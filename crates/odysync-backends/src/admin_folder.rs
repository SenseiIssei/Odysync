//! Where Odysync keeps what administrators have to be able to rely on.
//!
//! Something that was saved with administrator rights, or will be put back
//! with them, must not lie where the programs of the user can change it. It
//! goes to a folder in Program Files: only administrators can make one there,
//! so what is found under the name was not prepared by anybody else.

use std::path::{Path, PathBuf};

use odysync_core::error::{Error, Result};
use odysync_core::protected::{ANY_CHANGE, only_administrators_have};
use windows::Win32::UI::Shell::FOLDERID_ProgramFiles;

use crate::direct::private_dir::{ADMINS_ONLY, create_protected, known_folder};

const NAME: &str = "Odysync Backups";

/// Like [`ADMINS_ONLY`], and everybody may read.
const READABLE: &str = "O:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;0x1200a9;;;BU)";

/// Who may look into a folder. Nobody but administrators can change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    Everybody,
    Administrators,
}

/// The folder `name`, whether it is there or not.
pub fn path(name: &str) -> Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?.join(NAME).join(name))
}

/// The folder `name`, made if it is missing. Needs administrator rights.
pub fn open(name: &str, readers: Readers) -> Result<PathBuf> {
    let dir = path(name)?;
    if let Some(parent) = dir.parent() {
        make(parent, READABLE)?;
    }
    make(
        &dir,
        match readers {
            Readers::Everybody => READABLE,
            Readers::Administrators => ADMINS_ONLY,
        },
    )?;
    Ok(dir)
}

fn make(dir: &Path, access: &str) -> Result<()> {
    if std::fs::symlink_metadata(dir).is_err() {
        create_protected(dir, access)?;
    }
    if is_protected(dir) {
        return Ok(());
    }
    Err(Error::security(
        "protected folder",
        format!("{} can be changed by other programs", dir.display()),
    ))
}

/// A real file or folder that only administrators can change.
fn is_protected(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_symlink())
        && only_administrators_have(path, ANY_CHANGE)
}

/// Whether that is true of `dir` and of everything in it.
///
/// Each file is asked: whoever owns one could change it, no matter which
/// folder it lies in.
pub fn all_protected(dir: &Path) -> bool {
    if !is_protected(dir) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.into_iter().all(|entry| {
        entry.is_ok_and(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => all_protected(&entry.path()),
            Ok(_) => is_protected(&entry.path()),
            Err(_) => false,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::platform::is_elevated;

    #[test]
    fn the_folder_lies_where_only_administrators_can_make_one() {
        let dir = path("x").unwrap();
        let place = dir.parent().and_then(Path::parent).unwrap();
        assert!(only_administrators_have(place, ANY_CHANGE), "{place:?}");
    }

    #[test]
    fn a_folder_of_the_user_is_refused() {
        if is_elevated() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        assert!(make(root.path(), READABLE).is_err());
        assert!(!all_protected(root.path()));
        // Nor can one be made that looks like it.
        assert!(make(&root.path().join("new"), READABLE).is_err());
    }

    /// CI runs with administrator rights.
    #[test]
    fn what_administrators_put_there_counts_until_somebody_can_change_it() {
        if !is_elevated() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        for (name, access) in [("a", READABLE), ("b", ADMINS_ONLY)] {
            let dir = root.path().join(name);
            make(&dir, access).unwrap();
            make(&dir, access).expect("it is there already");
            std::fs::create_dir(dir.join("in")).unwrap();
            let file = dir.join("in").join("x.inf");
            std::fs::write(&file, "x").unwrap();
            assert!(all_protected(&dir), "{name}");

            // Everybody may change one file far down.
            let icacls = odysync_core::proc::system_directory()
                .unwrap()
                .join("icacls.exe");
            let status = std::process::Command::new(icacls)
                .arg(&file)
                .args(["/grant", "*S-1-5-32-545:(M)"])
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
            assert!(!all_protected(&dir), "{name}");
        }
    }
}
