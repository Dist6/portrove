use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 250;

#[derive(Deserialize, Serialize)]
struct Entry {
    id: String,
    alias: String,
    project: String,
    source: String,
    port: Option<u16>,
    started: u64,
    ended: Option<u64>,
    outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exit_code: Option<u32>,
}

pub struct Activity {
    file: PathBuf,
    entries: Vec<Entry>,
    read_error: Option<String>,
    write_error: Option<String>,
}

impl Activity {
    pub fn load(data: &Path) -> Self {
        let mut report = Self::read(data);
        let mut interrupted = false;
        for entry in &mut report.entries {
            if entry.outcome == "Running" && entry.ended.is_none() {
                entry.outcome = "Interrupted".into();
                interrupted = true;
            }
        }
        if interrupted {
            report.persist();
        }
        report
    }

    pub fn read(data: &Path) -> Self {
        let file = data.join("activity.json");
        let loaded = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.to_string()),
        };
        let (mut entries, read_error) = match loaded {
            Ok(entries) => (entries, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        entries.truncate(LIMIT);
        Self {
            file,
            entries,
            read_error,
            write_error: None,
        }
    }

    pub fn started(
        &mut self,
        id: &str,
        alias: &str,
        project: String,
        source: &str,
        port: Option<u16>,
    ) {
        self.entries.insert(
            0,
            Entry {
                id: id.into(),
                alias: alias.into(),
                project,
                source: source.chars().take(180).collect(),
                port,
                started: timestamp(),
                ended: None,
                outcome: "Running".into(),
                exit_code: None,
            },
        );
        self.entries.truncate(LIMIT);
        self.persist();
    }

    pub fn finish(&mut self, runs: impl IntoIterator<Item = (String, &'static str, Option<u32>)>) {
        let mut changed = false;
        for (id, outcome, exit_code) in runs {
            if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                entry.ended = Some(timestamp());
                entry.outcome = outcome.into();
                entry.exit_code = exit_code;
                changed = true;
            }
        }
        if changed {
            self.persist();
        }
    }

    pub fn latest(&self) -> Value {
        let mut seen = std::collections::HashSet::new();
        let entries: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| seen.insert(&entry.alias))
            .collect();
        json!(entries)
    }

    // A later run supersedes a failure, even if the retry has already finished.
    pub fn failures_since(&self, since: u64) -> Vec<&str> {
        let mut seen = std::collections::HashSet::new();
        self.entries
            .iter()
            .filter(|e| {
                seen.insert(&e.alias)
                    && e.outcome == "Failed"
                    && e.ended.is_some_and(|end| end > since)
            })
            .map(|e| e.project.as_str())
            .collect()
    }

    pub fn report(&self, available: bool) -> Value {
        json!({ "available": available, "runs": self.entries,
            "storage_error": self.read_error.as_ref().or(self.write_error.as_ref()) })
    }

    fn persist(&mut self) {
        if self.read_error.is_some() {
            return;
        }
        let temporary = self.file.with_extension("tmp");
        self.write_error = (|| -> io::Result<()> {
            fs::write(&temporary, serde_json::to_vec(&self.entries)?)?;
            fs::rename(temporary, &self.file)
        })()
        .err()
        .map(|error| error.to_string());
    }
}

#[cfg(test)]
#[test]
fn alerts_ignore_old_failures_retries_and_normal_stops() {
    let rows = [
        ("web", "Running", None),
        ("api", "Failed", Some(33)),
        ("db", "Stopped", Some(32)),
        ("web", "Failed", Some(31)),
        ("old", "Failed", Some(30)),
    ];
    let activity = Activity {
        file: PathBuf::new(),
        entries: rows
            .into_iter()
            .map(|(alias, outcome, ended)| Entry {
                alias: alias.into(),
                project: alias.into(),
                outcome: outcome.into(),
                ended,
                id: String::new(),
                source: String::new(),
                port: None,
                started: 0,
                exit_code: None,
            })
            .collect(),
        read_error: None,
        write_error: None,
    };
    assert_eq!(activity.failures_since(30), ["api"]);
    assert!(activity.failures_since(33).is_empty());
}

pub(crate) fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
