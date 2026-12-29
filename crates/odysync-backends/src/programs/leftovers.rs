//! What a program left behind that Odysync has just removed.
//!
//! What the entry said is remembered before it goes. Afterwards only folders
//! are shown whose name is exactly that of the program, in the few places
//! programs keep their things. Everything that speaks against one hides it: a
//! name others use too, another program in it, a place that is the user's own.
//! Nothing is picked beforehand, and what is picked goes to the Recycle Bin.

#[cfg(windows)]
mod windows;

use std::path::PathBuf;

use odysync_core::said::Said;
use serde::Serialize;

use crate::files::Moved;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverKind {
    /// Where the program was.
    Program,
    /// Settings, and what else it kept.
    Data,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leftover {
    /// What to pick it by.
    pub id: u32,
    pub path: PathBuf,
    pub kind: LeftoverKind,
    pub bytes: u64,
    pub files: u64,
    /// The newest file in it.
    pub changed: Option<jiff::Timestamp>,
    pub cautions: Vec<Said>,
    /// Why it cannot be picked.
    pub stays: Option<Said>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LeftoverReport {
    pub name: String,
    /// Largest first.
    pub folders: Vec<Leftover>,
    pub problem: Option<Said>,
}

fn changed() -> Said {
    Said::new(
        "leftover.stays.changed",
        "This folder is no longer what the search found, so it stays. Search again.",
    )
}

/// The programs removed since Odysync was started, and what the last search
/// found, so that the user can pick from it by number.
#[derive(Debug, Default)]
pub struct Leftovers {
    #[cfg(windows)]
    removed: Vec<windows::Facts>,
    #[cfg(windows)]
    found: Option<(windows::Facts, Vec<windows::Seen>)>,
}

/// What an entry says, from before it goes.
#[derive(Debug)]
pub struct Remembered {
    #[cfg(windows)]
    facts: windows::Facts,
}

/// Remember an entry. To be called before its uninstaller is started.
pub fn remember(key: &str) -> Option<Remembered> {
    #[cfg(windows)]
    {
        windows::remember(key).map(|facts| Remembered { facts })
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        None
    }
}

impl Leftovers {
    /// Its uninstaller has run.
    pub fn was_removed(&mut self, program: Remembered) {
        #[cfg(windows)]
        {
            const MOST: usize = 16;
            self.removed.retain(|r| !r.is_same_entry(&program.facts));
            let excess = (self.removed.len() + 1).saturating_sub(MOST);
            self.removed.drain(..excess);
            self.removed.push(program.facts);
        }
        #[cfg(not(windows))]
        let _ = program;
    }

    /// Look for what is left of the program that had this key. Only reads, but
    /// blocks while it does.
    pub fn find(&mut self, key: &str) -> LeftoverReport {
        #[cfg(windows)]
        {
            self.search(key).unwrap_or_else(|why| LeftoverReport {
                problem: Some(why),
                ..Default::default()
            })
        }
        #[cfg(not(windows))]
        {
            let _ = key;
            LeftoverReport {
                problem: Some(not_remembered()),
                ..Default::default()
            }
        }
    }

    #[cfg(windows)]
    fn search(&mut self, key: &str) -> Result<LeftoverReport, Said> {
        self.found = None;
        let program = self
            .removed
            .iter()
            .find(|r| r.key() == key)
            .ok_or_else(not_remembered)?;
        let seen = windows::Computer::here(program)?.search(program);
        let report = LeftoverReport {
            name: program.name.clone(),
            folders: seen.iter().map(|s| s.shown.clone()).collect(),
            problem: None,
        };
        self.found = Some((program.clone(), seen));
        Ok(report)
    }

    /// Move the folders with these numbers to the Recycle Bin. Everything is
    /// looked at again first, also whether the program is still gone.
    pub fn move_to_trash(&mut self, ids: &[u32]) -> Vec<Moved> {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        ids.iter()
            .map(|&id| {
                let (bytes, result) = self.recycle(id);
                Moved {
                    id,
                    bytes,
                    stays: result.err(),
                }
            })
            .collect()
    }

    #[cfg(windows)]
    fn recycle(&mut self, id: u32) -> (u64, Result<(), Said>) {
        match &mut self.found {
            Some((program, seen)) => windows::recycle(program, seen, id),
            None => (0, Err(changed())),
        }
    }

    #[cfg(not(windows))]
    fn recycle(&mut self, _: u32) -> (u64, Result<(), Said>) {
        (0, Err(changed()))
    }
}

fn not_remembered() -> Said {
    Said::new(
        "leftover.notRemembered",
        "Odysync only looks for what is left of a program it has just removed itself.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        let report = LeftoverReport {
            name: "A".into(),
            folders: vec![Leftover {
                id: 1,
                path: "a".into(),
                kind: LeftoverKind::Data,
                bytes: 2,
                files: 3,
                changed: Some(jiff::Timestamp::UNIX_EPOCH),
                cautions: Vec::new(),
                stays: None,
            }],
            problem: None,
        };
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            serde_json::json!({
                "name": "A",
                "folders": [{
                    "id": 1, "path": "a", "kind": "data", "bytes": 2, "files": 3,
                    "changed": "1970-01-01T00:00:00Z", "cautions": [], "stays": null,
                }],
                "problem": null,
            })
        );
        assert_eq!(
            serde_json::to_value(LeftoverKind::Program).unwrap(),
            "program"
        );
    }

    #[test]
    fn only_programs_that_were_just_removed_are_searched_for() {
        let mut leftovers = Leftovers::default();
        let report = leftovers.find(r"machine\Something");
        assert_eq!(report.problem.unwrap().id, "leftover.notRemembered");
        let moved = leftovers.move_to_trash(&[4, 4]);
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].stays, Some(changed()));
    }
}
