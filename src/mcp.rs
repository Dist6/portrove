use crate::{Endpoint, Options, http, state, windows};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

// A lock lasts only as long as the stdio process, even if the client kills it.
// Do not persist the connection's owner token, arguments or message contents.
struct Session(PathBuf, File);

impl Session {
    fn register(data: &Path, client: &str) -> io::Result<Self> {
        let dir = data.join("mcp-live");
        fs::create_dir_all(&dir)?;
        let name: String = client
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
            .take(60)
            .collect();
        let path = dir.join(format!("{}-{}.session", std::process::id(), name.trim()));
        let file = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        file.try_lock()?;
        Ok(Self(path, file))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.1.unlock();
        let _ = fs::remove_file(&self.0);
    }
}

pub fn connected(data: &Path) -> Vec<String> {
    fs::read_dir(data.join("mcp-live"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let (pid, name) = file.strip_suffix(".session")?.split_once('-')?;
            pid.parse::<u32>().ok()?;
            let handle = File::open(entry.path()).ok()?;
            matches!(handle.try_lock(), Err(std::fs::TryLockError::WouldBlock)).then(|| {
                if name.is_empty() {
                    "MCP".into()
                } else {
                    name.to_string()
                }
            })
        })
        .collect()
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name":name, "description":description,
        "inputSchema": { "type":"object", "properties":properties, "required":required, "additionalProperties":false },
    })
}

fn tools() -> Value {
    let alias = json!({"type":"string","description":"Alias of a project registered in Portrove."});
    let id = json!({"type":"string","description":"ID returned when the run started."});
    let minutes = json!({"type":"integer","minimum":1,"maximum":state::MAX_MINUTES,"default":state::DEFAULT_MINUTES});
    json!({"tools":[
        tool("portrove_import","Register a trusted local folder only on request. Does not launch it.",json!({"path":{"type":"string"}}),&["path"]),
        tool("portrove_diagnose","Explain startup issues. Set verify to send HEAD / to the managed local service.",json!({"alias":alias,"verify":{"type":"boolean"}}),&["alias"]),
        tool("portrove_review","Review temporary, long running and external local services. External processes must not be stopped.",json!({}),&[]),
        tool("portrove_requirements","Inspect declared and installed Node packages, possible missing environment key names and nested service folders.",json!({"alias":alias}),&["alias"]),
        tool("portrove_services_start","Start linked projects in order after user approval. Only manage IDs in started. Never stop reused services.",json!({"alias":alias,"minutes":minutes}),&["alias"]),
        tool("portrove_services_stop","Stop only the services launched in this connection's batch.",json!({"batch":{"type":"string"}}),&["batch"]),
        tool("portrove_status", "List managed projects and runs, TCP ports, memory usage, and CPU usage on Windows.", json!({}), &[]),
        tool("portrove_project", "Read the local repository, commits, worktrees, versions, and Compose services.", json!({"alias":alias}), &["alias"]),
        tool("portrove_android", "List configured AVDs and emulators visible to ADB.", json!({}), &[]),
        tool("portrove_android_inventory", "List configured Android virtual devices, authorized and unauthorized ADB devices, and projects associated with them.", json!({}), &[]),
        tool("portrove_android_device", "Read free data-partition space and third-party package IDs for one authorized device. Does not install or change apps.", json!({"serial":{"type":"string"}}), &["serial"]),
        tool("portrove_android_recommend", "Rank authorized running emulators by free data space. Excludes physical devices. Review the installed package IDs and use the returned exact serial for testing.", json!({"min_free_mib":{"type":"integer","minimum":0},"avoid_serials":{"type":"array","items":{"type":"string"}}}), &[]),
        tool("portrove_disk", "Measure a registered project's current disk usage.", json!({"alias":alias}), &["alias"]),
        tool("portrove_activity", "List recent Portrove runs, their start times, outcomes, and log IDs.", json!({}), &[]),
        tool("portrove_start", "Start a registered project's command and configured emulator. Keep the run ID and call portrove_stop when finished.", json!({
            "alias":alias, "minutes":minutes, "label":{"type":"string","description":"Short, recognizable label for the task."}
        }), &["alias"]),
        tool("portrove_stop", "Stop this MCP connection's run and its processes. Retrying with the same ID is safe.", json!({"id":id}), &["id"]),
        tool("portrove_keep", "Keep a run from this connection active for the user.", json!({"id":id}), &["id"]),
        tool("portrove_renew", "Extend the lifetime of a temporary run from this connection.", json!({"id":id,"minutes":minutes}), &["id"]),
        tool("portrove_logs", "Read the tail of a recorded run's logs.", json!({"id":id}), &["id"])
    ]})
}

fn call(
    endpoint: &Endpoint,
    owner: &str,
    client: &str,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let alias = || {
        args["alias"]
            .as_str()
            .filter(|v| state::valid_alias(v))
            .ok_or("Invalid alias.")
    };
    let id = || {
        args["id"]
            .as_str()
            .filter(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("Invalid ID.")
    };
    let minutes = args["minutes"].as_u64().unwrap_or(state::DEFAULT_MINUTES);
    let api = |method, path, body| http::client(endpoint, method, path, body);
    let start = |path, origin: &str| {
        api(
            "POST",
            path,
            Some(json!({
                "alias": alias()?, "owner": owner, "origin": origin,
                "minutes": minutes, "bridge_pid": std::process::id()
            })),
        )
    };
    match name {
        "portrove_import" => api(
            "POST",
            "/api/projects/import",
            Some(json!({"path":args["path"]})),
        ),
        "portrove_diagnose" => api(
            "POST",
            "/api/diagnose",
            Some(json!({"alias":alias()?,"verify":args["verify"]==true})),
        ),
        "portrove_review" => api("GET", "/api/review", None),
        "portrove_requirements" => api("GET", &format!("/api/requirements/{}", alias()?), None),
        "portrove_services_start" => start("/api/services/start", client),
        "portrove_services_stop" => api(
            "POST",
            "/api/services/stop",
            Some(json!({"batch":args["batch"],"owner":owner})),
        ),
        "portrove_status" => api("GET", "/api/status", None),
        "portrove_activity" => api("GET", "/api/activity", None),
        "portrove_project" => api("GET", &format!("/api/details/{}", alias()?), None),
        "portrove_android" => api("GET", "/api/android", None),
        "portrove_android_inventory" => api("GET", "/api/status", None)
            .map(|state| crate::android_workspace::inventory(&state["projects"], &state["runs"])),
        "portrove_android_device" => {
            crate::android_workspace::inspect(args["serial"].as_str().unwrap_or_default())
        }
        "portrove_android_recommend" => api("POST", "/api/android/recommend", Some(args.clone())),
        "portrove_disk" => api("GET", &format!("/api/disk/{}", alias()?), None),
        "portrove_logs" => api("GET", &format!("/api/logs/{}", id()?), None),
        "portrove_start" => {
            let label = args["label"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(|s| format!("{client} · {}", s.chars().take(120).collect::<String>()))
                .unwrap_or_else(|| client.into());
            start("/api/runs", &label)
        }
        "portrove_stop" => api(
            "POST",
            "/api/runs/stop",
            Some(json!({"id":id()?,"owner":owner})),
        ),
        "portrove_keep" => api(
            "POST",
            "/api/runs/keep",
            Some(json!({"id":id()?,"owner":owner})),
        ),
        "portrove_renew" => api(
            "POST",
            "/api/runs/renew",
            Some(json!({"id":id()?,"owner":owner,"minutes":minutes})),
        ),
        _ => Err(format!("Unknown tool: {name}")),
    }
}

fn reply(request: &Value, endpoint: &Endpoint, owner: &str, client: &mut String) -> Option<Value> {
    let id = request.get("id")?;
    let result = match request["method"].as_str() {
        Some("initialize") => {
            if let Some(name) = request["params"]["clientInfo"]["name"]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                *client = name
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(60)
                    .collect();
                if client.is_empty() {
                    client.push_str("MCP");
                }
            }
            let version = request["params"]["protocolVersion"]
                .as_str()
                .unwrap_or("2025-11-25");
            let protocol = match version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                _ => "2025-11-25",
            };
            json!({
                "protocolVersion":protocol,"capabilities":{"tools":{}},
                "serverInfo":{"name":"portrove","version":env!("CARGO_PKG_VERSION")},
                "instructions":"Check portrove_status first. Reuse a matching running project without stopping it. For a new test run use portrove_start, retain its ID and call portrove_stop on that ID when done. Never stop unrelated processes. Use portrove_keep only when requested.",
            })
        }
        Some("ping") => json!({}),
        Some("tools/list") => tools(),
        Some("resources/list") => json!({"resources":[]}),
        Some("resources/templates/list") => json!({"resourceTemplates":[]}),
        Some("tools/call") => {
            let method = request["params"]["name"].as_str().unwrap_or_default();
            match call(
                endpoint,
                owner,
                client,
                method,
                &request["params"]["arguments"],
            ) {
                Ok(data) => {
                    json!({"content":[{"type":"text","text":serde_json::to_string_pretty(&data).unwrap_or_default()}],"isError":false})
                }
                Err(error) => json!({"content":[{"type":"text","text":error}],"isError":true}),
            }
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub fn run(options: Options) -> io::Result<()> {
    let endpoint = Endpoint::start(&options)?;
    let owner = windows::random_id()?;
    let mut client = String::from("MCP");
    let mut initialized = false;
    let mut session = None;
    let mut out = io::stdout().lock();
    let result = (|| {
        for line in io::stdin().lock().lines() {
            let line = line?;
            let response = match serde_json::from_str::<Value>(&line) {
                Ok(request) => {
                    let response = reply(&request, &endpoint, &owner, &mut client);
                    if request["method"] == "initialize" && response.is_some() {
                        initialized = true;
                    }
                    if initialized
                        && session.is_none()
                        && request["method"] == "notifications/initialized"
                    {
                        session = Session::register(&options.data, &client).ok();
                    }
                    response
                }
                Err(_) => Some(
                    json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Invalid JSON"}}),
                ),
            };
            if let Some(response) = response {
                writeln!(out, "{response}")?;
                out.flush()?;
            }
        }
        Ok(())
    })();
    drop(session);
    let _ = http::client(
        &endpoint,
        "POST",
        "/api/runs/cleanup",
        Some(json!({"owner":owner})),
    );
    result
}
