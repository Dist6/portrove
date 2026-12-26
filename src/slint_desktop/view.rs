use super::{
    App, Fact, Page, ProjectCard, Row, SettingsState, TableSection, assets, model, slint_model,
    tables,
};
use model::{cpu, display, find, mib, text, values};
use serde_json::Value;
use slint::Model;

pub(super) fn run_source(run: &Value) -> &str {
    match text(&run["origin"]) {
        "Manual" => "You",
        "codex-mcp-client" => "Codex",
        "" => "—",
        name => name,
    }
}

pub(super) fn stop_time(run: &Value) -> String {
    match run["expires_in"].as_u64() {
        Some(0..60) => "Stops in <1 min".into(),
        Some(seconds) => format!("Stops in {} min", seconds.div_ceil(60)),
        None => String::new(),
    }
}

#[test]
fn temporary_run_labels_do_not_confuse_manual_or_kept_services() {
    let api = serde_json::json!({"origin": "Manual"});
    assert_eq!(run_source(&api), "You");
    assert_eq!(stop_time(&api), "");
    let mut web = serde_json::json!({"origin": "codex-mcp-client", "expires_in": 61});
    assert_eq!(run_source(&web), "Codex");
    assert_eq!(stop_time(&web), "Stops in 2 min");
    web["expires_in"] = 59.into();
    assert_eq!(stop_time(&web), "Stops in <1 min");
    web["expires_in"] = Value::Null;
    assert_eq!(stop_time(&web), "");
}

fn row(key: &str, title: &str, subtitle: &str) -> Row {
    Row {
        key: key.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        tint: assets::color(0xaaaaaa),
        ..Row::default()
    }
}

pub(super) fn external_rows(report: &Value, hidden: &std::collections::BTreeSet<u16>) -> Vec<Row> {
    let mut groups = std::collections::BTreeMap::new();
    for p in values(&report["external"]) {
        let (Some(pid), Some(port)) = (p["pid"].as_u64(), p["port"].as_u64()) else {
            continue;
        };
        if let Ok(port) = u16::try_from(port)
            && !hidden.contains(&port)
        {
            groups
                .entry(pid)
                .or_insert_with(|| (p, std::collections::BTreeSet::new()))
                .1
                .insert(port);
        }
    }
    groups
        .into_iter()
        .map(|(pid, (p, ports))| {
            let name = text(&p["name"]).trim_end_matches(".exe");
            let name = if name.is_empty() {
                "Unknown process"
            } else {
                name
            };
            let label = if ports.len() == 1 { "Port" } else { "Ports" };
            let ports = ports
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let mut item = row(
                &pid.to_string(),
                &format!("{name}   ·   {label} {ports}"),
                &format!("Process {pid}"),
            );
            item.detail = tables::byte_size(p["ram"].as_u64()).into();
            item
        })
        .collect()
}

#[test]
fn external_memory_is_shown_once_per_process() {
    let report = serde_json::json!({"external":[
        {"pid":7, "port":3000,"name":"node.exe"},
        {"pid":7, "port":3001,"name":"node.exe"},
        {"pid":8, "port":8000,"name":"python.exe"}
    ]});
    let items = external_rows(&report, &[8000].into());
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title.as_str(), "node   ·   Ports 3000, 3001");
}

pub(super) fn path_preview(path: &str) -> String {
    let mut parts = path.split(['/', '\\']).filter(|part| !part.is_empty());
    let first = parts.next().unwrap_or("");
    let Some(last) = parts.next_back() else {
        return path.to_owned();
    };
    if parts.next().is_none() {
        return path.to_owned();
    }
    let prefix = if first.ends_with(':') {
        format!("{first}\\")
    } else {
        String::new()
    };
    format!("{prefix}…\\{last}")
}

fn initials(name: &str) -> String {
    let mut parts = name.split_whitespace();
    let first = parts.next().unwrap_or("");
    match parts.next() {
        Some(second) => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect::<String>(),
        None => first.chars().take(2).collect(),
    }
    .to_uppercase()
}

impl App {
    pub(super) fn render_quick(&self, query: &str) {
        let Some(window) = &self.window else {
            return;
        };
        let query = query.trim().to_lowercase();
        let matches = |value: &str| value.to_lowercase().contains(&query);
        let pages = Page::ALL
            .iter()
            .enumerate()
            .filter(|(_, page)| matches(page.name()))
            .map(|(index, page)| row(&format!("page:{index}"), page.name(), "Section"));
        let projects = values(&self.overview()["projects"]).filter_map(|project| {
            let name = text(&project["name"]);
            let alias = text(&project["alias"]);
            (matches(name) || matches(alias)).then(|| {
                row(
                    &format!("project:{alias}"),
                    name,
                    &format!("{alias}.localhost"),
                )
            })
        });
        window.set_quick_rows(slint_model(pages.chain(projects).collect()));
    }

    pub(super) fn render_projects(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let all = &self.overview()["projects"];
        let query = self.project_query.trim().to_lowercase();
        let scope = window.get_project_scope();
        let is_running = |project: &Value| {
            !self.project_run(text(&project["alias"])).is_null()
                || self.running_services(project) > 0
        };
        window.set_running_projects(
            values(all)
                .filter(|p| !p["parent"].is_string() && is_running(p))
                .count() as i32,
        );
        window.set_pin_count(
            values(all)
                .filter(|p| self.workspace.pinned.contains(text(&p["alias"])))
                .count() as i32,
        );
        window.set_temporary_count(
            values(&self.overview()["runs"])
                .filter(|r| r["temporary"] == true && !self.project(text(&r["alias"])).is_null())
                .count() as i32,
        );
        let mut projects: Vec<_> = values(all)
            .filter(|p| matches!(scope, 2 | 3) || !p["parent"].is_string() || !query.is_empty())
            .filter(|project| {
                let alias = text(&project["alias"]);
                let run = self.project_run(alias);
                if !query.is_empty() {
                    let port = query.strip_prefix(':').unwrap_or(&query);
                    return ["name", "alias", "path", "avd"]
                        .into_iter()
                        .any(|field| text(&project[field]).to_lowercase().contains(&query))
                        || [&project["port"], &run["port"], &run["requested_port"]]
                            .into_iter()
                            .chain(values(&run["ports"]))
                            .filter_map(Value::as_u64)
                            .any(|p| !port.is_empty() && p.to_string().contains(port));
                }
                match scope {
                    1 => is_running(project),
                    2 => self.workspace.pinned.contains(alias),
                    3 => run["temporary"] == true,
                    _ => true,
                }
            })
            .collect();
        projects.sort_by(|left, right| {
            let a = text(&left["alias"]);
            let b = text(&right["alias"]);
            let pinned = self
                .workspace
                .pinned
                .contains(b)
                .cmp(&self.workspace.pinned.contains(a));
            let by_name = || {
                text(&left["name"])
                    .to_lowercase()
                    .cmp(&text(&right["name"]).to_lowercase())
            };
            pinned.then_with(|| match self.workspace.sort {
                1 => by_name(),
                2 => self
                    .project_run(a)
                    .is_null()
                    .cmp(&self.project_run(b).is_null())
                    .then_with(by_name),
                _ => std::cmp::Ordering::Equal,
            })
        });
        let model: Vec<_> = projects
            .into_iter()
            .map(|project| self.card(project))
            .collect();
        if window.get_projects().iter().ne(model.iter().cloned()) {
            window.set_projects(slint_model(model));
        }
    }

    fn running_services(&self, project: &Value) -> usize {
        values(&project["services"])
            .filter(|alias| !self.project_run(text(alias)).is_null())
            .count()
    }

    fn card(&self, project: &Value) -> ProjectCard {
        let name = text(&project["name"]);
        let alias = text(&project["alias"]);
        let run = self.project_run(alias);
        let active = !run.is_null();
        let outcome = find(&self.overview()["last_runs"], "alias", alias);
        let own_command = !text(&project["command"]).is_empty() || project["avd"].is_string();
        let linked = values(&project["services"]).count();
        let runnable = own_command || linked > 0;
        let (status, color) = model::run_state(run, outcome, runnable);
        let status = if !runnable && !active {
            "Not configured"
        } else {
            status
        };
        let logo = self
            .project_images
            .borrow_mut()
            .entry(alias.to_owned())
            .or_insert_with(|| {
                self.icons.image(
                    alias,
                    self.automatic_icons
                        .get(text(&project["path"]))
                        .map(String::as_str),
                )
            })
            .clone();
        ProjectCard {
            usage: if active {
                format!("{} CPU   ·   {} RAM", cpu(&run["cpu"]), mib(&run["ram"])).into()
            } else {
                self.workspace
                    .disk_history
                    .get(text(&project["path"]))
                    .and_then(|samples| samples.last())
                    .map(|&(_, size)| format!("{} on disk", tables::byte_size(Some(size))).into())
                    .unwrap_or_default()
            },
            name: match project["parent"]
                .as_str()
                .map(|a| text(&self.project(a)["name"]))
            {
                Some(parent) if !parent.is_empty() => format!("{parent} / {name}").into(),
                _ => name.into(),
            },
            alias: alias.into(),
            host: match text(&run["url"]).strip_prefix("http://") {
                Some(address) => address.into(),
                None => format!("{alias}.localhost").into(),
            },
            path: text(&project["path"]).into(),
            initials: initials(name).into(),
            pinned: self.workspace.pinned.contains(alias),
            has_logo: logo.size().width != 0,
            logo,
            grouped: linked > 0,
            status: if linked > 0 {
                format!(
                    "{}/{} running",
                    self.running_services(project) + usize::from(active),
                    linked + usize::from(own_command || active)
                )
                .into()
            } else {
                status.into()
            },
            tint: assets::status_color(color),
            port: run["port"]
                .as_u64()
                .or_else(|| project["port"].as_u64())
                .map(|port| port.to_string().into())
                .unwrap_or_default(),
            temporary: run["temporary"] == true,
            context: stop_time(run).into(),
            source: run_source(run).into(),
            active,
            openable: run["url"].is_string(),
            runnable: runnable || active,
        }
    }

    pub(super) fn render(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let runs = &self.overview()["runs"];
        window.set_project_count(
            values(&self.overview()["projects"])
                .filter(|p| !p["parent"].is_string())
                .count() as i32,
        );
        let percent = values(runs)
            .filter_map(|run| run["cpu"].as_f64())
            .sum::<f64>();
        let total = values(runs)
            .filter_map(|run| run["ram"].as_u64())
            .sum::<u64>();
        window.set_cpu(format!("{:.1}%", percent.abs().min(100.)).into());
        window.set_ram(super::tables::byte_size(Some(total)).into());
        window.set_active_count(values(runs).count() as i32);
        window.set_page(
            Page::ALL
                .iter()
                .position(|page| *page == self.page)
                .unwrap_or(0) as i32,
        );
        window.set_loading(!self.loaded);
        if !self.workspace.system_theme {
            window.set_light_theme(self.workspace.light_theme);
        }
        if window.get_settings_open() || self.page == Page::Settings {
            self.render_settings();
        }
        window.set_compact_rows(self.workspace.compact_rows);
        window.set_project_detail(self.page == Page::Projects && !self.project.is_empty());
        window.set_selected_key(self.selected.as_str().into());
        match self.page {
            Page::Projects if self.project.is_empty() => self.render_projects(),
            Page::Projects => self.render_project(),
            Page::Settings => (),
            Page::Android => self.render_android(),
            _ => self.render_inventory(),
        }
    }

    fn render_inventory(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let (heading, summary, mode, search) = match self.page {
            Page::Ports => ("Ports", "", "Show all ports", "Find an app or port"),
            Page::Processes => (
                "Processes",
                "",
                "Include Windows",
                "Find a project or process",
            ),
            Page::Activity => ("Activity", "", "", "Search runs"),
            _ => return,
        };
        window.set_heading(heading.into());
        window.set_summary(
            if self.page == Page::Processes && window.get_active_count() > 1 {
                format!(
                    "Managed apps   ·   {} RAM   ·   {} CPU",
                    window.get_ram(),
                    window.get_cpu()
                )
                .into()
            } else {
                summary.into()
            },
        );
        window.set_mode_label(mode.into());
        window.set_mode_enabled(self.mode());
        window.set_search_hint(search.into());
        window.set_page_commands(slint_model(match self.page {
            Page::Processes => {
                let mut actions =
                    vec![self.inventory_command("tools:discover", "Find apps", false, 112)];
                if values(&self.overview()["runs"]).count() > 1 {
                    actions.push(self.inventory_command("stop-all", "Stop all", false, 94));
                }
                actions
            }
            Page::Activity => vec![self.command("copy-history", "Copy history")],
            _ => Vec::new(),
        }));
        window.set_table_sections(slint_model(self.inventory_tables()));
        let log = self.open_log();
        window.set_detail_open(log.is_some());
        window.set_detail_heading("Run logs".into());
        window.set_detail_kind(if log.is_some() { "log" } else { "" }.into());
        window.set_commands(slint_model(if log.is_some() {
            vec![self.command("copy", "Copy logs")]
        } else {
            Vec::new()
        }));
        window.set_detail_text("".into());
        self.render_log();
    }

    fn render_settings(&self) {
        let Some(window) = &self.window else {
            return;
        };
        window.set_settings_state(SettingsState {
            system_theme: self.workspace.system_theme,
            alerts: self.workspace.alerts,
            alert_sound: self.workspace.alert_sound,
            quit_on_close: self.preferences.quit_on_close,
            release_window_on_close: self.preferences.release_window_on_close,
            startup_page: self.workspace.startup_page.min(4) as i32,
            restore_page: self.workspace.restore_page,
            compact_rows: self.workspace.compact_rows,
            refresh_ms: self.workspace.refresh_ms.clamp(1000, 10000) as i32,
            all_ports: self.workspace.all_ports,
            windows_processes: self.workspace.windows_processes,
            confirm_stop: self.workspace.confirm_stop,
            android_min_mib: self.workspace.android_min_mib.clamp(256, 4096) as i32,
            data_path: self.data.to_string_lossy().as_ref().into(),
        });
    }

    pub(super) fn project_url(&self) -> String {
        let url = text(&self.project_run(&self.project)["url"]);
        if !url.is_empty() {
            return url.into();
        }
        let port = self.overview()["dashboard_port"].as_u64().unwrap_or(47831);
        format!("http://{}.localhost:{port}", self.project)
    }

    pub(super) fn open_log(&self) -> Option<&str> {
        let key = self.detail_key();
        self.log
            .as_ref()
            .filter(|(target, _, _)| *target == key)
            .map(|(_, _, output)| output.as_str())
    }

    fn render_log(&self) {
        let Some(window) = &self.window else {
            return;
        };
        if self.open_log().is_some() && window.get_log_text() != self.styled_log {
            window.set_log_text(self.styled_log.clone());
        }
    }

    fn render_project(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let project = self.project(&self.project);
        let run = self.project_run(&self.project);
        let details = self
            .project_details
            .as_ref()
            .filter(|(alias, _)| *alias == self.project)
            .map_or(&Value::Null, |(_, value)| value);
        window.set_active_project(self.card(project));
        window.set_endpoint_open(run["url"].is_string());
        let uptime = run["age"]
            .as_u64()
            .map_or("—".into(), |age| format!("{age} s"));
        let runtime = vec![
            fact("Started by", run_source(run).into(), false),
            fact(
                "Auto-stop",
                if run.is_null() {
                    "—".into()
                } else if run["stops_on_disconnect"] == true {
                    "Timer or MCP disconnect".into()
                } else if run["temporary"] == true {
                    "Timer".into()
                } else {
                    "Off".into()
                },
                false,
            ),
            fact("Processes", display(&run["pids"]), true),
            fact("TCP ports", display(&run["ports"]), true),
        ];
        window.set_project_metrics(slint_model(vec![
            fact("Uptime", uptime, false),
            fact("App port", display(&run["port"]), false),
            fact("CPU", cpu(&run["cpu"]), false),
            fact("RAM", mib(&run["ram"]), false),
        ]));
        window.set_project_runtime(slint_model(runtime));
        let history = self
            .workspace
            .disk_history
            .get(text(&project["path"]))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let command = text(&project["command"]);
        let mut environment = Vec::new();
        if let Some(parent) = project["parent"].as_str() {
            environment.push(fact(
                "Project",
                text(&self.project(parent)["name"]).to_owned(),
                false,
            ));
        }
        for service in values(&project["services"]).map(text) {
            let run = self.project_run(service);
            let status = if run.is_null() {
                "Stopped".to_owned()
            } else if let Some(port) = run["port"].as_u64() {
                format!("Running · :{port}")
            } else {
                "Running".to_owned()
            };
            environment.push(fact(text(&self.project(service)["name"]), status, false));
        }
        if !command.is_empty() {
            environment.push(fact("Command", command.into(), true));
        }
        if !text(&project["avd"]).is_empty() {
            environment.push(fact("Android emulator", display(&project["avd"]), false));
        }
        if let Some(&(time, size)) = history.last() {
            environment.push(fact(
                "Last measurement",
                format!(
                    "{} · {}",
                    tables::byte_size(Some(size)),
                    elapsed(&serde_json::json!(time))
                ),
                false,
            ));
            if let [.., (_, previous), _] = history {
                let diff = if size > *previous {
                    "+"
                } else if size < *previous {
                    "−"
                } else {
                    ""
                };
                environment.push(fact(
                    "Since last check",
                    format!(
                        "{diff}{}",
                        tables::byte_size(Some(size.abs_diff(*previous)))
                    ),
                    false,
                ));
            }
            if let Some((_, value)) = &self.detail
                && value["skipped"].as_u64().unwrap_or(0) > 0
            {
                environment.push(fact("Skipped items", display(&value["skipped"]), false));
            }
        } else {
            environment.push(fact(
                "Disk usage",
                "Measure to start tracking size".into(),
                false,
            ));
        }
        window.set_project_environment(slint_model(environment));
        let mut stack = Vec::new();
        for (key, label) in LAYERS {
            let names = values(&details["stack"][key])
                .filter_map(|item| item["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            if !names.is_empty() {
                stack.push(fact(label, names, false));
            }
        }
        if stack.is_empty() {
            let status = if details.is_null() {
                "Checking…"
            } else {
                "Not detected"
            };
            stack.push(fact("Stack", status.into(), false));
        }
        window.set_stack_summary(slint_model(stack));
        let repository = &details["repository"];
        window.set_git_summary(slint_model(vec![
            fact("Branch", display(&repository["branch"]), true),
            fact("HEAD", display(&repository["head"]), true),
            fact(
                "Working folders",
                values(&repository["worktrees"]).count().to_string(),
                false,
            ),
        ]));
        let mut sections = project_tables(details, &self.selected);
        if let Some(section) = sections.first_mut() {
            let icon = if self.selected == "stack" {
                "stack-heading"
            } else {
                "repository-heading"
            };
            section.glyph = assets::command_icon(window, icon);
        }
        window.set_table_sections(slint_model(sections));
        window.set_log_lines(
            self.open_log()
                .map_or(0, |log| log.lines().count().min(1000) as i32),
        );
        window.set_detail_kind(if self.open_log().is_some() { "log" } else { "" }.into());
        window.set_log_available(!self.log_id().is_empty());
        self.render_log();
    }
}

const LAYERS: [(&str, &str); 5] = [
    ("frontend", "Frontend"),
    ("backend", "Backend"),
    ("databases", "Database / storage"),
    ("runtime", "Runtimes"),
    ("tooling", "Tooling"),
];

fn fact(label: &str, value: String, mono: bool) -> Fact {
    Fact {
        label: label.into(),
        value: value.into(),
        mono,
    }
}

fn project_tables(data: &Value, tab: &str) -> Vec<TableSection> {
    let section = |title, columns: &[(&str, i32, bool)], rows, empty| {
        tables::section(title, columns, rows, empty, Vec::new())
    };
    let empty = if data.is_null() {
        "Reading project information…"
    } else {
        "No records found."
    };
    if tab == "stack" {
        let mut rows = Vec::new();
        for (key, layer) in LAYERS {
            for entry in values(&data["stack"][key]) {
                let mut item = tables::row(
                    format!("{key}:{}", rows.len()),
                    vec![
                        layer.into(),
                        display(&entry["name"]),
                        display(&entry["version"]),
                        display(&entry["source"]),
                    ],
                    Vec::new(),
                );
                item.headline = display(&entry["name"]).into();
                item.subtitle = format!("{layer}   ·   {}", display(&entry["source"])).into();
                item.trailing = text(&entry["version"]).into();
                rows.push(item);
            }
        }
        let packages = values(&data["stack"]["packages"])
            .map(|p| {
                let name = text(&p["name"]);
                let installed = p["installed"].as_str().unwrap_or("Not detected");
                let latest = if data["latest"].is_object() {
                    super::checks::comparison(installed, &data["latest"][name])
                } else {
                    "Not checked".into()
                };
                let mut item = tables::row(
                    name,
                    vec![
                        name.into(),
                        installed.into(),
                        latest.clone(),
                        display(&p["source"]),
                    ],
                    vec![],
                );
                item.headline = name.into();
                item.subtitle = format!("Installed   {installed}").into();
                item.update_available = latest.starts_with("Update available");
                item.trailing = latest.into();
                item
            })
            .collect();
        let versions = values(&data["versions"])
            .enumerate()
            .map(|(index, version)| {
                let mut item = tables::row(
                    index.to_string(),
                    vec![
                        display(&version["name"]),
                        display(&version["version"]),
                        display(&version["source"]),
                    ],
                    Vec::new(),
                );
                item.headline = display(&version["name"]).into();
                item.subtitle = format!(
                    "{}   ·   {}",
                    display(&version["version"]),
                    display(&version["source"])
                )
                .into();
                item
            })
            .collect();
        return vec![
            section(
                "Detected stack",
                &[
                    ("Layer", 23, false),
                    ("Technology", 23, false),
                    ("Declared version", 19, true),
                    ("Source", 33, true),
                ],
                rows,
                empty,
            ),
            section(
                "Node packages",
                &[
                    ("Package", 25, false),
                    ("Installed", 18, true),
                    ("Registry", 32, false),
                    ("Source", 25, true),
                ],
                packages,
                "No supported Node packages detected.",
            ),
            section(
                "Tools and project versions",
                &[
                    ("Name", 29, false),
                    ("Version", 20, true),
                    ("Source", 41, true),
                ],
                versions,
                empty,
            ),
        ];
    }
    if tab != "repository" {
        return Vec::new();
    }
    let repository = &data["repository"];
    let worktrees = values(&repository["worktrees"])
        .map(|entry| {
            let mut item = tables::row(
                text(&entry["path"]),
                vec![
                    display(&entry["path"]),
                    display(&entry["branch"]),
                    display(&entry["head"]),
                ],
                Vec::new(),
            );
            item.headline = format!(
                "Branch {}   ·   Commit {}",
                display(&entry["branch"]),
                text(&entry["head"]).chars().take(8).collect::<String>()
            )
            .into();
            item.subtitle = path_preview(text(&entry["path"])).into();
            item
        })
        .collect();
    let commits = values(&repository["commits"])
        .map(|entry| {
            let mut item = tables::row(
                text(&entry["short_hash"]),
                vec![
                    display(&entry["short_hash"]),
                    display(&entry["subject"]),
                    display(&entry["author"]),
                    display(&entry["date"]),
                ],
                Vec::new(),
            );
            item.headline = display(&entry["subject"]).into();
            item.subtitle = format!(
                "{}   ·   {}   ·   {}",
                display(&entry["short_hash"]),
                display(&entry["author"]),
                display(&entry["date"])
            )
            .into();
            item
        })
        .collect();
    let tags = values(&repository["tags"])
        .map(|entry| {
            tables::row(
                text(&entry["name"]),
                vec![display(&entry["name"]), display(&entry["target"])],
                Vec::new(),
            )
        })
        .collect();
    vec![
        section(
            "Worktrees",
            &[("Path", 50, true), ("Branch", 31, true), ("HEAD", 23, true)],
            worktrees,
            data["git_message"].as_str().unwrap_or(empty),
        ),
        section(
            "Local commits",
            &[
                ("Commit", 12, true),
                ("Subject", 43, false),
                ("Author", 18, false),
                ("Date", 25, false),
            ],
            commits,
            empty,
        ),
        section(
            "Version tags",
            &[("Tag", 32, false), ("Target", 55, true)],
            tags,
            if data.is_null() {
                empty
            } else {
                "No tags yet. Tags mark commits, often for releases."
            },
        ),
    ]
}

pub(super) fn elapsed(timestamp: &Value) -> String {
    let Some(timestamp) = timestamp.as_u64() else {
        return "—".into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(timestamp, |duration| duration.as_secs());
    match now.saturating_sub(timestamp) {
        0..60 => "Just now".into(),
        seconds @ 60..3600 => format!("{} min ago", seconds / 60),
        seconds @ 3600..86400 => format!("{} h ago", seconds / 3600),
        seconds => format!("{} d ago", seconds / 86400),
    }
}
