//! What uninstalled programs left behind: shortcuts that lead nowhere, and
//! entries in the list of installed programs for programs that are gone.
//!
//! This is no registry cleaner. It knows these two things and nothing else,
//! and it only shows them; what goes is up to the user. Whatever is not surely
//! broken is not shown: a drive that is not connected, a share, a Store app
//! or something the Windows Installer looks after can all look like it.
//!
//! What is removed is in the [`ChangeLog`](odysync_core::changes::ChangeLog)
//! first, complete, and can be put back from there.

#[cfg(windows)]
mod windows;

use std::path::PathBuf;

#[cfg(windows)]
use odysync_core::changes::Step;
use odysync_core::said::Said;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrokenShortcut {
    /// What to pick it by.
    pub id: u32,
    pub name: String,
    /// Where the shortcut is.
    pub path: PathBuf,
    /// What it led to.
    pub target: PathBuf,
    /// It is there for all users.
    pub needs_admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftoverEntry {
    /// What to pick it by.
    pub id: u32,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    /// Where the program was.
    pub folder: PathBuf,
    /// It is there for all users.
    pub needs_admin: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Orphans {
    pub shortcuts: Vec<BrokenShortcut>,
    pub programs: Vec<LeftoverEntry>,
    /// How many of each were looked at.
    pub shortcuts_seen: usize,
    pub programs_seen: usize,
}

/// What the last search found, so that the user can pick from it by number.
#[derive(Debug, Default)]
pub struct Found {
    #[cfg(windows)]
    items: Vec<Item>,
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    id: u32,
    name: String,
    /// Removing it, with all it takes to put it back.
    step: Step,
}

/// What became of one that was picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Removed {
    pub id: u32,
    /// Why it is still there. `None` once it is gone.
    pub stays: Option<Said>,
}

fn stays() -> Said {
    Said::new(
        "orphan.stays",
        "This is no longer the way the search found it, so it stays. Search again.",
    )
}

/// Look for both. Only reads, but blocks while it does.
pub fn find() -> (Orphans, Found) {
    #[cfg(windows)]
    {
        windows::here().find()
    }
    #[cfg(not(windows))]
    Default::default()
}

impl Found {
    /// Remove the ones with these numbers. Each is looked at again first, and
    /// each is a change of its own that can be undone.
    pub fn remove(&mut self, ids: &[u32]) -> Vec<Removed> {
        #[cfg(windows)]
        {
            let log = odysync_core::changes::ChangeLog::open();
            windows::here().remove(self, &log, ids)
        }
        #[cfg(not(windows))]
        ids.iter()
            .map(|id| Removed {
                id: *id,
                stays: Some(stays()),
            })
            .collect()
    }
}

/// Where the removed things were, for putting them back.
#[cfg(windows)]
pub(crate) fn place() -> impl crate::startup_items::Place {
    windows::here()
}
