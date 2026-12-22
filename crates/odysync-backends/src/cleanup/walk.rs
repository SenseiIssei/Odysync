//! Measuring folder trees, several folders at a time.
//!
//! Nearly all of a scan is waiting for the file system, one folder after the
//! other, and developer caches have tens of thousands of them.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use super::{Measured, is_recent};

/// More at once than this only makes a disk seek.
const MAX_THREADS: usize = 8;

/// What is in one tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Tree {
    pub(super) found: Measured,
    /// Something in it is newer than the limit.
    pub(super) recent: bool,
    /// Something in it has one of the names that were looked for.
    pub(super) named: bool,
}

impl Tree {
    fn add(&mut self, other: Tree) {
        self.found.add(other.found);
        self.recent |= other.recent;
        self.named |= other.named;
    }
}

struct State {
    /// Folders still to be read, and which tree they belong to.
    waiting: Vec<(usize, PathBuf)>,
    /// Folders somebody is reading right now, which may add more.
    reading: usize,
    trees: Vec<Tree>,
}

/// Measure every tree in `roots`, in their order. Links are neither followed
/// nor counted.
pub(super) fn trees(roots: Vec<PathBuf>, cutoff: Option<SystemTime>, names: &[&str]) -> Vec<Tree> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
    trees_with(threads.clamp(1, MAX_THREADS), roots, cutoff, names)
}

/// One tree on the calling thread, for the many small ones a cleanup removes.
pub(super) fn tree(root: &Path, cutoff: Option<SystemTime>, names: &[&str]) -> Tree {
    trees_with(1, vec![root.to_path_buf()], cutoff, names)
        .pop()
        .unwrap_or_default()
}

fn trees_with(
    threads: usize,
    roots: Vec<PathBuf>,
    cutoff: Option<SystemTime>,
    names: &[&str],
) -> Vec<Tree> {
    if roots.is_empty() {
        return Vec::new();
    }
    let state = Mutex::new(State {
        trees: vec![Tree::default(); roots.len()],
        waiting: roots.into_iter().enumerate().collect(),
        reading: 0,
    });
    let changed = Condvar::new();
    let work = || {
        let mut folders = Vec::new();
        let mut now = lock(&state);
        loop {
            // The latest first: deep before wide keeps the list short.
            let Some((index, folder)) = now.waiting.pop() else {
                if now.reading == 0 {
                    return;
                }
                now = changed.wait(now).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            now.reading += 1;
            drop(now);

            let part = read_folder(&folder, cutoff, names, &mut folders);

            now = lock(&state);
            now.reading -= 1;
            now.trees[index].add(part);
            let more = !folders.is_empty();
            now.waiting.extend(folders.drain(..).map(|f| (index, f)));
            if more || now.reading == 0 {
                changed.notify_all();
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(work);
        }
        work();
    });
    state
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .trees
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What lies directly in one folder. Its subfolders go to `folders`.
fn read_folder(
    folder: &Path,
    cutoff: Option<SystemTime>,
    names: &[&str],
    folders: &mut Vec<PathBuf>,
) -> Tree {
    let mut tree = Tree::default();
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) => {
            tree.found.unreadable = usize::from(e.kind() != std::io::ErrorKind::NotFound);
            return tree;
        }
    };
    for entry in entries.flatten() {
        if !names.is_empty() {
            let name = entry.file_name();
            tree.named |= names.iter().any(|n| name.eq_ignore_ascii_case(n));
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_symlink() {
            continue;
        }
        tree.recent |= is_recent(&meta, cutoff);
        if meta.is_dir() {
            folders.push(entry.path());
        } else if meta.is_file() {
            tree.found.bytes += meta.len();
            tree.found.files += 1;
        }
    }
    tree
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_threads_find_what_one_finds() {
        let dir = tempfile::tempdir().unwrap();
        let mut roots = Vec::new();
        for r in 0..5usize {
            let root = dir.path().join(r.to_string());
            for a in 0..6 {
                let deep = root.join(a.to_string()).join("x").join("y");
                std::fs::create_dir_all(&deep).unwrap();
                std::fs::write(deep.join("f"), vec![0u8; r * 10 + a]).unwrap();
            }
            roots.push(root);
        }
        std::fs::write(roots[2].join("4").join("x").join("COOKIES"), b"").unwrap();
        roots.push(dir.path().join("missing"));

        let one = trees_with(1, roots.clone(), None, &["cookies"]);
        for _ in 0..20 {
            assert_eq!(trees_with(8, roots.clone(), None, &["cookies"]), one);
        }
        // Each tree has its own result, in the order asked for.
        let bytes: Vec<u64> = one.iter().map(|t| t.found.bytes).collect();
        assert_eq!(bytes, [15, 75, 135, 195, 255, 0]);
        let named: Vec<bool> = one.iter().map(|t| t.named).collect();
        assert_eq!(named, [false, false, true, false, false, false]);
        assert!(trees_with(8, Vec::new(), None, &[]).is_empty());
    }
}
