//! What an update replaces, kept for a while so that it can be put back.
//!
//! Only whole folders of programs that one user installed for themselves, see
//! `odysync_auto::undo` for which. A copy, not hard links: an installer that
//! writes into an existing file would change both.
//!
//! ```text
//! <local data>/kept-versions/<random>/version.json   what it is
//!                                    /files/          the folder as it was
//!                                    /replaced/       only while it is put back
//! ```
//!
//! Everything that writes here is called with the
//! [`ApplyLock`](crate::ApplyLock) held.

use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::model::{ApplyOutcome, PackageId, UpdateCandidate};

pub const DAYS: i64 = 7;
pub const LIMIT_BYTES: u64 = 2 * GB;
/// With less than this left on the drive, nothing is kept.
pub const RESERVE_BYTES: u64 = 10 * GB;
const GB: u64 = 1024 * 1024 * 1024;

/// Asked by the [`Runner`](crate::Runner) around every installation.
#[async_trait]
pub trait KeepsVersions: Send + Sync {
    /// Right before the installer starts. Failing to keep something is no
    /// reason not to update.
    async fn before(&self, candidate: &UpdateCandidate);
    /// What came of it.
    async fn after(&self, candidate: &UpdateCandidate, outcome: &ApplyOutcome);
}

/// One value of the entry in the system's list of programs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryValue {
    pub name: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

/// The entry in the system's list of programs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    pub values: Vec<EntryValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeptVersion {
    /// The package, as in the list of updates.
    pub id: String,
    pub name: String,
    pub from: String,
    /// What replaced it, as it was read back.
    pub to: String,
    pub kept_at: Timestamp,
    /// When the update was done. `None` until then.
    pub updated_at: Option<Timestamp>,
    pub place: PathBuf,
    pub entry: Entry,
    pub files: u64,
    pub bytes: u64,
    /// Its folder below the root.
    #[serde(skip)]
    folder: PathBuf,
}

impl KeptVersion {
    /// What is in `place` right now, for [`KeptVersions::keep`].
    pub fn new(id: &PackageId, name: &str, from: &str, place: PathBuf, entry: Entry) -> Self {
        Self {
            id: id.to_string(),
            name: name.into(),
            from: from.into(),
            to: String::new(),
            kept_at: Timestamp::now(),
            updated_at: None,
            place,
            entry,
            files: 0,
            bytes: 0,
            folder: PathBuf::new(),
        }
    }

    pub fn until(&self) -> Timestamp {
        self.kept_at + SignedDuration::from_hours(24 * DAYS)
    }

    fn files_folder(&self) -> PathBuf {
        self.folder.join("files")
    }

    fn replaced_folder(&self) -> PathBuf {
        self.folder.join("replaced")
    }

    /// Whether every file is still there.
    pub fn is_whole(&self) -> bool {
        measure(&self.files_folder(), u64::MAX).is_ok_and(|m| m == (self.files, self.bytes))
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec(self)?;
        crate::files::replace(&self.folder.join("version.json"), &json)
    }
}

#[derive(Debug, Clone)]
pub struct KeptVersions {
    root: PathBuf,
}

impl KeptVersions {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Where this user's are kept.
    pub fn default_place() -> Option<PathBuf> {
        let dirs = directories::ProjectDirs::from("dev", "SenseiIssei", "Odysync")?;
        Some(dirs.data_local_dir().join("kept-versions"))
    }

    fn all(&self) -> Vec<KeptVersion> {
        let Ok(folders) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let read = |folder: PathBuf| {
            let json = std::fs::read(folder.join("version.json")).ok()?;
            let version: KeptVersion = serde_json::from_slice(&json).ok()?;
            Some(KeptVersion { folder, ..version })
        };
        let mut all: Vec<_> = folders.flatten().filter_map(|f| read(f.path())).collect();
        all.sort_by_key(|v| std::cmp::Reverse(v.kept_at));
        all
    }

    /// Those that can be put back, the newest first.
    pub fn list(&self) -> Vec<KeptVersion> {
        let now = Timestamp::now();
        let mut all = self.all();
        all.retain(|v| v.updated_at.is_some() && now < v.until());
        all
    }

    pub fn find(&self, id: &str) -> Option<KeptVersion> {
        self.list().into_iter().find(|v| v.id == id)
    }

    /// Whether a folder of this size may be kept, given the space there is.
    pub fn has_room_for(&self, bytes: u64) -> bool {
        let existing = self.root.ancestors().find(|p| p.is_dir());
        let free = existing.and_then(crate::health::free_space);
        free.is_none_or(|free| free >= RESERVE_BYTES.saturating_add(bytes))
    }

    /// Copy `place`. It counts once [`finish`](Self::finish) was called.
    pub fn keep(&self, mut version: KeptVersion) -> Result<KeptVersion> {
        let (files, bytes) = measure(&version.place, LIMIT_BYTES)?;
        self.tidy(bytes);
        version.folder = self.root.join(random_name());
        (version.files, version.bytes) = (files, bytes);
        version.updated_at = None;
        let copied = copy_folder(&version.place, &version.files_folder())
            .map_err(crate::Error::from)
            .and_then(|()| version.save());
        if let Err(e) = copied {
            remove(&version);
            return Err(e);
        }
        Ok(version)
    }

    /// The update is done and `to` is what is installed now.
    pub fn finish(&self, id: &str, to: &str) -> Result<()> {
        let (mut open, done): (Vec<_>, Vec<_>) = self
            .all()
            .into_iter()
            .filter(|v| v.id == id)
            .partition(|v| v.updated_at.is_none());
        if open.is_empty() {
            return Ok(());
        }
        let mut version = open.remove(0);
        version.to = to.into();
        version.updated_at = Some(Timestamp::now());
        version.save()?;
        // Only the one before what is installed now can be put back.
        open.iter().chain(&done).for_each(remove);
        Ok(())
    }

    /// The update did not happen.
    pub fn abandon(&self, id: &str) {
        let open = |v: &&KeptVersion| v.id == id && v.updated_at.is_none();
        self.all().iter().filter(open).for_each(remove);
    }

    /// Delete what is kept of `id`.
    pub fn forget(&self, id: &str) {
        self.all().iter().filter(|v| v.id == id).for_each(remove);
    }

    /// Delete what is too old, was never finished, or takes the space `more`
    /// bytes need; the oldest first.
    pub fn tidy(&self, more: u64) {
        let now = Timestamp::now();
        let mut used = more;
        for version in self.all() {
            if self.resume(&version) {
                continue;
            }
            used = used.saturating_add(version.bytes);
            if version.updated_at.is_none() || now >= version.until() || used > LIMIT_BYTES {
                used -= version.bytes;
                remove(&version);
            }
        }
        // Copies that were broken off before they were described.
        for folder in std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
        {
            if !folder.path().join("version.json").exists() {
                let _ = std::fs::remove_dir_all(folder.path());
            }
        }
    }

    /// Finish putting a version back if that was interrupted between its two
    /// steps, when the program is in neither place.
    fn resume(&self, version: &KeptVersion) -> bool {
        let replaced = version.replaced_folder();
        if version.place.exists() || !replaced.is_dir() {
            return false;
        }
        let back = std::fs::rename(version.files_folder(), &version.place)
            .or_else(|_| std::fs::rename(&replaced, &version.place));
        match back {
            Ok(()) => remove(version),
            Err(e) => {
                tracing::error!(error = %e, id = %version.id, "a program is not in its place")
            }
        }
        true
    }

    /// Put `version` back in its place and forget it.
    ///
    /// Two renames on one drive. If the second fails the first is reversed, so
    /// the program is there afterwards either way. Files somebody put into the
    /// folder after the update come along, except for what is in `own`: folders
    /// where the program itself writes, for the version that is running.
    pub fn put_back(
        &self,
        version: &KeptVersion,
        own: &[&str],
    ) -> std::result::Result<(), NotPutBack> {
        let (files, replaced) = (version.files_folder(), version.replaced_folder());
        // Fails while any file in there is open.
        std::fs::rename(&version.place, &replaced).map_err(NotPutBack::InUse)?;
        if let Err(e) = std::fs::rename(&files, &version.place) {
            return Err(match std::fs::rename(&replaced, &version.place) {
                Ok(()) => NotPutBack::Failed(e),
                Err(worse) => NotPutBack::Failed(worse),
            });
        }
        if let Some(updated) = version.updated_at
            && let Err(e) = bring_along(&replaced, &version.place, at(updated), own)
        {
            // They stay in `replaced`, which is left alone then.
            tracing::warn!(error = %e, "newer files were not brought along");
            return Ok(());
        }
        remove(version);
        Ok(())
    }
}

#[derive(Debug)]
pub enum NotPutBack {
    /// Nothing was changed.
    InUse(io::Error),
    Failed(io::Error),
}

fn remove(version: &KeptVersion) {
    if let Err(e) = std::fs::remove_dir_all(&version.folder)
        && e.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "a kept version could not be removed");
    }
}

/// To the last digit: a file the installer wrote in the same millisecond is
/// not newer than the update.
fn at(time: Timestamp) -> SystemTime {
    let nanos = u64::try_from(time.as_nanosecond()).unwrap_or(0);
    SystemTime::UNIX_EPOCH + Duration::from_nanos(nanos)
}

fn random_name() -> String {
    // `RandomState` is seeded by the operating system.
    let random = std::collections::hash_map::RandomState::new();
    format!("{:016x}", random.build_hasher().finish())
}

/// The user's folder for local data.
pub fn local_data() -> Option<PathBuf> {
    Some(directories::BaseDirs::new()?.data_local_dir().to_path_buf())
}

/// Whether `place` is the folder of one program below `local`, the user's
/// folder for local data, and nothing in between leads elsewhere. One program:
/// it is in there itself or, like GIMP, in `bin`.
pub fn is_program_folder(place: &Path, local: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let (small, small_local) = (lower(place), lower(local));
    let Ok(below) = small.strip_prefix(&small_local) else {
        return false;
    };
    let mut names = Vec::new();
    for part in below.components() {
        match part {
            Component::Normal(name) => names.push(name.to_string_lossy()),
            _ => return false,
        }
    }
    let own = match names.first().map(|n| n.as_ref()) {
        None | Some("microsoft" | "packages" | "temp" | "senseiissei") => false,
        Some("programs") => names.len() >= 2,
        Some(_) => true,
    };
    let is_folder = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    let above = place.ancestors().take(names.len());
    let has_program = |folder: &Path| {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        files
            .map(|f| f.path())
            .any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
    };
    let bin = place.join("bin");
    let programs = || has_program(place) || (is_folder(&bin) && has_program(&bin));
    own && above.into_iter().all(is_folder) && programs()
}

/// Calls `each` with everything in `folder`, folders before what is in them. A
/// link is an error: what is behind it is not part of the program.
fn walk(
    folder: &Path,
    each: &mut impl FnMut(&Path, &std::fs::Metadata) -> io::Result<()>,
) -> io::Result<()> {
    for found in std::fs::read_dir(folder)? {
        let found = found?;
        let (path, meta) = (found.path(), found.metadata()?);
        if meta.is_dir() {
            each(&path, &meta)?;
            walk(&path, each)?;
        } else if meta.is_file() {
            each(&path, &meta)?;
        } else {
            return Err(io::Error::other("there is a link in the folder"));
        }
    }
    Ok(())
}

/// How many files and bytes are in `folder`. An error once there are more than
/// `limit` bytes.
pub fn measure(folder: &Path, limit: u64) -> io::Result<(u64, u64)> {
    let (mut files, mut bytes) = (0, 0);
    walk(folder, &mut |_, meta| {
        if meta.is_file() {
            files += 1;
            bytes += meta.len();
        }
        if bytes > limit {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(())
    })?;
    Ok((files, bytes))
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    walk(from, &mut |path, meta| {
        let Ok(below) = path.strip_prefix(from) else {
            return Ok(());
        };
        if meta.is_dir() {
            std::fs::create_dir(to.join(below))
        } else {
            std::fs::copy(path, to.join(below)).map(drop)
        }
    })
}

/// Move what was created in `from` after `since` to the same place in `to`,
/// unless there is something or it is below one of `except`.
fn bring_along(from: &Path, to: &Path, since: SystemTime, except: &[&str]) -> io::Result<()> {
    let mut newer = Vec::new();
    walk(from, &mut |path, meta| {
        if meta.is_file() && meta.created()? > since {
            newer.push(path.to_path_buf());
        }
        Ok(())
    })?;
    for path in newer {
        let Ok(below) = path.strip_prefix(from) else {
            continue;
        };
        let first = below.components().next().map(|c| c.as_os_str());
        if first.is_some_and(|f| except.iter().any(|e| f.eq_ignore_ascii_case(e))) {
            continue;
        }
        let target = to.join(below);
        if target.exists() {
            continue;
        }
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::rename(&path, target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, read_to_string, write};

    struct Place {
        _dir: tempfile::TempDir,
        local: PathBuf,
        program: PathBuf,
        kept: KeptVersions,
    }

    fn place() -> Place {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("Local");
        let program = local.join("Programs").join("App");
        create_dir_all(program.join("lib")).unwrap();
        write(program.join("App.exe"), "one").unwrap();
        write(program.join("lib").join("old.dll"), "old").unwrap();
        Place {
            kept: KeptVersions::at(local.join("Odysync").join("kept")),
            local,
            program,
            _dir: dir,
        }
    }

    fn version(place: &Path, id: &str) -> KeptVersion {
        let id = PackageId::new(crate::model::BackendKind::Direct, id);
        KeptVersion {
            id: id.native.clone(),
            ..KeptVersion::new(&id, "App", "1", place.into(), Entry::default())
        }
    }

    fn update(p: &Place) {
        p.kept.keep(version(&p.program, "a")).unwrap();
        write(p.program.join("App.exe"), "two!").unwrap();
        std::fs::remove_file(p.program.join("lib").join("old.dll")).unwrap();
        write(p.program.join("new.dll"), "new").unwrap();
        p.kept.finish("a", "2.0").unwrap();
    }

    #[test]
    fn an_updated_program_is_put_back_as_it_was() {
        let p = place();
        update(&p);
        std::thread::sleep(std::time::Duration::from_millis(50));
        write(p.program.join("mine.txt"), "mine").unwrap();

        let kept = p.kept.find("a").unwrap();
        assert_eq!((kept.to.as_str(), kept.files, kept.bytes), ("2.0", 2, 6));
        assert!(kept.is_whole());
        p.kept.put_back(&kept, &[]).unwrap();
        assert_eq!(read_to_string(p.program.join("App.exe")).unwrap(), "one");
        assert_eq!(
            read_to_string(p.program.join("lib").join("old.dll")).unwrap(),
            "old"
        );
        assert!(!p.program.join("new.dll").exists());
        if cfg!(windows) {
            assert_eq!(read_to_string(p.program.join("mine.txt")).unwrap(), "mine");
        }
        assert!(p.kept.all().is_empty());
        assert_eq!(std::fs::read_dir(&p.kept.root).unwrap().count(), 0);
    }

    #[test]
    fn what_the_newer_version_wrote_for_itself_does_not_come_along() {
        let p = place();
        update(&p);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let state = p.program.join("Configuration").join("cache");
        create_dir_all(&state).unwrap();
        write(state.join("framework.info.2"), "of 2.0").unwrap();
        write(p.program.join("configuration.txt"), "mine").unwrap();
        let kept = p.kept.find("a").unwrap();
        p.kept.put_back(&kept, &["configuration"]).unwrap();
        assert!(!p.program.join("Configuration").exists());
        assert!(p.program.join("configuration.txt").exists() || !cfg!(windows));
        assert!(p.kept.all().is_empty());
    }

    #[test]
    fn a_moment_keeps_all_its_digits() {
        let time = Timestamp::from_nanosecond(1_766_000_000_123_456_789).unwrap();
        let json = serde_json::to_string(&time).unwrap();
        let read: Timestamp = serde_json::from_str(&json).unwrap();
        let since = at(read).duration_since(SystemTime::UNIX_EPOCH).unwrap();
        // Windows counts in steps of 100 nanoseconds.
        assert_eq!(since.as_nanos() / 100, 17_660_000_001_234_567);
    }

    #[cfg(windows)]
    #[test]
    fn a_program_in_use_stays_as_it_is() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = place();
        update(&p);
        let open = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(p.program.join("App.exe"))
            .unwrap();
        let kept = p.kept.find("a").unwrap();
        assert!(matches!(
            p.kept.put_back(&kept, &[]),
            Err(NotPutBack::InUse(_))
        ));
        drop(open);
        assert_eq!(read_to_string(p.program.join("App.exe")).unwrap(), "two!");
        p.kept.put_back(&kept, &[]).unwrap();
        assert_eq!(read_to_string(p.program.join("App.exe")).unwrap(), "one");
    }

    #[test]
    fn a_damaged_copy_is_noticed() {
        let p = place();
        update(&p);
        let kept = p.kept.find("a").unwrap();
        std::fs::remove_file(kept.files_folder().join("App.exe")).unwrap();
        assert!(!kept.is_whole());
    }

    #[test]
    fn an_update_that_did_not_happen_leaves_the_earlier_copy() {
        let p = place();
        update(&p);
        p.kept.keep(version(&p.program, "a")).unwrap();
        assert_eq!(p.kept.all().len(), 2);
        p.kept.abandon("a");
        assert_eq!(p.kept.list().len(), 1);
        // And a second one that did takes its place.
        p.kept.keep(version(&p.program, "a")).unwrap();
        p.kept.finish("a", "3.0").unwrap();
        assert_eq!(p.kept.all().len(), 1);
        assert_eq!(p.kept.find("a").unwrap().to, "3.0");
    }

    #[test]
    fn what_is_too_old_too_much_or_unfinished_goes() {
        let p = place();
        let add = |id: &str, hours: i64, bytes: u64, done: bool| {
            let mut v = p.kept.keep(version(&p.program, id)).unwrap();
            v.kept_at = Timestamp::now() - SignedDuration::from_hours(hours);
            v.updated_at = done.then(Timestamp::now);
            v.bytes = bytes;
            v
        };
        let made = [
            add("new", 1, GB, true),
            add("older", 2, GB / 2, true),
            add("oldest", 3, GB, true),
            add("expired", 24 * DAYS + 1, 1, true),
            add("unfinished", 1, 1, false),
        ];
        // `keep` tidies as well, so they are written down together.
        for v in &made {
            create_dir_all(&v.folder).unwrap();
            v.save().unwrap();
        }
        create_dir_all(p.kept.root.join("broken off").join("files")).unwrap();
        assert!(p.kept.find("expired").is_none());
        p.kept.tidy(0);
        let left: Vec<_> = p.kept.all().into_iter().map(|v| v.id).collect();
        assert_eq!(left, ["new", "older"]);
        assert_eq!(std::fs::read_dir(&p.kept.root).unwrap().count(), 2);
        p.kept.tidy(GB);
        assert_eq!(p.kept.all().len(), 1);
    }

    #[test]
    fn an_interrupted_return_is_finished() {
        let p = place();
        update(&p);
        let kept = p.kept.find("a").unwrap();
        std::fs::rename(&p.program, kept.replaced_folder()).unwrap();
        p.kept.tidy(0);
        assert_eq!(read_to_string(p.program.join("App.exe")).unwrap(), "one");
        assert!(p.kept.all().is_empty());
    }

    #[test]
    fn only_the_folder_of_one_program_is_taken() {
        let p = place();
        let fine = |place: &Path| is_program_folder(place, &p.local);
        assert!(fine(&p.program));
        assert!(fine(&p.local.join("programs").join("APP")) || !cfg!(windows));
        assert!(!fine(&p.local));
        assert!(!fine(&p.local.join("Programs")));
        assert!(!fine(&p.program.join("lib")), "no program in it");
        assert!(!fine(&p.program.join("..").join("App")));
        let gimp = p.local.join("Programs").join("GIMP 3");
        create_dir_all(gimp.join("bin")).unwrap();
        assert!(!fine(&gimp), "no program in it");
        write(gimp.join("bin").join("gimp-3.exe"), "").unwrap();
        assert!(fine(&gimp));
        assert!(!fine(&p.local.join("Programs")), "two programs");
        assert!(!fine(p.local.parent().unwrap()));
        for theirs in ["Microsoft", "Temp", "Packages"] {
            let folder = p.local.join(theirs);
            create_dir_all(&folder).unwrap();
            write(folder.join("a.exe"), "").unwrap();
            assert!(!fine(&folder), "{theirs}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_with_a_link_in_it_is_not_kept() {
        let p = place();
        let elsewhere = tempfile::tempdir().unwrap();
        let cmd = crate::proc::system_directory().unwrap().join("cmd.exe");
        let link = |at: &Path, to: &Path| {
            let status = std::process::Command::new(&cmd)
                .args(["/d", "/c", "mklink", "/J"])
                .args([at, to])
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
        };
        link(&p.program.join("data"), elsewhere.path());
        assert!(p.kept.keep(version(&p.program, "a")).is_err());
        assert!(p.kept.all().is_empty());
        std::fs::remove_dir(p.program.join("data")).unwrap();

        let other = p.local.join("Programs").join("Other");
        link(&other, &p.program);
        assert!(!is_program_folder(&other, &p.local));
        std::fs::remove_dir(&other).unwrap();
    }
}
