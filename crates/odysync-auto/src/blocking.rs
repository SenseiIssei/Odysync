//! Which programs use a file or a folder, and asking them to close.
//!
//! Only ever because somebody chose the file and then the programs. Nothing is
//! forced and nothing is taken away from a program: it is asked to close, the
//! way [`open_programs`](crate::open_programs) does it, or it stays as it is.
//! Services, Windows itself, Explorer and consoles are named and left alone.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use odysync_core::{Error, Result, Said};
use serde::Serialize;

use crate::helper::call::Cancel;

#[cfg(windows)]
mod windows;

/// How much of a folder is looked at.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub entries: u32,
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            entries: 20_000,
            time: Duration::from_secs(30),
        }
    }
}

/// How many files of a program are named. The others are only counted.
pub const EXAMPLES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Program,
    Console,
    Service,
    Explorer,
    System,
}

#[derive(Debug, Clone, Serialize)]
pub struct Blocker {
    /// What it is called in this one search.
    pub number: u32,
    pub name: String,
    pub exe: Option<PathBuf>,
    pub kind: Kind,
    pub processes: u32,
    pub files: Vec<PathBuf>,
    pub file_count: u32,
    pub can_close: bool,
    /// Why it cannot be closed.
    pub why: Option<Said>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub path: PathBuf,
    pub folder: bool,
    pub checked: u32,
    /// Windows let nobody look at these.
    pub unchecked: u32,
    /// Whether everything was looked at before the limits were reached.
    pub complete: bool,
    pub programs: Vec<Blocker>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Closing {
    pub number: u32,
    pub name: String,
    pub closed: bool,
    pub why: Option<Said>,
}

/// A search and the processes it found, held so that no other can take their
/// place before somebody decides.
#[derive(Debug)]
pub struct Search {
    pub found: Found,
    #[cfg(windows)]
    held: windows::Held,
}

/// Look who uses `path`, and everything below it if it is a folder. Reads
/// nothing but names; `stop` ends it early, with what is known by then.
pub fn find(path: &Path, limits: Limits, stop: &AtomicBool) -> Result<Search> {
    #[cfg(windows)]
    return windows::find(path, limits, stop);
    #[cfg(not(windows))]
    {
        let _ = (path, limits, stop);
        Err(unsupported())
    }
}

impl Search {
    /// Ask these programs to close, one after the other. A search is good for
    /// one such round: afterwards everything may be different.
    pub async fn close(self, numbers: &[u32], cancel: &Cancel) -> Vec<Closing> {
        #[cfg(windows)]
        return windows::close(self, numbers, cancel).await;
        #[cfg(not(windows))]
        {
            let _ = (numbers, cancel);
            Vec::new()
        }
    }
}

/// Windows' own dialog, for a file or a folder. `owner` is the window it
/// belongs to. `None` if somebody closed it.
pub fn pick(folder: bool, owner: isize) -> Result<Option<PathBuf>> {
    #[cfg(windows)]
    return windows::pick(folder, owner);
    #[cfg(not(windows))]
    {
        let _ = (folder, owner);
        Err(unsupported())
    }
}

#[cfg(not(windows))]
fn unsupported() -> Error {
    Error::Said(Said::new(
        "blocked.unsupported",
        "Odysync can only find this out on Windows.",
    ))
}

pub fn outdated() -> Error {
    Error::Said(Said::new(
        "blocked.outdated",
        "This list is out of date. Search again.",
    ))
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn elsewhere_it_says_that_it_cannot() {
        let stop = AtomicBool::new(false);
        let e = find(Path::new("/"), Limits::default(), &stop).unwrap_err();
        assert_eq!(e.said().id, "blocked.unsupported");
    }
}
