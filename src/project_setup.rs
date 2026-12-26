use serde_json::{Value, json};
use std::{fs, io::Read, path::Path};

fn alternate_script(name: &str) -> bool {
    matches!(name, "web" | "server" | "client" | "preview")
        || name.split_once(':').is_some_and(|(prefix, suffix)| {
            matches!(prefix, "dev" | "start" | "serve")
                && !suffix.is_empty()
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
        })
}

#[test]
fn alternate_scripts_are_literal_names() {
    assert!(alternate_script("dev:web-app"));
    assert!(alternate_script("start:api"));
    assert!(!alternate_script("dev:app & echo test"));
    assert!(!alternate_script("dev:%PORT%"));
    assert!(!alternate_script("build"));
}

pub fn inspect(folder: &str) -> Result<Value, String> {
    let path = Path::new(folder.trim());
    if !path.is_absolute() || !path.is_dir() {
        return Err("Choose an existing project folder.".into());
    }
    let mut result = launch_options(path, path);
    result["stack"] = json!(crate::stack::detect(path));
    Ok(result)
}

fn launch_options(root: &Path, path: &Path) -> Value {
    let name = path
        .file_name()
        .and_then(|part| part.to_str())
        .unwrap_or_default();
    let mut stacks = Vec::new();
    let mut commands = Vec::new();
    let mut alternatives = Vec::new();
    if let Some(manifest) = read_manifest(&path.join("package.json"))
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        let manager = node_manager(root, path, &manifest);
        stacks.push("Node.js");
        let extra = manifest["scripts"]
            .as_object()
            .into_iter()
            .flat_map(|scripts| scripts.keys())
            .map(String::as_str)
            .filter(|name| alternate_script(name))
            .take(6);
        for script in ["dev", "start", "serve", "develop"]
            .into_iter()
            .chain(extra)
        {
            let Some(command) = manifest["scripts"][script]
                .as_str()
                .filter(|command| !command.trim().is_empty())
            else {
                continue;
            };
            let mut suggestion = format!("{manager} run {script}");
            let program = command.split_whitespace().next();
            if !command.contains("--port")
                && !command.contains(" -p ")
                && (program == Some("vite") || command.starts_with("next dev"))
            {
                if manager == "npm" {
                    suggestion.push_str(" --");
                }
                suggestion.push_str(" --port %PORT%");
            }
            // Extra commands always require an explicit selection.
            if alternate_script(script) {
                alternatives.push(suggestion);
            } else {
                commands.push(suggestion);
            }
        }
    }
    if let Some(manifest) = read_manifest(&path.join("Cargo.toml"))
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
    {
        stacks.push("Rust");
        if manifest.get("package").is_some()
            && (path.join("src/main.rs").is_file()
                || manifest
                    .get("bin")
                    .and_then(toml::Value::as_array)
                    .is_some_and(|bins| bins.len() == 1))
        {
            commands.push("cargo run".into());
        }
    }
    if ["pyproject.toml", "requirements.txt"]
        .iter()
        .any(|file| path.join(file).is_file())
    {
        stacks.push("Python");
    }
    if crate::stack::COMPOSE_FILES
        .iter()
        .any(|file| path.join(file).is_file())
    {
        stacks.push("Docker Compose");
    }
    json!({ "name": name, "commands": commands, "stacks": stacks, "alternatives": alternatives })
}

// Only inspect the same bounded, non-junction directories used by stack detection.
pub fn import_plan(root: &Path) -> Value {
    let mut folders = Vec::new();
    for dir in crate::stack::project_dirs(root) {
        let mut item = launch_options(root, &dir);
        if dir != root && item["stacks"].as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        item["folder"] = json!(dir.strip_prefix(root).unwrap().to_string_lossy());
        folders.push(item);
    }
    json!({"path":root,"folders":folders,"stack":crate::stack::detect(root)})
}

pub(crate) fn read_manifest(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 256 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 256 * 1024 {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn node_manager(root: &Path, path: &Path, manifest: &Value) -> &'static str {
    let declared = manifest["packageManager"]
        .as_str()
        .and_then(|value| value.split('@').next());
    let managers = [
        ("pnpm", &["pnpm-lock.yaml"][..]),
        ("yarn", &["yarn.lock"][..]),
        ("bun", &["bun.lock", "bun.lockb"][..]),
        ("npm", &["package-lock.json", "npm-shrinkwrap.json"][..]),
    ];
    managers
        .into_iter()
        .find_map(|(name, _)| (declared == Some(name)).then_some(name))
        .or_else(|| {
            managers.into_iter().find_map(|(name, files)| {
                files
                    .iter()
                    .any(|file| path.join(file).is_file())
                    .then_some(name)
            })
        })
        .unwrap_or_else(|| {
            if root == path {
                return "npm";
            }
            let parent = read_manifest(&root.join("package.json"))
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or(Value::Null);
            node_manager(root, root, &parent)
        })
}

pub fn alias(name: &str) -> String {
    let mut alias = String::new();
    let mut separator = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if separator && !alias.is_empty() && alias.len() < 59 {
                alias.push('-');
            }
            if alias.len() == 60 {
                break;
            }
            alias.push(ch.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    alias
}
