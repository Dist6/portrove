use crate::inventory::{adb_connection, adb_device_rows};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
};

pub fn inventory(projects: &Value, runs: &Value) -> Value {
    let rows = adb_device_rows();
    let notice = rows
        .as_ref()
        .err()
        .map(|_| "Start ADB or connect a device with USB debugging to see online devices.");
    let devices: Vec<_> = rows
        .unwrap_or_default()
        .iter()
        .filter_map(|line| device(line, runs))
        .collect();
    let mut avds = Vec::new();
    for root in avd_roots() {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            if file.extension().and_then(|part| part.to_str()) != Some("ini") {
                continue;
            }
            let Some(name) = file.file_stem().and_then(|part| part.to_str()) else {
                continue;
            };
            if avds.iter().any(|avd: &Value| avd["name"] == name) {
                continue;
            }
            let descriptor = read_text(&file);
            let path = setting(&descriptor, "path")
                .map(PathBuf::from)
                .or_else(|| {
                    setting(&descriptor, "path.rel")
                        .and_then(|entry| root.parent().map(|parent| parent.join(entry)))
                })
                .unwrap_or_else(|| root.join(format!("{name}.avd")));
            let config = read_text(&path.join("config.ini"));
            let associated: Vec<_> = project_rows(projects)
                .filter(|project| project["avd"] == name)
                .map(|project| json!({"name": project["name"], "alias": project["alias"]}))
                .collect();
            avds.push(json!({
                "name": name, "path": path, "config_available": path.join("config.ini").is_file(),
                "ram_mib": setting(&config, "hw.ramSize").and_then(|value| value.parse::<u32>().ok()),
                "disk": setting(&config, "disk.dataPartition.size"),
                "disk_bytes": setting(&config, "disk.dataPartition.size").and_then(configured_bytes),
                "projects": associated,
            }));
        }
    }
    avds.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let application_ids: Vec<_> = project_rows(projects).filter_map(|project| {
        let path = Path::new(project["path"].as_str()?);
        Some(json!({ "name": project["name"], "alias": project["alias"], "package": application_id(path)? }))
    }).collect();
    json!({"devices": devices, "avds": avds, "application_ids": application_ids, "notice": notice})
}

fn project_rows(projects: &Value) -> impl Iterator<Item = &Value> {
    projects.as_array().into_iter().flatten()
}

fn device(line: &str, runs: &Value) -> Option<Value> {
    let mut fields = line.split_whitespace();
    let serial = fields.next()?;
    let status = fields.next()?;
    let model = fields
        .find_map(|field| field.strip_prefix("model:"))
        .map(|model| model.replace('_', " "));
    let active = project_rows(runs).find(|run| run["emulator"] == serial);
    Some(
        json!({"serial": serial, "status": status, "emulator":serial.starts_with("emulator-"), "model": model,
        "project":active.map(|run| &run["alias"])}),
    )
}

fn avd_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = env::var_os("ANDROID_AVD_HOME") {
        roots.push(PathBuf::from(root));
    }
    if let Some(root) = env::var_os("ANDROID_USER_HOME") {
        roots.push(PathBuf::from(root).join("avd"));
    }
    if let Some(root) = env::var_os("ANDROID_SDK_HOME") {
        roots.push(PathBuf::from(root).join(".android/avd"));
    }
    if let Some(root) = env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(root).join(".android/avd"));
    }
    roots
}

fn read_text(path: &Path) -> String {
    let mut text = String::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(256 * 1024).read_to_string(&mut text);
    }
    text
}

fn setting<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find_map(|(name, value)| {
            (name.trim() == key && !value.trim().is_empty()).then_some(value.trim())
        })
}

fn configured_bytes(value: &str) -> Option<u64> {
    let value = value.trim();
    let (amount, unit) = value.split_at(
        value
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(value.len()),
    );
    let multiplier = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1,
        "K" | "KB" | "KIB" => 1024,
        "M" | "MB" | "MIB" => 1024_u64.pow(2),
        "G" | "GB" | "GIB" => 1024_u64.pow(3),
        "T" | "TB" | "TIB" => 1024_u64.pow(4),
        _ => return None,
    };
    amount.parse::<u64>().ok()?.checked_mul(multiplier)
}

fn application_id(path: &Path) -> Option<String> {
    [
        "android/app/build.gradle",
        "android/app/build.gradle.kts",
        "app/build.gradle",
        "app/build.gradle.kts",
        "build.gradle",
        "build.gradle.kts",
    ]
    .iter()
    .find_map(|file| {
        let text = read_text(&path.join(file));
        text.lines().find_map(|line| {
            let value = line
                .trim_start()
                .strip_prefix("applicationId")?
                .trim_start_matches([' ', '\t', '=']);
            let quote = value.chars().next().filter(|ch| matches!(ch, '\'' | '"'))?;
            let id = value[1..].split_once(quote)?.0;
            (id.contains('.')
                && id
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'.' | b'_')))
            .then(|| id.to_owned())
        })
    })
}

pub fn inspect(serial: &str) -> Result<Value, String> {
    if serial.is_empty()
        || serial.len() > 200
        || !serial.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err("Choose an Android device.".into());
    }
    let rows = adb_device_rows().map_err(|error| format!("ADB: {error}"))?;
    if !rows.iter().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next() == Some(serial) && fields.next() == Some("device")
    }) {
        return Err("This device is offline or has not authorized ADB.".into());
    }
    let storage = shell(serial, "df -Pk /data")
        .ok()
        .and_then(|text| free_bytes(&text));
    let packages = shell(serial, "pm list packages -3").ok().map(|text| {
        let mut packages: Vec<_> = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("package:"))
            .map(str::to_owned)
            .collect();
        packages.sort_unstable();
        packages
    });
    Ok(json!({"serial": serial, "free_bytes": storage, "packages": packages}))
}

fn free_bytes(text: &str) -> Option<u64> {
    let row = text.lines().rev().find(|line| {
        // Android can report a bind mount for the volume queried by df /data.
        let mount = line.split_whitespace().next_back().unwrap_or_default();
        mount == "/data" || mount.starts_with("/storage/emulated/")
    })?;
    row.split_whitespace()
        .nth(3)?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

pub fn valid_avd(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        && name != "."
        && name != ".."
}
pub fn profiles(data: &Path) -> Result<Value, String> {
    match fs::read(data.join("android-profiles.json")) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .ok()
            .filter(Value::is_object)
            .ok_or("Invalid Android profiles.".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}
pub fn save_profile(data: &Path, name: &str, role: &str) -> Result<Value, String> {
    if !valid_avd(name) || !matches!(role, "Primary" | "Testing" | "Standard") {
        return Err("Invalid emulator profile.".into());
    }
    let mut map = profiles(data)?;
    map[name] = json!(role);
    let temp = data.join("android-profiles.new");
    fs::write(&temp, map.to_string())
        .and_then(|_| fs::rename(temp, data.join("android-profiles.json")))
        .map_err(|e| e.to_string())?;
    Ok(map)
}

pub fn recommend(min_free_mib: u64, avoid: &[&str], roles: &Value) -> Result<Value, String> {
    let rows = adb_device_rows().map_err(|error| format!("ADB: {error}"))?;
    let serials: Vec<_> = rows
        .iter()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields
                .next()?
                .strip_prefix("emulator-")
                .filter(|tail| tail.bytes().all(|byte| byte.is_ascii_digit()))?;
            (fields.next() == Some("device")).then(|| format!("emulator-{serial}"))
        })
        .filter(|serial| !avoid.contains(&serial.as_str()))
        .collect();
    let minimum = min_free_mib.saturating_mul(1024 * 1024);
    let mut candidates: Vec<_> = std::thread::scope(|scope| {
        let work: Vec<_> = serials
            .iter()
            .map(|serial| scope.spawn(|| inspect(serial).ok()))
            .collect();
        work.into_iter()
            .filter_map(|probe| probe.join().ok().flatten())
            .collect()
    });
    candidates.retain(|candidate| {
        candidate["free_bytes"]
            .as_u64()
            .is_some_and(|bytes| bytes >= minimum)
    });
    let protected = roles
        .as_object()
        .is_some_and(|m| m.values().any(|r| r == "Primary"));
    candidates.retain_mut(|candidate| {
        let serial = candidate["serial"].as_str().unwrap_or_default();
        let name = shell(serial, "getprop ro.boot.qemu.avd_name").unwrap_or_default();
        let name = name.trim();
        if protected && (name.is_empty() || roles[name] == "Primary") {
            return false;
        }
        candidate["avd"] = json!(name);
        candidate["profile"] = roles[name].clone();
        true
    });
    candidates.sort_by_key(|candidate| {
        (
            candidate["profile"] != "Testing",
            std::cmp::Reverse(candidate["free_bytes"].as_u64()),
        )
    });
    Ok(
        json!({"recommended": candidates.first(), "candidates": candidates, "minimum_free_mib": min_free_mib,
        "selection": "Testing devices first, then available storage. Primary and physical devices are excluded."}),
    )
}

fn shell(serial: &str, command: &str) -> io::Result<String> {
    let mut socket = adb_connection()?;
    adb_request(&mut socket, &format!("host:transport:{serial}"))?;
    adb_request(&mut socket, &format!("shell:{command}"))?;
    let mut output = Vec::new();
    socket.take(512 * 1024).read_to_end(&mut output)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

fn adb_request(socket: &mut TcpStream, command: &str) -> io::Result<()> {
    write!(socket, "{:04x}{command}", command.len())?;
    let mut status = [0; 4];
    socket.read_exact(&mut status)?;
    if &status != b"OKAY" {
        return Err(io::Error::other("ADB rejected the device request."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_android_11_data_volume_with_an_obb_bind_mount() {
        assert_eq!(
            free_bytes("/dev/block/dm-5 6082144 114084 5825848 2% /storage/emulated/0/Android/obb"),
            Some(5_825_848 * 1024_u64)
        );
        assert_eq!(free_bytes("/dev/block 310 100 - 32% /data"), None);
    }

    #[test]
    fn reads_storage_from_android_df() {
        assert_eq!(
            free_bytes(
                "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/block 310 100 210 32% /data\n"
            ),
            Some(215040)
        );
        assert_eq!(free_bytes("/dev/block 310 100 210 32% /system"), None);
        assert_eq!(configured_bytes("6442450944"), Some(6 * 1024_u64.pow(3)));
        assert_eq!(configured_bytes("8G"), Some(8 * 1024_u64.pow(3)));
    }

    #[test]
    fn matches_managed_emulator_by_serial_and_lists_phones() {
        let runs = json!([{"emulator":"emulator-5554","alias":"sample"}]);
        assert_eq!(
            device("emulator-5554 device model:Pixel_8", &runs).unwrap()["project"],
            "sample"
        );
        let phone = device("abc unauthorized", &runs).unwrap();
        assert_eq!(phone["emulator"], false);
        assert_eq!(phone["status"], "unauthorized");
    }
}
