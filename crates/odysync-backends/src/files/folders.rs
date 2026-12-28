//! Which folders take up the space.
//!
//! Only looks. What is counted is the space a file takes on the disk, so one
//! that is only in the cloud counts for nothing and is never fetched. A file
//! with several names counts once, and links to other folders are not followed.
//!
//! The memory this takes does not grow with the number of files: a folder is
//! kept only while something in it is still to be read, and afterwards only if
//! it is one of the large ones.

#[cfg_attr(windows, path = "folders/windows.rs")]
#[cfg_attr(unix, path = "folders/unix.rs")]
mod imp;

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use odysync_core::said::Said;
use serde::Serialize;

use super::Until;

/// A folder smaller than this part of the whole is not listed.
const SHARE: u64 = 5000;

/// Between two reports on how far it has come, in milliseconds.
const TELL_EVERY: u64 = 250;

/// Somewhere to begin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderPlace {
    pub path: PathBuf,
    pub kind: PlaceKind,
    /// Only for a drive.
    pub total_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaceKind {
    Drive,
    Home,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub name: String,
    pub path: PathBuf,
    /// Space taken by everything in it.
    pub bytes: u64,
    /// Files anywhere in it.
    pub files: u64,
    /// Space taken by the files that lie directly in it.
    pub own_bytes: u64,
    /// The large ones, largest first.
    pub folders: Vec<Folder>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FolderReport {
    /// Missing only with a problem.
    pub root: Option<Folder>,
    /// What is taken on the drive, when the root is a whole one.
    pub used_bytes: Option<u64>,
    /// Folders that could not be read.
    pub unreadable: u64,
    /// Stopped, or the time was up, before everything was counted.
    pub truncated: bool,
    pub problem: Option<Said>,
}

/// The drives in this computer and the user's own folder.
pub fn places() -> Vec<FolderPlace> {
    let mut places: Vec<FolderPlace> = imp::drives()
        .into_iter()
        .map(|path| {
            let space = imp::space(&path);
            FolderPlace {
                path,
                kind: PlaceKind::Drive,
                total_bytes: space.map(|(total, _)| total),
                free_bytes: space.map(|(_, free)| free),
            }
        })
        .collect();
    places.extend(super::home().map(|path| FolderPlace {
        path,
        kind: PlaceKind::Home,
        total_bytes: None,
        free_bytes: None,
    }));
    places
}

/// Count everything in `root`. `tell` hears now and then how many files and
/// bytes that was so far.
pub fn sizes(root: &Path, until: Until<'_>, tell: &(dyn Fn(u64, u64) + Sync)) -> FolderReport {
    sizes_with(crate::cleanup::walk_threads(), root, until, tell)
}

fn sizes_with(
    threads: usize,
    root: &Path,
    until: Until<'_>,
    tell: &(dyn Fn(u64, u64) + Sync),
) -> FolderReport {
    let plain = root.is_absolute() && !root.components().any(|c| c == Component::ParentDir);
    let is_folder = std::fs::symlink_metadata(root).is_ok_and(|m| m.is_dir());
    let volume = (plain && is_folder && imp::is_local(root))
        .then(|| imp::Volume::of(root))
        .flatten();
    let Some(volume) = volume else {
        let problem = Said::new(
            "folders.notThere",
            "There is no folder at {path} that can be looked through.",
        );
        return FolderReport {
            problem: Some(problem.with("path", root.display().to_string())),
            ..Default::default()
        };
    };
    let top = Arc::new(Node::new(None, root.as_os_str()));
    let walk = Walk {
        state: Mutex::new(State {
            waiting: vec![Frame {
                folder: Arc::clone(&top),
                names: vec![root.as_os_str().into()],
            }],
            reading: 0,
        }),
        changed: Condvar::new(),
        volume,
        until,
        tell,
        started: Instant::now(),
        told: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        files: AtomicU64::new(0),
        unreadable: AtomicU64::new(0),
        cut: AtomicBool::new(false),
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(|| walk.work());
        }
        walk.work();
    });

    let mut root_folder = lock(&top.sum).folders.pop();
    if let Some(folder) = &mut root_folder {
        let least = folder.bytes / SHARE;
        tidy(&mut folder.folders, least);
    }
    let is_drive = root.parent().is_none();
    FolderReport {
        root: root_folder,
        used_bytes: is_drive
            .then(|| imp::space(root))
            .flatten()
            .map(|(total, free)| total.saturating_sub(free)),
        unreadable: walk.unreadable.into_inner(),
        truncated: walk.cut.into_inner(),
        problem: None,
    }
}

/// Leave out the small ones and put the largest first, all the way down.
fn tidy(folders: &mut Vec<Folder>, least: u64) {
    folders.retain(|f| f.bytes > 0 && f.bytes >= least);
    folders.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    for folder in folders {
        tidy(&mut folder.folders, least);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One thing in a folder.
enum Entry {
    Folder,
    /// With the space it takes here.
    File(u64),
}

/// A folder in which something is still to be read.
struct Node {
    /// `None` for the one above the root, which only collects the result.
    parent: Option<Arc<Node>>,
    name: Box<OsStr>,
    /// Its subfolders that are not finished, and one for itself.
    open: AtomicUsize,
    sum: Mutex<Sum>,
}

#[derive(Default)]
struct Sum {
    bytes: u64,
    files: u64,
    own_bytes: u64,
    folders: Vec<Folder>,
}

impl Node {
    fn new(parent: Option<Arc<Node>>, name: &OsStr) -> Self {
        Self {
            parent,
            name: name.into(),
            open: AtomicUsize::new(1),
            sum: Mutex::default(),
        }
    }

    fn path(&self) -> PathBuf {
        let mut names = Vec::new();
        let mut node = self;
        while let Some(parent) = &node.parent {
            names.push(&*node.name);
            node = parent;
        }
        names.into_iter().rev().collect()
    }
}

/// Subfolders that wait to be read. Names only: a system folder can have tens
/// of thousands of them.
struct Frame {
    folder: Arc<Node>,
    names: Vec<Box<OsStr>>,
}

struct State {
    waiting: Vec<Frame>,
    /// Folders somebody is reading right now, which may add more.
    reading: usize,
}

struct Walk<'a> {
    state: Mutex<State>,
    changed: Condvar,
    volume: imp::Volume,
    until: Until<'a>,
    tell: &'a (dyn Fn(u64, u64) + Sync),
    started: Instant,
    told: AtomicU64,
    bytes: AtomicU64,
    files: AtomicU64,
    unreadable: AtomicU64,
    cut: AtomicBool,
}

impl Walk<'_> {
    fn work(&self) {
        let mut reader = imp::Reader::new();
        let mut now = lock(&self.state);
        loop {
            // The latest first: deep before wide keeps the list short.
            let Some((parent, name)) = next(&mut now.waiting) else {
                if now.reading == 0 {
                    return;
                }
                now = self
                    .changed
                    .wait(now)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            now.reading += 1;
            drop(now);

            let node = Arc::new(Node::new(Some(parent), &name));
            let names = if self.until.is_over() {
                self.cut.store(true, Ordering::Relaxed);
                Vec::new()
            } else {
                self.read(&node, &mut reader)
            };
            // Before it is finished itself, so that it is not finished early.
            node.open.fetch_add(names.len(), Ordering::Relaxed);

            now = lock(&self.state);
            now.reading -= 1;
            let more = !names.is_empty();
            if more {
                now.waiting.push(Frame {
                    folder: Arc::clone(&node),
                    names,
                });
            }
            let ended = now.reading == 0;
            drop(now);
            if more || ended {
                self.changed.notify_all();
            }
            self.finish(node);
            now = lock(&self.state);
        }
    }

    /// Count what lies directly in a folder, and name the folders in it.
    fn read(&self, node: &Node, reader: &mut imp::Reader) -> Vec<Box<OsStr>> {
        let mut names = Vec::new();
        let (mut bytes, mut files) = (0u64, 0u64);
        let read = reader.each(&node.path(), &self.volume, |name, entry| match entry {
            Entry::Folder => names.push(name.into()),
            Entry::File(size) => {
                bytes += size;
                files += 1;
            }
        });
        if read.is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
            self.unreadable.fetch_add(1, Ordering::Relaxed);
        }
        {
            let mut sum = lock(&node.sum);
            sum.bytes = bytes;
            sum.own_bytes = bytes;
            sum.files = files;
        }
        let bytes = self.bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let files = self.files.fetch_add(files, Ordering::Relaxed) + files;
        let at = self.started.elapsed().as_millis() as u64;
        let told = self.told.load(Ordering::Relaxed);
        if at >= told + TELL_EVERY
            && self
                .told
                .compare_exchange(told, at, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            (self.tell)(files, bytes);
        }
        names
    }

    /// One thing less to wait for in `node`. The last one hands its sum up.
    fn finish(&self, mut node: Arc<Node>) {
        while node.open.fetch_sub(1, Ordering::AcqRel) == 1 {
            let Some(parent) = node.parent.clone() else {
                return;
            };
            let mut sum = std::mem::take(&mut *lock(&node.sum));
            // The whole only grows, so what is too small now stays so.
            let least = self.bytes.load(Ordering::Relaxed) / SHARE;
            let is_root = parent.parent.is_none();
            let folder = (is_root || sum.bytes >= least.max(1)).then(|| {
                tidy(&mut sum.folders, least);
                Folder {
                    name: node.name.to_string_lossy().into_owned(),
                    path: node.path(),
                    bytes: sum.bytes,
                    files: sum.files,
                    own_bytes: sum.own_bytes,
                    folders: sum.folders,
                }
            });
            {
                let mut above = lock(&parent.sum);
                above.bytes += sum.bytes;
                above.files += sum.files;
                above.folders.extend(folder);
            }
            node = parent;
        }
    }
}

fn next(waiting: &mut Vec<Frame>) -> Option<(Arc<Node>, Box<OsStr>)> {
    loop {
        let frame = waiting.last_mut()?;
        if let Some(name) = frame.names.pop() {
            return Some((Arc::clone(&frame.folder), name));
        }
        waiting.pop();
    }
}

#[cfg(test)]
mod tests;
