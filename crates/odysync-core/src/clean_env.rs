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
    let mut variables = of_the_computer()?;
    let mut set = |name: &str, value: &OsStr| {
        variables.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        variables.push((name.into(), value.into()));
    };
    for (name, id) in [
        ("USERPROFILE", &FOLDERID_Profile),
        ("APPDATA", &FOLDERID_RoamingAppData),
        ("LOCALAPPDATA", &FOLDERID_LocalAppData),
    ] {
        if let Some(folder) = known_folder(id) {
            set(name, folder.as_os_str());
        }
    }
    set("TEMP", temp.as_os_str());
    set("TMP", temp.as_os_str());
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

fn known_folder(id: &GUID) -> Option<PathBuf> {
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
