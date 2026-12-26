use super::{App, Reply};
use crate::{
    dashboard_model::{text, values},
    windows::hidden_command,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn desktop_codex() -> Option<PathBuf> {
    // Only query the current user's registered Store package on explicit setup.
    let shell = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let output = hidden_command(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; (Get-AppxPackage -Name OpenAI.Codex | Select-Object -First 1).InstallLocation"])
        .output().ok()?;
    let base = PathBuf::from(
        std::str::from_utf8(&output.stdout)
            .ok()?
            .trim()
            .trim_start_matches('\u{feff}'),
    );
    let cli = base.join(r"app\resources\codex.exe");
    (output.status.success() && base.is_absolute() && cli.is_file()).then_some(cli)
}

fn codex_cli() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("npm")))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("codex.exe"))
        .find(|file| file.is_file())
        .or_else(desktop_codex)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum CodexAction {
    Check,
    Register,
    Remove,
}

fn configure_codex(data: &Path, action: CodexAction) -> Result<Value, String> {
    let cli = codex_cli()
        .ok_or("Automatic setup unavailable. Copy the prompt into Codex or use Config.")?;
    let list = hidden_command(&cli)
        .args(["mcp", "list", "--json"])
        .output()
        .map_err(|e| e.to_string())?;
    let servers: Vec<Value> = serde_json::from_slice(&list.stdout)
        .map_err(|_| "Could not read Codex settings. Nothing changed.")?;
    if !list.status.success() {
        return Err("Could not read Codex settings.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(server) = servers.iter().find(|s| s["name"] == "portrove") {
        let transport = &server["transport"];
        if transport["command"] != json!(exe)
            || transport["args"] != json!(["mcp", "--data-dir", data])
        {
            return Err("Portrove is registered with a different setup. Review it in Codex. Nothing changed.".into());
        }
        if action != CodexAction::Remove {
            return Ok(
                json!({"registered":true, "note": if server["enabled"] == false {
                    "Registered but disabled. Enable Portrove in Codex."
                } else {
                    "Registered with this installation. Restart Codex if it is offline."
                }}),
            );
        }
        let output = hidden_command(&cli)
            .args(["mcp", "remove", "portrove"])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("Codex could not remove Portrove. Check the settings in Codex.".into());
        }
        return Ok(
            json!({"registered":false,"note":"Registration removed. Restart Codex to close existing connections."}),
        );
    }
    if action != CodexAction::Register {
        return Ok(
            json!({"registered":false,"note":"Not registered. Set up Codex to let it inspect projects and run saved commands."}),
        );
    }
    let result = hidden_command(cli)
        .args(["mcp", "add", "portrove", "--"])
        .arg(exe)
        .args(["mcp", "--data-dir"])
        .arg(data)
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err("Setup failed. Try the prompt or manual setup.".into());
    }
    Ok(json!({"registered":true,"note":"Registered. Restart Codex to connect."}))
}

impl App {
    pub(super) fn setup_codex(&self, action: CodexAction) {
        let Some(w) = &self.window else { return };
        if w.get_setup_busy() {
            return;
        }
        w.set_setup_busy(true);
        w.set_setup_note("Checking Codex settings…".into());
        let send = self.results.clone();
        let data = self.data.clone();
        std::thread::spawn(move || {
            let _ = send.send((Reply::CodexSetup, configure_codex(&data, action)));
        });
    }

    pub(super) fn scan_versions(&self) {
        let Some(w) = &self.window else { return };
        let Some((alias, details)) = &self.project_details else {
            return;
        };
        if w.get_scan_busy() || alias != &self.project {
            return;
        }
        let names: BTreeSet<_> = values(&details["stack"]["packages"])
            .map(|p| text(&p["name"]).to_owned())
            .collect();
        if names.is_empty() {
            return;
        }
        w.set_scan_busy(true);
        let send = self.results.clone();
        let alias = alias.clone();
        std::thread::spawn(move || {
            let mut versions = json!({});
            let names: Vec<_> = names.into_iter().collect();
            for group in names.chunks(3) {
                std::thread::scope(|scope| {
                    let checks: Vec<_> = group
                        .iter()
                        .map(|name| scope.spawn(move || crate::insights::latest(name)))
                        .collect();
                    for (name, check) in group.iter().zip(checks) {
                        versions[name] = check
                            .join()
                            .ok()
                            .and_then(Result::ok)
                            .map_or(Value::Null, |v| v["version"].clone());
                    }
                });
            }
            let _ = send.send((Reply::VersionScan(alias), Ok(versions)));
        });
    }
}

pub(super) fn comparison(installed: &str, latest: &Value) -> String {
    let Some(version) = latest.as_str() else {
        return "Check unavailable".into();
    };
    match (
        installed.parse::<semver::Version>(),
        version.parse::<semver::Version>(),
    ) {
        (Ok(current), Ok(new)) if new.cmp_precedence(&current).is_gt() => {
            format!("Update available · {version}")
        }
        (Ok(current), Ok(new)) if new.cmp_precedence(&current).is_eq() => "Up to date".into(),
        _ => format!("Latest · {version}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparisons_use_semver_and_require_evidence() {
        assert_eq!(
            comparison("1.9.0", &json!("1.10.0")),
            "Update available · 1.10.0"
        );
        assert_eq!(comparison("2.0.0", &json!("2.0.0")), "Up to date");
        assert_eq!(comparison("", &json!("2.0.0")), "Latest · 2.0.0");
        assert_eq!(comparison("1.0.0", &Value::Null), "Check unavailable");
    }
}
