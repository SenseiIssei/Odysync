//! Large and duplicate files, and moving the ones the user picked to the
//! Recycle Bin.
//!
//! These files are where the root-safety rule of `cleanup` rightly says no:
//! among the user's own documents. So nothing here decides what goes. A search
//! hands out numbers, the user picks, and only those numbers come back, never
//! a path. Right before a file is moved it is looked at again, one copy of
//! each group always stays, and a file the Recycle Bin does not take is left
//! where it is. Nothing is ever deleted for good.

mod duplicates;
pub mod folders;
pub mod installers;
#[cfg(windows)]
mod recycle_bin;

use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use jiff::Timestamp;
use odysync_core::said::Said;
use serde::Serialize;
use sha2::{Digest, Sha256};

pub use duplicates::{DuplicateGroup, DuplicateReport, find_duplicates, smallest_duplicate};

type Hash = [u8; 32];

/// Read at a time. One such buffer is all a search holds of the files' content.
const BUFFER: usize = 256 * 1024;

/// When a search or a move has to end.
#[derive(Clone, Copy)]
pub struct Until<'a> {
    stop: &'a AtomicBool,
    deadline: Option<Instant>,
}

impl<'a> Until<'a> {
    pub fn stopped(stop: &'a AtomicBool) -> Self {
        Self {
            stop,
            deadline: None,
        }
    }

    pub fn or_after(self, budget: Duration) -> Self {
        Self {
            deadline: Instant::now().checked_add(budget),
            ..self
        }
    }

    fn is_over(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.deadline.is_some_and(|at| Instant::now() >= at)
    }
}

/// What tells one state of one file from every other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    volume: u64,
    index: u64,
    /// Names the same content has. Taking one of several away frees nothing.
    links: u64,
    bytes: u64,
    modified: Option<SystemTime>,
}

impl Identity {
    /// Of a folder itself, never of what a link leads to.
    #[cfg(windows)]
    pub(crate) fn of_folder(path: &Path) -> io::Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        };
        let folder = std::fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)?;
        Self::of(&folder)
    }

    #[cfg(windows)]
    fn of(file: &File) -> io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };

        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open as long as `file` is, and `info` is ours.
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
            .map_err(io::Error::other)?;
        let meta = file.metadata()?;
        Ok(Self {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
            links: u64::from(info.nNumberOfLinks),
            bytes: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    #[cfg(unix)]
    fn of(file: &File) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;

        let meta = file.metadata()?;
        Ok(Self {
            volume: meta.dev(),
            index: meta.ino(),
            links: meta.nlink(),
            bytes: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// How a file is held while it is looked at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// Whoever wants to may change it meanwhile.
    Loosely,
    /// Nobody can write to it, but it can be moved.
    Unchanged,
    /// Nobody can write to it, move it or delete it.
    InPlace,
}

/// Open a file for reading. Only Windows can keep others from changing it.
fn open(path: &Path, hold: Hold) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        options
            .share_mode(match hold {
                Hold::Loosely => FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0,
                Hold::Unchanged => FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0,
                Hold::InPlace => FILE_SHARE_READ.0,
            })
            .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN.0);
    }
    #[cfg(not(windows))]
    let _ = hold;
    options.open(path)
}

/// Whether reading the file would fetch it from a cloud first.
pub(crate) fn is_only_in_the_cloud(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            FILE_ATTRIBUTE_RECALL_ON_OPEN,
        };
        let fetched = FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN;
        meta.file_attributes() & fetched.0 != 0
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const SF_DATALESS: u32 = 0x4000_0000;
        meta.st_flags() & SF_DATALESS != 0
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = meta;
        false
    }
}

/// Folders programs keep their own files in. Two equal files in there are both
/// needed.
fn is_program_folder(name: &str) -> bool {
    const NAMES: [&str; 5] = [
        "AppData",
        "Application Data",
        "node_modules",
        "scoop",
        "steamapps",
    ];
    const BUNDLES: [&str; 3] = [".app", ".photoslibrary", ".framework"];
    let lower = name.to_ascii_lowercase();
    name.starts_with('.')
        || NAMES.iter().any(|n| name.eq_ignore_ascii_case(n))
        || BUNDLES.iter().any(|end| lower.ends_with(end))
        || (cfg!(target_os = "macos") && name == "Library")
        || (cfg!(target_os = "linux") && name == "snap")
}

/// Parts of programs, wherever they lie.
fn is_program_file(name: &str, meta: &Metadata) -> bool {
    const ENDS: [&str; 4] = [".dll", ".sys", ".so", ".dylib"];
    let lower = name.to_ascii_lowercase();
    ENDS.iter().any(|end| lower.ends_with(end)) || is_system_file(meta)
}

#[cfg(windows)]
fn is_system_file(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_SYSTEM;
    meta.file_attributes() & FILE_ATTRIBUTE_SYSTEM.0 != 0
}

#[cfg(not(windows))]
fn is_system_file(_: &Metadata) -> bool {
    false
}

/// Whether a file under `root` belongs to a program and not to the user.
fn belongs_to_a_program(root: &Path, path: &Path, meta: &Metadata) -> bool {
    let inside = path.strip_prefix(root).unwrap_or(path);
    let in_program_folder = inside.parent().is_some_and(|folders| {
        folders.components().any(
            |part| matches!(part, Component::Normal(n) if is_program_folder(&n.to_string_lossy())),
        )
    });
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    in_program_folder || is_program_file(&name, meta)
}

/// Hash all of an open file, or `None` when it is time to end.
fn hash(
    file: &mut File,
    buffer: &mut [u8],
    until: Until<'_>,
    mut read: impl FnMut(u64),
) -> io::Result<Option<Hash>> {
    file.seek(SeekFrom::Start(0))?;
    let mut hasher = Sha256::new();
    loop {
        if until.is_over() {
            return Ok(None);
        }
        match file.read(buffer) {
            Ok(0) => return Ok(Some(hasher.finalize().into())),
            Ok(n) => {
                hasher.update(&buffer[..n]);
                read(n as u64);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// A file a search has given a number.
#[derive(Debug, Clone)]
struct Listed {
    id: u32,
    path: PathBuf,
    was: Identity,
}

impl Listed {
    /// Numbers are used once, so one of an earlier search never means another
    /// file.
    fn new(path: PathBuf, was: Identity) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            path,
            was,
        }
    }

    /// Open it, provided it is still what the search saw.
    fn reopen(&self, hold: Hold) -> Result<File, Said> {
        let meta = std::fs::symlink_metadata(&self.path).map_err(|e| self.not_opened(&e))?;
        if meta.is_symlink() || !meta.is_file() {
            return Err(changed());
        }
        if is_only_in_the_cloud(&meta) {
            return Err(only_in_the_cloud());
        }
        let file = open(&self.path, hold).map_err(|e| self.not_opened(&e))?;
        match Identity::of(&file) {
            Ok(now) if now == self.was => Ok(file),
            Ok(_) => Err(changed()),
            Err(e) => Err(failed(&e)),
        }
    }

    fn not_opened(&self, e: &io::Error) -> Said {
        /// `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`.
        const IN_USE: [i32; 2] = [32, 33];
        if e.kind() == io::ErrorKind::NotFound {
            changed()
        } else if cfg!(windows) && e.raw_os_error().is_some_and(|code| IN_USE.contains(&code)) {
            Said::new(
                "trash.refused.inUse",
                "A program is using the file, so it stays.",
            )
        } else {
            failed(e)
        }
    }

    fn modified(&self) -> Option<Timestamp> {
        Timestamp::try_from(self.was.modified?).ok()
    }
}

fn changed() -> Said {
    Said::new(
        "trash.refused.changed",
        "The file is no longer what the search found, so it stays. Search again.",
    )
}

fn only_in_the_cloud() -> Said {
    Said::new(
        "trash.refused.cloud",
        "The file is only in the cloud and takes up no space here.",
    )
}

fn failed(e: &dyn std::fmt::Display) -> Said {
    Said::new("trash.failed", "The file could not be moved: {error}").with("error", e.to_string())
}

/// Files with the same content, or one file by itself.
#[derive(Debug, Clone)]
struct Group {
    /// The content they share. `None` for a file that is no duplicate.
    content: Option<Hash>,
    files: Vec<Listed>,
}

/// What the last search found, so that the user can pick from it by number.
#[derive(Debug, Default)]
pub struct Found(Vec<Group>);

/// Where picked files go.
trait Trash {
    /// Whether a file of this size can go there, and come back.
    fn takes(&self, path: &Path, bytes: u64) -> Result<(), Said>;
    fn put(&self, path: &Path) -> Result<(), Said>;
}

/// Whether the Recycle Bin takes something of this size from there.
#[cfg(windows)]
pub(crate) fn trash_takes(path: &Path, bytes: u64) -> Result<(), Said> {
    recycle_bin::RecycleBin.takes(path, bytes)
}

/// Move something to the Recycle Bin. The caller has looked what it is.
#[cfg(windows)]
pub(crate) fn put_in_trash(path: &Path) -> Result<(), Said> {
    recycle_bin::RecycleBin.put(path)
}

/// What became of one picked file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Moved {
    pub id: u32,
    pub bytes: u64,
    /// Why it was left where it is. `None` once it is in the Recycle Bin.
    pub stays: Option<Said>,
}

/// Whether Odysync can move files to the Recycle Bin on this system.
pub const HAS_TRASH: bool = cfg!(windows);

impl Found {
    /// Move the files with these numbers to the Recycle Bin. This reads every
    /// duplicate again, so it blocks for as long as that takes.
    ///
    /// Not with administrator rights: the shell is only given a path, and in
    /// the user's folders that can lead somewhere else by then.
    pub fn move_to_trash(&mut self, ids: &[u32], stop: &AtomicBool) -> Vec<Moved> {
        if odysync_core::platform::has_rights_the_user_lacks() {
            let stays = Some(crate::cleanup::own_folders());
            return ids
                .iter()
                .map(|&id| Moved {
                    id,
                    bytes: 0,
                    stays: stays.clone(),
                })
                .collect();
        }
        self.recycle(ids, stop)
    }

    /// [`Self::move_to_trash`] without asking which rights this process has.
    fn recycle(&mut self, ids: &[u32], stop: &AtomicBool) -> Vec<Moved> {
        #[cfg(windows)]
        let trash = recycle_bin::RecycleBin;
        #[cfg(not(windows))]
        let trash = NoTrash;
        self.move_to(&trash, ids, Until::stopped(stop))
    }

    fn move_to(&mut self, trash: &dyn Trash, ids: &[u32], until: Until<'_>) -> Vec<Moved> {
        let mut picked: HashSet<u32> = ids.iter().copied().collect();
        let mut done = Vec::with_capacity(picked.len());
        let mut buffer = Vec::new();
        for group in &mut self.0 {
            let (going, staying): (Vec<_>, Vec<_>) =
                group.files.iter().partition(|f| picked.contains(&f.id));
            if going.is_empty() {
                continue;
            }
            buffer.resize(BUFFER, 0);
            let kept = match &group.content {
                None => Ok(None),
                Some(_) if staying.is_empty() => Err(Said::new(
                    "trash.refused.last",
                    "Every copy was picked. One has to stay, so none was moved.",
                )),
                Some(content) => kept_copy(&staying, content, &mut buffer, until).map(Some),
            };
            let mut gone = HashSet::new();
            for file in going {
                picked.remove(&file.id);
                let result = match &kept {
                    Err(why) => Err(why.clone()),
                    Ok(kept) => {
                        let content = group.content.as_ref().zip(kept.as_ref());
                        move_one(file, content, trash, &mut buffer, until)
                    }
                };
                if result.is_ok() {
                    gone.insert(file.id);
                }
                done.push(Moved {
                    id: file.id,
                    bytes: file.was.bytes,
                    stays: result.err(),
                });
            }
            group.files.retain(|f| !gone.contains(&f.id));
        }
        // Numbers of an earlier search, or of a file that is gone already.
        done.extend(picked.into_iter().map(|id| Moved {
            id,
            bytes: 0,
            stays: Some(changed()),
        }));
        done
    }
}

/// The copy that stays: held open, so that it cannot go missing meanwhile.
struct Kept {
    _file: File,
    was: Identity,
}

fn stopped() -> Said {
    Said::new("trash.stopped", "Stopped before this file was moved.")
}

/// Find a copy among those nobody picked that still has the content.
fn kept_copy(
    staying: &[&Listed],
    content: &Hash,
    buffer: &mut [u8],
    until: Until<'_>,
) -> Result<Kept, Said> {
    for copy in staying {
        let Ok(mut file) = copy.reopen(Hold::InPlace) else {
            continue;
        };
        match hash(&mut file, buffer, until, |_| {}) {
            Ok(Some(now)) if now == *content => {
                return Ok(Kept {
                    _file: file,
                    was: copy.was.clone(),
                });
            }
            Ok(None) => return Err(stopped()),
            Ok(Some(_)) | Err(_) => {}
        }
    }
    Err(Said::new(
        "trash.refused.noCopy",
        "None of the other copies could be confirmed, so the file stays.",
    ))
}

fn move_one(
    file: &Listed,
    content: Option<(&Hash, &Kept)>,
    trash: &dyn Trash,
    buffer: &mut [u8],
    until: Until<'_>,
) -> Result<(), Said> {
    if until.is_over() {
        return Err(stopped());
    }
    trash.takes(&file.path, file.was.bytes)?;
    // Held until it is moved: what was compared is what goes.
    let mut held = file.reopen(Hold::Unchanged)?;
    if let Some((content, kept)) = content {
        if (kept.was.volume, kept.was.index) == (file.was.volume, file.was.index) {
            return Err(changed());
        }
        match hash(&mut held, buffer, until, |_| {}) {
            Ok(Some(now)) if now == *content => {}
            Ok(Some(_)) => return Err(changed()),
            Ok(None) => return Err(stopped()),
            Err(e) => return Err(failed(&e)),
        }
    }
    trash.put(&file.path)?;
    tracing::info!(bytes = file.was.bytes, "moved a file to the recycle bin");
    Ok(())
}

fn no_trash() -> Said {
    Said::new(
        "trash.refused.noBin",
        "There is no Recycle Bin for this file, so it stays.",
    )
}

#[cfg(not(windows))]
struct NoTrash;

#[cfg(not(windows))]
impl Trash for NoTrash {
    fn takes(&self, _: &Path, _: u64) -> Result<(), Said> {
        Err(no_trash())
    }

    fn put(&self, _: &Path) -> Result<(), Said> {
        Err(no_trash())
    }
}

// ── Large files ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct LargeFile {
    /// What to pick it by. `None` when it cannot be moved.
    pub id: Option<u32>,
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: Option<Timestamp>,
    /// Why it cannot be moved.
    pub stays: Option<Said>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LargeFileReport {
    /// Largest first.
    pub files: Vec<LargeFile>,
    pub scanned: u64,
    /// The time was up before everything was looked at.
    pub truncated: bool,
    pub can_trash: bool,
}

/// The largest files under `root`, and the numbers to pick them by.
pub fn find_large(
    root: &Path,
    limit: usize,
    min_bytes: u64,
    budget: Duration,
) -> (LargeFileReport, Found) {
    let seen = crate::cleanup::largest_files_under(root, limit, min_bytes, budget);
    let mut found = Found::default();
    let files = seen
        .files
        .into_iter()
        .map(|file| match list_large(root, &file.path) {
            Ok(listed) => {
                let shown = LargeFile {
                    id: Some(listed.id),
                    path: file.path,
                    bytes: listed.was.bytes,
                    modified: listed.modified(),
                    stays: None,
                };
                found.0.push(Group {
                    content: None,
                    files: vec![listed],
                });
                shown
            }
            Err(why) => LargeFile {
                id: None,
                path: file.path,
                bytes: file.bytes,
                modified: None,
                stays: Some(why),
            },
        })
        .collect();
    let report = LargeFileReport {
        files,
        scanned: seen.scanned,
        truncated: seen.truncated,
        can_trash: HAS_TRASH,
    };
    (report, found)
}

fn list_large(root: &Path, path: &Path) -> Result<Listed, Said> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| failed(&e))?;
    if belongs_to_a_program(root, path, &meta) {
        return Err(Said::new(
            "trash.refused.program",
            "The file belongs to a program. Free the space in that program.",
        ));
    }
    if is_only_in_the_cloud(&meta) {
        return Err(only_in_the_cloud());
    }
    let was = open(path, Hold::Loosely)
        .and_then(|file| Identity::of(&file))
        .map_err(|e| failed(&e))?;
    Ok(Listed::new(path.to_path_buf(), was))
}

/// The user's own folder, where both searches look.
pub fn home() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    type Meanwhile = Rc<dyn Fn(&Path)>;

    /// A folder that stands in for the Recycle Bin.
    struct Folder {
        dir: tempfile::TempDir,
        room: u64,
        put: RefCell<Vec<PathBuf>>,
        /// Done to a file after it was checked and before it is moved.
        meanwhile: Option<Meanwhile>,
    }

    impl Folder {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
                room: u64::MAX,
                put: RefCell::default(),
                meanwhile: None,
            }
        }
    }

    impl Trash for Folder {
        fn takes(&self, _: &Path, bytes: u64) -> Result<(), Said> {
            if bytes > self.room {
                return Err(no_trash());
            }
            Ok(())
        }

        fn put(&self, path: &Path) -> Result<(), Said> {
            if let Some(meanwhile) = &self.meanwhile {
                meanwhile(path);
            }
            let to = self.dir.path().join(self.put.borrow().len().to_string());
            std::fs::rename(path, to).map_err(|e| failed(&e))?;
            self.put.borrow_mut().push(path.to_path_buf());
            Ok(())
        }
    }

    static GO: AtomicBool = AtomicBool::new(false);

    fn ids(found: &Found) -> Vec<u32> {
        found
            .0
            .iter()
            .flat_map(|g| &g.files)
            .map(|f| f.id)
            .collect()
    }

    fn why(moved: &[Moved]) -> Vec<&str> {
        moved
            .iter()
            .map(|m| m.stays.as_ref().map_or("moved", |s| s.id.as_str()))
            .collect()
    }

    /// `n` equal files, found.
    fn copies(dir: &Path, n: usize) -> Found {
        for i in 0..n {
            std::fs::write(dir.join(format!("{i}.bin")), vec![7u8; 300_000]).unwrap();
        }
        let until = Until::stopped(&GO);
        let (report, mut found) = find_duplicates(dir, 1000, until, &mut |_, _| {});
        assert_eq!(report.groups.len(), 1);
        found.0[0].files.sort_by(|a, b| a.path.cmp(&b.path));
        found
    }

    #[test]
    fn picked_copies_go_and_the_others_stay() {
        let dir = tempfile::tempdir().unwrap();
        let bin = Folder::new();
        let mut found = copies(dir.path(), 3);
        let ids = ids(&found);
        // The same number twice is still one file.
        let picked = [ids[1], ids[2], ids[1]];
        let moved = found.move_to(&bin, &picked, Until::stopped(&GO));
        assert_eq!(why(&moved), ["moved", "moved"]);
        assert!(dir.path().join("0.bin").is_file());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // The last one stays, now that it is the last.
        let moved = found.move_to(&bin, &ids[..1], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.last"]);
        // A number that is used up means nothing any more.
        let moved = found.move_to(&bin, &ids[1..2], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.changed"]);
        assert!(dir.path().join("0.bin").is_file());
    }

    #[test]
    fn a_group_picked_whole_stays_whole() {
        let dir = tempfile::tempdir().unwrap();
        let bin = Folder::new();
        let mut found = copies(dir.path(), 3);
        let all = ids(&found);
        let moved = found.move_to(&bin, &all, Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.last"; 3]);
        assert!(bin.put.borrow().is_empty());
    }

    #[test]
    fn a_file_that_changed_since_the_search_stays() {
        let dir = tempfile::tempdir().unwrap();
        let bin = Folder::new();
        let mut found = copies(dir.path(), 3);
        let ids = ids(&found);
        // Same size and same time, other content.
        let path = dir.path().join("1.bin");
        let time = std::fs::metadata(&path).unwrap().modified().unwrap();
        let mut other = vec![7u8; 300_000];
        other[150_000] = 8;
        std::fs::write(&path, other).unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(time).unwrap();
        drop(file);
        let moved = found.move_to(&bin, &ids[1..2], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.changed"]);

        // The same content under the same name, but another file.
        let path = dir.path().join("2.bin");
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, vec![7u8; 300_000]).unwrap();
        let moved = found.move_to(&bin, &ids[2..], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.changed"]);
        assert!(bin.put.borrow().is_empty());
    }

    #[test]
    fn without_a_confirmed_copy_nothing_goes() {
        let dir = tempfile::tempdir().unwrap();
        let bin = Folder::new();
        let mut found = copies(dir.path(), 3);
        let ids = ids(&found);
        std::fs::remove_file(dir.path().join("0.bin")).unwrap();
        std::fs::write(dir.path().join("1.bin"), vec![8u8; 300_000]).unwrap();
        let moved = found.move_to(&bin, &ids[2..], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.noCopy"]);
        assert!(dir.path().join("2.bin").is_file());
    }

    #[test]
    fn what_the_bin_does_not_take_stays() {
        let dir = tempfile::tempdir().unwrap();
        let bin = Folder {
            room: 299_999,
            ..Folder::new()
        };
        let mut found = copies(dir.path(), 2);
        let ids = ids(&found);
        let moved = found.move_to(&bin, &ids[1..], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.noBin"]);
        assert!(dir.path().join("1.bin").is_file());
    }

    #[test]
    fn a_stopped_move_leaves_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let bin = Folder::new();
        let mut found = copies(dir.path(), 2);
        let ids = ids(&found);
        let stop = AtomicBool::new(true);
        let moved = found.move_to(&bin, &ids[1..], Until::stopped(&stop));
        assert_eq!(why(&moved), ["trash.stopped"]);
        assert!(dir.path().join("1.bin").is_file());
    }

    /// Between the last look and the move, neither the file nor the copy that
    /// stays can be touched.
    #[cfg(windows)]
    #[test]
    fn nobody_gets_in_between_the_check_and_the_move() {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("0.bin");
        let mut bin = Folder::new();
        let tried = Rc::new(RefCell::new(Vec::new()));
        bin.meanwhile = Some(Rc::new({
            let tried = Rc::clone(&tried);
            move |path: &Path| {
                tried.borrow_mut().extend([
                    File::options().write(true).open(path).is_err(),
                    File::options().write(true).open(&kept).is_err(),
                    std::fs::remove_file(&kept).is_err(),
                ]);
            }
        }));
        let mut found = copies(dir.path(), 2);
        let ids = ids(&found);
        let moved = found.move_to(&bin, &ids[1..], Until::stopped(&GO));
        assert_eq!(*tried.borrow(), [true; 3]);
        assert_eq!(why(&moved), ["moved"]);

        // And a file somebody is writing to is not even looked at.
        let mut found = copies(dir.path(), 2);
        let ids = self::ids(&found);
        let writer = File::options()
            .append(true)
            .open(dir.path().join("1.bin"))
            .unwrap();
        let moved = found.move_to(&Folder::new(), &ids[1..], Until::stopped(&GO));
        assert_eq!(why(&moved), ["trash.refused.inUse"]);
        drop(writer);
    }

    #[test]
    fn large_files_of_programs_cannot_be_picked() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("AppData").join("Local");
        std::fs::create_dir_all(&program).unwrap();
        std::fs::write(program.join("disk.vhdx"), vec![0u8; 5000]).unwrap();
        std::fs::write(dir.path().join("film.mkv"), vec![0u8; 4000]).unwrap();
        std::fs::write(dir.path().join("part.DLL"), vec![0u8; 3000]).unwrap();

        let (report, mut found) = find_large(dir.path(), 10, 1000, Duration::from_secs(30));
        let movable: Vec<bool> = report.files.iter().map(|f| f.id.is_some()).collect();
        assert_eq!(movable, [false, true, false]);
        assert_eq!(
            report.files[0].stays.as_ref().unwrap().id,
            "trash.refused.program"
        );
        // It is no duplicate, so no copy has to stay.
        let bin = Folder::new();
        let film = report.files[1].id.unwrap();
        let moved = found.move_to(&bin, &[film], Until::stopped(&GO));
        assert_eq!(why(&moved), ["moved"]);
        assert!(!dir.path().join("film.mkv").exists());
        assert!(program.join("disk.vhdx").is_file());
    }

    /// The real Recycle Bin, on a machine that is thrown away afterwards.
    #[cfg(windows)]
    #[test]
    #[ignore = "puts files into the Recycle Bin; CI only"]
    fn the_real_bin_takes_a_copy() {
        assert!(
            std::env::var_os("GITHUB_ACTIONS").is_some(),
            "this test changes the machine and only runs in CI"
        );
        let dir = tempfile::tempdir().unwrap();
        let before = recycle_bin::used(dir.path()).unwrap_or(0);
        let mut found = copies(dir.path(), 2);
        let ids = ids(&found);
        if odysync_core::platform::has_rights_the_user_lacks() {
            let left = found.move_to_trash(&ids[1..], &GO);
            assert_eq!(why(&left), ["cleanup.note.ownFolders"], "{left:?}");
            assert!(dir.path().join("1.bin").exists());
        }
        let moved = found.recycle(&ids[1..], &GO);
        assert_eq!(why(&moved), ["moved"], "{moved:?}");
        assert!(!dir.path().join("1.bin").exists());
        let after = recycle_bin::used(dir.path()).expect("the bin can be asked");
        assert!(after >= before + 300_000, "{before} then {after}");
    }
}
