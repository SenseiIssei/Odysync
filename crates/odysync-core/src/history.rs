//! Persistent update history.
//!
//! Records every apply attempt (success or failure) to a JSON file so the GUI
//! can show "recently updated" and the user can audit what happened and when.
//!
//! The history file lives in the Odysync config directory as `history.json`.

use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::model::{ApplyOutcome, BackendKind, PackageId};
use crate::version::Version;

/// Where an update came from and what was checked before it was installed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    /// The address it was downloaded from.
    pub url: String,
    /// Of the file that was installed.
    pub sha256: String,
    /// The certificate the file is signed with.
    pub signer: String,
}

/// A single history entry recording the result of one update attempt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// When the apply was attempted.
    pub timestamp: Timestamp,
    /// Which package was being updated.
    pub package_id: String,
    /// Human-readable package name.
    pub package_name: String,
    /// Which backend handled the update.
    pub backend: BackendKind,
    /// Version before the update.
    pub from_version: String,
    /// Target version.
    pub to_version: String,
    /// Outcome of the attempt.
    pub outcome: HistoryOutcome,
    /// `None` for sources that do not tell Odysync, and before 3.5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<Receipt>,
    /// What the system said was installed afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_version: Option<String>,
    /// When the update was taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_back: Option<Timestamp>,
}

/// Simplified outcome for history storage.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum HistoryOutcome {
    Updated,
    Failed,
    Skipped,
    DidNotConverge,
}

impl From<&ApplyOutcome> for HistoryOutcome {
    fn from(o: &ApplyOutcome) -> Self {
        match o {
            ApplyOutcome::Updated { .. } => HistoryOutcome::Updated,
            ApplyOutcome::Failed { .. } => HistoryOutcome::Failed,
            ApplyOutcome::Skipped { .. } => HistoryOutcome::Skipped,
            ApplyOutcome::DidNotConverge { .. } => HistoryOutcome::DidNotConverge,
            ApplyOutcome::VerificationFailed { .. } => HistoryOutcome::Failed,
        }
    }
}

/// Manages the persistent update history file.
pub struct UpdateHistory {
    entries: Vec<HistoryEntry>,
    path: PathBuf,
    max_entries: usize,
}

impl UpdateHistory {
    /// Load history from the default config directory.
    pub fn load() -> Self {
        Self::load_from(history_path())
    }

    /// Load from a specific path.
    ///
    /// A file that exists but cannot be read as a history is moved aside, not
    /// treated as empty: the next save would replace it.
    pub fn load_from(path: PathBuf) -> Self {
        let entries = match std::fs::read_to_string(&path) {
            Ok(contents) => match serde_json::from_str(&contents) {
                Ok(entries) => entries,
                Err(e) => {
                    let aside = path.with_extension("json.corrupt");
                    let kept = crate::files::rename(&path, &aside, true).is_ok();
                    tracing::warn!(error = %e, kept, "update history could not be read");
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        Self {
            entries,
            path,
            max_entries: 500,
        }
    }

    /// Record a completed update attempt.
    pub fn record(
        &mut self,
        package_id: &PackageId,
        package_name: &str,
        from: &str,
        to: &str,
        outcome: &ApplyOutcome,
        receipt: Option<Receipt>,
    ) {
        let confirmed_version = match outcome {
            ApplyOutcome::Updated { to, .. } => Some(to.clone()),
            // Where the version could not be read, a sentence says so.
            ApplyOutcome::DidNotConverge { actual, .. } => {
                Some(actual.clone()).filter(|v| Version::parse(v).is_known())
            }
            _ => None,
        };
        let entry = HistoryEntry {
            timestamp: Timestamp::now(),
            package_id: package_id.to_string(),
            package_name: package_name.to_string(),
            backend: package_id.backend,
            from_version: from.to_string(),
            to_version: to.to_string(),
            outcome: HistoryOutcome::from(outcome),
            receipt,
            confirmed_version,
            taken_back: None,
        };
        self.entries.push(entry);

        // Trim to max size, keeping the most recent entries.
        if self.entries.len() > self.max_entries {
            let excess = self.entries.len() - self.max_entries;
            self.entries.drain(0..excess);
        }
    }

    /// Note at the newest update of `package_id` to `version` that it was taken
    /// back.
    pub fn mark_taken_back(&mut self, package_id: &str, version: &str) {
        let update = self.entries.iter_mut().rev().find(|e| {
            e.package_id == package_id && e.confirmed_version.as_deref() == Some(version)
        });
        if let Some(update) = update {
            update.taken_back = Some(Timestamp::now());
        }
    }

    /// Persist the history to disk.
    pub fn save(&self) -> crate::Result<()> {
        let json = serde_json::to_string_pretty(&self.entries)?;
        crate::files::replace(&self.path, json.as_bytes())
    }

    /// Return all history entries, most recent last.
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Return entries for a specific backend.
    pub fn for_backend(&self, kind: BackendKind) -> Vec<&HistoryEntry> {
        self.entries.iter().filter(|e| e.backend == kind).collect()
    }

    /// Return the most recent `n` entries.
    pub fn recent(&self, n: usize) -> Vec<&HistoryEntry> {
        let len = self.entries.len();
        let start = len.saturating_sub(n);
        self.entries[start..].iter().collect()
    }

    /// Clear all history.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Where the history is kept. Written by every run that installs something.
pub fn history_path() -> PathBuf {
    // Must match Config::default_path's qualifier, or history lands in a
    // different directory tree from the config it is documented to sit beside.
    let dir = directories::ProjectDirs::from("dev", "SenseiIssei", "Odysync")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    dir.join("history.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_history_is_kept_beside_the_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        std::fs::write(&path, "{ not a history").unwrap();
        let history = UpdateHistory::load_from(path.clone());
        assert!(history.entries().is_empty());
        history.save().unwrap();
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.corrupt")).unwrap(),
            "{ not a history"
        );
    }

    /// Histories written before 3.2 carry the timestamps of another library,
    /// with nanoseconds and either spelling of UTC. They must keep loading:
    /// an unreadable entry would empty the whole page.
    #[test]
    fn older_history_timestamps_still_load() {
        for ts in [
            "2026-10-16T13:24:07.123456789Z",
            "2026-10-16T13:24:07Z",
            "2026-10-16T13:24:07.123456789+00:00",
        ] {
            let parsed: Timestamp = serde_json::from_str(&format!("{ts:?}")).expect(ts);
            assert_eq!(parsed.as_second(), 1_792_157_047, "{ts}");
        }
    }
    use tempfile::tempdir;

    #[test]
    fn history_round_trips_through_disk() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");

        let mut history = UpdateHistory::load_from(path.clone());
        history.record(
            &PackageId::new(BackendKind::Winget, "test.package"),
            "Test Package",
            "1.0.0",
            "2.0.0",
            &ApplyOutcome::Updated {
                from: "1.0.0".into(),
                to: "2.0.0".into(),
            },
            None,
        );
        history.save().unwrap();

        let loaded = UpdateHistory::load_from(path);
        assert_eq!(loaded.entries().len(), 1);
        assert_eq!(loaded.entries()[0].package_name, "Test Package");
        assert_eq!(loaded.entries()[0].outcome, HistoryOutcome::Updated);
    }

    #[test]
    fn history_trims_to_max_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");

        let mut history = UpdateHistory::load_from(path);
        history.max_entries = 3;
        for i in 0..10 {
            history.record(
                &PackageId::new(BackendKind::Winget, format!("pkg.{i}")),
                &format!("Package {i}"),
                "1.0.0",
                "2.0.0",
                &ApplyOutcome::Updated {
                    from: "1.0.0".into(),
                    to: "2.0.0".into(),
                },
                None,
            );
        }
        assert_eq!(history.entries().len(), 3);
        // Should keep the last 3 entries.
        assert_eq!(history.entries()[0].package_name, "Package 7");
        assert_eq!(history.entries()[2].package_name, "Package 9");
    }

    #[test]
    fn history_filters_by_backend() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");

        let mut history = UpdateHistory::load_from(path);
        history.record(
            &PackageId::new(BackendKind::Winget, "pkg.winget"),
            "Winget Package",
            "1.0.0",
            "2.0.0",
            &ApplyOutcome::Updated {
                from: "1.0.0".into(),
                to: "2.0.0".into(),
            },
            None,
        );
        history.record(
            &PackageId::new(BackendKind::Apt, "pkg.apt"),
            "Apt Package",
            "1.0.0",
            "2.0.0",
            &ApplyOutcome::Failed {
                detail: "test".into(),
            },
            None,
        );

        let winget_entries = history.for_backend(BackendKind::Winget);
        assert_eq!(winget_entries.len(), 1);
        assert_eq!(winget_entries[0].package_name, "Winget Package");

        let apt_entries = history.for_backend(BackendKind::Apt);
        assert_eq!(apt_entries.len(), 1);
        assert_eq!(apt_entries[0].outcome, HistoryOutcome::Failed);
    }

    #[test]
    fn history_returns_recent_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");

        let mut history = UpdateHistory::load_from(path);
        for i in 0..5 {
            history.record(
                &PackageId::new(BackendKind::Winget, format!("pkg.{i}")),
                &format!("Package {i}"),
                "1.0.0",
                "2.0.0",
                &ApplyOutcome::Updated {
                    from: "1.0.0".into(),
                    to: "2.0.0".into(),
                },
                None,
            );
        }

        let recent = history.recent(2);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].package_name, "Package 3");
        assert_eq!(recent[1].package_name, "Package 4");
    }

    #[test]
    fn a_receipt_is_kept_and_older_histories_still_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");
        std::fs::write(
            &path,
            r#"[{"timestamp":"2026-10-16T13:24:07Z","package_id":"direct:user:a",
                "package_name":"A","backend":"direct","from_version":"1",
                "to_version":"2","outcome":"updated"}]"#,
        )
        .unwrap();
        let mut history = UpdateHistory::load_from(path.clone());
        assert_eq!(history.entries()[0].receipt, None);

        let receipt = Receipt {
            url: "https://example.org/a.exe".into(),
            sha256: "ab".into(),
            signer: "CN=A".into(),
        };
        let id = PackageId::new(BackendKind::Direct, "user:a");
        let updated = ApplyOutcome::Updated {
            from: "2".into(),
            to: "3.0".into(),
        };
        history.record(&id, "A", "2", "3", &updated, Some(receipt.clone()));
        let unread = ApplyOutcome::DidNotConverge {
            expected: "4".into(),
            actual: "unreadable".into(),
        };
        history.record(&id, "A", "3", "4", &unread, None);
        history.mark_taken_back(&id.to_string(), "3.0");
        history.save().unwrap();

        let loaded = UpdateHistory::load_from(path);
        let [old, new, failed] = loaded.entries() else {
            panic!("{:?}", loaded.entries());
        };
        assert_eq!(old.taken_back, None);
        assert_eq!(new.receipt.as_ref(), Some(&receipt));
        assert_eq!(new.confirmed_version.as_deref(), Some("3.0"));
        assert!(new.taken_back.is_some());
        assert_eq!(failed.confirmed_version, None);
    }
}
