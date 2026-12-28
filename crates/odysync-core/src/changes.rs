//! What Odysync changed on this machine and can put back.
//!
//! The state from before is on disk before anything is changed, so a crash in
//! between leaves an entry too many, never a change without a way back. An
//! entry is only undone while the machine still looks the way Odysync left it;
//! what somebody else has changed since is theirs.
//!
//! Installed updates are not in here, they have the
//! [`history`](crate::history): an update cannot be put back.
//!
//! The file belongs to the user, and an elevated Odysync reads it too. So a
//! [`Step`] names what it changes in terms of a few known places and never by
//! a free path or registry key.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::files;
use crate::said::Said;

/// Older entries go when there are more.
const MAX_ENTRIES: usize = 200;

/// Which of the lists Windows keeps for switched-off startup entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartupList {
    Run,
    /// 32-bit programs on a 64-bit Windows.
    Run32,
    Folder,
}

/// The folders shortcuts are removed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShortcutPlace {
    Desktop,
    /// The desktop of all users.
    PublicDesktop,
    StartMenu,
    /// The Start menu of all users.
    CommonStartMenu,
}

/// The lists of installed programs Windows keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UninstallList {
    User,
    Machine,
    /// 32-bit programs on a 64-bit Windows.
    Machine32,
}

/// The privacy settings that can be switched, by the policy Windows has for
/// each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyPolicy {
    AdvertisingId,
    /// Of this user alone; the others are for all users.
    TailoredExperiences,
    DiagnosticData,
}

impl PrivacyPolicy {
    pub const ALL: [Self; 3] = [
        Self::AdvertisingId,
        Self::TailoredExperiences,
        Self::DiagnosticData,
    ];
}

/// A value in the registry, exactly as it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryValue {
    pub name: String,
    /// The number Windows has for its type.
    pub kind: u32,
    /// The bytes, in hex.
    pub data: String,
}

/// One thing that was changed, with the state before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Step {
    /// Windows' own mark for a startup entry; `None` when there was none.
    StartupFlag {
        /// For all users instead of this one.
        machine: bool,
        list: StartupList,
        name: String,
        before: Option<Vec<u8>>,
        after: Option<Vec<u8>>,
    },
    /// A file in a Startup folder got another name.
    StartupRename {
        machine: bool,
        from: String,
        to: String,
    },
    /// A file in the user's XDG autostart folder; `None` when there was none.
    AutostartFile {
        file: String,
        before: Option<String>,
        after: String,
    },
    /// A macOS LaunchAgent was switched.
    LaunchAgent { label: String, enabled: bool },
    /// A shortcut was removed.
    Shortcut {
        place: ShortcutPlace,
        /// Below that folder.
        path: String,
        /// The whole file, in hex.
        content: String,
    },
    /// An entry was removed from the list of installed programs.
    UninstallEntry {
        list: UninstallList,
        /// The key directly below the list.
        name: String,
        values: Vec<RegistryValue>,
    },
    /// A privacy setting was switched on.
    Privacy {
        policy: PrivacyPolicy,
        /// The number that was there; `None` when there was none.
        before: Option<u32>,
    },
}

/// One change as the user made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub at: Timestamp,
    pub said: Said,
    /// In the order they were made.
    pub steps: Vec<Step>,
    #[serde(default)]
    pub undone: bool,
}

/// The file the changes are kept in.
#[derive(Debug, Clone)]
pub struct ChangeLog {
    path: PathBuf,
}

impl ChangeLog {
    /// The log beside the update history.
    pub fn open() -> Self {
        Self::at(crate::history::history_path().with_file_name("changes.json"))
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// Every change, oldest first.
    pub fn entries(&self) -> Result<Vec<Change>> {
        read(&self.path)
    }

    pub fn find(&self, id: &str) -> Result<Change> {
        self.entries()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| {
                Error::Said(Said::new(
                    "change.gone",
                    "This change is no longer in the list.",
                ))
            })
    }

    /// Write down what is about to be changed. Call it first: when this fails,
    /// nothing may be changed.
    pub fn record(&self, said: Said, steps: Vec<Step>) -> Result<String> {
        self.edit(|entries| {
            let at = Timestamp::now();
            // Two changes in the same microsecond still get two ids.
            let mut number = at.as_microsecond();
            while entries.iter().any(|c| c.id == number.to_string()) {
                number += 1;
            }
            let id = number.to_string();
            entries.push(Change {
                id: id.clone(),
                at,
                said,
                steps,
                undone: false,
            });
            let excess = entries.len().saturating_sub(MAX_ENTRIES);
            entries.drain(..excess);
            id
        })
    }

    /// The change was not made after all.
    pub fn forget(&self, id: &str) -> Result<()> {
        self.edit(|entries| entries.retain(|c| c.id != id))
    }

    pub fn mark_undone(&self, id: &str) -> Result<()> {
        self.edit(|entries| {
            for change in entries.iter_mut().filter(|c| c.id == id) {
                change.undone = true;
            }
        })
    }

    /// Read, change and write under a lock: the app and a terminal are two
    /// processes, and the slower one would drop the other's entry.
    fn edit<T>(&self, change: impl FnOnce(&mut Vec<Change>) -> T) -> Result<T> {
        let mut as_lock = File::options();
        as_lock.create(true).truncate(false).write(true);
        let lock = files::open(&self.path.with_extension("lock"), &mut as_lock)?;
        lock.lock()?;

        let mut entries = read(&self.path)?;
        let result = change(&mut entries);
        let new = files::NewFile::create(&self.path)?;
        let mut file = BufWriter::new(new.file());
        serde_json::to_writer_pretty(&mut file, &entries)?;
        // On the disk, not only on its way there.
        file.into_inner()
            .map_err(std::io::IntoInnerError::into_error)?
            .sync_all()?;
        new.finish()?;
        Ok(result)
    }
}

/// An unreadable log is an error, never an empty one: the next entry would
/// replace every way back that is in it.
fn read(path: &Path) -> Result<Vec<Change>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
            let said = Said::new(
                "change.unreadable",
                "The list of changes is damaged, so nothing is changed: {detail}",
            );
            Error::Said(said.with("detail", e.to_string()))
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> (tempfile::TempDir, ChangeLog) {
        let dir = tempfile::tempdir().unwrap();
        let log = ChangeLog::at(dir.path().join("sub").join("changes.json"));
        (dir, log)
    }

    fn step(name: &str) -> Vec<Step> {
        vec![Step::StartupFlag {
            machine: false,
            list: StartupList::Run,
            name: name.into(),
            before: None,
            after: Some(vec![3, 0]),
        }]
    }

    #[test]
    fn a_change_is_on_disk_with_the_state_before_it() {
        let (_dir, log) = log();
        assert!(log.entries().unwrap().is_empty());
        let id = log.record(Said::new("x", "X"), step("Discord")).unwrap();
        let again = ChangeLog::at(log.path.clone()).find(&id).unwrap();
        assert_eq!(again.steps, step("Discord"));
        assert!(!again.undone);

        log.mark_undone(&id).unwrap();
        assert!(log.find(&id).unwrap().undone);
        log.forget(&id).unwrap();
        assert!(log.find(&id).is_err());
    }

    #[test]
    fn changes_made_at_once_all_stay() {
        let (_dir, log) = log();
        std::thread::scope(|scope| {
            for n in 0..8 {
                let log = &log;
                scope.spawn(move || {
                    log.record(Said::default(), step(&n.to_string())).unwrap();
                });
            }
        });
        let entries = log.entries().unwrap();
        let ids: std::collections::HashSet<_> = entries.iter().map(|c| &c.id).collect();
        assert_eq!((entries.len(), ids.len()), (8, 8));
    }

    #[test]
    fn the_log_does_not_grow_without_end() {
        let (_dir, log) = log();
        let old: Vec<Change> = (0..MAX_ENTRIES)
            .map(|n| Change {
                id: format!("old-{n}"),
                at: Timestamp::UNIX_EPOCH,
                said: Said::default(),
                steps: step("x"),
                undone: false,
            })
            .collect();
        std::fs::create_dir_all(log.path.parent().unwrap()).unwrap();
        std::fs::write(&log.path, serde_json::to_vec(&old).unwrap()).unwrap();
        let id = log.record(Said::default(), step("new")).unwrap();
        let entries = log.entries().unwrap();
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].id, "old-1");
        assert_eq!(entries.last().unwrap().id, id);
    }

    #[test]
    fn an_unreadable_log_is_never_replaced() {
        let (_dir, log) = log();
        std::fs::create_dir_all(log.path.parent().unwrap()).unwrap();
        std::fs::write(&log.path, "{ broken").unwrap();
        assert!(log.record(Said::default(), step("x")).is_err());
        assert_eq!(std::fs::read_to_string(&log.path).unwrap(), "{ broken");
    }
}
