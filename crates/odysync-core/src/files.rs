//! Writing files of Odysync, most of them in the user's folders.
//!
//! A file is written under a name nobody can guess and then takes the place of
//! the old one, so that an interrupted write leaves the old one whole.
//!
//! With administrator rights, more has to hold: the user's folders can be
//! changed by every program of the user, and one that leads elsewhere would
//! have Odysync write where only administrators may. So a file is only touched
//! where its path says it is. Windows is asked where the *opened* file lies,
//! and as long as it is open, no folder above it can be put elsewhere.

use std::fs::{File, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf, Prefix};

use crate::error::Result;

#[cfg(windows)]
mod in_place;
#[cfg(windows)]
pub use in_place::{Pinned, hold, lies_at, move_open, remove_open};

/// Whether the user's folders have to be distrusted.
fn careful() -> bool {
    cfg!(windows) && crate::platform::has_rights_the_user_lacks()
}

/// Put `content` in the place of what is at `path`.
pub fn replace(path: &Path, content: &[u8]) -> Result<()> {
    replace_as(path, content, careful())
}

fn replace_as(path: &Path, content: &[u8], careful: bool) -> Result<()> {
    let new = NewFile::create_as(path, careful)?;
    new.file().write_all(content)?;
    new.finish()
}

/// Write to a path the user has named, which may be a device such as `NUL`.
pub fn write_named(path: &Path, content: &[u8]) -> Result<()> {
    if careful() && !is_device(path)? {
        return replace(path, content);
    }
    Ok(std::fs::write(path, content)?)
}

/// Whether Windows takes `path` for a device such as `\\.\NUL`.
fn is_device(path: &Path) -> io::Result<bool> {
    let path = std::path::absolute(path)?;
    Ok(matches!(
        path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::DeviceNS(_))
    ))
}

/// A file that is being written and has not taken its place yet. Dropped before
/// that, it is removed again.
#[derive(Debug)]
pub struct NewFile {
    /// `None` once it is closed.
    file: Option<File>,
    /// Where it is until then.
    at: PathBuf,
    to: PathBuf,
    #[cfg(windows)]
    careful: bool,
}

impl NewFile {
    /// Begin a file that will be at `path`. Makes the folder if it is missing.
    pub fn create(path: &Path) -> Result<Self> {
        Self::create_as(path, careful())
    }

    fn create_as(path: &Path, careful: bool) -> Result<Self> {
        let to = std::path::absolute(path)?;
        let at = to.with_file_name(name_for(&to));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(windows)]
        in_place::movable(&mut options);
        let file = open_as(&at, &mut options, careful)?;
        Ok(Self {
            file: Some(file),
            at,
            to,
            #[cfg(windows)]
            careful,
        })
    }

    pub fn file(&self) -> &File {
        self.file.as_ref().expect("open until it is finished")
    }

    /// Put it in its place.
    pub fn finish(mut self) -> Result<()> {
        #[cfg(windows)]
        if self.careful {
            // While it is open, so that the folder stays the same one.
            move_open(self.file(), &self.to, true)?;
            self.file = None;
            self.at = PathBuf::new();
            return Ok(());
        }
        self.file = None;
        std::fs::rename(&self.at, &self.to)?;
        self.at = PathBuf::new();
        Ok(())
    }
}

impl Drop for NewFile {
    fn drop(&mut self) {
        self.file = None;
        if !self.at.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.at);
        }
    }
}

/// `settings.json` becomes `settings.json.<random>.tmp`.
fn name_for(path: &Path) -> std::ffi::OsString {
    // `RandomState` is seeded by the operating system.
    let random = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{random:016x}.tmp"));
    name
}

/// Open or create the file at `path` itself, not what a link there leads to.
/// Makes the folder if it is missing.
pub fn open(path: &Path, options: &mut OpenOptions) -> Result<File> {
    open_as(path, options, careful())
}

fn open_as(path: &Path, options: &mut OpenOptions, careful: bool) -> Result<File> {
    make_folder(path, careful)?;
    #[cfg(windows)]
    if careful {
        return in_place::open(path, options);
    }
    Ok(options.open(path)?)
}

/// The folder `path` is in.
fn make_folder(path: &Path, careful: bool) -> Result<()> {
    let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    #[cfg(windows)]
    if careful {
        return in_place::make_folder(folder);
    }
    let _ = careful;
    Ok(std::fs::create_dir_all(folder)?)
}

/// Give the file at `from` the name `to` in the same folder. What is there goes
/// if `replace` says so.
pub fn rename(from: &Path, to: &Path, replace: bool) -> Result<()> {
    rename_as(from, to, replace, careful())
}

fn rename_as(from: &Path, to: &Path, replace: bool, careful: bool) -> Result<()> {
    #[cfg(windows)]
    if careful {
        let file = in_place::open_to_move(from)?;
        return Ok(move_open(&file, to, replace)?);
    }
    let _ = careful;
    if !replace && std::fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    Ok(std::fs::rename(from, to)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Both ways, on systems that have both.
    const WAYS: &[bool] = if cfg!(windows) {
        &[false, true]
    } else {
        &[false]
    };

    #[test]
    fn a_file_takes_the_place_of_the_old_one_and_leaves_nothing_behind() {
        for &careful in WAYS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("sub").join("settings.json");
            for content in ["one", "two"] {
                replace_as(&path, content.as_bytes(), careful).unwrap();
                assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
            }
            assert_eq!(names(path.parent().unwrap()), ["settings.json"]);
        }
    }

    #[test]
    fn somebody_who_reads_the_old_one_is_not_in_the_way() {
        for &careful in WAYS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("settings.json");
            std::fs::write(&path, "one").unwrap();
            let reader = File::open(&path).unwrap();
            replace_as(&path, b"two", careful).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
            assert_eq!(io::read_to_string(reader).unwrap(), "one");
        }
    }

    #[test]
    fn an_unfinished_file_changes_nothing() {
        for &careful in WAYS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("settings.json");
            std::fs::write(&path, "one").unwrap();
            let new = NewFile::create_as(&path, careful).unwrap();
            new.file().write_all(b"tw").unwrap();
            assert_eq!(names(dir.path()).len(), 2);
            drop(new);
            assert_eq!(names(dir.path()), ["settings.json"]);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        }
    }

    #[test]
    fn a_rename_replaces_only_when_told_to() {
        for &careful in WAYS {
            let dir = tempfile::tempdir().unwrap();
            let (a, b) = (dir.path().join("a"), dir.path().join("b"));
            std::fs::write(&a, "a").unwrap();
            std::fs::write(&b, "b").unwrap();
            assert!(rename_as(&a, &b, false, careful).is_err());
            assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
            rename_as(&a, &b, true, careful).unwrap();
            assert_eq!(std::fs::read_to_string(&b).unwrap(), "a");
            assert_eq!(names(dir.path()), ["b"]);
        }
    }

    #[test]
    fn nobody_can_guess_the_name() {
        let path = Path::new("settings.json");
        assert_ne!(name_for(path), name_for(path));
    }

    #[cfg(windows)]
    mod with_administrator_rights {
        use super::*;

        fn junction(at: &Path, to: &Path) {
            let cmd = crate::proc::system_directory().unwrap().join("cmd.exe");
            let status = std::process::Command::new(cmd)
                .args(["/d", "/c", "mklink", "/J"])
                .args([at, to])
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
        }

        fn is_refused<T: std::fmt::Debug>(result: Result<T>) {
            let e = result.expect_err("leads elsewhere");
            assert_eq!(e.said().id, "files.leadsElsewhere", "{e}");
        }

        #[test]
        fn nothing_is_written_through_a_folder_that_leads_elsewhere() {
            let dir = tempfile::tempdir().unwrap();
            let elsewhere = tempfile::tempdir().unwrap();
            let theirs = elsewhere.path().join("settings.json");
            std::fs::write(&theirs, "theirs").unwrap();
            let link = dir.path().join("Odysync");
            junction(&link, elsewhere.path());
            let path = link.join("settings.json");

            is_refused(replace_as(&path, b"ours", true));
            is_refused(replace_as(&link.join("new").join("x.json"), b"ours", true));
            is_refused(rename_as(&path, &link.join("aside"), true, true));
            let mut append = OpenOptions::new();
            is_refused(open_as(&path, append.append(true).create(true), true));
            is_refused(in_place::hold_as(&path, true));

            assert_eq!(names(elsewhere.path()), ["settings.json"]);
            assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs");
            // Without those rights it is the user's own business.
            replace_as(&path, b"ours", false).unwrap();
            assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "ours");
            std::fs::remove_dir(&link).unwrap();
        }

        #[test]
        fn the_folder_cannot_be_swapped_while_a_file_is_written() {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("a").join("b");
            let path = folder.join("settings.json");
            let new = NewFile::create_as(&path, true).unwrap();
            new.file().write_all(b"ours").unwrap();
            assert!(std::fs::rename(&folder, dir.path().join("a").join("c")).is_err());
            assert!(std::fs::rename(dir.path().join("a"), dir.path().join("d")).is_err());
            assert!(std::fs::rename(&new.at, folder.join("moved")).is_err());
            new.finish().unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "ours");
        }

        #[test]
        fn a_held_file_is_the_one_that_goes() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.lnk");
            std::fs::write(&path, "x").unwrap();
            let held = in_place::hold_as(&path, true).unwrap();
            assert_eq!(io::read_to_string(&held).unwrap(), "x");
            remove_open(&held).unwrap();
            drop(held);
            assert!(names(dir.path()).is_empty());
        }

        #[test]
        fn windows_own_devices_can_be_named() {
            assert!(is_device(Path::new("NUL")).unwrap());
            assert!(is_device(Path::new("nul")).unwrap());
            assert!(!is_device(Path::new("report.json")).unwrap());
        }
    }
}
