use super::{
    App, Fact, Page, ProjectCard, Row, SettingsState, TableSection, assets, model, slint_model,
    tables,
};
use model::{cpu, display, find, mib, text, values};
use serde_json::Value;
use slint::Model;

fn row(key: &str, title: &str, subtitle: &str) -> Row {
    Row {
        key: key.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        tint: assets::color(0xaaaaaa),
        ..Row::default()
    }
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
        window.set_project_count(values(all).count() as i32);
        let query = self.project_query.trim().to_lowercase();
        let scope = window.get_project_scope();
        window.set_pin_count(
            values(all)
                .filter(|p| self.workspace.pinned.contains(text(&p["alias"])))
                .count() as i32,
        );
        window.set_review_count(
            values(&self.overview()["runs"])
                .filter(|r| r["temporary"] == true || r["age"].as_u64().unwrap_or(0) >= 7200)
                .count() as i32,
        );
        window.set_temporary_count(
            values(&self.overview()["runs"])
                .filter(|r| r["temporary"] == true)
                .count() as i32,
        );
        let mut projects: Vec<_> = values(all)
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
                    1 => !run.is_null(),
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

    fn card(&self, project: &Value) -> ProjectCard {
        let name = text(&project["name"]);
        let alias = text(&project["alias"]);
        let run = self.project_run(alias);
        let active = !run.is_null();
        let outcome = find(&self.overview()["last_runs"], "alias", alias);
        let runnable = !text(&project["command"]).is_empty()
            || project["avd"].is_string()
            || values(&project["services"]).next().is_some();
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
            name: name.into(),
            alias: alias.into(),
            host: format!("{alias}.localhost").into(),
            path: text(&project["path"]).into(),
            initials: initials(name).into(),
            pinned: self.workspace.pinned.contains(alias),
            has_logo: logo.size().width != 0,
            logo,
            status: status.into(),
            tint: assets::status_color(color),
            port: run["port"]
                .as_u64()
                .or_else(|| project["port"].as_u64())
                .map(|port| port.to_string().into())
                .unwrap_or_default(),
            temporary: run["temporary"] == true,
            context: if let Some(seconds) = run["expires_in"].as_u64() {
                format!("{} · {}m", text(&run["origin"]), seconds.div_ceil(60)).into()
            } else if active && run["port"].is_null() {
                status.into()
            } else {
                text(&project["avd"]).into()
            },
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
        window.set_compact_rows(self.workspace.compact_rows);
        window.set_project_detail(self.page == Page::Projects && !self.project.is_empty());
        window.set_selected_key(self.selected.as_str().into());
        match self.page {
            Page::Projects if self.project.is_empty() => self.render_projects(),
            Page::Projects => self.render_project(),
            Page::Settings => self.render_settings(),
            Page::Android => self.render_android(),
            _ => self.render_inventory(),
        }
    }

    fn render_inventory(&self) {
        let Some(window) = &self.window else {
            return;
        };
        let (heading, summary, mode, search) = match self.page {
            Page::Ports => (
                "TCP ports",
                "Listening TCP sockets on this PC",
                "Show all ports",
                "Search port, PID or process",
            ),
            Page::Processes => (
                "Processes",
                "",
                "Show Windows processes",
                "Search process, project or PID",
            ),
            Page::Activity => (
                "Activity",
                "Recent runs started by you or an agent",
                "",
                "Search runs",
            ),
            _ => return,
        };
        window.set_heading(heading.into());
        window.set_summary(summary.into());
        window.set_mode_label(mode.into());
        window.set_mode_enabled(self.mode());
        window.set_search_hint(search.into());
        window.set_page_commands(slint_model(match self.page {
            Page::Processes if values(&self.overview()["runs"]).count() > 1 => {
                vec![self.inventory_command("stop-all", "Stop all managed runs", false, 169)]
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
        let url = self.project_url();
        window.set_endpoint(url.trim_start_matches("http://").into());
        window.set_endpoint_open(run["url"].is_string());
        let uptime = run["age"]
            .as_u64()
            .map_or("—".into(), |age| format!("{age} s"));
        let runtime = vec![
            fact("Source", display(&run["origin"]), false),
            fact(
                "Lifetime",
                if run.is_null() {
                    "—".into()
                } else if run["temporary"] == true {
                    format!("{} s remaining", display(&run["expires_in"]))
                } else {
                    "Until stopped".into()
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
        let disk = self
            .detail
            .as_ref()
            .filter(|(key, _)| key.project == self.project)
            .map(|(_, value)| mib(&value["bytes"]))
            .unwrap_or_else(|| "Not measured".into());
        let command = text(&project["command"]);
        let mut environment = Vec::new();
        if !command.is_empty() {
            environment.push(fact("Command", command.into(), true));
        }
        if !text(&project["avd"]).is_empty() {
            environment.push(fact("Android emulator", display(&project["avd"]), false));
        }
        environment.push(fact("Disk usage", disk, false));
        window.set_project_environment(slint_model(environment));
        window.set_stack_summary(slint_model(
            LAYERS
                .into_iter()
                .map(|(key, label)| {
                    let names = values(&details["stack"][key])
                        .filter_map(|item| item["name"].as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    fact(
                        label,
                        if names.is_empty() {
                            "—".into()
                        } else {
                            names
                        },
                        false,
                    )
                })
                .collect(),
        ));
        let repository = &details["repository"];
        window.set_git_summary(slint_model(vec![
            fact("Branch", display(&repository["branch"]), true),
            fact("HEAD", display(&repository["head"]), true),
            fact(
                "Worktrees",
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
                rows.push(tables::row(
                    format!("{key}:{}", rows.len()),
                    vec![
                        layer.into(),
                        display(&entry["name"]),
                        display(&entry["version"]),
                        display(&entry["source"]),
                    ],
                    Vec::new(),
                ));
            }
        }
        let versions = values(&data["versions"])
            .enumerate()
            .map(|(index, version)| {
                tables::row(
                    index.to_string(),
                    vec![
                        display(&version["name"]),
                        display(&version["version"]),
                        display(&version["source"]),
                    ],
                    Vec::new(),
                )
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
                "Project metadata and installed tools",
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
            tables::row(
                text(&entry["path"]),
                vec![
                    display(&entry["path"]),
                    display(&entry["branch"]),
                    display(&entry["head"]),
                ],
                Vec::new(),
            )
        })
        .collect();
    let commits = values(&repository["commits"])
        .map(|entry| {
            tables::row(
                text(&entry["short_hash"]),
                vec![
                    display(&entry["short_hash"]),
                    display(&entry["subject"]),
                    display(&entry["author"]),
                    display(&entry["date"]),
                ],
                Vec::new(),
            )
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
            empty,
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
            "Local tags",
            &[("Tag", 32, false), ("Target", 55, true)],
            tags,
            empty,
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
        0..60 => "Less than a minute ago".into(),
        seconds @ 60..3600 => format!("{} min ago", seconds / 60),
        seconds @ 3600..86400 => format!("{} h ago", seconds / 3600),
        seconds => format!("{} d ago", seconds / 86400),
    }
}
