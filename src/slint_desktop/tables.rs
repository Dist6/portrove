use super::{
    App, Command, InventoryRow, Page, TableColumn, TableSection, assets, model, slint_model,
};
use model::{address, display, text, values};
use serde_json::Value;
use slint::{Model, SharedString};

pub(super) fn row(
    key: impl Into<SharedString>,
    cells: Vec<String>,
    commands: Vec<Command>,
) -> InventoryRow {
    InventoryRow {
        key: key.into(),
        cells: slint_model(cells.into_iter().map(SharedString::from).collect()),
        tint_column: -1,
        commands: slint_model(commands),
        ..InventoryRow::default()
    }
}

pub(super) fn section(
    title: &str,
    columns: &[(&str, i32, bool)],
    rows: Vec<InventoryRow>,
    empty: &str,
    commands: Vec<Command>,
) -> TableSection {
    let action_slots = rows
        .iter()
        .map(|row| row.commands.row_count())
        .max()
        .unwrap_or(0) as i32;
    TableSection {
        title: title.into(),
        empty_text: empty.into(),
        action_slots,
        columns: slint_model(
            columns
                .iter()
                .map(|(label, weight, mono)| TableColumn {
                    label: (*label).into(),
                    weight: *weight,
                    mono: *mono,
                })
                .collect(),
        ),
        rows: slint_model(rows),
        commands: slint_model(commands),
        glyph: slint::Image::default(),
        ..TableSection::default()
    }
}

pub(super) fn byte_size(size: Option<u64>) -> String {
    let Some(size) = size else {
        return "—".into();
    };
    for (unit, factor) in [
        ("TiB", 1_u64 << 40),
        ("GiB", 1 << 30),
        ("MiB", 1 << 20),
        ("KiB", 1 << 10),
    ] {
        if size >= factor {
            let amount = format!("{:.1}", size as f64 / factor as f64);
            return format!("{} {unit}", amount.trim_end_matches(".0"));
        }
    }
    format!("{size} B")
}

fn uptime(seconds: &Value) -> String {
    let Some(seconds) = seconds.as_u64() else {
        return "—".into();
    };
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min", seconds / 60)
    } else {
        format!("{} h {} min", seconds / 3600, (seconds / 60) % 60)
    }
}

impl App {
    pub(super) fn command(&self, key: &str, label: &str) -> Command {
        Command {
            key: key.into(),
            label: label.into(),
            glyph: self
                .window
                .as_ref()
                .map_or_else(Default::default, |window| assets::command_icon(window, key)),
            ..Command::default()
        }
    }

    pub(super) fn inventory_command(
        &self,
        key: &str,
        label: &str,
        quiet: bool,
        width: i32,
    ) -> Command {
        let mut command = self.command(key, label);
        command.quiet = quiet;
        command.width = width;
        command
    }

    pub(super) fn inventory_tables(&self) -> Vec<TableSection> {
        let query = self.query.trim().to_lowercase();
        let matches = |cells: &[String]| {
            query.is_empty()
                || cells
                    .iter()
                    .any(|cell| cell.to_lowercase().contains(&query))
        };
        let project_name = |alias: &Value| {
            let project = self.project(text(alias));
            if project.is_null() {
                display(alias)
            } else {
                display(&project["name"])
            }
        };
        match self.page {
            Page::Ports => {
                // Use the same development-port list as the Windows fallback.
                let visible: std::collections::BTreeSet<_> =
                    model::rows(Page::Ports, &self.snapshot, self.mode())
                        .into_iter()
                        .map(|row| row.key)
                        .collect();
                let rows = values(&self.overview()["ports"])
                    .filter_map(|port| {
                        let key = format!("{}|{}", address(port), port["pid"]);
                        let owner_alias = if port["managed"] == true {
                            values(&self.overview()["runs"])
                                .find(|run| values(&run["pids"]).any(|pid| pid == &port["pid"]))
                                .and_then(|run| run["alias"].as_str())
                                .filter(|alias| !self.project(alias).is_null())
                        } else {
                            None
                        };
                        let source = if let Some(alias) = owner_alias {
                            display(&self.project(alias)["name"])
                        } else if port["managed"] == true {
                            "Portrove".into()
                        } else {
                            "External".into()
                        };
                        let cells = vec![
                            display(&port["port"]),
                            display(&port["ip"]),
                            display(&port["name"]),
                            display(&port["pid"]),
                            source.clone(),
                        ];
                        (visible.contains(&key) && matches(&cells)).then(|| {
                            let owner = if port["managed"] != true {
                                &cells[2]
                            } else {
                                &source
                            };
                            let title = if port["managed"] == true {
                                owner.clone()
                            } else {
                                format!("{owner}  ·  External")
                            };
                            let subtitle = if port["managed"] == true {
                                format!("{}   ·   {}", address(port), cells[2])
                            } else {
                                address(port)
                            };
                            let mut actions = Vec::new();
                            if let Some(alias) = owner_alias {
                                actions.push(self.inventory_command(
                                    &format!("quick-select:project:{alias}"),
                                    "Project",
                                    false,
                                    91,
                                ));
                            }
                            actions.push(self.inventory_command(
                                "copy",
                                "Copy address",
                                false,
                                124,
                            ));
                            let mut listener = row(key, cells, actions);
                            listener.annotation = address(port).into();
                            listener.headline = title.into();
                            listener.subtitle = subtitle.into();
                            listener
                        })
                    })
                    .collect();
                let weights = if self.mode() {
                    [92, 160, 179, 111, 146]
                } else {
                    [97, 167, 143, 116, 153]
                };
                let mut ports = section(
                    "",
                    &[
                        ("Port", weights[0], true),
                        ("Address", weights[1], true),
                        ("Process", weights[2], false),
                        ("PID", weights[3], false),
                        ("Source", weights[4], false),
                    ],
                    rows,
                    if !query.is_empty() {
                        "No results match your search."
                    } else if self.mode() {
                        "No listening ports found."
                    } else {
                        "No development ports found. Turn on Show all ports to see other listeners."
                    },
                    Vec::new(),
                );
                ports.action_width = 266;
                ports.row_action_height = 30;
                vec![ports]
            }
            Page::Processes => {
                let runs = &self.overview()["runs"];
                let mut rows: Vec<_> = values(runs)
                    .filter_map(|run| {
                        let cells = vec![
                            project_name(&run["alias"]),
                            display(&run["origin"]),
                            display(&run["pids"]),
                            run["cpu"].as_f64().map_or_else(
                                || "—".into(),
                                |cpu| {
                                    let cpu = format!("{cpu:.1}");
                                    format!("{}%", cpu.trim_end_matches(".0"))
                                },
                            ),
                            byte_size(run["ram"].as_u64()),
                            uptime(&run["age"]),
                        ];
                        if !matches(&cells[..3])
                            && !text(&run["alias"]).to_lowercase().contains(&query)
                        {
                            return None;
                        }
                        let mut commands = Vec::new();
                        let temporary = run["expires_in"].is_u64();
                        if temporary {
                            commands.push(self.inventory_command("keep", "Keep", true, 76));
                        }
                        commands.push(self.inventory_command("stop", "Stop", false, 84));
                        let title = cells[0].clone();
                        let reason = if temporary {
                            super::view::stop_time(run)
                        } else if run["age"].as_u64().unwrap_or_default() >= 7200 {
                            "Running for 2h+".into()
                        } else {
                            String::new()
                        };
                        let subtitle = if reason.is_empty() {
                            format!("Started by {}", super::view::run_source(run))
                        } else {
                            format!("{}   ·   {reason}", super::view::run_source(run))
                        };
                        let pids = format!("PIDs  {}", cells[2]);
                        let mut managed = row(text(&run["id"]), cells, commands);
                        managed.headline = title.into();
                        managed.subtitle = subtitle.into();
                        managed.annotation = pids.into();
                        managed.trailing = reason.into();
                        managed.link_action = "open-project".into();
                        Some(managed)
                    })
                    .collect();
                rows.sort_by_key(|row| row.trailing.is_empty());
                let review = rows
                    .iter()
                    .take_while(|row| !row.trailing.is_empty())
                    .count();
                let regular = rows.split_off(review);
                let managed_section = |title: &str, rows| {
                    section(
                        title,
                        &[
                            ("Project", 171, false),
                            ("Source", 101, false),
                            ("PIDs", 249, true),
                            ("CPU", 77, false),
                            ("Memory", 110, false),
                            ("Uptime", 93, false),
                        ],
                        rows,
                        if query.is_empty() {
                            "No Portrove runs are active."
                        } else {
                            "No managed runs match your search."
                        },
                        Vec::new(),
                    )
                };
                let mut sections = Vec::new();
                if review > 0 {
                    sections.push(managed_section("Needs review", rows));
                }
                if !regular.is_empty() || review == 0 {
                    sections.push(managed_section("Running now", regular));
                }
                if self.mode() {
                    let managed: std::collections::BTreeSet<_> = values(runs)
                        .flat_map(|run| values(&run["pids"]))
                        .filter_map(Value::as_u64)
                        .collect();
                    let mut processes: Vec<_> = values(&self.snapshot["items"]).collect();
                    processes.sort_by_key(|process| {
                        std::cmp::Reverse(process["ram"].as_u64().unwrap_or(0))
                    });
                    let rows = processes
                        .into_iter()
                        .filter_map(|process| {
                            let source = if process["pid"]
                                .as_u64()
                                .is_some_and(|id| managed.contains(&id))
                            {
                                "Portrove"
                            } else {
                                "Windows / external"
                            };
                            let cells = vec![
                                display(&process["name"]),
                                display(&process["pid"]),
                                display(&process["parent_pid"]),
                                byte_size(process["ram"].as_u64().filter(|value| *value > 0)),
                                source.into(),
                            ];
                            matches(&cells[..3]).then(|| {
                                let title = cells[0].clone();
                                let subtitle = format!(
                                    "PID {}   ·   Parent {}   ·   {}",
                                    cells[1], cells[2], source
                                );
                                let mut item =
                                    row(format!("os:{}", process["pid"]), cells, Vec::new());
                                item.headline = title.into();
                                item.subtitle = subtitle.into();
                                item
                            })
                        })
                        .collect();
                    sections.push(section(
                        "Windows process snapshot",
                        &[
                            ("Process", 199, false),
                            ("PID", 124, false),
                            ("Parent PID", 159, false),
                            ("Memory", 145, false),
                            ("Source", 281, false),
                        ],
                        rows,
                        "No matching processes found.",
                        vec![self.inventory_command("refresh", "Refresh", false, 106)],
                    ));
                }
                sections
            }
            Page::Activity => {
                let rows = values(&self.snapshot["items"]["runs"])
                    .filter_map(|run| {
                        let cells = vec![
                            display(&run["project"]),
                            super::view::elapsed(&run["started"]),
                            display(&run["outcome"]),
                            display(&run["source"]),
                            display(&run["port"]),
                        ];
                        if !matches(&cells) {
                            return None;
                        }
                        let mut commands = vec![self.inventory_command("logs", "Logs", false, 80)];
                        let alias = text(&run["alias"]);
                        let project = self.project(alias);
                        if self.project_run(alias).is_null()
                            && (!text(&project["command"]).is_empty() || project["avd"].is_string())
                        {
                            commands.push(self.inventory_command("retry", "Run again", false, 110));
                        }
                        let title = cells[0].clone();
                        let subtitle = format!(
                            "{}   ·   {}   ·   {}{}",
                            cells[2],
                            cells[1],
                            cells[3],
                            run["port"]
                                .as_u64()
                                .map(|port| format!("   ·   :{port}"))
                                .unwrap_or_default()
                        );
                        let mut row = row(text(&run["id"]), cells, commands);
                        row.headline = title.into();
                        row.subtitle = subtitle.into();
                        row.tint_column = 2;
                        row.tint = assets::color(if run["outcome"] == "Failed" {
                            0xff6378
                        } else {
                            0xaaaaaa
                        });
                        Some(row)
                    })
                    .collect();
                let mut activity = section(
                    "",
                    &[
                        ("Project", 24, false),
                        ("Started", 27, false),
                        ("Outcome", 15, false),
                        ("Source", 17, false),
                        ("Port", 11, true),
                    ],
                    rows,
                    if query.is_empty() {
                        "Start a project to see its history here."
                    } else {
                        "No matching runs."
                    },
                    Vec::new(),
                );
                activity.action_title = "Actions".into();
                activity.action_width = 226;
                vec![activity]
            }
            _ => Vec::new(),
        }
    }
}
