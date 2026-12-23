//! Moving a file of the user with administrator rights.
//!
//! The path was named by a scan, and every folder on it belongs to the user.
//! What it leads to can change at any moment. So the file is opened once,
//! Windows is asked where the opened file really lies, and from then on only
//! that open file is used and no path.

use std::ffi::OsString;
use std::fs::File;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED,
    FILE_RENAME_INFO, FileDispositionInfo, FileRenameInfo, GetFinalPathNameByHandleW,
    SetFileInformationByHandle,
};

use odysync_core::error::{Error, Result};

/// A file, held open.
pub struct Held {
    file: File,
    /// Where it lies, with every link on the way resolved.
    pub path: PathBuf,
}

/// Open `path` itself, not what it may point at.
pub fn hold(path: &Path) -> Result<Held> {
    let file = std::fs::OpenOptions::new()
        .access_mode(GENERIC_READ.0 | DELETE.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::security(
            "file quarantine",
            format!("{} is a link, not a file", path.display()),
        ));
    }
    let path = lies_at(&file)?;
    Ok(Held { file, path })
}

fn lies_at(file: &File) -> Result<PathBuf> {
    let mut buffer = vec![0u16; 32 * 1024];
    // SAFETY: the handle is open for as long as `file` lives, and the buffer
    // is passed with its length.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            HANDLE(file.as_raw_handle()),
            &mut buffer,
            FILE_NAME_NORMALIZED,
        )
    } as usize;
    if length == 0 || length > buffer.len() {
        return Err(std::io::Error::last_os_error().into());
    }
    let full = OsString::from_wide(&buffer[..length]);
    let text = full.to_string_lossy();
    // `\\?\UNC\...` keeps its prefix and is inside no folder that is allowed.
    Ok(match text.strip_prefix(r"\\?\") {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => plain.into(),
        _ => full.into(),
    })
}

impl Held {
    /// Move the file to `dest`, which must not exist. Returns whether a rename
    /// was enough; otherwise it was copied and then removed.
    pub fn move_to(mut self, dest: &Path) -> Result<bool> {
        if self.rename(dest).is_ok() {
            return Ok(true);
        }
        // Another drive.
        let mut copy = File::create_new(dest)?;
        std::io::copy(&mut self.file, &mut copy)?;
        let gone = FILE_DISPOSITION_INFO {
            DeleteFile: true.into(),
        };
        // SAFETY: `gone` is what this kind of information consists of.
        let removed = unsafe {
            SetFileInformationByHandle(
                HANDLE(self.file.as_raw_handle()),
                FileDispositionInfo,
                (&raw const gone).cast(),
                size_of_val(&gone) as u32,
            )
        };
        if let Err(e) = removed {
            drop(copy);
            let _ = std::fs::remove_file(dest);
            return Err(std::io::Error::from(e).into());
        }
        Ok(false)
    }

    fn rename(&self, dest: &Path) -> windows::core::Result<()> {
        let name: Vec<u16> = dest.as_os_str().encode_wide().collect();
        let bytes = size_of::<FILE_RENAME_INFO>() + size_of_val(name.as_slice());
        // Of `u64`, so that the structure is aligned.
        let mut buffer = vec![0u64; bytes.div_ceil(8)];
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // SAFETY: the buffer is zeroed, aligned, and large enough for the
        // structure with the name and a zero behind it.
        unsafe {
            (*info).FileNameLength = size_of_val(name.as_slice()) as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                (&raw mut (*info).FileName).cast::<u16>(),
                name.len(),
            );
            SetFileInformationByHandle(
                HANDLE(self.file.as_raw_handle()),
                FileRenameInfo,
                info.cast_const().cast(),
                bytes as u32,
            )
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A junction, which needs no rights to make.
    pub(in crate::security) fn junction(at: &Path, to: &Path) {
        let cmd = odysync_core::proc::system_directory()
            .unwrap()
            .join("cmd.exe");
        let status = std::process::Command::new(cmd)
            .args(["/d", "/c", "mklink", "/J"])
            .args([at, to])
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn real(dir: &tempfile::TempDir) -> PathBuf {
        let file = dir.path().join("marker");
        std::fs::write(&file, "").unwrap();
        let path = hold(&file).unwrap().path;
        path.parent().unwrap().to_path_buf()
    }

    #[test]
    fn a_file_is_moved() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.exe"), dir.path().join("b.quarantined"));
        std::fs::write(&from, "x").unwrap();
        assert!(hold(&from).unwrap().move_to(&to).unwrap());
        assert!(!from.exists());
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "x");
    }

    #[test]
    fn nothing_is_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.exe"), dir.path().join("b.quarantined"));
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        assert!(hold(&from).unwrap().move_to(&to).is_err());
        assert_eq!(std::fs::read_to_string(&from).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "old");
    }

    #[test]
    fn a_folder_that_leads_elsewhere_is_seen_through() {
        let dir = tempfile::tempdir().unwrap();
        let root = real(&dir);
        for name in ["allowed", "elsewhere"] {
            std::fs::create_dir(root.join(name)).unwrap();
        }
        std::fs::write(root.join("elsewhere").join("x.exe"), "x").unwrap();
        junction(&root.join("allowed").join("in"), &root.join("elsewhere"));

        let named = root.join("allowed").join("in").join("x.exe");
        let allowed = [root.join("allowed").display().to_string()];
        let check = super::super::remediate::check_quarantinable;
        check(&named.display().to_string(), &allowed).expect("the name alone looks right");

        let held = hold(&named).unwrap();
        assert_eq!(held.path, root.join("elsewhere").join("x.exe"));
        assert!(check(&held.path.display().to_string(), &allowed).is_err());
    }

    #[test]
    fn the_open_file_is_moved_whatever_its_path_leads_to_by_then() {
        let dir = tempfile::tempdir().unwrap();
        let root = real(&dir);
        let folder = root.join("folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("x.exe"), "meant").unwrap();
        let held = hold(&folder.join("x.exe")).unwrap();
        // The name now belongs to another file.
        std::fs::rename(folder.join("x.exe"), folder.join("old.exe")).unwrap();
        std::fs::write(folder.join("x.exe"), "other").unwrap();

        let to = root.join("kept");
        held.move_to(&to).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "meant");
        assert_eq!(
            std::fs::read_to_string(folder.join("x.exe")).unwrap(),
            "other"
        );
    }

    #[test]
    fn a_folder_is_not_a_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(hold(dir.path()).is_err());
    }
}
