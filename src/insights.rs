use crate::{project_setup::read_manifest, state, windows};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, TcpStream},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

// Do not copy raw terminal output, filesystem paths or environment values to the clipboard.
fn failure(log: &str) -> (&'static str, &'static str) {
    let lower = log.to_ascii_lowercase();
    for (patterns, title, help) in [
        (
            &["missing script:", "err_pnpm_no_script", "script not found"][..],
            "Startup script not found",
            "Choose a script listed in this folder’s package.json.",
        ),
        (
            &["eaddrinuse", "address already in use"][..],
            "Port already in use",
            "Check the Ports tab before changing the project port.",
        ),
        (
            &[
                "cannot find module",
                "err_module_not_found",
                "module not found",
                "modulenotfounderror",
                "missing package",
            ][..],
            "Missing dependency",
            "Check dependencies and the package manager in this folder.",
        ),
        (
            &[
                "is not recognized",
                "command not found",
                "no se reconoce",
                "os error 2",
            ][..],
            "Command not found",
            "Check the startup command and install the required runtime.",
        ),
        (
            &["econnrefused", "connection refused"][..],
            "Connection refused",
            "Check the API or database this service needs.",
        ),
        (
            &["missing environment", "environment variable", "dotenv"][..],
            "Check environment settings",
            "Compare .env.example with your local configuration.",
        ),
        (
            &["unsupported engine", "ebadengine", "requires node"][..],
            "Runtime version mismatch",
            "Compare your runtime with the project requirements.",
        ),
        (
            &["eacces", "permission denied"][..],
            "Access denied",
            "Check the file or port permissions.",
        ),
    ] {
        if patterns.iter().any(|p| lower.contains(p)) {
            return (title, help);
        }
    }
    (
        "The command failed",
        "Check Logs for the first error, then review the start command.",
    )
}

pub fn diagnose(snapshot: &Value, data: &Path, alias: &str, verify: bool) -> Result<Value, String> {
    let find = |key: &str| rows(&snapshot[key]).find(|v| v["alias"] == alias);
    let project = find("projects").ok_or("Unknown project")?;
    let run = find("runs");
    let last = find("last_runs");
    let port = project["port"].as_u64();
    let conflict =
        rows(&snapshot["ports"]).find(|p| port.is_some() && p["port"] == project["port"]);
    let (title, help) = if let Some(r) = run {
        if r["url"].is_string() {
            if verify {
                probe(
                    snapshot["dashboard_port"].as_u64().unwrap_or(0) as u16,
                    alias,
                )
            } else {
                (
                    "Listening",
                    "Check the local HTTP response or open the app.",
                )
            }
        } else if r["awaiting_port"] == true {
            (
                "Starting",
                "Waiting for a local port. Check Logs if this takes longer than expected.",
            )
        } else if r["ports"].as_array().is_some_and(|a| !a.is_empty()) {
            (
                "Choose a port",
                "The process is listening, but the configured port does not match a unique endpoint.",
            )
        } else {
            (
                "Running without a web address",
                "Workers and emulators may not serve a web page. Check Logs for startup errors.",
            )
        }
    } else if !Path::new(text(&project["path"])).is_dir() {
        ("Folder missing", "Use Edit to locate the project folder.")
    } else if conflict.is_some() || port == snapshot["dashboard_port"].as_u64() {
        (
            "Port already in use",
            "Review Ports or change the app port in Edit.",
        )
    } else if let Some(failed) = last.filter(|l| l["outcome"] == "Failed") {
        failure(&state::tail(data, text(&failed["id"])).unwrap_or_default())
    } else if rows(&project["services"]).next().is_some() {
        (
            "Services linked",
            "Use Services to start the group or review each linked command.",
        )
    } else if text(&project["command"]).is_empty() && text(&project["avd"]).is_empty() {
        ("Setup needed", "Choose a command or an emulator in Edit.")
    } else if last.is_some_and(|l| l["outcome"] == "Exited") {
        (
            "Command finished",
            "The previous command exited. Check whether it starts a persistent service.",
        )
    } else {
        ("Ready to start", "Start the project when you are ready.")
    };
    let port = run.and_then(|r| r["port"].as_u64()).or(port);
    Ok(
        json!({"title":title,"help":help,"alias":alias,"port":port,"holder":if run.is_none(){conflict}else{None},"exit_code":last.map(|l|&l["exit_code"])}),
    )
}

fn probe(port: u16, alias: &str) -> (&'static str, &'static str) {
    let request = || -> Option<u16> {
        let timeout = Duration::from_millis(1500);
        let mut s =
            TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), timeout).ok()?;
        s.set_read_timeout(Some(timeout)).ok()?;
        s.set_write_timeout(Some(timeout)).ok()?;
        write!(
            s,
            "HEAD / HTTP/1.1\r\nHost: {alias}.localhost:{port}\r\nConnection: close\r\n\r\n"
        )
        .ok()?;
        let mut header = [0u8; 12];
        s.read_exact(&mut header).ok()?;
        let line = std::str::from_utf8(&header).ok()?;
        line.strip_prefix("HTTP/")?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    match request() {
        Some(200..=299) => (
            "HTTP responded",
            "The root URL responded successfully. Check the app in your browser.",
        ),
        Some(300..=399) => (
            "Redirect",
            "The app redirected the request. No redirect was followed.",
        ),
        Some(401 | 403) => (
            "Sign-in required",
            "The server responded and denied anonymous access.",
        ),
        Some(500..=599) => (
            "Server error",
            "The server returned a 5xx response. Review Logs.",
        ),
        Some(_) => (
            "HTTP responded",
            "The server did not accept HEAD at /. Open the app to verify.",
        ),
        None => (
            "HTTP not verified",
            "The service might use another protocol or still be starting.",
        ),
    }
}

pub fn review(snapshot: &Value) -> Value {
    let mut seen = BTreeSet::new();
    let mut outside = vec![];
    for p in rows(&snapshot["ports"]) {
        if p["managed"] == true {
            continue;
        }
        let pid = p["pid"].as_u64().unwrap_or_default() as u32;
        let port = p["port"].as_u64().unwrap_or_default();
        if !seen.insert((pid, port)) {
            continue;
        }
        let name = text(&p["name"]).to_ascii_lowercase();
        if !matches!(
            name.as_str(),
            "node.exe"
                | "bun.exe"
                | "deno.exe"
                | "python.exe"
                | "python3.exe"
                | "ruby.exe"
                | "php.exe"
                | "java.exe"
                | "dotnet.exe"
                | "emulator.exe"
                | "qemu-system-x86_64.exe"
        ) && !matches!(port, 3000..=3010|4200|5173..=5180|5432|6379|8000|8080|8081|8888|27017)
            && !rows(&snapshot["projects"]).any(|pr| pr["port"] == port)
        {
            continue;
        }
        let mut entry = (*p).clone();
        entry["ram"] = json!(windows::working_set(pid));
        entry["age"] = json!(windows::process_age(pid));
        entry["possible_alias"] = json!(
            rows(&snapshot["projects"])
                .find(|pr| pr["port"] == port)
                .map(|pr| &pr["alias"])
        );
        outside.push(entry);
    }
    let managed: Vec<_> = rows(&snapshot["runs"])
        .filter(|r| r["temporary"] == true || r["age"].as_u64().unwrap_or(0) >= 7200)
        .collect();
    json!({"external":outside,"attention":managed})
}

// Inspect only candidate developer processes on explicit discovery. Never return command lines.
pub fn discover(snapshot: &Value) -> Value {
    let mut report = review(snapshot);
    let ids: BTreeSet<_> = rows(&report["external"])
        .filter_map(|p| p["pid"].as_u64())
        .take(64)
        .collect();
    if ids.is_empty() {
        return report;
    }
    let filter = ids
        .iter()
        .map(|id| format!("ProcessId={id}"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let ps = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !ps.is_absolute() {
        return report;
    }
    let script = format!(
        r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); Get-CimInstance Win32_Process -Filter '{filter}' -OperationTimeoutSec 3 | ForEach-Object {{ if ($_.CommandLine -match '(?i)([a-z]:\\[^":*?<>|]+?)\\(?:node_modules\\|\.venv\\|target\\(?:debug|release)\\[^"\\]+\.exe(?:[" ]|$)|[^"\\]+\.(?:c?js|mjs|py|ts)(?:[" ]|$))') {{ [string]$_.ProcessId + '|' + $Matches[1] }} }}"#
    );
    if let Ok(out) = Command::new(ps)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((id, path)) = line.split_once('|') else {
                continue;
            };
            let Ok(pid) = id.parse::<u64>() else { continue };
            let Ok(folder) = state::local_folder(Path::new(path)) else {
                continue;
            };
            if ![
                "package.json",
                "Cargo.toml",
                "pyproject.toml",
                "requirements.txt",
            ]
            .iter()
            .any(|f| folder.join(f).is_file())
            {
                continue;
            }
            for item in report["external"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .filter(|p| p["pid"] == pid)
            {
                item["folder"] = json!(folder);
                item["registered"] = json!(
                    rows(&snapshot["projects"])
                        .find(|pr| Path::new(text(&pr["path"])) == folder)
                        .map(|pr| &pr["alias"])
                );
            }
        }
    }
    report
}

pub fn requirements(path: &Path) -> Value {
    let mut missing = vec![];
    if let Some(example) = read_manifest(&path.join(".env.example")) {
        let local = read_manifest(&path.join(".env")).unwrap_or_default()
            + "\n"
            + &read_manifest(&path.join(".env.local")).unwrap_or_default();
        let keys = |s: &str| {
            s.lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, _)| k.trim().trim_start_matches("export ").to_string())
                .filter(|k| {
                    !k.is_empty()
                        && k.len() < 100
                        && k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                })
                .collect::<BTreeSet<_>>()
        };
        missing.extend(keys(&example).difference(&keys(&local)).cloned());
    }
    let mut deps = vec![];
    let manifest = |file: &Path| {
        read_manifest(file)
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_default()
    };
    let package = manifest(&path.join("package.json"));
    for group in ["dependencies", "devDependencies"] {
        for (name, version) in package[group].as_object().into_iter().flatten().take(200) {
            if !package_name(name) {
                continue;
            }
            let installed = manifest(&path.join("node_modules").join(name).join("package.json"));
            deps.push(json!({"name":name,"declared":version,"installed":installed["version"]}));
        }
    }
    let mut folders = vec![];
    for key in [
        "apps", "packages", "services", "frontend", "backend", "api", "web", "client", "server",
    ] {
        let dir = path.join(key);
        let mut candidates = vec![dir.clone()];
        if matches!(key, "apps" | "packages" | "services")
            && let Ok(list) = fs::read_dir(dir)
        {
            candidates.extend(list.flatten().take(64).map(|e| e.path()));
        }
        for folder in candidates {
            if ["package.json", "Cargo.toml", "pyproject.toml"]
                .iter()
                .any(|f| folder.join(f).is_file())
                && state::local_folder(&folder).is_ok_and(|p| p.starts_with(path))
            {
                folders.push(folder)
            }
        }
    }
    json!({"missing_keys":missing,"dependencies":deps,"folders":folders,"engines":package["engines"]})
}

pub fn package_name(s: &str) -> bool {
    let valid = |p: &str| {
        !p.is_empty()
            && !p.starts_with(['.', '-'])
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    s.len() <= 214
        && (valid(s)
            || s.strip_prefix('@')
                .and_then(|s| s.split_once('/'))
                .is_some_and(|(scope, name)| valid(scope) && valid(name)))
}

pub fn latest(name: &str) -> Result<Value, String> {
    if !package_name(name) {
        return Err("Invalid package name.".into());
    }
    let curl = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?)
        .join("System32/curl.exe");
    if !curl.is_absolute() {
        return Err("Missing Windows directory".into());
    }
    let url = format!(
        "https://registry.npmjs.org/{}/latest",
        name.replace('/', "%2f")
    );
    let output = windows::hidden_command(curl)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--max-time",
            "6",
            "--max-filesize",
            "1048576",
            &url,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Package unavailable. Check your connection or npm package name.".into());
    }
    let package: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    Ok(json!({"name":name,"version":package["version"]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_failures() {
        assert_eq!(
            failure("Error: EADDRINUSE: listen").0,
            "Port already in use"
        );
        assert_eq!(failure("Cannot find module 'vite'").0, "Missing dependency");
        assert_eq!(
            failure("npm error Missing script: \"dev\"").0,
            "Startup script not found"
        );
    }
    #[test]
    fn names_only() {
        for bad in ["..", "@a/../b", "http://host", "--config", "x?other", "x/y"] {
            assert!(!package_name(bad))
        }
        assert!(package_name("@vitejs/plugin-react"));
    }
    #[test]
    fn attention_excludes_recent_manual_and_managed_ports() {
        let s = json!({"runs":[{"age":1},{"temporary":true},{"age":7200}],"ports":[{"pid":1,"port":3000,"managed":true}]});
        let out = review(&s);
        assert_eq!(out["attention"].as_array().unwrap().len(), 2);
        assert_eq!(out["external"], json!([]));
    }
}
