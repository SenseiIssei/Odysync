//! Whether something on disk belongs to administrators alone.
//!
//! Read from the owner and the access list, not from what this process may do:
//! the user it runs for can have more rights than it has right now. What
//! cannot be read, or is not understood, is not protected.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, GetAce, INHERIT_ONLY_ACE,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};
use windows::core::{PCWSTR, PWSTR};

const SYSTEM: &str = "S-1-5-18";
const ADMINISTRATORS: &str = "S-1-5-32-544";
const TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

/// Everything that changes a file, or a directory and what lies in it.
///
/// Write, append (for a directory: add a file, add a directory), write
/// attributes of both kinds, delete, delete children, change the access list
/// or the owner, and the generic rights that contain them.
pub const ANY_CHANGE: u32 = REPLACE | 0x0002 | 0x0004 | 0x0010 | 0x0100;

/// What it takes to put something else in its place, or in the place of
/// something in it. Adding to it is not part of this: on most computers
/// everybody may make directories in `C:\`.
pub const REPLACE: u32 = 0x0040 | 0x0001_0000 | 0x0004_0000 | 0x0008_0000 | 0x5000_0000;

/// Whether Administrators or SYSTEM own `path`.
pub fn owned_by_administrators(path: &Path) -> bool {
    read(path).is_some_and(|s| s.owner == ADMINISTRATORS || s.owner == SYSTEM)
}

/// Whether nobody but SYSTEM, Administrators and Windows' own installer has
/// any of `rights` to `path`, or owns it and could take them.
pub fn only_administrators_have(path: &Path, rights: u32) -> bool {
    let trusted = |sid: &str| [SYSTEM, ADMINISTRATORS, TRUSTED_INSTALLER].contains(&sid);
    read(path).is_some_and(|s| {
        trusted(&s.owner)
            && s.allowed
                .iter()
                .all(|(sid, mask)| mask & rights == 0 || trusted(sid))
    })
}

struct Security {
    owner: String,
    /// Who is allowed what. What is denied is left out: that errs on the side
    /// of too many rights.
    allowed: Vec<(String, u32)>,
}

fn read(path: &Path) -> Option<Security> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut owner = PSID::default();
    let mut list: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the path ends in a zero, everything else is a live local. The
    // owner and the list lie in the descriptor, released after they were read.
    unsafe {
        let asked = GetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut list),
            None,
            &mut descriptor,
        );
        let security = (asked == ERROR_SUCCESS)
            .then(|| {
                Some(Security {
                    owner: text(owner)?,
                    allowed: allowed(list)?,
                })
            })
            .flatten();
        if !descriptor.0.is_null() {
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        }
        security
    }
}

/// `None` without a list, which means that everybody may do everything, and
/// for an entry of a kind that is not known.
///
/// # Safety
/// `list` must be null or a valid list.
unsafe fn allowed(list: *const ACL) -> Option<Vec<(String, u32)>> {
    const ALLOWED: u8 = 0;
    const DENIED: u8 = 1;
    /// Allowed under a condition, which counts as fulfilled. Begins alike.
    const ALLOWED_IF: u8 = 9;
    // SAFETY: Windows returns entries of the list by number, and the kinds
    // that are read begin with these fields.
    unsafe {
        let count = u32::from(list.as_ref()?.AceCount);
        let mut allowed = Vec::new();
        for i in 0..count {
            let mut entry = std::ptr::null_mut();
            GetAce(list, i, &mut entry).ok()?;
            let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
            let header = (*entry).Header;
            // Only for what will be made in it.
            if u32::from(header.AceFlags) & INHERIT_ONLY_ACE.0 != 0 {
                continue;
            }
            match header.AceType {
                ALLOWED | ALLOWED_IF => {
                    let sid = PSID((&raw mut (*entry).SidStart).cast());
                    allowed.push((text(sid)?, (*entry).Mask));
                }
                DENIED => {}
                _ => return None,
            }
        }
        Some(allowed)
    }
}

/// # Safety
/// `sid` must be null or a valid identifier.
unsafe fn text(sid: PSID) -> Option<String> {
    if sid.0.is_null() {
        return None;
    }
    let mut text = PWSTR::null();
    // SAFETY: the string Windows allocates is copied before it is released.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        let copied = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        copied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_own_files_are_protected() {
        let system = crate::proc::system_directory().unwrap();
        for path in [
            system.clone(),
            system.join("msiexec.exe"),
            "C:\\Program Files".into(),
        ] {
            assert!(only_administrators_have(&path, ANY_CHANGE), "{path:?}");
        }
        assert!(only_administrators_have(Path::new("C:\\"), REPLACE));
    }

    #[test]
    fn what_everybody_may_add_to_is_not_protected() {
        // Made by Windows itself, so the owner alone says too little.
        let public = Path::new(r"C:\Users\Public\Documents");
        assert!(!only_administrators_have(public, ANY_CHANGE));
    }

    #[test]
    fn what_is_not_there_is_not_protected() {
        let missing = Path::new(r"C:\odysync-no-such-thing");
        assert!(!only_administrators_have(missing, REPLACE));
        assert!(!owned_by_administrators(missing));
    }

    #[test]
    fn a_list_that_was_never_set_protects_nothing() {
        // SAFETY: null is allowed.
        assert!(unsafe { allowed(std::ptr::null()) }.is_none());
    }

    #[test]
    fn a_file_of_this_user_is_not_protected() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x");
        std::fs::write(&file, "x").unwrap();
        // The user has rights to the folder for temporary files, whoever owns
        // what an administrator makes in it.
        if !crate::platform::is_elevated() {
            assert!(!owned_by_administrators(&file));
            assert!(!only_administrators_have(&file, ANY_CHANGE));
        }
    }
}
