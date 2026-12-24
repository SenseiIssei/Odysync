//! Measuring folder trees, several folders at a time.
//!
//! Nearly all of a scan is waiting for the file system, one folder after the
//! other, and developer caches have tens of thousands of them.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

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
    /// Folders still to be read, and which root they are under.
    waiting: Vec<(usize, PathBuf)>,
    /// Folders somebody is reading right now, which may add more.
    reading: usize,
    /// The time was up while there still were some.
    cut: bool,
}

/// As many threads as reading folders is worth on this computer.
pub(super) fn threads() -> usize {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
    threads.clamp(1, MAX_THREADS)
}

/// Measure every tree in `roots`, in their order. Links are neither followed
/// nor counted.
pub(super) fn trees(roots: Vec<PathBuf>, cutoff: Option<SystemTime>, names: &[&str]) -> Vec<Tree> {
    trees_with(threads(), roots, cutoff, names)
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
    let empty = vec![Tree::default(); roots.len()];
    let (parts, _) = each_folder(
        threads,
        roots,
        None,
        || empty.clone(),
        |trees, index, folder, folders| {
            trees[index].add(read_folder(folder, cutoff, names, folders));
        },
    );
    let mut trees = empty;
    for part in parts {
        for (tree, part) in trees.iter_mut().zip(part) {
            tree.add(part);
        }
    }
    trees
}

/// Read `roots` and every folder that is found below them, several at a time.
///
/// `read` is given what its thread has found so far, the root by its position,
/// the folder, and a list for the folders in it. The answer is what each thread
/// found, and whether `deadline` came before the end.
pub(super) fn each_folder<T: Send>(
    threads: usize,
    roots: Vec<PathBuf>,
    deadline: Option<Instant>,
    start: impl Fn() -> T + Sync,
    read: impl Fn(&mut T, usize, &Path, &mut Vec<PathBuf>) + Sync,
) -> (Vec<T>, bool) {
    if roots.is_empty() {
        return (Vec::new(), false);
    }
    let state = Mutex::new(State {
        waiting: roots.into_iter().enumerate().collect(),
        reading: 0,
        cut: false,
    });
    let changed = Condvar::new();
    let work = || {
        let mut found = start();
        let mut folders = Vec::new();
        let mut now = lock(&state);
        loop {
            // The latest first: deep before wide keeps the list short.
            let Some((index, folder)) = now.waiting.pop() else {
                if now.reading == 0 {
                    return found;
                }
                now = changed.wait(now).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            if deadline.is_some_and(|at| Instant::now() >= at) {
                now.cut = true;
                now.waiting.clear();
                changed.notify_all();
                continue;
            }
            now.reading += 1;
            drop(now);

            read(&mut found, index, &folder, &mut folders);

            now = lock(&state);
            now.reading -= 1;
            let more = !folders.is_empty();
            now.waiting.extend(folders.drain(..).map(|f| (index, f)));
            if more || now.reading == 0 {
                changed.notify_all();
            }
        }
    };
    let found = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut found = vec![work()];
        for other in others {
            match other.join() {
                Ok(part) => found.push(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        found
    });
    (found, lock(&state).cut)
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

    #[test]
    fn a_walk_ends_when_its_time_is_up() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..20 {
            std::fs::create_dir_all(dir.path().join(n.to_string()).join("x")).unwrap();
        }
        let walk = |deadline| {
            let (parts, cut) = each_folder(
                4,
                vec![dir.path().to_path_buf()],
                deadline,
                || 0,
                |seen: &mut usize, _, folder, folders| {
                    *seen += 1;
                    folders.extend(
                        std::fs::read_dir(folder)
                            .unwrap()
                            .map(|entry| entry.unwrap().path()),
                    );
                },
            );
            (parts.into_iter().sum::<usize>(), cut)
        };
        assert_eq!(walk(None), (41, false));
        assert_eq!(walk(Some(Instant::now())), (0, true));
    }
}
