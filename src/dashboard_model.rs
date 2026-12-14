use crate::{Endpoint, Options, http};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Projects,
    Ports,
    Processes,
    Android,
    Activity,
    Settings,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::Projects,
        Self::Ports,
        Self::Processes,
        Self::Android,
        Self::Activity,
        Self::Settings,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Projects => "Projects",
            Self::Ports => "TCP ports",
            Self::Processes => "Processes",
            Self::Android => "Android",
            Self::Activity => "Activity",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub searchable: String,
    pub color: u32,
}

pub const MUTED: u32 = rgb(169, 174, 183);
pub const GREEN: u32 = rgb(78, 224, 143);
pub const YELLOW: u32 = rgb(255, 215, 67);
pub const RED: u32 = rgb(255, 108, 128);
pub const BLUE: u32 = rgb(106, 182, 255);
pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

pub enum Task {
    Refresh(Page, bool),
    Call(&'static str, String, Option<Value>),
}

#[cfg(all(feature = "native", not(feature = "slint-ui")))]
#[derive(Clone, PartialEq, Eq)]
pub enum Reply {
    Refresh(Page, bool),
    Detail(Page, String),
    Logs(Page, String),
    Preview(String),
    Saved,
    Changed,
    Quit,
}

#[cfg(all(feature = "native", not(feature = "slint-ui")))]
pub struct Request {
    pub task: Task,
    pub reply: Reply,
}
#[cfg(all(feature = "native", not(feature = "slint-ui")))]
pub type Response = (Reply, Result<Value, String>);

pub fn execute(
    endpoint: &mut Option<Endpoint>,
    options: &Options,
    task: Task,
) -> Result<Value, String> {
    if endpoint.is_none() {
        *endpoint = Some(Endpoint::start(options).map_err(|error| error.to_string())?);
    }
    let server = endpoint.as_ref().unwrap();
    let result = match task {
        Task::Call(method, route, body) => http::client(server, method, &route, body),
        Task::Refresh(Page::Ports, _) => http::client(server, "GET", "/api/status", None)
            .map(|overview| json!({ "overview": overview })),
        Task::Refresh(page, all) => {
            let mut next = http::client(server, "GET", "/api/overview", None)
                .or_else(|error| {
                    if error == "Unknown route." {
                        http::client(server, "GET", "/api/status", None)
                    } else {
                        Err(error)
                    }
                })
                .map(|overview| json!({"overview": overview}))?;
            next["items"] = match (page, all) {
                (Page::Processes, true) => http::client(server, "GET", "/api/processes", None)
                    .or_else(|error| {
                        if error == "Unknown route." {
                            crate::windows::process_inventory()
                        } else {
                            Err(error)
                        }
                    })?,
                (Page::Activity, _) => http::client(server, "GET", "/api/activity", None)?,
                (Page::Android, _) => http::client(server, "GET", "/api/android/workspace", None)
                    .or_else(|error| {
                    if error == "Unknown route." {
                        Ok(crate::android_workspace::inventory(
                            &next["overview"]["projects"],
                            &next["overview"]["runs"],
                        ))
                    } else {
                        Err(error)
                    }
                })?,
                _ => Value::Null,
            };
            Ok(next)
        }
    };
    if result.is_err() && Endpoint::live(&options.data).is_none() {
        *endpoint = None;
    }
    result
}

pub fn values(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
pub fn display(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        Value::Array(rows) => rows.iter().map(display).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}
pub fn mib(value: &Value) -> String {
    value.as_u64().map_or("—".into(), |bytes| {
        format!("{:.1} MiB", bytes as f64 / 1048576.0)
    })
}

pub fn cpu(value: &Value) -> String {
    value
        .as_f64()
        .map_or("—".into(), |amount| format!("{amount:.1}%"))
}

#[cfg(all(feature = "native", not(feature = "slint-ui")))]
pub fn android_details(data: &Value, stock: &Value) -> String {
    if let Some(minimum) = data["minimum_free_mib"].as_u64() {
        let recommendation = &data["recommended"];
        if recommendation.is_null() {
            return format!(
                "Emulator recommendation\n\nNo running, authorized emulator reported at least {minimum} MiB of free space."
            );
        }
        return format!(
            "Recommended emulator\n\n{}",
            android_details(recommendation, stock)
        );
    }
    let mut result = format!(
        "Device {}\n\nFree space on /data\n  {}\n\nInstalled third-party apps",
        display(&data["serial"]),
        mib(&data["free_bytes"])
    );
    for package in values(&data["packages"]) {
        let project = find(&stock["application_ids"], "package", text(package));
        result.push_str(&format!("\n  {}", display(package)));
        if let Some(name) = project["name"].as_str() {
            result.push_str(&format!("  ·  {name}"));
        }
    }
    if values(&data["packages"]).count() == 0 {
        result.push_str("\n  No third-party packages were reported.");
    }
    result
}
pub fn find<'a>(value: &'a Value, field: &str, key: &str) -> &'a Value {
    values(value)
        .find(|v| v[field].as_str() == Some(key))
        .unwrap_or(&Value::Null)
}

pub fn run_state(run: &Value, history: &Value, ready: bool) -> (&'static str, u32) {
    if run["exit_code"].as_u64().is_some_and(|code| code != 0)
        || (run.is_null() && history["outcome"] == "Failed")
    {
        ("Run failed", RED)
    } else if !run.is_null() {
        if run["awaiting_port"] == true {
            ("Starting", YELLOW)
        } else if !run["requested_port"].is_null() && run["port"].is_null() {
            ("No local port", YELLOW)
        } else {
            ("Running", GREEN)
        }
    } else if history["outcome"] == "Exited" {
        ("Exited", MUTED)
    } else if ready {
        ("Stopped", MUTED)
    } else {
        ("Inspect only", MUTED)
    }
}

pub fn rows(page: Page, snapshot: &Value, all: bool) -> Vec<Row> {
    let overview = &snapshot["overview"];
    let items = &snapshot["items"];
    match page {
        Page::Projects => values(&overview["projects"])
            .map(|p| {
                let alias = text(&p["alias"]);
                let run = find(&overview["runs"], "alias", alias);
                let outcome = find(&overview["last_runs"], "alias", alias);
                let (state, color) = run_state(
                    run,
                    outcome,
                    !text(&p["command"]).is_empty() || !p["avd"].is_null(),
                );
                let subtitle = if let Some(port) = run["port"].as_u64() {
                    format!("{state}   ·   {alias}.localhost   ·   Port {port}")
                } else {
                    format!("{state}   ·   {alias}.localhost")
                };
                row(alias, text(&p["name"]), subtitle, text(&p["path"]), color)
            })
            .collect(),
        Page::Ports => values(&overview["ports"])
            .filter(|port| {
                let n = port["port"].as_u64().unwrap_or(0);
                if all
                    || port["managed"] == true
                    || values(&overview["projects"]).any(|p| p["port"].as_u64() == Some(n))
                {
                    return true;
                }
                let name = text(&port["name"]).to_ascii_lowercase();
                if [
                    "system",
                    "svchost.exe",
                    "lsass.exe",
                    "spoolsv.exe",
                    "services.exe",
                    "portrove.exe",
                ]
                .contains(&name.as_str())
                {
                    return false;
                }
                (3000..=3010).contains(&n)
                    || (5173..=5183).contains(&n)
                    || [
                        4000, 4200, 4321, 5000, 5001, 5500, 5555, 6006, 8000, 8001, 8080, 8081,
                        8443, 8888, 9000, 9229,
                    ]
                    .contains(&n)
            })
            .map(|p| {
                let endpoint = address(p);
                row(
                    &format!("{}|{}", endpoint, p["pid"]),
                    &format!("{}  ·  {}", display(&p["port"]), display(&p["name"])),
                    format!("{endpoint}   ·   PID {}", display(&p["pid"])),
                    "",
                    if p["managed"] == true { GREEN } else { MUTED },
                )
            })
            .collect(),
        Page::Processes if all => {
            let mut processes: Vec<_> = values(items).collect();
            processes.sort_by_key(|p| std::cmp::Reverse(p["ram"].as_u64().unwrap_or(0)));
            processes
                .into_iter()
                .map(|p| {
                    row(
                        &display(&p["pid"]),
                        text(&p["name"]),
                        format!("PID {}  ·  {}", display(&p["pid"]), mib(&p["ram"])),
                        "",
                        MUTED,
                    )
                })
                .collect()
        }
        Page::Processes => values(&overview["runs"])
            .map(|r| {
                let project = find(&overview["projects"], "alias", text(&r["alias"]));
                row(
                    text(&r["id"]),
                    text(&project["name"]),
                    format!("{}  ·  {}", text(&r["origin"]), display(&r["pids"])),
                    text(&r["alias"]),
                    GREEN,
                )
            })
            .collect(),
        Page::Android => {
            let mut rows: Vec<_> = values(&items["devices"])
                .map(|d| {
                    let serial = text(&d["serial"]);
                    row(
                        &format!("device:{serial}"),
                        d["model"].as_str().unwrap_or(serial),
                        format!(
                            "{}  ·  {}",
                            if d["emulator"] == true {
                                "Emulator"
                            } else {
                                "Physical device"
                            },
                            display(&d["status"])
                        ),
                        serial,
                        if d["status"] == "device" {
                            GREEN
                        } else {
                            YELLOW
                        },
                    )
                })
                .collect();
            rows.extend(values(&items["avds"]).map(|d| {
                row(
                    &format!("avd:{}", text(&d["name"])),
                    text(&d["name"]),
                    format!(
                        "Virtual device  ·  RAM {}  ·  Disk {}",
                        d["ram_mib"]
                            .as_u64()
                            .map_or("—".into(), |v| format!("{v} MiB")),
                        mib(&d["disk_bytes"])
                    ),
                    text(&d["path"]),
                    BLUE,
                )
            }));
            rows
        }
        Page::Activity => values(&items["runs"])
            .map(|r| {
                row(
                    text(&r["id"]),
                    text(&r["project"]),
                    format!("{}  ·  {}", display(&r["outcome"]), display(&r["source"])),
                    text(&r["alias"]),
                    if r["outcome"] == "Failed" { RED } else { MUTED },
                )
            })
            .collect(),
        Page::Settings => [
            ("window", "Window behavior"),
            ("codex", "Codex"),
            ("antigravity", "Antigravity"),
            ("claude", "Claude Code"),
            ("other", "Other MCP client"),
        ]
        .into_iter()
        .map(|(key, name)| {
            row(
                key,
                name,
                if key == "window" {
                    "Tray and shutdown".into()
                } else {
                    "Connect an MCP client".into()
                },
                "",
                BLUE,
            )
        })
        .collect(),
    }
}

fn row(key: &str, title: &str, subtitle: String, extra: &str, color: u32) -> Row {
    Row {
        key: key.into(),
        title: title.into(),
        searchable: format!("{title} {subtitle} {extra}").to_lowercase(),
        subtitle,
        color,
    }
}

pub fn address(port: &Value) -> String {
    let ip = match text(&port["ip"]) {
        "0.0.0.0" => "127.0.0.1",
        "::" => "::1",
        other => other,
    };
    if ip.contains(':') {
        format!("[{ip}]:{}", display(&port["port"]))
    } else {
        format!("{ip}:{}", display(&port["port"]))
    }
}

#[cfg(all(feature = "native", not(feature = "slint-ui")))]
pub fn stack(data: &Value) -> String {
    let mut lines = Vec::new();
    for (key, label) in [
        ("frontend", "Frontend"),
        ("backend", "Backend"),
        ("databases", "Database / storage"),
        ("runtime", "Runtimes"),
        ("tooling", "Tooling"),
    ] {
        lines.push(label.to_owned());
        for entry in values(&data[key]) {
            lines.push(format!(
                "  {}   {}   {}",
                display(&entry["name"]),
                display(&entry["version"]),
                display(&entry["source"])
            ));
        }
        if values(&data[key]).count() == 0 {
            lines.push("  Not detected".into());
        }
        lines.push(String::new());
    }
    lines.join("\n")
}

#[cfg(all(feature = "native", not(feature = "slint-ui")))]
pub fn details(data: &Value) -> String {
    format!("{}\n{}", stack(&data["stack"]), repository_details(data))
}

#[cfg(all(feature = "native", not(feature = "slint-ui")))]
pub fn repository_details(data: &Value) -> String {
    let mut result = String::new();
    let repo = &data["repository"];
    if repo.is_object() {
        result.push_str(&format!(
            "\nLocal Git\n  Branch: {}\n  HEAD: {}\n  {}",
            display(&repo["branch"]),
            display(&repo["head"]),
            display(&repo["root"])
        ));
        result.push_str("\n\nWorktrees");
        for entry in values(&repo["worktrees"]) {
            result.push_str(&format!(
                "\n  {}   {}",
                display(&entry["branch"]),
                display(&entry["path"])
            ));
        }
        result.push_str("\n\nLocal commits");
        for entry in values(&repo["commits"]) {
            result.push_str(&format!(
                "\n  {}   {}   {}",
                display(&entry["short_hash"]),
                display(&entry["subject"]),
                display(&entry["date"])
            ));
        }
        for entry in values(&repo["tags"]) {
            result.push_str(&format!(
                "\n  Tag {}   {}",
                display(&entry["name"]),
                display(&entry["target"])
            ));
        }
    }
    if result.is_empty() {
        result.push_str("No local Git repository detected.");
    }
    if values(&data["versions"]).count() > 0 {
        result.push_str("\n\nProject metadata and installed tools");
    }
    for entry in values(&data["versions"]) {
        result.push_str(&format!(
            "\n  {}   {}   {}",
            display(&entry["name"]),
            display(&entry["version"]),
            display(&entry["source"])
        ));
    }
    result
}

pub fn integration_config(client: &str, data: &std::path::Path) -> String {
    let command = std::env::current_exe().map_or_else(
        |_| "portrove.exe".into(),
        |path| path.to_string_lossy().into_owned(),
    );
    let args = ["mcp", "--data-dir", data.to_str().unwrap_or_default()];
    if client == "codex" {
        format!(
            "[mcp_servers.portrove]\ncommand = {}\nargs = {}",
            json!(command),
            json!(args)
        )
    } else {
        let mut server = json!({"command":command,"args":args});
        if client == "claude" {
            server["type"] = json!("stdio");
        }
        serde_json::to_string_pretty(&json!({"mcpServers":{"portrove":server}})).unwrap_or_default()
    }
}

pub fn integration(client: &str, data: &std::path::Path) -> String {
    let label = match client {
        "codex" => "Codex",
        "claude" => "Claude Code",
        "antigravity" => "Antigravity",
        _ => "my local MCP client",
    };
    let config = integration_config(client, data);
    format!(
        "Connect my local Portrove (portrove.exe) installation to {label} on this Windows PC as a stdio MCP server. Use the exact executable and arguments below, preserve existing servers and settings, and verify that portrove_status is available. Keep current project runs as they are.\n\n{config}"
    )
}

pub fn clean_log(log: &str) -> String {
    let mut result = String::with_capacity(log.len());
    let mut chars = log.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.next() {
                Some('[') => {
                    for item in chars.by_ref() {
                        if ('@'..='~').contains(&item) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(item) = chars.next() {
                        if item == '\x07' || (item == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else if !ch.is_control() || matches!(ch, '\n' | '\r' | '\t') {
            result.push(ch);
        }
    }
    result
}
