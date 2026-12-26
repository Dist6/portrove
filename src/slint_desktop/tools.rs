use super::{App, Confirmation, Page, Reply, ResultValue, ToolRow, slint_model, tables::byte_size};
use crate::dashboard_model::{text, values};
use serde_json::{Value, json};
use std::path::Path;

fn row(title: impl AsRef<str>, note: impl AsRef<str>, button: &str, key: &str) -> ToolRow {
    ToolRow {
        title: title.as_ref().into(),
        note: note.as_ref().into(),
        button: button.into(),
        key: key.into(),
    }
}

pub(super) struct ImportReview {
    plan: Value,
    choices: std::collections::BTreeMap<String, String>,
}

fn options(folder: &Value) -> impl Iterator<Item = &Value> {
    values(&folder["commands"]).chain(values(&folder["alternatives"]))
}

impl ImportReview {
    fn new(plan: Value) -> Self {
        let folders = &plan["folders"];
        let root_has_options = options(&folders[0]).next().is_some();
        let choices = values(folders)
            .filter_map(|item| {
                let path = text(&item["folder"]);
                let [command] = item["commands"].as_array()?.as_slice() else {
                    return None;
                };
                (path.is_empty() || !root_has_options)
                    .then(|| (path.to_owned(), text(command).to_owned()))
            })
            .collect();
        Self { plan, choices }
    }

    fn toggle(&mut self, key: &str) {
        let Some((i, j)) = key
            .split_once(':')
            .and_then(|(i, j)| Some((i.parse::<usize>().ok()?, j.parse::<usize>().ok()?)))
        else {
            return;
        };
        let item = &self.plan["folders"][i];
        let Some(command) = options(item).nth(j).and_then(Value::as_str) else {
            return;
        };
        let path = text(&item["folder"]);
        if self.choices.remove(path).as_deref() != Some(command) {
            self.choices.insert(path.into(), command.into());
        }
    }
}

#[test]
fn review_does_not_guess_between_commands_or_duplicate_a_root_launcher() {
    let mut plan = json!({"folders":[
        {"folder":"","commands":["npm run dev"]},
        {"folder":"frontend","commands":["npm run dev"]},
        {"folder":"api","commands":["npm run dev","npm run start"]},
        {"folder":"other","commands":[],"alternatives":["npm run preview"]}
    ]});
    let root = ImportReview::new(plan.clone());
    assert_eq!(root.choices.len(), 1);
    assert_eq!(root.choices[""], "npm run dev");
    plan["folders"][0]["commands"] = json!([]);
    let mut review = ImportReview::new(plan);
    assert_eq!(review.choices.len(), 1);
    assert_eq!(review.choices["frontend"], "npm run dev");
    review.toggle("2:0");
    review.toggle("2:1");
    assert_eq!(review.choices["api"], "npm run start");
    review.toggle("2:1");
    assert!(!review.choices.contains_key("api"));
}

impl App {
    fn show_import(&self) {
        let Some(review) = &self.import_review else {
            return;
        };
        let plan = &review.plan;
        let folders = &plan["folders"];
        let name = text(&folders[0]["name"]);
        let stack = ["frontend", "backend", "databases"]
            .iter()
            .flat_map(|key| values(&plan["stack"][*key]))
            .filter_map(|tech| tech["name"].as_str())
            .take(6)
            .collect::<Vec<_>>()
            .join(" · ");
        let mut rows = vec![];
        let can_start = !review.choices.is_empty();
        let mut count = 0;
        for (i, item) in values(folders).enumerate() {
            let path = text(&item["folder"]);
            let title = if path.is_empty() {
                "Start command"
            } else {
                path
            };
            for (j, cmd) in options(item).enumerate() {
                let selected = review.choices.get(path).is_some_and(|c| c == text(cmd));
                rows.push(row(
                    title,
                    text(cmd),
                    if selected { "✓ Selected" } else { "Select" },
                    &format!("pick-command:{i}:{j}"),
                ));
                count += 1;
            }
        }
        if !stack.is_empty() {
            rows.insert(0, row("Detected technologies", stack, "", ""));
        }
        let note = if count == 0 {
            rows.push(row(
                "No start command found",
                "Use Set up on the project page to add a command later.",
                "",
                "",
            ));
            "You can add this folder now to explore its files and Git history."
        } else if !can_start {
            "Select a command to run this project, or just save the folder."
        } else if count == 1 {
            if let Some(command) = rows.last_mut() {
                command.button = "".into();
                command.key = "".into();
            }
            "Add only saves the project. Add & start runs the command below. Only run trusted code."
        } else {
            "Choose one command per folder. Add & start runs the selected commands."
        };
        self.sheet(&format!("Add {name}"), note, rows, false);
        if let Some(w) = &self.window {
            w.set_reviewing_import(true);
            w.set_can_start_import(can_start);
        }
    }

    fn sheet(&self, title: &str, note: &str, rows: Vec<ToolRow>, back: bool) {
        if let Some(w) = &self.window {
            w.set_reviewing_import(false);
            w.set_tools_qr(slint::Image::default());
            w.set_tools_title(title.into());
            w.set_tools_subtitle(note.into());
            w.set_tools_rows(slint_model(rows));
            w.set_tools_back(back);
            w.set_tools_busy(false);
        }
    }

    pub(super) fn tools(&mut self, key: &str) {
        self.tool_id += 1;
        let id = self.tool_id;
        let alias = self.project.clone();
        let project = self.project(&alias);
        let (action, value) = key.split_once(':').unwrap_or((key, ""));
        let close = |app: &App| app.sheet("", "", vec![], false);
        match action {
            "close" => {
                self.import_review = None;
                close(self)
            }
            "ignore" => {
                if let Ok(port) = value.parse::<u16>() {
                    self.ignored_ports.insert(port);
                }
                self.tools("discover");
            }
            "reset-ignored" => {
                self.ignored_ports.clear();
                self.tools("discover");
            }
            "single" => {
                close(self);
                self.start(&alias)
            }

            "back" => close(self),
            "timer" => {
                if let Some(run) = self.project_run(&alias)["id"].as_str() {
                    self.tools(&format!("schedule:{run}"));
                }
            }
            "address" => self.show_address(),
            "qr" => self.show_qr(value),
            "edit" => {
                close(self);
                self.begin_editor(&alias)
            }
            "refresh" => {
                close(self);
                self.action("project-refresh")
            }
            "logs" => {
                close(self);
                self.select("logs".into())
            }
            "ports" => {
                close(self);
                self.navigate(Page::Ports)
            }
            "folder" => self.open_folder(Path::new(text(&project["path"]))),
            "pick-command" => {
                if let Some(review) = &mut self.import_review {
                    review.toggle(value);
                    self.show_import();
                }
            }
            "save-import" | "start-import" => {
                let Some(review) = self.import_review.take() else {
                    return;
                };
                close(self);
                if let Some(w) = &self.window {
                    w.set_importing(true);
                }
                self.call(
                    Reply::Imported {
                        start: action == "start-import" && !review.choices.is_empty(),
                    },
                    "POST",
                    "/api/projects/import",
                    Some(json!({"path":review.plan["path"],"choices":review.choices})),
                );
            }
            "inspect" => {
                close(self);
                self.inspect(value.to_owned())
            }
            "copy" => self.copy("Copied.", value),
            "stop" => {
                close(self);
                self.request_stop(value.to_owned())
            }
            "keep" | "schedule" => {
                close(self);
                self.call(
                    Reply::Changed,
                    "POST",
                    format!("/api/runs/{action}"),
                    Some(json!({"id":value,"minutes":30})),
                );
            }
            "services" => self.show_services(),
            "ask-start" => {
                let names = values(&project["services"])
                    .map(text)
                    .chain(
                        (!text(&project["command"]).is_empty() || project["avd"].is_string())
                            .then_some(alias.as_str()),
                    )
                    .collect::<Vec<_>>()
                    .join(", ");
                self.confirm(
                    Confirmation::Tool("launch".into()),
                    &format!("Run the saved commands for {names}? Only start trusted services."),
                )
            }
            "ask-stop" => {
                let names = values(&self.overview()["runs"])
                    .filter(|r| r["batch"] == value)
                    .map(|r| text(&r["alias"]))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.confirm(
                    Confirmation::Tool(format!("batch:{value}")),
                    &format!("Stop {names}? Other runs will stay active."),
                )
            }
            "avd-start" => {
                close(self);
                self.call(
                    Reply::Changed,
                    "POST",
                    "/api/android/start",
                    Some(json!({"name":value})),
                )
            }
            "ask-recycle" | "recycle" => {
                let root = Path::new(text(&project["path"]));
                if !self.project_run(&alias).is_null() {
                    self.notice("Stop the project before cleaning caches.");
                    return;
                }
                let Some(dir) = crate::inventory::cache_path(root, value) else {
                    self.notice("The cache is missing or linked.");
                    return;
                };
                if values(&self.overview()["projects"])
                    .any(|p| Path::new(text(&p["path"])).starts_with(&dir))
                {
                    self.notice("A registered project uses this folder.");
                    return;
                }
                if action == "ask-recycle" {
                    self.confirm(Confirmation::Tool(format!("recycle:{value}")),&format!("Move {value} for {alias} to the Recycle Bin? Stop any external builds first."));
                } else {
                    match super::platform::recycle_cache(&dir) {
                        Ok(()) => self.tools("storage"),
                        Err(e) => self.notice(&e),
                    }
                }
            }
            "launch" | "batch" => {
                close(self);
                self.call(
                    Reply::Changed,
                    "POST",
                    if action == "launch" {
                        "/api/services/start"
                    } else {
                        "/api/services/stop"
                    },
                    Some(json!({"alias":alias,"batch":value})),
                )
            }
            _ => {
                let (route, body) = match action {
                    "import" => ("/api/projects/plan".into(), Some(json!({"path":value}))),
                    "devices" => ("/api/android/profiles".into(), None),
                    "profile" => {
                        let Some((name, role)) = value.split_once(':') else {
                            return;
                        };
                        (
                            "/api/android/profile".into(),
                            Some(json!({"name":name,"role":role})),
                        )
                    }
                    "link" | "unlink" => (
                        "/api/services/link".into(),
                        Some(json!({"alias":alias,"service":value,"add":action=="link"})),
                    ),
                    "discover" => (format!("/api/{action}"), None),
                    "diagnose" | "verify" => (
                        "/api/diagnose".into(),
                        Some(json!({"alias":alias,"verify":action=="verify"})),
                    ),
                    "requirements" => (format!("/api/requirements/{alias}"), None),
                    "storage" => (format!("/api/disk/{alias}"), None),
                    "latest" => ("/api/package/latest".into(), Some(json!({"package":value}))),
                    _ => return,
                };
                self.sheet(
                    "Checking…",
                    "You can close this panel while the check runs.",
                    vec![],
                    !alias.is_empty(),
                );
                if let Some(w) = &self.window {
                    w.set_tools_busy(true);
                }
                self.call(
                    Reply::Tools(id, key.into()),
                    if body.is_some() { "POST" } else { "GET" },
                    route,
                    body,
                );
            }
        }
    }

    pub(super) fn tool_result(&mut self, id: u64, key: &str, result: ResultValue) {
        if id != self.tool_id || self.window.is_none() {
            return;
        }
        let data = match result {
            Ok(data) => data,
            Err(message) => {
                self.sheet(
                    "Check unavailable",
                    "",
                    vec![row("Try again", message, "Retry", key)],
                    !self.project.is_empty(),
                );
                return;
            }
        };
        if key.starts_with("import:") {
            self.import_review = Some(ImportReview::new(data));
            self.show_import();
            return;
        }
        let mut list = vec![];
        let mut add = |title: &str, note: &str, button: &str, key: &str| {
            list.push(row(title, note, button, key))
        };
        let (title, note) = match key.split(':').next().unwrap_or_default() {
            "link" | "unlink" => {
                if let Some(p) = self.snapshot["overview"]["projects"]
                    .as_array_mut()
                    .and_then(|projects| projects.iter_mut().find(|p| p["alias"] == self.project))
                {
                    p["services"] = data;
                }
                self.tools("services");
                self.refresh();
                return;
            }
            "devices" | "profile" => {
                for avd in values(&self.snapshot["items"]["avds"]) {
                    let name = text(&avd["name"]);
                    let role = data[name].as_str().unwrap_or("Standard");
                    let next = match role {
                        "Testing" => "Primary",
                        "Primary" => "Standard",
                        _ => "Testing",
                    };
                    let run = values(&self.overview()["runs"]).find(|r| r["avd"] == name);
                    if let Some(run) = run {
                        if run["origin"] == "Android" {
                            add(
                                name,
                                "Started by Portrove",
                                "Stop",
                                &format!("stop:{}", text(&run["id"])),
                            )
                        } else {
                            add(name, "Running with a project. Stop from Projects.", "", "")
                        }
                    } else {
                        add(
                            name,
                            "Launch independently from a project.",
                            "Start",
                            &format!("avd-start:{name}"),
                        )
                    }
                    add(
                        &format!("{name} · {role}"),
                        "Change the recommendation priority.",
                        &format!("→ {next}"),
                        &format!("profile:{name}:{next}"),
                    );
                }
                if list.is_empty() {
                    list.push(row(
                        "No emulators found",
                        "Create a virtual device in Android Studio first.",
                        "",
                        "",
                    ))
                }
                self.sheet("Virtual devices","Testing is preferred. Primary is excluded from recommendations and project starts through MCP.",list,false);
                return;
            }
            "discover" => {
                if values(&data["external"]).next().is_none() {
                    add(
                        "No external apps found",
                        "No other development ports were detected.",
                        "",
                        "",
                    );
                }
                if !self.ignored_ports.is_empty() {
                    add(
                        "Hidden ports",
                        "Hidden until Portrove quits.",
                        "Show all",
                        "reset-ignored",
                    );
                }
                let mut candidates: Vec<_> = values(&data["external"]).collect();
                candidates.sort_by_key(|p| !p["folder"].is_string());
                for p in candidates {
                    if self
                        .ignored_ports
                        .contains(&(p["port"].as_u64().unwrap_or_default() as u16))
                    {
                        continue;
                    }

                    let title = format!("{} · :{}", text(&p["name"]), p["port"]);
                    let age = p["age"]
                        .as_u64()
                        .map(|s| format!("{} min", s / 60))
                        .unwrap_or_else(|| "Age unknown".into());
                    let details = format!(
                        "PID {} · {} · {}",
                        p["pid"],
                        age,
                        byte_size(p["ram"].as_u64())
                    );
                    if let Some(alias) = p["registered"].as_str() {
                        add(
                            &title,
                            &format!("{alias} · {details}"),
                            "Project",
                            &format!("inspect:{alias}"),
                        )
                    } else if let Some(folder) = p["folder"].as_str() {
                        add(
                            &title,
                            &super::view::path_preview(folder),
                            "Add folder",
                            &format!("import:{folder}"),
                        )
                    } else {
                        let note = if let Some(name) = p["possible_alias"].as_str() {
                            format!("{details} · Possible match: {name}")
                        } else {
                            details
                        };
                        add(&title, &note, "Hide port", &format!("ignore:{}", p["port"]))
                    }
                }
                (
                    "Project folders",
                    "Check the folder before adding it. Saving a project won’t start or stop any services. Unrecognized ports can be hidden.",
                )
            }
            "diagnose" | "verify" => {
                let problem = text(&data["title"]);
                let help = text(&data["help"]);
                let missing_script = problem == "Startup script not found";
                if missing_script {
                    add(problem, help, "Edit command", "edit");
                    add(
                        "Run output",
                        "Read the original error message.",
                        "Logs",
                        "logs",
                    );
                } else {
                    add(problem, help, "Logs", "logs");
                }
                if let Some(pid) = data["holder"]["pid"].as_u64() {
                    add(
                        "Port in use",
                        &format!("{} · PID {pid}", text(&data["holder"]["name"])),
                        "Ports",
                        "ports",
                    )
                }
                if self.project_run(&self.project)["url"].is_string() {
                    add(
                        "Check HTTP",
                        "Send HEAD / to this local service.",
                        "Check",
                        "verify",
                    )
                }
                if !missing_script {
                    add(
                        "Startup settings",
                        "Check the command, emulator or port.",
                        "Edit",
                        "edit",
                    );
                }
                let prompt = format!(
                    "Help diagnose my local project. {problem}. {help} Port: {}. Previous exit code: {}. Ask before changing files or stopping services.",
                    data["port"], data["exit_code"]
                );
                add(
                    "Share with your assistant",
                    "Summary only. No logs, paths or credentials.",
                    "Copy for AI",
                    &format!("copy:{prompt}"),
                );
                (
                    "Startup check",
                    "Check the last run and the current local port.",
                )
            }
            "storage" => {
                add(
                    "Project size",
                    &format!(
                        "{} · {} files · {} skipped",
                        byte_size(data["bytes"].as_u64()),
                        data["files"],
                        data["skipped"]
                    ),
                    "Folder",
                    "folder",
                );
                for (name, n) in data["caches"].as_object().into_iter().flatten() {
                    add(
                        name,
                        &format!("Build cache · {} · included below", byte_size(n.as_u64())),
                        "Recycle",
                        &format!("ask-recycle:{name}"),
                    );
                }
                for (name, n) in data["categories"].as_object().into_iter().flatten() {
                    add(name, &byte_size(n.as_u64()), "", "")
                }
                (
                    "Storage",
                    "Logical sizes skip links. Recycle only rebuildable caches. Empty the Recycle Bin separately to free space.",
                )
            }
            "requirements" => {
                for folder in values(&data["folders"]).map(text) {
                    add(
                        "Nested project",
                        folder,
                        "Add folder",
                        &format!("import:{folder}"),
                    )
                }
                for name in values(&data["missing_keys"]).map(text) {
                    add(
                        name,
                        "Missing in .env and .env.local. May be set externally.",
                        "",
                        "",
                    )
                }
                for (name, v) in data["engines"].as_object().into_iter().flatten() {
                    add(name, &format!("Required runtime · {}", text(v)), "", "")
                }
                for dep in values(&data["dependencies"]) {
                    let name = text(&dep["name"]);
                    add(
                        name,
                        &format!(
                            "Declared {} · Local {}",
                            text(&dep["declared"]),
                            dep["installed"].as_str().unwrap_or("not found")
                        ),
                        "Latest",
                        &format!("latest:{name}"),
                    );
                }
                if list.is_empty() {
                    list.push(row(
                        "No findings",
                        "No nested services, missing keys or Node packages detected.",
                        "",
                        "",
                    ));
                }
                (
                    "Requirements",
                    "Latest sends only the selected package name to npm. Hoisted dependencies may be outside this folder.",
                )
            }
            "latest" => {
                add(
                    text(&data["name"]),
                    &format!("Latest npm version · {}", text(&data["version"])),
                    "Go back",
                    "requirements",
                );
                (
                    "Package version",
                    "Review release notes before updating. No dependencies were changed.",
                )
            }
            _ => return,
        };
        self.sheet(title, note, list, key != "discover")
    }

    fn show_address(&self) {
        let alias = &self.project;
        let port = self.overview()["dashboard_port"].as_u64().unwrap_or(47831);
        let run = self.project_run(alias);
        let local = if port == 80 {
            format!("http://{alias}.localhost")
        } else {
            format!("http://{alias}.localhost:{port}")
        };
        let mut rows = vec![
            row("Local URL", &local, "Copy", &format!("copy:{local}")),
            row(
                "Alias and port",
                "Reserve an app port in Edit. The proxy URL stays the same.",
                "Edit",
                "edit",
            ),
        ];
        if port != 80 {
            let caddy = format!(
                "https://{alias}.localhost {{\n    bind 127.0.0.1 ::1\n    tls internal\n    reverse_proxy 127.0.0.1:{port} {{\n        header_up Host {alias}.localhost:{port}\n    }}\n}}"
            );
            rows.push(row(
                "Optional local HTTPS",
                "Copy a Caddyfile snippet. Requires Caddy and local certificate trust.",
                "Copy",
                &format!("copy:{caddy}"),
            ));
        }
        let mut shared = false;
        if run["lan_ipv4"] == true
            && let Some(port) = run["port"].as_u64()
        {
            for ip in crate::windows::private_ipv4() {
                shared = true;
                let url = format!("http://{ip}:{port}");
                rows.push(row("Phone preview", &url, "Show QR", &format!("qr:{url}")));
            }
        }
        if !shared {
            rows.push(row(
                "Phone preview unavailable",
                "QR requires an active app already listening on all IPv4 interfaces.",
                "",
                "",
            ));
        }
        self.sheet(
            "Local address",
            "Portrove does not change firewall settings or expose local servers.",
            rows,
            true,
        )
    }

    fn show_qr(&self, value: &str) {
        if let Ok(code) = qrcode::QrCode::new(value.as_bytes())
            && let Some(w) = &self.window
        {
            let width = code.width();
            let side = (width + 8) * 6;
            let mut image =
                slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(side as u32, side as u32);
            image.make_mut_bytes().fill(255);
            for (i, rgb) in image
                .make_mut_bytes()
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .enumerate()
            {
                let x = (i % side) / 6;
                let y = (i / side) / 6;
                if (4..width + 4).contains(&x)
                    && (4..width + 4).contains(&y)
                    && code[(x - 4, y - 4)] == qrcode::Color::Dark
                {
                    rgb.fill(0)
                }
            }
            self.sheet("Scan on the same network", value, vec![], true);
            w.set_tools_qr(slint::Image::from_rgb8(image));
        }
    }

    fn show_services(&self) {
        let alias = &self.project;
        let project = self.project(alias);
        let linked = &project["services"];
        let mut rows = vec![];
        let can_start = self.project_run(alias).is_null()
            && (!text(&project["command"]).is_empty() || project["avd"].is_string());
        if values(linked).any(|service| self.project_run(text(service)).is_null())
            || (can_start && values(linked).next().is_some())
        {
            rows.push(row(
                "Start services together",
                "Reuses any services that are already running.",
                "Start all",
                "ask-start",
            ));
        }
        if can_start {
            rows.push(row(
                "Run only this project",
                text(&project["command"]),
                "Start",
                "single",
            ));
        }
        let mut batches = std::collections::BTreeSet::new();
        for name in values(linked)
            .map(text)
            .chain(std::iter::once(alias.as_str()))
        {
            let r = self.project_run(name);
            if let Some(batch) = r["batch"].as_str()
                && batches.insert(batch)
            {
                let names: Vec<_> = values(&self.overview()["runs"])
                    .filter(|r| r["batch"] == batch)
                    .map(|r| text(&self.project(text(&r["alias"]))["name"]))
                    .collect();
                if names.len() > 1 {
                    rows.push(row(
                        "Started together",
                        names.join(", "),
                        "Stop group",
                        &format!("ask-stop:{batch}"),
                    ));
                }
            }
            let p = self.project(name);
            if !r.is_null() {
                let timing = super::view::stop_time(r);
                let state = if timing.is_empty() {
                    "Running"
                } else {
                    &timing
                };
                let port = r["port"]
                    .as_u64()
                    .map(|n| format!("  ·  :{n}"))
                    .unwrap_or_default();
                let (button, key) = if name == alias {
                    ("Stop", format!("stop:{}", text(&r["id"])))
                } else {
                    ("Details", format!("inspect:{name}"))
                };
                rows.push(row(
                    text(&p["name"]),
                    format!("{state}  ·  {}{port}", super::view::run_source(r)),
                    button,
                    &key,
                ));
            } else if p["parent"] == alias.as_str() {
                rows.push(row(
                    text(&p["name"]),
                    format!("Stopped  ·  {}", text(&p["command"])),
                    "Details",
                    &format!("inspect:{name}"),
                ));
            }
        }
        for name in values(linked).map(text) {
            let p = self.project(name);
            if p["parent"] != alias.as_str() {
                rows.push(row(
                    text(&p["name"]),
                    text(&p["command"]),
                    "Unlink",
                    &format!("unlink:{name}"),
                ));
            }
        }
        for p in values(&self.overview()["projects"])
            .filter(|p| p["alias"] != alias.as_str() && !values(linked).any(|l| l == &p["alias"]))
        {
            rows.push(row(
                text(&p["name"]),
                super::view::path_preview(text(&p["path"])),
                "Link",
                &format!("link:{}", text(&p["alias"])),
            ));
        }
        if let Some((loaded, details)) = &self.project_details
            && loaded == alias
        {
            for tree in values(&details["repository"]["worktrees"]) {
                let path = text(&tree["path"]);
                if tree["prunable"] != true
                    && !values(&self.overview()["projects"])
                        .any(|p| Path::new(text(&p["path"])) == Path::new(path))
                {
                    rows.push(row(
                        format!("Worktree · {}", text(&tree["branch"])),
                        path,
                        "Add folder",
                        &format!("import:{path}"),
                    ));
                }
            }
            for service in values(&details["compose"]["services"]) {
                let name = text(&service["name"]);
                if !name.is_empty()
                    && !name.starts_with('-')
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                {
                    rows.push(row(
                        format!("Compose · {name}"),
                        "Docker owns these containers. Run compose stop separately.",
                        "Copy start",
                        &format!("copy:docker compose up -d {name}"),
                    ));
                    rows.push(row(
                        format!("Stop {name}"),
                        "Run in this project folder to stop this Compose service.",
                        "Copy stop",
                        &format!("copy:docker compose stop {name}"),
                    ));
                }
            }
        }
        rows.push(row(
            "Find nested projects",
            "Look for services inside this folder.",
            "Scan",
            "requirements",
        ));
        self.sheet(
            "Services",
            "See who started each service. Services already running stay independent.",
            rows,
            true,
        )
    }
}
