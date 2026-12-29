//! The two files of unattended care, next to the configuration.
//!
//! `automation.json` holds what the user chose and is written by the app.
//! `auto-report.json` holds what the runs did and is written by the runs. Two
//! files, so that neither side can overwrite the other's half.
//!
//! A report carries ids and values, never sentences: it is read later, perhaps
//! in another language.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use odysync_backends::full_drives::FullDrive;
use odysync_core::Said;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::moment::End;

/// More than anyone reads, and still a small file.
const KEPT_REPORTS: usize = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frequency {
    #[default]
    Daily,
    Weekly,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub frequency: Frequency,
    /// "12:00". Kept while care is off; the task itself has the last word.
    pub time: Option<String>,
    pub paused_until: Option<Timestamp>,
    /// When it was switched on.
    pub since: Option<Timestamp>,
}

/// A reason: which sentence, and the values that go into it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    pub id: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, serde_json::Value>,
}

impl From<Said> for Reason {
    fn from(said: Said) -> Self {
        Self {
            id: said.id,
            args: said.args,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Updated {
    pub name: String,
    pub from: String,
    pub to: String,
}

/// An update that was not installed, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub name: String,
    pub reason: Reason,
}

/// What one run did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoReport {
    pub started: Timestamp,
    pub finished: Timestamp,
    pub end: End,
    /// Nothing was installed or deleted; `updated` and `reclaimed_bytes` say
    /// what would have been.
    #[serde(default)]
    pub dry_run: bool,
    pub updated: Vec<Updated>,
    /// Nothing went wrong, it is just not their turn.
    pub waiting: Vec<Left>,
    pub failed: Vec<Left>,
    /// Sources that could not be asked.
    #[serde(default)]
    pub unreachable: Vec<Left>,
    pub reclaimed_bytes: u64,
    pub reboot_required: bool,
    /// Drives that were almost full when it ended.
    #[serde(default)]
    pub full_drives: Vec<FullDrive>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub last_complete: Option<Timestamp>,
    /// Newest first.
    pub runs: Vec<AutoReport>,
}

impl Log {
    pub fn add(&mut self, report: AutoReport) {
        // A dry run is no reason to skip the real one.
        if report.end == End::Complete && !report.dry_run {
            self.last_complete = Some(report.finished);
        }
        self.runs.insert(0, report);
        self.runs.truncate(KEPT_REPORTS);
    }
}

/// The directory both files live in.
#[derive(Debug, Clone)]
pub struct Store(PathBuf);

impl Store {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self(dir.into())
    }

    pub fn dir(&self) -> &Path {
        &self.0
    }

    fn settings_file(&self) -> PathBuf {
        self.0.join("automation.json")
    }

    fn log_file(&self) -> PathBuf {
        self.0.join("auto-report.json")
    }

    /// An error when there are settings that cannot be read: a pause must not
    /// end because a file is damaged.
    pub fn settings(&self) -> io::Result<Settings> {
        read(&self.settings_file())
    }

    pub fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        write(&self.settings_file(), settings)
    }

    /// A log that cannot be read is started afresh: it only holds the past.
    pub fn log(&self) -> Log {
        read(&self.log_file()).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the last reports could not be read");
            Log::default()
        })
    }

    pub fn save_log(&self, log: &Log) -> io::Result<()> {
        write(&self.log_file(), log)
    }
}

fn read<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}

/// Written next to it and renamed, so a reader never sees half a file.
fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    odysync_core::files::replace(path, &bytes).map_err(|e| match e {
        odysync_core::Error::Io(e) => e,
        other => io::Error::other(other),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(end: End, dry_run: bool, minute: i64) -> AutoReport {
        let at = Timestamp::from_second(1_800_000_000 + minute * 60).unwrap();
        AutoReport {
            started: at,
            finished: at,
            end,
            dry_run,
            updated: Vec::new(),
            waiting: Vec::new(),
            failed: Vec::new(),
            unreachable: Vec::new(),
            reclaimed_bytes: 0,
            reboot_required: false,
            full_drives: Vec::new(),
        }
    }

    #[test]
    fn the_log_stays_small_and_newest_first() {
        let mut log = Log::default();
        for minute in 0..25 {
            log.add(report(End::Complete, false, minute));
        }
        assert_eq!(log.runs.len(), KEPT_REPORTS);
        assert_eq!(log.runs[0], report(End::Complete, false, 24));
        assert_eq!(log.last_complete, Some(log.runs[0].finished));
    }

    #[test]
    fn only_a_complete_real_run_counts_as_done() {
        let mut log = Log::default();
        for end in [End::Battery, End::UserReturned, End::Offline, End::Busy] {
            log.add(report(end, false, 1));
        }
        log.add(report(End::Complete, true, 2));
        assert_eq!(log.last_complete, None);
        assert_eq!(log.runs.len(), 5);
    }

    #[test]
    fn both_files_survive_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("new"));
        assert_eq!(store.settings().unwrap(), Settings::default());
        assert_eq!(store.log(), Log::default());

        let settings = Settings {
            time: Some("08:30".into()),
            frequency: Frequency::Weekly,
            paused_until: Timestamp::from_second(1_800_000_000).ok(),
            since: None,
        };
        store.save_settings(&settings).unwrap();
        let mut log = Log::default();
        log.add(report(End::Complete, false, 0));
        store.save_log(&log).unwrap();
        assert_eq!(store.settings().unwrap(), settings);
        assert_eq!(store.log(), log);
    }

    /// Reports from before 3.7 say nothing about drives.
    #[test]
    fn an_older_report_can_still_be_read() {
        let new = report(End::Complete, false, 0);
        let mut old = serde_json::to_value(&new).unwrap();
        old.as_object_mut().unwrap().remove("full_drives").unwrap();
        assert_eq!(serde_json::from_value::<AutoReport>(old).unwrap(), new);
    }

    #[test]
    fn damaged_settings_are_an_error_and_a_damaged_log_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        std::fs::write(store.settings_file(), "{ paused").unwrap();
        std::fs::write(store.log_file(), "{ runs").unwrap();
        assert!(store.settings().is_err());
        assert_eq!(store.log(), Log::default());
    }

    #[test]
    fn a_reason_is_stored_without_its_sentence() {
        let said = Said::new(
            "signature.revoked",
            "The certificate of {name} was revoked.",
        )
        .with("name", "Example");
        assert_eq!(
            serde_json::to_value(Reason::from(said)).unwrap(),
            serde_json::json!({ "id": "signature.revoked", "args": { "name": "Example" } })
        );
    }
}
