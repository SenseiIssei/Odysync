//! The environment an installer with administrator rights gets.
//!
//! An elevated process inherits the variables of the user who started it, and
//! every program of that user can write them (`HKCU\Environment`). Some decide
//! what code runs: `COR_PROFILER` names a library every .NET program loads,
//! `PATH` where a helper is looked for, `TEMP` where an installer unpacks what
//! it then starts. So nothing is taken over. Windows is asked for the
//! variables of the computer, which only administrators can change.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::GUID;

use crate::error::Result;

/// The computer's variables, the user's folders as Windows knows them, and
/// `temp` for everything temporary.
pub fn for_installer(temp: &Path) -> Result<Vec<(OsString, OsString)>> {
    let mut variables = without_the_users()?;
    set(&mut variables, "TEMP", temp.as_os_str());
    set(&mut variables, "TMP", temp.as_os_str());
    Ok(variables)
}

/// Replace the variables of this process by the same ones, with the
/// computer's own directory for temporary files.
///
/// # Safety
/// No other thread may be running: this changes what all of them read.
pub unsafe fn enter() -> Result<()> {
    let variables = without_the_users()?;
    let old: Vec<_> = std::env::vars_os().map(|(name, _)| name).collect();
    // SAFETY: as promised by the caller.
    unsafe {
        for name in old {
            // `=C:` and its like are the shell's notes, no variables.
            if !name.as_encoded_bytes().starts_with(b"=") {
                std::env::remove_var(name);
            }
        }
        for (name, value) in variables {
            std::env::set_var(name, value);
        }
    }
    Ok(())
}

fn set(variables: &mut Vec<(OsString, OsString)>, name: &str, value: &OsStr) {
    variables.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
    variables.push((name.into(), value.into()));
}

/// The computer's variables and the user's folders as Windows knows them.
fn without_the_users() -> Result<Vec<(OsString, OsString)>> {
    let mut variables = of_the_computer()?;
    for (name, id) in [
        ("USERPROFILE", &FOLDERID_Profile),
        ("APPDATA", &FOLDERID_RoamingAppData),
        ("LOCALAPPDATA", &FOLDERID_LocalAppData),
    ] {
        if let Some(folder) = known_folder(id) {
            set(&mut variables, name, folder.as_os_str());
        }
    }
    Ok(variables)
}

fn of_the_computer() -> Result<Vec<(OsString, OsString)>> {
    let mut block = std::ptr::null_mut();
    let mut variables = Vec::new();
    // SAFETY: without a user Windows returns the computer's variables: strings
    // that each end in a zero, the last followed by an empty one. They are
    // copied before the block is released.
    unsafe {
        CreateEnvironmentBlock(&mut block, None, false).map_err(std::io::Error::from)?;
        let mut at = block.cast::<u16>().cast_const();
        while *at != 0 {
            let text = windows::core::PCWSTR(at);
            let line = text.as_wide();
            at = at.add(line.len() + 1);
            // From the second character on: `=C:=C:\dir` is a variable too.
            if let Some(eq) = line.iter().skip(1).position(|c| *c == u16::from(b'=')) {
                variables.push((
                    OsString::from_wide(&line[..eq + 1]),
                    OsString::from_wide(&line[eq + 2..]),
                ));
            }
        }
        let _ = DestroyEnvironmentBlock(block);
    }
    Ok(variables)
}

pub(crate) fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the string Windows allocates is copied before it is released.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let copied = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        Some(copied.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a process of its own, with one thread that matters.
    #[test]
    fn a_process_can_leave_the_users_variables_behind() {
        const MARK: &str = "ODYSYNC_TEST_ENTER";
        if std::env::var_os(MARK).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "clean_env::tests::a_process_can_leave_the_users_variables_behind",
                ])
                .env(MARK, "1")
                .env("PATH", r"C:\odysync-planted")
                .env("HTTPS_PROXY", "http://127.0.0.1:9")
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        // SAFETY: the only test of this process, and the thread that waits
        // for it reads no variables.
        unsafe { enter() }.unwrap();
        for gone in [MARK, "HTTPS_PROXY"] {
            assert_eq!(std::env::var_os(gone), None, "{gone}");
        }
        let get = |name: &str| std::env::var(name).unwrap().to_ascii_lowercase();
        assert!(!get("PATH").contains("planted"));
        let temp = Path::new(&get("SystemRoot")).join("temp");
        assert_eq!(Path::new(&get("TEMP")), temp);
        assert!(Path::new(&get("LOCALAPPDATA")).is_dir());
    }

    #[test]
    fn it_has_what_installers_need_and_the_given_temp() {
        let variables = for_installer(Path::new(r"X:\only here")).unwrap();
        let get = |name: &str| {
            let hits: Vec<_> = variables
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(name))
                .collect();
            assert_eq!(hits.len(), 1, "{name}: {hits:?}");
            PathBuf::from(&hits[0].1)
        };
        for folder in [
            "SystemRoot",
            "ProgramData",
            "ProgramFiles",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            assert!(get(folder).is_dir(), "{folder}: {:?}", get(folder));
        }
        assert!(!get("PATH").as_os_str().is_empty());
        assert_eq!(get("TEMP"), Path::new(r"X:\only here"));
        assert_eq!(get("TMP"), Path::new(r"X:\only here"));
    }
}
