use std::{
    fs, io,
    path::{Path, PathBuf},
};

// Only the migration needs the previous product identifier.
const LEGACY: &str = "TaskSpan";
const SETTINGS: [&str; 6] = [
    "slint-workspace.json",
    "project-icons.json",
    "projects.json",
    "window-settings.json",
    "activity.json",
    "android-profiles.json",
];

pub fn open(root: &Path) -> io::Result<PathBuf> {
    let base = root.join("Portrove");
    let data = base.join("data");
    let old = root.join(LEGACY);
    if data.try_exists()? || !old.try_exists()? {
        return Ok(data);
    }
    fs::create_dir_all(&base)?;
    // Publish a complete profile in one rename, even if MCP and the UI start together.
    let staging = base.join(format!("import-{}", std::process::id()));
    fs::create_dir(&staging)?;
    let result = (|| -> io::Result<()> {
        for name in SETTINGS {
            let source = old.join(name);
            if source.try_exists()? {
                let mut input = fs::File::open(source)?;
                let mut output = fs::File::create_new(staging.join(name))?;
                io::copy(&mut input, &mut output)?;
            }
        }
        fs::rename(&staging, &data)
    })();
    if let Err(error) = result {
        for name in SETTINGS {
            let _ = fs::remove_file(staging.join(name));
        }
        let _ = fs::remove_dir(staging);
        if !data.is_dir() {
            return Err(error);
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_settings_once_without_runtime_credentials() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("portrove-profile-{}", std::process::id()));
        fs::create_dir(&root)?;
        let old = root.join(LEGACY);
        fs::create_dir(&old)?;
        for name in SETTINGS
            .into_iter()
            .chain(["server.json", "supervisor.lock"])
        {
            fs::write(old.join(name), name)?;
        }
        let new = open(&root)?;
        for name in SETTINGS {
            assert_eq!(fs::read_to_string(new.join(name))?, name);
        }
        assert!(!new.join("server.json").exists());
        assert!(!new.join("supervisor.lock").exists());
        fs::write(new.join("projects.json"), "updated")?;
        assert_eq!(
            fs::read_to_string(open(&root)?.join("projects.json"))?,
            "updated"
        );
        assert_eq!(
            fs::read_to_string(old.join("projects.json"))?,
            "projects.json"
        );
        fs::remove_dir_all(root)
    }
}
