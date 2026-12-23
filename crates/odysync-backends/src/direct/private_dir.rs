//! A download directory only administrators can write to.
//!
//! An installer that runs with administrator rights must not run from a
//! directory an ordinary process can write to; see
//! [`super::http::DownloadDir`]. The directory is created with its access list
//! in the same call, so there is no moment in which it is open, and under a
//! name nobody can guess, so it cannot be put in place beforehand: creating a
//! directory that already exists fails.

use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_ProgramData, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath};
use windows::core::{GUID, HSTRING, PCWSTR};

use odysync_core::error::{Error, Result};

const PREFIX: &str = "Odysync-download-";

/// Protected (nothing inherited): full control for Administrators and SYSTEM,
/// nothing for anyone else. Owned by Administrators, because an owner can
/// always change the list, and it could be the user otherwise.
pub(crate) const ADMINS_ONLY: &str = "O:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)";

/// Create a fresh directory for `label` under ProgramData.
pub fn create(label: &str) -> Result<PathBuf> {
    let root = known_folder(&FOLDERID_ProgramData)?;
    remove_leftovers(&root);
    create_in(&root, label)
}

/// Remove what a killed run left there.
pub fn remove_abandoned() {
    if let Ok(root) = known_folder(&FOLDERID_ProgramData) {
        remove_leftovers(&root);
    }
}

/// Everybody can make directories in ProgramData. Those others made are theirs.
fn remove_leftovers(root: &Path) {
    let ours = odysync_core::protected::owned_by_administrators;
    super::http::remove_leftovers(root, PREFIX, ours);
}

/// A folder as Windows knows it. Not `%ProgramData%` and the like: an elevated
/// process inherits the environment of the user who started it, and that user's
/// programs can point the variable at a folder of their own.
pub(crate) fn known_folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: the string Windows allocates is copied before it is released.
    unsafe {
        let path =
            SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).map_err(std::io::Error::from)?;
        let copied = path.to_string();
        CoTaskMemFree(Some(path.0 as *const _));
        copied
            .map(PathBuf::from)
            .map_err(|_| Error::Config("a folder of Windows has no readable path".into()))
    }
}

fn create_in(root: &Path, label: &str) -> Result<PathBuf> {
    let dir = root.join(name_for(label));
    create_protected(&dir, ADMINS_ONLY)?;
    Ok(dir)
}

fn name_for(label: &str) -> String {
    let label: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        .take(40)
        .collect();
    // `RandomState` is seeded by the operating system for every instance.
    let random = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    format!("{PREFIX}{label}-{random:016x}")
}

/// Create `dir` with the owner and access list `sddl` describes. Fails if it is
/// already there.
pub(crate) fn create_protected(dir: &Path, sddl: &str) -> Result<()> {
    let sddl = HSTRING::from(sddl);
    let path = HSTRING::from(dir.as_os_str());
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: every pointer is to a live local; the descriptor Windows
    // allocates is released below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
        .map_err(std::io::Error::from)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let created = CreateDirectoryW(PCWSTR(path.as_ptr()), Some(&attributes));
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        created.map_err(std::io::Error::from)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What an ordinary process may make: the same list, owned by the user.
    const NOT_OWNED: &str = "D:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)";

    /// The access list as Windows reports it, e.g. `D:PAI(A;OICI;FA;;;BA)...`.
    fn access_list(dir: &Path) -> String {
        let out = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!(
                    "(New-Object System.Security.AccessControl.DirectorySecurity \
                     '{}', 'Access').GetSecurityDescriptorSddlForm('Access')",
                    dir.display()
                ),
            ])
            .env_remove("PSModulePath")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn only_administrators_can_write_to_it() {
        use odysync_core::protected::{
            ANY_CHANGE, only_administrators_have, owned_by_administrators,
        };
        let root = tempfile::tempdir().unwrap();
        if odysync_core::platform::is_elevated() {
            // CI runs elevated: there the access list itself can be read.
            let dir = create_in(root.path(), "git-2.56.1").expect("create");
            let acl = access_list(&dir);
            assert!(acl.starts_with("D:P"), "nothing is inherited: {acl}");
            assert_eq!(acl.matches("(A;").count(), 2, "{acl}");
            assert!(acl.contains(";;;BA)") && acl.contains(";;;SY)"), "{acl}");
            assert!(owned_by_administrators(&dir));
            assert!(only_administrators_have(&dir, ANY_CHANGE));
        } else {
            // Nobody else can make one that looks like it.
            assert!(create_in(root.path(), "git-2.56.1").is_err());
            assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
            // This is the attack: an ordinary process of the same user puts a
            // library next to the installer.
            let dir = root.path().join("not-owned");
            create_protected(&dir, NOT_OWNED).unwrap();
            let err = std::fs::write(dir.join("version.dll"), b"evil").expect_err("refused");
            assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn the_place_for_downloads_is_windows_own_answer() {
        let root = known_folder(&FOLDERID_ProgramData).expect("ProgramData");
        assert!(root.is_absolute() && root.is_dir(), "{root:?}");
    }

    #[test]
    fn a_directory_that_is_already_there_is_not_used() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("planted");
        std::fs::create_dir(&dir).unwrap();
        assert!(create_protected(&dir, NOT_OWNED).is_err());
    }

    #[test]
    fn names_are_not_guessable_and_stay_inside_the_root() {
        let root = Path::new(r"C:\ProgramData");
        let (a, b) = (name_for(r"..\..\evil"), name_for(r"..\..\evil"));
        assert_ne!(a, b);
        assert_eq!(root.join(a).parent(), Some(root));
        let name = name_for("git-2.56.1");
        assert!(name.starts_with("Odysync-download-git-2.56.1-"), "{name}");
    }
}
