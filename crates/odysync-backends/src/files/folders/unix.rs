use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{Entry, lock};

/// Free and total space are only asked on Windows.
pub(super) fn space(_: &Path) -> Option<(u64, u64)> {
    None
}

pub(super) fn drives() -> Vec<PathBuf> {
    vec!["/".into()]
}

pub(super) fn is_local(_: &Path) -> bool {
    true
}

/// The file system the root is on. Others that are mounted in it are left out.
pub(super) struct Volume {
    device: u64,
    /// Files with several names that were counted.
    seen: Mutex<HashSet<u64>>,
}

impl Volume {
    pub(super) fn of(root: &Path) -> Option<Self> {
        Some(Self {
            device: std::fs::symlink_metadata(root).ok()?.dev(),
            seen: Mutex::default(),
        })
    }
}

pub(super) struct Reader;

impl Reader {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn each(
        &mut self,
        folder: &Path,
        volume: &Volume,
        mut found: impl FnMut(&OsStr, Entry),
    ) -> std::io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            // Says what a link is, not what it leads to.
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_symlink() || meta.dev() != volume.device {
                continue;
            }
            if meta.is_dir() {
                found(&entry.file_name(), Entry::Folder);
            } else if meta.nlink() < 2 || lock(&volume.seen).insert(meta.ino()) {
                found(&entry.file_name(), Entry::File(meta.blocks() * 512));
            }
        }
        Ok(())
    }
}
