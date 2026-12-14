use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::{fs, io::Read, os::windows::fs::MetadataExt, path::Path};

const LIMIT: u64 = 192 * 1024;
const DIRS: &[&str] = &[
    "public",
    "src/app",
    "app",
    "static",
    "assets",
    "",
    "frontend/public",
    "frontend/src/app",
    "frontend/static",
    "web/public",
    "client/public",
    "frontend",
];
const NAMES: &[&str] = &["favicon", "icon", "logo", "apple-touch-icon"];
const EXTENSIONS: &[&str] = &["svg", "png", "ico", "webp", "jpg", "jpeg"];

#[derive(Serialize)]
pub struct ProjectIcon {
    source: String,
    data_url: String,
}

pub fn detect(folder: &str) -> Option<ProjectIcon> {
    let root = Path::new(folder.trim());
    if !root.is_absolute() || folder.starts_with(r"\\") || !root.is_dir() {
        return None;
    }
    for dir in DIRS {
        let dir = Path::new(dir);
        let mut candidate = root.to_path_buf();
        if !dir.components().all(|part| {
            candidate.push(part.as_os_str());
            fs::symlink_metadata(&candidate)
                .is_ok_and(|meta| meta.is_dir() && meta.file_attributes() & 0x400 == 0)
        }) {
            continue;
        }
        for name in NAMES {
            for ext in EXTENSIONS {
                let relative = dir.join(format!("{name}.{ext}"));
                if let Some((mime, bytes)) = image(&root.join(&relative), ext) {
                    return Some(ProjectIcon {
                        source: relative.to_string_lossy().replace('\\', "/"),
                        data_url: format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
                    });
                }
            }
        }
    }
    None
}

fn image(path: &Path, extension: &str) -> Option<(&'static str, Vec<u8>)> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 || metadata.len() > LIMIT {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let mime = match extension {
        "svg" if std::str::from_utf8(&bytes).is_ok_and(|source| source.contains("<svg")) => {
            "image/svg+xml"
        }
        "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
        "ico" if bytes.starts_with(b"\0\0\x01\0") => "image/x-icon",
        "webp" if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => "image/webp",
        "jpg" | "jpeg" if bytes.starts_with(b"\xff\xd8\xff") => "image/jpeg",
        _ => return None,
    };
    Some((mime, bytes))
}
