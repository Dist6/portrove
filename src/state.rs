use crate::{
    activity::Activity,
    inventory,
    windows::{self, ChildProcess, Job, Listener},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const DEFAULT_MINUTES: u64 = 30;
pub const MAX_MINUTES: u64 = 24 * 60;

#[derive(Clone, Deserialize, Serialize)]
pub struct Project {
    pub name: String,
    pub alias: String,
    pub path: PathBuf,
    #[serde(default)]
    pub command: String,
    pub port: Option<u16>,
    pub avd: Option<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

#[derive(Deserialize)]
pub struct Start {
    pub alias: String,
    pub owner: Option<String>,
    pub bridge_pid: Option<u32>,
    pub origin: Option<String>,
    pub minutes: Option<u64>,
}

struct Run {
    id: String,
    alias: String,
    origin: String,
    owner: Option<String>,
    bridge: Option<windows::ProcessWatch>,
    batch: Option<String>,
    avd: Option<String>,
    job: Job,
    port: Option<u16>,
    fixed_port: bool,
    detected_port: Option<u16>,
    emulator: Option<u16>,
    command_process: Option<ChildProcess>,
    emulator_process: Option<ChildProcess>,
    started: Instant,
    expires: Option<Instant>,
    cpu_sample: Option<(Instant, i64)>,
    cpu: f64,
}

impl Run {
    fn expired(&self, now: Instant) -> bool {
        self.expires.is_some_and(|at| now >= at)
    }

    fn backend(&self, pids: &[u32], listeners: &[Listener]) -> Option<Listener> {
        let port = self.port?;
        let local = |l: &&Listener| {
            pids.contains(&l.pid)
                && (l.ip.is_loopback() || l.ip.is_unspecified())
                && !self
                    .emulator
                    .is_some_and(|emulator| l.port == emulator || l.port == emulator + 1)
        };
        let preferred = listeners
            .iter()
            .filter(local)
            .filter(|l| l.port == port)
            .min_by_key(|l| l.ip.is_ipv6());
        if preferred.is_some() || self.fixed_port || self.emulator.is_some() {
            return preferred.copied();
        }
        if let Some(port) = self.detected_port
            && let Some(listener) = listeners
                .iter()
                .filter(local)
                .filter(|listener| listener.port == port)
                .min_by_key(|listener| listener.ip.is_ipv6())
        {
            return Some(*listener);
        }
        let mut listeners = listeners.iter().filter(local);
        let mut selected = listeners.next()?;
        for listener in listeners {
            if listener.port != selected.port {
                return None;
            }
            if selected.ip.is_ipv6() && listener.ip.is_ipv4() {
                selected = listener;
            }
        }
        Some(*selected)
    }

    fn failure_code(&self) -> Option<u32> {
        [&self.command_process, &self.emulator_process]
            .into_iter()
            .filter_map(|process| process.as_ref()?.exit_code())
            .find(|&code| code != 0)
    }

    fn exit_code(&self) -> Option<u32> {
        self.failure_code().or_else(|| {
            self.command_process
                .as_ref()
                .or(self.emulator_process.as_ref())?
                .exit_code()
        })
    }

    fn summary(&mut self, pids: &[u32], rows: &[Listener], web_port: u16) -> Value {
        let now = Instant::now();
        if let Some(ticks) = self.job.cpu_ticks()
            && self.cpu_sample.is_none_or(|(previous, _)| {
                now.duration_since(previous) >= Duration::from_millis(500)
            })
        {
            if let Some((previous, old_ticks)) = self.cpu_sample {
                let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
                self.cpu = ((ticks - old_ticks).max(0) as f64
                    / 1e7
                    / now.duration_since(previous).as_secs_f64()
                    / cores
                    * 100.0)
                    .clamp(0.0, 100.0);
            }
            self.cpu_sample = Some((now, ticks));
        }
        let backend = self.backend(pids, rows);
        self.detected_port = backend.map(|listener| listener.port);
        let ports: Vec<_> = rows
            .iter()
            .filter(|r| pids.contains(&r.pid))
            .map(|r| r.port)
            .collect();
        let age = self.started.elapsed().as_secs();
        json!({
            "id": self.id, "alias": self.alias, "origin": self.origin,
            "avd":self.avd,"age": age,"batch":self.batch, "temporary": self.expires.is_some(),
            "stops_on_disconnect": self.bridge.is_some(),
            "expires_in": self.expires.map(|at| at.saturating_duration_since(now).as_secs()),
            "lan_ipv4":backend.is_some_and(|r|r.ip.is_ipv4()&&r.ip.is_unspecified()),
            "requested_port": self.port, "port": backend.map(|r| r.port), "ports": ports, "pids": pids,
            "url": backend.map(|_| local_url(&self.alias,web_port)),
            "emulator": self.emulator.map(|port| format!("emulator-{port}")),
            "awaiting_port": self.port.is_some() && backend.is_none() && age < 12,
            "exit_code": self.failure_code(),
            "cpu": self.cpu, "ram": pids.iter().map(|pid| windows::working_set(*pid)).sum::<u64>(),
        })
    }
}

pub struct State {
    pub data: PathBuf,
    pub port: u16,
    projects: Vec<Project>,
    runs: Vec<Run>,
    activity: Activity,
}

impl State {
    pub fn load(data: PathBuf, port: u16) -> io::Result<Self> {
        fs::create_dir_all(data.join("logs"))?;
        let projects = match fs::read(data.join("projects.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let activity = Activity::load(&data);
        Ok(Self {
            data,
            port,
            projects,
            runs: Vec::new(),
            activity,
        })
    }

    pub fn project(&self, alias: &str) -> Result<Project, String> {
        self.projects
            .iter()
            .find(|p| p.alias == alias)
            .cloned()
            .ok_or_else(|| "Project not found.".into())
    }

    // Each import is idempotent. An existing project keeps its user-defined launch settings.
    pub fn import_folder(&mut self, path: PathBuf, preview: &Value) -> Result<Value, String> {
        if let Some(existing) = self.projects.iter().find(|p| p.path == path) {
            return Ok(json!({"project": existing, "added": false}));
        }
        let command = match preview["commands"].as_array().map(Vec::as_slice) {
            Some([only]) => only.as_str().unwrap_or_default().to_owned(),
            _ => String::new(),
        };
        let project = Self::new_project(
            &self.projects,
            path,
            preview["name"].as_str().unwrap_or_default(),
            command,
        );
        let project = self.save_project(project, None)?;
        Ok(json!({"project":project,"added":true}))
    }

    fn new_project(existing: &[Project], path: PathBuf, title: &str, command: String) -> Project {
        let mut name = title.trim().to_owned();
        while name.len() > 120 {
            name.pop();
        }
        if name.is_empty() {
            name = "Local project".into();
        }
        let mut base = crate::project_setup::alias(&name);
        if !valid_alias(&base) {
            base = "project".into();
        }
        let mut alias = base.clone();
        for index in 2.. {
            if !existing.iter().any(|p| p.alias == alias) {
                break;
            }
            let suffix = format!("-{index}");
            alias = format!("{}{}", &base[..base.len().min(60 - suffix.len())], suffix);
        }
        Project {
            name,
            alias,
            path,
            command,
            port: None,
            avd: None,
            services: vec![],
            parent: None,
        }
    }

    pub fn import_plan(
        &mut self,
        path: PathBuf,
        plan: &Value,
        choices: &Value,
    ) -> Result<Value, String> {
        if let Some(existing) = self.projects.iter().find(|p| p.path == path) {
            return Ok(json!({"project":existing,"added":false}));
        }
        let folders = plan["folders"].as_array().ok_or("Missing folder list")?;
        let mut selected = choices.as_object().ok_or("Invalid selection")?.clone();
        let mut next = self.projects.clone();
        let mut main = Self::new_project(
            &next,
            path.clone(),
            folders[0]["name"].as_str().unwrap_or_default(),
            String::new(),
        );
        let index = next.len();
        next.push(main.clone());
        for item in folders {
            let relative = item["folder"].as_str().ok_or("Invalid folder")?;
            let Some(choice) = selected.remove(relative) else {
                continue;
            };
            let command = choice.as_str().ok_or("Invalid command")?;
            if !["commands", "alternatives"].iter().any(|k| {
                item[*k]
                    .as_array()
                    .is_some_and(|options| options.contains(&choice))
            }) {
                return Err(
                    "The project changed. Choose the folder again to review its commands.".into(),
                );
            }
            if relative.is_empty() {
                main.command = command.to_owned();
                continue;
            }
            let folder = local_folder(&path.join(relative))?;
            if !folder.starts_with(&path) || folder == path {
                return Err("Service must be inside this project.".into());
            }
            if next.iter().any(|p| p.path == folder) {
                return Err(format!(
                    "{relative} is already saved. Skip it here and link it under Services."
                ));
            }
            let mut service = Self::new_project(
                &next,
                folder,
                &format!("{} {relative}", main.alias),
                command.to_owned(),
            );
            service.name = relative.chars().take(30).collect();
            service.parent = Some(main.alias.clone());
            main.services.push(service.alias.clone());
            next.push(service);
        }
        if !selected.is_empty() {
            return Err("Folder list changed. Choose the project again.".into());
        }
        next[index] = main.clone();
        self.persist(next)?;
        Ok(json!({"project":main,"added":true}))
    }

    pub fn save_project(
        &mut self,
        mut project: Project,
        replacing: Option<&str>,
    ) -> Result<Project, String> {
        project.name = project.name.trim().into();
        project.alias = project.alias.trim().to_ascii_lowercase();
        if project.name.is_empty() || project.name.len() > 120 || !valid_alias(&project.alias) {
            return Err("Enter a name and an alias using letters, numbers, or hyphens.".into());
        }
        if project.port == Some(0)
            || project.command.contains(['\r', '\n', '\0'])
            || project.command.len() > 4000
        {
            return Err("Check the app port and startup command.".into());
        }
        project.avd = project.avd.take().filter(|s| !s.is_empty());
        if project.avd.as_ref().is_some_and(|avd| {
            avd.len() > 100
                || !avd
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        }) {
            return Err("The AVD name contains unsupported characters.".into());
        }
        if project.port.is_some_and(|p| {
            p == self.port
                || self
                    .projects
                    .iter()
                    .any(|other| other.port == Some(p) && Some(other.alias.as_str()) != replacing)
        }) {
            return Err("This port is reserved. Choose another app port.".into());
        }
        if self
            .projects
            .iter()
            .any(|p| p.alias == project.alias && replacing != Some(p.alias.as_str()))
        {
            return Err("This alias is already in use.".into());
        }
        if let Some(old) = replacing {
            self.project(old)?;
            if self.runs.iter().any(|run| run.alias == old) {
                return Err("Stop the project before editing it.".into());
            }
        }
        project.path = local_folder(&project.path)?;
        let mut next = self.projects.clone();
        if let Some(old) = replacing {
            let index = next.iter().position(|p| p.alias == old).unwrap();
            project.services = next[index].services.clone();
            project.parent = next[index].parent.clone();
            for other in &mut next {
                if other.parent.as_deref() == Some(old) {
                    other.parent = Some(project.alias.clone());
                }
                for link in &mut other.services {
                    if link == old {
                        link.clone_from(&project.alias);
                    }
                }
            }
            next[index] = project.clone();
        } else {
            project.services.clear();
            project.parent = None;
            next.push(project.clone());
        }
        self.persist(next)?;
        Ok(project)
    }

    pub fn forget(&mut self, alias: &str) -> Result<(), String> {
        self.project(alias)?;
        if self.runs.iter().any(|run| run.alias == alias) {
            return Err("Stop the project before removing it.".into());
        }
        self.persist(
            self.projects
                .iter()
                .filter(|p| p.alias != alias)
                .cloned()
                .map(|mut p| {
                    p.services.retain(|a| a != alias);
                    if p.parent.as_deref() == Some(alias) {
                        p.parent = None;
                    }
                    p
                })
                .collect(),
        )
    }

    pub fn link_service(&mut self, alias: &str, service: &str, add: bool) -> Result<Value, String> {
        let mut next = self.projects.clone();
        self.project(service)?;
        if alias == service {
            return Err("Select another project.".into());
        }
        let main = next
            .iter_mut()
            .find(|p| p.alias == alias)
            .ok_or("Project not found")?;
        main.services.retain(|a| a != service);
        if add {
            main.services.push(service.to_owned());
        }
        let links = json!(main.services);
        if !add
            && let Some(child) = next
                .iter_mut()
                .find(|p| p.alias == service && p.parent.as_deref() == Some(alias))
        {
            child.parent = None;
        }
        self.persist(next)?;
        Ok(links)
    }

    // A bundle is a flat launch plan. Never claim or stop an already running service.
    pub fn bundle(&mut self, input: Start) -> Result<Value, String> {
        self.sweep();
        let main = self.project(&input.alias)?;
        let mut aliases = main.services;
        if !main.command.is_empty() || main.avd.is_some() {
            aliases.push(main.alias);
        }
        if aliases.is_empty() {
            return Err("Choose at least one service.".into());
        }
        for alias in &aliases {
            self.project(alias)?;
            if self
                .runs
                .iter()
                .any(|r| &r.alias == alias && r.expires.is_some() && r.owner != input.owner)
            {
                return Err(format!(
                    "{alias} is temporary in another session. Keep it running first."
                ));
            }
        }
        let batch = windows::random_id().map_err(to_string)?;
        let mut started = vec![];
        let mut reused = vec![];
        for alias in aliases {
            if let Some(run) = self.runs.iter().find(|r| r.alias == alias) {
                reused.push(json!({"id":run.id,"alias":alias}));
                continue;
            }
            match self.start(Start {
                alias: alias.clone(),
                owner: input.owner.clone(),
                bridge_pid: input.bridge_pid,
                origin: input.origin.clone(),
                minutes: input.minutes,
            }) {
                Ok(info) => {
                    if let Some(r) = self.runs.iter_mut().find(|r| r.id == info["id"]) {
                        r.batch = Some(batch.clone());
                    }
                    started.push(info);
                }
                Err(reason) => {
                    self.stop_batch(&batch, input.owner.as_deref())?;
                    return Err(format!("{alias}: {reason}"));
                }
            }
        }
        Ok(json!({"started":started,"reused":reused,"batch":batch}))
    }

    pub fn stop_batch(&mut self, batch: &str, owner: Option<&str>) -> Result<Value, String> {
        let ids: Vec<_> = self
            .runs
            .iter()
            .rev()
            .filter(|r| r.batch.as_deref() == Some(batch))
            .map(|r| r.id.clone())
            .collect();
        for id in &ids {
            self.check_owner(id, owner)?;
        }
        for id in &ids {
            self.stop(id, owner)?;
        }
        Ok(json!({"stopped":ids}))
    }

    pub fn schedule(&mut self, id: &str, minutes: u64) -> Result<Value, String> {
        let run = self
            .runs
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or("This run has ended.")?;
        run.expires = Some(deadline(Instant::now(), minutes));
        Ok(json!({"scheduled":id}))
    }

    fn persist(&mut self, projects: Vec<Project>) -> Result<(), String> {
        let temp = self.data.join("projects.new.json");
        fs::write(
            &temp,
            serde_json::to_vec_pretty(&projects).map_err(to_string)?,
        )
        .map_err(to_string)?;
        fs::rename(temp, self.data.join("projects.json")).map_err(to_string)?;
        self.projects = projects;
        Ok(())
    }

    pub fn sweep(&mut self) {
        let now = Instant::now();
        let mut finished = Vec::new();
        self.runs.retain(|run| {
            let exited = run.job.pids().is_ok_and(|pids| pids.is_empty());
            let expired = run.expired(now);
            // Some clients terminate the MCP bridge before it can send cleanup.
            let disconnected = run
                .bridge
                .as_ref()
                .is_some_and(windows::ProcessWatch::exited);
            if !exited && !expired && !disconnected {
                return true;
            }
            let code = if expired || disconnected {
                None
            } else {
                run.exit_code()
            };
            let outcome = if disconnected {
                "Agent disconnected"
            } else if expired {
                "Expired"
            } else if code.is_some_and(|code| code != 0) {
                "Failed"
            } else {
                "Exited"
            };
            finished.push((run.id.clone(), outcome, code));
            false
        });
        self.activity.finish(finished);
    }

    pub fn activity(&mut self) -> Value {
        self.sweep();
        self.activity.report(true)
    }

    pub fn finish_runs(&mut self) {
        self.activity.finish(
            self.runs
                .drain(..)
                .map(|run| (run.id, "Portrove quit", None)),
        );
    }

    // Tray polling must not sample CPU, RAM or TCP listeners.
    pub fn tray_alerts(&self, since: u64) -> Value {
        let now = crate::activity::timestamp();
        json!({
            "checked": now,
            "failures": self.activity.failures_since(since.max(now.saturating_sub(60_000))),
            "due": self.expiring(true)
        })
    }

    pub fn expiring(&self, details: bool) -> Value {
        let now = Instant::now();
        Value::Array(
            self.runs
                .iter()
                .filter_map(|run| {
                    let remaining = run.expires?.checked_duration_since(now)?;
                    if remaining > Duration::from_secs(120) {
                        return None;
                    }
                    if !details {
                        return Some(json!(run.id));
                    }
                    let name = self
                        .projects
                        .iter()
                        .find(|p| p.alias == run.alias)
                        .map(|p| &p.name)
                        .unwrap_or(&run.alias);
                    Some(json!({"id":run.id,"name":name,"seconds":remaining.as_secs()}))
                })
                .collect(),
        )
    }

    pub fn status(&mut self) -> Value {
        self.snapshot(true)
    }

    pub fn overview(&mut self) -> Value {
        self.snapshot(false)
    }

    fn snapshot(&mut self, include_ports: bool) -> Value {
        self.sweep();
        let rows = if include_ports || !self.runs.is_empty() {
            windows::listeners()
        } else {
            Vec::new()
        };
        let mut managed = Vec::new();
        let mut runs = Vec::new();
        for run in &mut self.runs {
            let mut pids = run.job.pids().unwrap_or_default();
            pids.sort_unstable();
            runs.push(run.summary(&pids, &rows, self.port));
            if include_ports {
                managed.extend(pids);
            }
        }
        let mut snapshot = json!({ "projects": self.projects, "runs": runs, "last_runs": self.activity.latest(), "dashboard_port": self.port,
            "executable": std::env::current_exe().ok() });
        if include_ports {
            snapshot["ports"] = json!(port_inventory(&rows, &managed));
        }
        snapshot
    }

    pub fn start(&mut self, input: Start) -> Result<Value, String> {
        self.sweep();
        let project = self.project(&input.alias)?;
        self.launch(input, project)
    }

    pub fn start_avd(&mut self, name: &str) -> Result<Value, String> {
        self.sweep();
        if !crate::android_workspace::valid_avd(name) {
            return Err("Invalid emulator name.".into());
        }
        let alias = format!(
            "android-{}",
            &windows::random_id().map_err(to_string)?[..12]
        );
        let project = Project {
            name: name.into(),
            alias: alias.clone(),
            path: self.data.clone(),
            command: String::new(),
            avd: Some(name.into()),
            parent: None,
            services: vec![],
            port: None,
        };
        self.launch(
            Start {
                alias,
                owner: None,
                bridge_pid: None,
                origin: Some("Android".into()),
                minutes: None,
            },
            project,
        )
    }

    fn launch(&mut self, input: Start, project: Project) -> Result<Value, String> {
        let bridge = match (input.owner.as_ref(), input.minutes, input.bridge_pid) {
            (Some(_), Some(_), Some(pid)) => Some(
                windows::ProcessWatch::open(pid)
                    .map_err(|e| format!("Could not watch the MCP connection: {e}"))?,
            ),
            _ => None,
        };
        if let Some(name) = project.avd.as_deref() {
            if self.runs.iter().any(|r| r.avd.as_deref() == Some(name)) {
                return Err(format!("{name} is already running in Portrove."));
            }
            if input.owner.is_some()
                && crate::android_workspace::profiles(&self.data)?[name] == "Primary"
            {
                return Err("This emulator is marked Primary. Choose a testing device.".into());
            }
        }
        if self.runs.iter().any(|run| run.alias == project.alias) {
            return Err("This project is already running.".into());
        }
        let command = project.command.trim();
        if command.is_empty() && project.avd.is_none() {
            return Err("Set a startup command or an Android emulator for this project.".into());
        }
        let rows = windows::listeners();
        let mut reserved: Vec<u16> = self
            .runs
            .iter()
            .flat_map(|r| {
                [r.port, r.emulator, r.emulator.map(|port| port + 1)]
                    .into_iter()
                    .flatten()
            })
            .collect();
        reserved.push(self.port);
        reserved.extend(
            self.projects
                .iter()
                .filter(|p| p.alias != project.alias)
                .filter_map(|p| p.port),
        );
        let unavailable =
            |port| reserved.contains(&port) || rows.iter().any(|row| row.port == port);
        let port = if command.is_empty() {
            None
        } else if let Some(port) = project.port {
            if unavailable(port) || !available(port) {
                return Err(format!(
                    "Port {port} is in use. Choose a different app port."
                ));
            }
            Some(port)
        } else {
            let mut selected = None;
            for _ in 0..20 {
                let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(to_string)?;
                let port = socket.local_addr().map_err(to_string)?.port();
                if !unavailable(port) {
                    selected = Some(port);
                    break;
                }
            }
            Some(selected.ok_or("No app port is available.")?)
        };
        let emulator = if project.avd.is_some() {
            let port = (5554..=5584)
                .step_by(2)
                .find(|p| {
                    Some(*p) != port
                        && Some(*p + 1) != port
                        && !unavailable(*p)
                        && !unavailable(*p + 1)
                        && available(*p)
                        && available(*p + 1)
                })
                .ok_or("No port pair is available for the emulator.")?;
            Some(port)
        } else {
            None
        };
        let id = windows::random_id().map_err(to_string)?;
        let mut log = File::options()
            .create_new(true)
            .append(true)
            .open(self.data.join("logs").join(format!("{id}.log")))
            .map_err(to_string)?;
        let origin = input.origin.unwrap_or_else(|| "Manual".into());
        self.activity
            .started(&id, &project.alias, project.name, &origin, port);
        let launch = (|| -> Result<_, String> {
            let job = Job::new().map_err(|e| format!("Could not create the process group: {e}"))?;
            let command_process = if let Some(port) = port {
                let system = std::env::var_os("SystemRoot")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
                // cmd.exe interprets a slash in its command line as an option.
                let cmd = system.join("System32").join("cmd.exe");
                Some(
                    job.spawn(
                        &cmd,
                        &format!("/D /S /C \"{command}\""),
                        &project.path,
                        &log,
                        &[("PORT", port.to_string()), ("PORTROVE_RUN_ID", id.clone())],
                    )
                    .map_err(|e| format!("Could not start the command: {e}"))?,
                )
            } else {
                None
            };
            let emulator_process = if let (Some(avd), Some(port)) = (&project.avd, emulator) {
                let binary = inventory::android_tool("emulator")
                    .ok_or("Android Emulator is missing or is not on PATH.")?;
                Some(
                    job.spawn(
                        &binary,
                        &format!("-avd \"{avd}\" -port {port} -no-snapshot-save"),
                        &project.path,
                        &log,
                        &[("PORTROVE_RUN_ID", id.clone())],
                    )
                    .map_err(|e| format!("Could not start the AVD {avd}: {e}"))?,
                )
            } else {
                None
            };
            Ok((job, command_process, emulator_process))
        })();
        let (job, command_process, emulator_process) = match launch {
            Ok(launch) => launch,
            Err(error) => {
                let _ = writeln!(log, "Portrove error: {error}");
                self.activity.finish([(id, "Failed", None)]);
                return Err(error);
            }
        };
        let now = Instant::now();
        let expires = input.minutes.map(|minutes| deadline(now, minutes));
        let run = Run {
            id: id.clone(),
            alias: project.alias,
            origin,
            owner: input.owner,
            bridge,
            job,
            batch: None,
            avd: project.avd,
            port,
            fixed_port: project.port.is_some(),
            detected_port: None,
            emulator,
            command_process,
            emulator_process,
            started: now,
            expires,
            cpu_sample: None,
            cpu: 0.0,
        };
        self.runs.push(run);
        Ok(json!({
            "id": id, "alias": input.alias, "port": port, "emulator": emulator.map(|p| format!("emulator-{p}")),
            "url": port.map(|_| local_url(&input.alias,self.port)),
            "temporary": expires.is_some(),
        }))
    }

    pub fn stop(&mut self, id: &str, owner: Option<&str>) -> Result<Value, String> {
        self.check_owner(id, owner)?;
        let Some(index) = self.runs.iter().position(|run| run.id == id) else {
            return Ok(json!({ "stopped": false }));
        };
        self.runs[index].job.stop().map_err(to_string)?;
        self.runs.remove(index);
        self.activity.finish([(id.to_owned(), "Stopped", None)]);
        Ok(json!({ "stopped": true }))
    }

    fn check_owner(&self, id: &str, owner: Option<&str>) -> Result<(), String> {
        if let Some(owner) = owner
            && self
                .runs
                .iter()
                .any(|run| run.id == id && run.owner.as_deref() != Some(owner))
        {
            return Err("This run belongs to another session.".into());
        }
        Ok(())
    }

    pub fn keep(&mut self, id: &str, owner: Option<&str>) -> Result<Value, String> {
        self.sweep();
        self.check_owner(id, owner)?;
        let run = self
            .runs
            .iter_mut()
            .find(|run| run.id == id)
            .ok_or("This run has already ended.")?;
        run.expires = None;
        run.bridge = None;
        Ok(json!({ "id": id, "temporary": false }))
    }

    pub fn renew(&mut self, id: &str, owner: Option<&str>, minutes: u64) -> Result<Value, String> {
        self.sweep();
        self.check_owner(id, owner)?;
        let run = self
            .runs
            .iter_mut()
            .find(|run| run.id == id)
            .ok_or("This run has already ended.")?;
        if run.expires.is_some() {
            run.expires = Some(deadline(Instant::now(), minutes));
        }
        Ok(json!({ "id": id, "temporary": run.expires.is_some() }))
    }

    pub fn cleanup(&mut self, owner: &str) {
        let removed = self.runs.extract_if(.., |run| {
            run.owner.as_deref() == Some(owner) && run.expires.is_some()
        });
        self.activity
            .finish(removed.map(|run| (run.id, "Agent disconnected", None)));
    }

    pub fn backend(&self, alias: &str) -> Option<Listener> {
        let run = self
            .runs
            .iter()
            .find(|run| run.alias == alias && !run.expired(Instant::now()))?;
        run.backend(&run.job.pids().ok()?, &windows::listeners())
    }
}

fn deadline(now: Instant, minutes: u64) -> Instant {
    now + Duration::from_secs(minutes.clamp(1, MAX_MINUTES) * 60)
}

fn port_inventory(rows: &[Listener], managed: &[u32]) -> Vec<Value> {
    let mut names = std::collections::HashMap::new();
    rows.iter().filter(|r| r.pid != std::process::id()).map(|r| {
        let name = names.entry(r.pid).or_insert_with(|| windows::process_name(r.pid));
        json!({ "ip": r.ip, "port": r.port, "pid": r.pid, "name": name, "managed": managed.contains(&r.pid) })
    }).collect()
}

pub fn local_folder(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("Choose a project folder on this PC.".into());
    }
    let path = path
        .canonicalize()
        .map_err(|error| format!("Project folder: {error}"))?;
    if !path.is_dir() {
        return Err("Choose a folder.".into());
    }
    let path_text = path.to_string_lossy();
    let local = if let Some(unc) = path_text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(normal) = path_text.strip_prefix(r"\\?\") {
        PathBuf::from(normal)
    } else {
        path
    };
    if local.to_string_lossy().starts_with(r"\\") {
        return Err("Choose a folder on a local Windows drive.".into());
    }
    Ok(local)
}

fn local_url(alias: &str, port: u16) -> String {
    if port == 80 {
        format!("http://{alias}.localhost")
    } else {
        format!("http://{alias}.localhost:{port}")
    }
}

pub fn valid_alias(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 60
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && value != "localhost"
}

fn available(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}

fn to_string(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn tail(data: &Path, id: &str) -> Result<String, String> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid run ID.".into());
    }
    let mut file = File::open(data.join("logs").join(format!("{id}.log"))).map_err(to_string)?;
    let bytes = file.metadata().map_err(to_string)?.len();
    file.seek(io::SeekFrom::Start(bytes.saturating_sub(65536)))
        .map_err(to_string)?;
    let mut buffer = Vec::new();
    file.take(65536)
        .read_to_end(&mut buffer)
        .map_err(to_string)?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}
