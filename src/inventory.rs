use crate::windows::hidden_command;
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpStream},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Output,
    time::Duration,
};

fn command(path: &Path, program: &str, args: &[&str]) -> io::Result<Output> {
    hidden_command(program)
        .current_dir(path)
        .args(args)
        .output()
}

fn first_line(output: io::Result<Output>) -> Option<String> {
    let output = output.ok()?;
    if !output.status.success() {
        return None;
    }
    let bytes = if output.stdout.is_empty() {
        &output.stderr
    } else {
        &output.stdout
    };
    String::from_utf8_lossy(bytes)
        .lines()
        .next()
        .map(str::to_owned)
}

fn git(path: &Path, args: &[&str]) -> io::Result<Output> {
    let mut command = hidden_command("git");
    for variable in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
    ] {
        command.env_remove(variable);
    }
    command
        .current_dir(path)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=NUL",
        ])
        .args(args)
        .output()
}

#[derive(Serialize, Default)]
struct Repository {
    root: String,
    git_dir: String,
    branch: Option<String>,
    head: Option<String>,
    worktrees: Vec<Worktree>,
    commits: Vec<Commit>,
    tags: Vec<Tag>,
}

#[derive(Serialize, Default)]
struct Worktree {
    path: String,
    head: Option<String>,
    branch: Option<String>,
    locked: bool,
    prunable: bool,
}

#[derive(Serialize)]
struct Commit {
    hash: String,
    short_hash: String,
    author: String,
    date: String,
    subject: String,
}

#[derive(Serialize)]
struct Tag {
    name: String,
    target: String,
    date: String,
}

fn worktrees(bytes: &[u8]) -> Vec<Worktree> {
    let text = String::from_utf8_lossy(bytes);
    let mut list = Vec::new();
    for field in text.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            list.push(Worktree {
                path: path.into(),
                ..Worktree::default()
            });
        } else if let Some(row) = list.last_mut() {
            if let Some(head) = field.strip_prefix("HEAD ") {
                row.head = head.bytes().any(|byte| byte != b'0').then(|| head.into());
            } else if let Some(branch) = field.strip_prefix("branch ") {
                row.branch = Some(branch.trim_start_matches("refs/heads/").into());
            } else if field == "locked" || field.starts_with("locked ") {
                row.locked = true;
            } else if field == "prunable" || field.starts_with("prunable ") {
                row.prunable = true;
            }
        }
    }
    list
}

fn repository(path: &Path) -> (Option<Repository>, Option<String>) {
    let output = match git(
        path,
        &["rev-parse", "--show-toplevel", "--absolute-git-dir"],
    ) {
        Ok(value) => value,
        Err(error) => return (None, Some(error.to_string())),
    };
    if !output.status.success() {
        return (
            None,
            Some(String::from_utf8_lossy(&output.stderr).trim().into()),
        );
    }
    let paths = String::from_utf8_lossy(&output.stdout);
    let mut paths = paths.lines();
    let branch = first_line(git(path, &["symbolic-ref", "--quiet", "--short", "HEAD"]));
    let head = first_line(git(path, &["rev-parse", "--verify", "HEAD"]));
    let trees = git(path, &["worktree", "list", "--porcelain", "-z"])
        .ok()
        .filter(|o| o.status.success())
        .map(|o| worktrees(&o.stdout))
        .unwrap_or_default();
    let mut commits = Vec::new();
    let mut log_args = vec![
        "log",
        "-z",
        "-n",
        "30",
        "--format=%H%x00%h%x00%an%x00%aI%x00%s",
        "--branches",
    ];
    if head.is_some() {
        log_args.push("HEAD");
    }
    let log = git(path, &log_args);
    if let Ok(output) = log {
        let text = String::from_utf8_lossy(&output.stdout);
        let fields: Vec<_> = text.split('\0').collect();
        for row in fields
            .as_chunks::<5>()
            .0
            .iter()
            .filter(|row| !row[0].is_empty())
        {
            commits.push(Commit {
                hash: row[0].into(),
                short_hash: row[1].into(),
                author: row[2].into(),
                date: row[3].into(),
                subject: row[4].into(),
            });
        }
    }
    let tags = git(
        path,
        &[
            "for-each-ref",
            "--count=20",
            "--sort=-creatordate",
            "--format=%(refname:short)%09%(objectname:short)%09%(creatordate:iso-strict)",
            "refs/tags",
        ],
    )
    .ok()
    .filter(|output| output.status.success())
    .map(|output| {
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                Some(Tag {
                    name: fields.next()?.into(),
                    target: fields.next()?.into(),
                    date: fields.next()?.into(),
                })
            })
            .collect()
    })
    .unwrap_or_default();
    (
        Some(Repository {
            root: paths.next().unwrap_or_default().into(),
            git_dir: paths.next().unwrap_or_default().into(),
            branch,
            head,
            worktrees: trees,
            commits,
            tags,
        }),
        None,
    )
}

#[derive(Serialize)]
struct Version {
    name: String,
    version: String,
    source: String,
}

fn versions(path: &Path) -> Vec<Version> {
    let mut versions = Vec::new();
    let mut push = |name: &str, version: &str, source: &str| {
        if !version.trim().is_empty() {
            versions.push(Version {
                name: name.into(),
                version: version.trim().into(),
                source: source.into(),
            });
        }
    };
    if let Some(version) = first_line(command(path, "git", &["--version"])) {
        push("Git", &version, "Installed");
    }
    let manifest = path.join("package.json");
    if let Ok(text) = fs::read_to_string(&manifest) {
        if let Ok(manifest) = serde_json::from_str::<Value>(&text) {
            if let Some(version) = manifest["version"].as_str() {
                push(
                    manifest["name"].as_str().unwrap_or("Node.js project"),
                    version,
                    "package.json",
                );
            }
            if let Some(node) = manifest["engines"]["node"].as_str() {
                push("Node.js", node, "package.json · engines");
            }
            if let Some(manager) = manifest["packageManager"].as_str() {
                push("Package manager", manager, "package.json");
            }
            for group in ["dependencies", "devDependencies"] {
                for dependency in [
                    "next",
                    "vite",
                    "react",
                    "vue",
                    "svelte",
                    "astro",
                    "expo",
                    "react-native",
                    "typescript",
                    "express",
                    "fastify",
                ] {
                    if let Some(version) = manifest[group][dependency].as_str() {
                        push(dependency, version, "package.json");
                    }
                }
            }
        }
        if let Some(version) = first_line(command(path, "node", &["--version"])) {
            push("Node.js", &version, "Installed");
        }
        for file in [".nvmrc", ".node-version"] {
            if let Ok(text) = fs::read_to_string(path.join(file)) {
                push("Node.js", text.lines().next().unwrap_or_default(), file);
            }
        }
    }
    for (file, table) in [("Cargo.toml", "package"), ("pyproject.toml", "project")] {
        if let Ok(text) = fs::read_to_string(path.join(file))
            && let Ok(manifest) = toml::from_str::<toml::Value>(&text)
            && let Some(spec) = manifest.get(table)
        {
            if let Some(version) = spec.get("version").and_then(toml::Value::as_str) {
                push(
                    spec.get("name")
                        .and_then(toml::Value::as_str)
                        .unwrap_or(table),
                    version,
                    file,
                );
            }
            for (key, name) in [("rust-version", "Rust"), ("requires-python", "Python")] {
                if let Some(version) = spec.get(key).and_then(toml::Value::as_str) {
                    push(name, version, file);
                }
            }
        }
    }
    if path.join("Cargo.toml").exists() {
        // The host toolchain query avoids rustup downloads triggered by a repo-specific override.
        if let Ok(home) = std::env::current_exe()
            && let Some(version) = first_line(command(
                home.parent().unwrap_or(path),
                "rustc",
                &["--version"],
            ))
        {
            push("Rust", &version, "Installed");
        }
    }
    if (path.join("pyproject.toml").exists() || path.join("requirements.txt").exists())
        && let Some(version) = first_line(command(path, "py", &["-V"]))
    {
        push("Python", &version, "Installed");
    }
    versions
}

#[derive(Serialize)]
struct ComposeService {
    name: String,
    image: Option<String>,
    database: bool,
}

#[derive(Serialize)]
struct Compose {
    files: Vec<String>,
    services: Vec<ComposeService>,
    message: Option<String>,
}

fn compose(path: &Path) -> Compose {
    let files: Vec<String> = crate::stack::COMPOSE_FILES
        .into_iter()
        .filter(|file| path.join(file).is_file())
        .map(str::to_owned)
        .collect();
    let mut info = Compose {
        files,
        services: Vec::new(),
        message: None,
    };
    if info.files.is_empty() {
        return info;
    }
    let output = command(
        path,
        "docker",
        &[
            "compose",
            "config",
            "--no-interpolate",
            "--no-env-resolution",
            "--no-path-resolution",
            "--format",
            "json",
        ],
    );
    if let Ok(output) = output
        && output.status.success()
        && let Ok(data) = serde_json::from_slice::<Value>(&output.stdout)
        && let Some(services) = data["services"].as_object()
    {
        for (name, service) in services {
            let image = service["image"].as_str().map(str::to_owned);
            info.services.push(compose_service(name.to_owned(), image));
        }
    } else {
        if let Some(text) = crate::project_setup::read_manifest(&path.join(&info.files[0])) {
            info.services = crate::stack::compose_images(&text)
                .into_iter()
                .map(|(name, image)| compose_service(name, image))
                .collect();
        }
        info.message = Some("Showing declarations from the Compose manifest.".into());
    }
    info
}

fn compose_service(name: String, image: Option<String>) -> ComposeService {
    let database = image
        .as_deref()
        .and_then(crate::stack::database_image)
        .is_some();
    ComposeService {
        name,
        image,
        database,
    }
}

#[derive(Serialize)]
pub struct Details {
    repository: Option<Repository>,
    git_message: Option<String>,
    versions: Vec<Version>,
    compose: Compose,
    stack: crate::stack::Stack,
}

pub fn details(path: &Path) -> Details {
    let (repository, git_message) = repository(path);
    Details {
        repository,
        git_message,
        versions: versions(path),
        compose: compose(path),
        stack: crate::stack::detect(path),
    }
}

#[derive(Serialize, Default)]
pub struct Disk {
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    pub caches: std::collections::BTreeMap<String, u64>,
    pub categories: std::collections::BTreeMap<String, u64>,
}

pub const CACHE_DIRS: [&str; 4] = [
    "target/debug/incremental",
    "target/release/incremental",
    ".next/cache",
    "node_modules/.vite",
];

pub fn cache_path(root: &Path, relative: &str) -> Option<PathBuf> {
    if !CACHE_DIRS.contains(&relative) || !root.is_absolute() {
        return None;
    }
    let mut path = root.to_path_buf();
    for part in std::iter::once("").chain(relative.split('/')) {
        if !part.is_empty() {
            path.push(part);
        }
        let metadata = fs::symlink_metadata(&path).ok()?;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    (crate::state::local_folder(&path).ok()? == path).then_some(path)
}

pub fn disk(path: &Path) -> Disk {
    let mut disk = Disk::default();
    let mut dirs = vec![(path.to_path_buf(), "Other files", None::<&str>)];
    let caches: Vec<_> = CACHE_DIRS
        .into_iter()
        .filter_map(|r| cache_path(path, r).map(|p| (p, r)))
        .collect();
    while let Some((dir, bucket, cache)) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            disk.skipped += 1;
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                disk.skipped += 1;
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                disk.skipped += 1;
                continue;
            };
            if meta.file_attributes() & 0x400 != 0 {
                disk.skipped += 1;
            } else if meta.is_dir() {
                let bucket = if bucket != "Other files" {
                    bucket
                } else {
                    match entry.file_name().to_str() {
                        Some("node_modules") => "Node dependencies",
                        Some("target") => "Rust build",
                        Some(".git") => "Git history",
                        Some(".next" | ".cache" | ".turbo" | ".gradle" | "__pycache__") => {
                            "Tool caches"
                        }
                        Some("dist" | "build" | "out") => "Build outputs",
                        Some(".venv" | "venv") => "Python environment",
                        _ => bucket,
                    }
                };
                let child = entry.path();
                let cache =
                    cache.or_else(|| caches.iter().find(|(p, _)| p == &child).map(|(_, r)| *r));
                dirs.push((child, bucket, cache));
            } else if meta.is_file() {
                *disk.categories.entry(bucket.to_owned()).or_default() += meta.len();
                if let Some(cache) = cache {
                    *disk.caches.entry(cache.to_string()).or_default() += meta.len();
                }
                disk.bytes += meta.len();
                disk.files += 1;
            }
        }
    }
    disk
}

pub fn android_tool(name: &str) -> Option<PathBuf> {
    let relative = if name == "adb" {
        "platform-tools/adb.exe"
    } else {
        "emulator/emulator.exe"
    };
    let candidates = [
        std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
        std::env::var_os("ANDROID_HOME").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Android/SDK")),
    ];
    for root in candidates.into_iter().flatten() {
        let path = root.join(relative);
        if path.is_file() {
            return Some(path);
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(format!("{name}.exe")))
            .find(|path| path.is_file())
    })
}

#[derive(Serialize)]
pub struct Android {
    pub avds: Vec<String>,
    pub devices: Vec<String>,
    pub notices: Vec<String>,
}

pub fn android() -> Android {
    let mut result = Android {
        avds: Vec::new(),
        devices: Vec::new(),
        notices: Vec::new(),
    };
    if let Some(emulator) = android_tool("emulator") {
        match hidden_command(emulator).arg("-list-avds").output() {
            Ok(o) if o.status.success() => {
                result.avds = String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            _ => result
                .notices
                .push("The emulator could not list Android virtual devices.".into()),
        }
    } else {
        result
            .notices
            .push("Android Emulator was not found in the SDK or on PATH.".into());
    }
    match adb_device_rows() {
        Ok(devices) => {
            result.devices = devices
                .into_iter()
                .filter(|line| line.starts_with("emulator-"))
                .collect()
        }
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            result.notices.push(
                "ADB is offline. Open Android Studio or start an emulator to see devices.".into(),
            );
        }
        Err(error) => result.notices.push(format!("ADB: {error}")),
    }
    result
}

pub fn adb_device_rows() -> io::Result<Vec<String>> {
    // Query the existing ADB server without launching a shared daemon from the inventory.
    let mut socket = adb_connection()?;
    let command = "host:devices-l";
    write!(socket, "{:04x}{command}", command.len())?;
    let mut status = [0; 4];
    let mut length = [0; 4];
    socket.read_exact(&mut status)?;
    socket.read_exact(&mut length)?;
    let size =
        usize::from_str_radix(&String::from_utf8_lossy(&length), 16).map_err(io::Error::other)?;
    let mut output = vec![0; size];
    socket.read_exact(&mut output)?;
    let text = String::from_utf8_lossy(&output);
    if &status != b"OKAY" {
        return Err(io::Error::other(text.to_string()));
    }
    Ok(text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect())
}

pub fn adb_connection() -> io::Result<TcpStream> {
    let port = std::env::var("ANDROID_ADB_SERVER_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|port: &u16| *port != 0)
        .unwrap_or(5037);
    let address = (Ipv4Addr::LOCALHOST, port).into();
    let socket = TcpStream::connect_timeout(&address, Duration::from_millis(600))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    Ok(socket)
}

#[cfg(test)]
mod tests {
    #[test]
    fn cleanup_is_limited_to_known_caches() {
        let root = std::env::temp_dir();
        for path in [
            "target",
            "node_modules",
            "..",
            ".git",
            "src",
            "target/debug/../..",
            "",
        ] {
            assert!(super::cache_path(&root, path).is_none());
        }
    }

    #[test]
    fn worktrees_with_spaces_detached_and_locked() {
        let trees = super::worktrees(b"worktree C:/Con espacio\0HEAD abc\0branch refs/heads/main\0\0worktree C:/Other\0HEAD def\0detached\0locked keep\0\0worktree C:/Nuevo\0HEAD 0000000000000000000000000000000000000000\0branch refs/heads/main\0\0");
        assert_eq!(trees.len(), 3);
        assert_eq!(trees[0].path, "C:/Con espacio");
        assert_eq!(trees[0].branch.as_deref(), Some("main"));
        assert!(trees[1].locked);
        assert!(trees[1].branch.is_none());
        assert!(trees[2].head.is_none());
    }
}
