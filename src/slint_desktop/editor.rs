use super::{EditorData, EditorPreview, StackRow};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slint::{Image, ModelRc, SharedString, VecModel};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::Path,
};

const ICON_LIMIT: u64 = 4 * 1024 * 1024;
const ICON_PREFERENCES: &str = "project-icons.json";

pub fn project(value: &Value) -> EditorData {
    let field = |key: &str| SharedString::from(value[key].as_str().unwrap_or_default());
    EditorData {
        name: field("name"),
        alias: field("alias"),
        alias_manual: !value.is_null(),
        path: field("path"),
        command: field("command"),
        port: value["port"]
            .as_u64()
            .map_or_else(SharedString::default, |port| port.to_string().into()),
        avd: field("avd"),
        inspect_only: !value.is_null() && field("command").is_empty() && field("avd").is_empty(),
        icon_mode: "auto".into(),
        icon_data: SharedString::default(),
    }
}

pub fn preview(value: &Value) -> EditorPreview {
    let commands = value["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(value["alternatives"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .map(SharedString::from)
        .collect::<Vec<_>>();
    let rows = [
        ("frontend", "Frontend"),
        ("backend", "Backend"),
        ("databases", "Database / storage"),
        ("runtime", "Runtimes"),
        ("tooling", "Tooling"),
    ]
    .map(|(key, title)| {
        let mut technologies: Vec<(&str, Option<&str>)> = Vec::new();
        for entry in value["stack"][key].as_array().into_iter().flatten() {
            let Some(name) = entry["name"].as_str() else {
                continue;
            };
            let version = entry["version"]
                .as_str()
                .filter(|version| !version.is_empty());
            if let Some((_, known_version)) =
                technologies.iter_mut().find(|(known, _)| *known == name)
            {
                *known_version = known_version.or(version);
            } else {
                technologies.push((name, version));
            }
        }
        let mut shown: Vec<_> = technologies
            .iter()
            .take(3)
            .map(|(name, version)| match version {
                Some(version) => format!("{name} {version}"),
                None => (*name).to_owned(),
            })
            .collect();
        if technologies.len() > shown.len() {
            shown.push(format!("+{}", technologies.len() - shown.len()));
        }
        let summary = shown.join("  ");
        StackRow {
            title: title.into(),
            summary: if summary.is_empty() {
                "Not detected".into()
            } else {
                summary.into()
            },
        }
    });
    EditorPreview {
        name: value["name"].as_str().unwrap_or_default().into(),
        commands: ModelRc::new(VecModel::from(commands)),
        sections: ModelRc::new(VecModel::from(rows.to_vec())),
    }
}

pub use crate::project_setup::alias;

pub fn payload(data: &EditorData) -> Result<Value, String> {
    let name = data.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err("Enter a project name up to 120 bytes long.".into());
    }
    let candidate = data.alias.trim().to_ascii_lowercase();
    let alias = if candidate.is_empty() {
        alias(name)
    } else {
        candidate
    };
    if !crate::state::valid_alias(&alias) {
        return Err("Choose an alias of up to 60 letters, numbers or hyphens.".into());
    }
    let path = data.path.trim();
    if !Path::new(path).is_absolute() {
        return Err("Choose a local folder or enter its full path.".into());
    }
    let (command, avd, port) = if data.inspect_only {
        ("", None, None)
    } else {
        let command = data.command.trim();
        let avd = data.avd.trim();
        if command.is_empty() && avd.is_empty() {
            return Err("Enter a startup command or choose an emulator.".into());
        }
        let port = match data.port.trim() {
            "" => None,
            input => Some(
                input
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port != 0)
                    .ok_or("The port must be between 1 and 65535.")?,
            ),
        };
        (command, (!avd.is_empty()).then_some(avd), port)
    };
    if data.icon_mode == "custom" && data.icon_data.is_empty() {
        return Err("Choose an image or select another icon source.".into());
    }
    Ok(json!({"name":name,"alias":alias,"path":path,"command":command,"port":port,"avd":avd}))
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "mode", content = "image", rename_all = "snake_case")]
enum IconChoice {
    Initials,
    Custom(String),
}

#[derive(Default)]
pub struct IconPreferences(BTreeMap<String, IconChoice>);

impl IconPreferences {
    pub fn load(directory: &Path) -> Self {
        Self(
            fs::read(directory.join(ICON_PREFERENCES))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default(),
        )
    }

    pub fn apply(&self, data: &mut EditorData) {
        match self.0.get(data.alias.as_str()) {
            Some(IconChoice::Initials) => data.icon_mode = "initials".into(),
            Some(IconChoice::Custom(url)) => {
                data.icon_mode = "custom".into();
                data.icon_data = url.as_str().into();
            }
            None => {}
        }
    }

    pub fn save(
        &mut self,
        directory: &Path,
        previous_alias: &str,
        alias: &str,
        data: &EditorData,
    ) -> io::Result<()> {
        let mut entries = self.0.clone();
        entries.remove(previous_alias);
        match data.icon_mode.as_str() {
            "initials" => entries.insert(alias.into(), IconChoice::Initials),
            "custom" => {
                entries.insert(alias.into(), IconChoice::Custom(data.icon_data.to_string()))
            }
            _ => entries.remove(alias),
        };
        self.write(directory, entries)
    }

    pub fn remove(&mut self, directory: &Path, alias: &str) -> io::Result<()> {
        let mut entries = self.0.clone();
        if entries.remove(alias).is_none() {
            return Ok(());
        }
        self.write(directory, entries)
    }

    pub fn image(&self, alias: &str, automatic_data_url: Option<&str>) -> Image {
        match self.0.get(alias) {
            Some(IconChoice::Initials) => Image::default(),
            Some(IconChoice::Custom(url)) => decode_image(url),
            None => automatic_data_url.map(decode_image).unwrap_or_default(),
        }
    }

    fn write(&mut self, directory: &Path, entries: BTreeMap<String, IconChoice>) -> io::Result<()> {
        let temporary = directory.join("project-icons.new.json");
        fs::write(&temporary, serde_json::to_vec(&entries)?)?;
        fs::rename(temporary, directory.join(ICON_PREFERENCES))?;
        self.0 = entries;
        Ok(())
    }
}

pub fn custom_icon(path: &str) -> Result<String, String> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err("Choose an image file from this PC.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(ICON_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Could not read the icon. {error}"))?;
    if bytes.len() as u64 > ICON_LIMIT {
        return Err("Choose an image no larger than 4 MB.".into());
    }
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return Err("Choose a PNG, JPEG, SVG, ICO, WebP or GIF image.".into()),
    };
    let url = format!("data:{mime};base64,{}", STANDARD.encode(bytes));
    if decode_image(&url).size().width == 0 {
        return Err("This file could not be opened as an image.".into());
    }
    Ok(url)
}

pub fn decode_image(url: &str) -> Image {
    let Some((mime, data)) = url
        .strip_prefix("data:")
        .and_then(|url| url.split_once(";base64,"))
    else {
        return Image::default();
    };
    if data.len() as u64 > ICON_LIMIT.div_ceil(3) * 4 {
        return Image::default();
    }
    let format = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/svg+xml" => "svg",
        "image/x-icon" => "ico",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => return Image::default(),
    };
    STANDARD
        .decode(data)
        .ok()
        .and_then(|bytes| Image::load_from_data(&bytes, Some(format)).ok())
        .unwrap_or_default()
}
