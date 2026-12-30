//! The OS's own list of installed programs.
//!
//! On Windows that is the `Uninstall` key in three places: the 64-bit and
//! 32-bit views of `HKEY_LOCAL_MACHINE` (machine-wide installs) and
//! `HKEY_CURRENT_USER` (per-user installs). It is the same list Settings →
//! Apps shows, read directly — no winget, no WMI (`Win32_Product` is famously
//! slow and triggers an MSI consistency check on every package it touches).

use std::path::{Path, PathBuf};

use super::catalog::InstalledApp;
#[cfg(windows)]
use super::catalog::{Scope, Technology};

/// The CPU architecture of the machine, as the catalog spells it.
///
/// Not `std::env::consts::ARCH`, which is the architecture this *binary* was
/// built for: an x64 build running under emulation on an ARM64 machine would
/// otherwise conclude the machine is x64.
#[cfg(windows)]
pub fn machine_arch() -> &'static str {
    // A 32-bit process on 64-bit Windows sees its own arch in
    // PROCESSOR_ARCHITECTURE and the machine's in PROCESSOR_ARCHITEW6432.
    let raw = std::env::var("PROCESSOR_ARCHITEW6432")
        .or_else(|_| std::env::var("PROCESSOR_ARCHITECTURE"))
        .unwrap_or_default();
    arch_from_processor_architecture(&raw)
}

/// Map Windows' `PROCESSOR_ARCHITECTURE` spelling onto the catalog's.
pub fn arch_from_processor_architecture(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "ARM64" => "arm64",
        "X86" => "x86",
        // AMD64, and anything unrecognised: x64 is by far the common case,
        // and an asset that does not exist for it is simply not offered.
        _ => "x64",
    }
}

/// The directory a program lives in, from whatever the uninstall entry offers.
///
/// `InstallLocation` is optional and frequently empty — Notepad++ leaves it
/// blank — so the folder of `DisplayIcon` or of the uninstaller is the next
/// best answer. Both can carry quotes and a `,0` icon index.
pub fn install_dir_from(
    install_location: Option<&str>,
    display_icon: Option<&str>,
    uninstall_string: Option<&str>,
) -> Option<PathBuf> {
    if let Some(loc) = install_location.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(loc.trim_matches('"')));
    }
    for raw in [display_icon, uninstall_string].into_iter().flatten() {
        if let Some(exe) = executable_path(raw)
            && let Some(parent) = Path::new(&exe).parent()
            && parent.components().count() > 1
        {
            return Some(parent.to_path_buf());
        }
    }
    None
}

/// The architecture of a program that is listed in the 32-bit view.
///
/// The view tells what the *installer* was. NSIS builds 32-bit installers, and
/// those of OBS Studio and HandBrake put a 64-bit program on the disk. Taken
/// for 32-bit ones, they had no matching download and were never updated.
///
/// So the program itself is asked, and the folder where it cannot be. Nothing
/// is read for what lives in the 32-bit program folder, which is most of them.
///
/// Bundles of several packages are always listed here, and their icon is that
/// of the bundle in Windows' package cache. It says nothing about the program:
/// Moonlight, a 64-bit one, was never updated for it. A bundle chooses what
/// fits this computer.
#[cfg_attr(not(windows), allow(dead_code))]
fn arch_in_32bit_view(
    install_dir: Option<&Path>,
    display_icon: Option<&str>,
    folders: &ProgramFolders,
    native: &'static str,
) -> &'static str {
    let within = |folder: &Option<PathBuf>| match (install_dir, folder) {
        (Some(dir), Some(folder)) => is_within(dir, folder),
        _ => false,
    };
    if within(&folders.x86) {
        return "x86";
    }
    let icon = display_icon.and_then(executable_path);
    if icon
        .as_deref()
        .is_some_and(|path| path.to_ascii_lowercase().contains(r"\package cache\"))
    {
        return native;
    }
    let program = icon
        // The uninstaller is as 32-bit as the installer that wrote it.
        .filter(|path| !path.to_ascii_lowercase().contains("unins"));
    if let Some(arch) = program.and_then(|p| arch_of_executable(Path::new(&p))) {
        return arch;
    }
    if within(&folders.native) {
        native
    } else {
        "x86"
    }
}

/// Where Windows puts programs, by architecture.
struct ProgramFolders {
    native: Option<PathBuf>,
    x86: Option<PathBuf>,
}

/// Whether `path` is in `folder`, whatever the case of either.
fn is_within(path: &Path, folder: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(folder))
}

/// What a program file says it was built for.
fn arch_of_executable(path: &Path) -> Option<&'static str> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = std::fs::File::open(path).ok()?;
    let mut dos = [0u8; 0x40];
    file.read_exact(&mut dos).ok()?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let header = u32::from_le_bytes(dos[0x3c..0x40].try_into().ok()?);
    file.seek(SeekFrom::Start(header.into())).ok()?;
    let mut pe = [0u8; 6];
    file.read_exact(&mut pe).ok()?;
    if &pe[..4] != b"PE\0\0" {
        return None;
    }
    match u16::from_le_bytes([pe[4], pe[5]]) {
        0x8664 => Some("x64"),
        0xaa64 => Some("arm64"),
        0x014c => Some("x86"),
        _ => None,
    }
}

/// The executable path at the start of a command line or icon reference.
pub(crate) fn executable_path(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix('"') {
        return rest.split('"').next().map(str::to_string);
    }
    // Unquoted: up to ".exe", then drop an icon index such as ",0".
    let lower = raw.to_ascii_lowercase();
    let end = lower.find(".exe").map(|i| i + 4)?;
    // `MsiExec.exe /X{GUID}` names the Windows Installer, not the program.
    let path = &raw[..end];
    if path.to_ascii_lowercase().ends_with("msiexec.exe") {
        return None;
    }
    Some(path.to_string())
}

#[cfg(windows)]
pub fn installed_apps() -> Vec<InstalledApp> {
    use winreg::RegKey;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };

    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let native = machine_arch();
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let folders = ProgramFolders {
        native: folder("ProgramW6432"),
        x86: folder("ProgramFiles(x86)"),
    };

    let views: [(RegKey, u32, Scope, &'static str); 3] = [
        (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_64KEY,
            Scope::Machine,
            native,
        ),
        (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_WOW64_32KEY,
            Scope::Machine,
            "x86",
        ),
        // Per-user installs carry no architecture in their location; the
        // machine's own is the right default, and the catalog only offers an
        // asset that exists for it.
        (RegKey::predef(HKEY_CURRENT_USER), 0, Scope::User, native),
    ];

    let mut out: Vec<InstalledApp> = Vec::new();
    for (hive, view, scope, arch) in views {
        let Ok(root) = hive.open_subkey_with_flags(UNINSTALL, KEY_READ | view) else {
            continue;
        };
        for key_name in root.enum_keys().flatten() {
            let Ok(key) = root.open_subkey_with_flags(&key_name, KEY_READ | view) else {
                continue;
            };
            let s = |name: &str| -> Option<String> {
                key.get_value::<String, _>(name)
                    .ok()
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            };
            let d = |name: &str| -> Option<u32> { key.get_value::<u32, _>(name).ok() };

            let Some(display_name) = s("DisplayName") else {
                continue;
            };
            // Components, patches and updates hang off a parent product and
            // are not separately updatable programs.
            if d("SystemComponent") == Some(1)
                || s("ParentKeyName").is_some()
                || matches!(
                    s("ReleaseType").as_deref(),
                    Some("Update" | "Hotfix" | "Security Update")
                )
            {
                continue;
            }

            let technology = if d("WindowsInstaller") == Some(1) {
                Technology::Msi
            } else if key_name.to_ascii_lowercase().ends_with("_is1") {
                Technology::Inno
            } else if s("BundleCachePath").is_some() {
                Technology::Burn
            } else {
                Technology::Other
            };

            let install_dir = install_dir_from(
                s("InstallLocation").as_deref(),
                s("DisplayIcon").as_deref(),
                s("UninstallString").as_deref(),
            );

            let arch = if view == KEY_WOW64_32KEY {
                let icon = s("DisplayIcon");
                arch_in_32bit_view(install_dir.as_deref(), icon.as_deref(), &folders, native)
            } else {
                arch
            };

            out.push(InstalledApp {
                display_name,
                display_version: s("DisplayVersion"),
                publisher: s("Publisher"),
                scope,
                arch,
                technology,
                install_dir,
                uninstall: s("UninstallString"),
            });
        }
    }

    // On 32-bit Windows both HKLM views are the same key; drop the echo.
    out.sort_by(|a, b| {
        (a.display_name.as_str(), a.scope.as_str())
            .cmp(&(b.display_name.as_str(), b.scope.as_str()))
    });
    out.dedup_by(|a, b| {
        a.display_name == b.display_name
            && a.scope == b.scope
            && a.display_version == b.display_version
            && a.install_dir == b.install_dir
    });
    out
}

/// No inventory source is implemented for this platform yet; its own package
/// managers (apt, dnf, Homebrew…) already cover installed software there.
#[cfg(not(windows))]
pub fn installed_apps() -> Vec<InstalledApp> {
    Vec::new()
}

/// Full paths of every running executable this user can see.
///
/// Used to refuse updating a program that is open: an installer that cannot
/// replace a locked file either fails half-way or, worse, schedules the
/// replacement for the next reboot and reports success now.
///
/// An error, not an empty list, when the question could not be answered:
/// "nothing is running" is what lets an installer start.
#[cfg(windows)]
pub async fn running_executables() -> odysync_core::error::Result<Vec<PathBuf>> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let unknown = super::refusal::running_unknown;
    let mut running = Vec::new();
    // The longest path Windows has, once for all of them.
    let mut buffer = vec![0u16; 32_768];
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is closed below, and `entry` has its size set.
    let end = unsafe {
        let list =
            CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| unknown(e.to_string()))?;
        let mut more = Process32FirstW(list, &mut entry);
        while more.is_ok() {
            running.extend(executable_of(entry.th32ProcessID, &mut buffer));
            more = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
        more
    };
    // A list that broke off is not a list.
    if let Err(e) = end
        && e.code() != ERROR_NO_MORE_FILES.to_hresult()
    {
        return Err(unknown(e.to_string()));
    }
    // This process is always in its own list.
    if running.is_empty() {
        return Err(unknown("the list is empty".into()));
    }
    Ok(running)
}

/// The file a process was started from. `None` for one that has just ended and
/// for the few Windows shows nobody, such as its own protected ones.
#[cfg(windows)]
fn executable_of(pid: u32, path: &mut [u16]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };

    let mut len = path.len() as u32;
    // SAFETY: the handle is closed right after its only use, and `len` is the
    // size of the buffer it goes with.
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        read
    };
    read.ok()?;
    let path = path.get(..len as usize).filter(|p| !p.is_empty())?;
    Some(std::ffi::OsString::from_wide(path).into())
}

/// The first running executable whose path ends in one of `suffixes`.
///
/// For programs whose uninstall entry does not say where they live, which is
/// true of most Windows Installer packages.
pub fn running_named<'a>(suffixes: &[String], running: &'a [PathBuf]) -> Option<&'a PathBuf> {
    running.iter().find(|exe| {
        let exe = exe.to_string_lossy().to_ascii_lowercase();
        suffixes
            .iter()
            .any(|s| exe.ends_with(&format!("\\{}", s.to_ascii_lowercase())))
    })
}

/// The first running executable whose path contains one of `parts`: the
/// updater a program brings along, which lives in a folder of its own.
pub fn running_through<'a>(parts: &[String], running: &'a [PathBuf]) -> Option<&'a PathBuf> {
    running.iter().find(|exe| {
        let exe = exe.to_string_lossy().to_ascii_lowercase();
        parts.iter().any(|p| exe.contains(&p.to_ascii_lowercase()))
    })
}

/// `dir` and, where it leads elsewhere, the folder it really is.
///
/// Windows names a running program by its real path. One on a drive made with
/// `subst`, or behind a junction, would otherwise count as closed.
pub fn folders_of(dir: &Path) -> Vec<PathBuf> {
    let mut folders = vec![dir.to_path_buf()];
    if let Ok(real) = std::fs::canonicalize(dir) {
        let text = real.to_string_lossy();
        let real = match text.strip_prefix(r"\\?\UNC\") {
            Some(share) => PathBuf::from(format!(r"\\{share}")),
            None => PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text)),
        };
        if real != dir {
            folders.push(real);
        }
    }
    folders
}

/// The first running executable inside `dir`, if any.
pub fn running_inside<'a>(dir: &Path, running: &'a [PathBuf]) -> Option<&'a PathBuf> {
    running
        .iter()
        .find(|exe| odysync_core::cleanup::is_within(dir, exe) && exe.as_path() != dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_running_by_the_end_of_its_path() {
        let running = vec![
            PathBuf::from(r"C:\Program Files\Microsoft VS Code\node.exe"),
            PathBuf::from(r"C:\Program Files\NodeJS\Node.exe"),
            PathBuf::from(r"C:\tools\notgh.exe"),
        ];
        let hit = |s: &str| running_named(&[s.to_string()], &running).cloned();
        assert_eq!(hit(r"nodejs\node.exe"), Some(running[1].clone()));
        assert_eq!(hit("gh.exe"), None, "a longer name is another program");
        assert_eq!(hit("notgh.exe"), Some(running[2].clone()));
        assert_eq!(running_named(&[], &running), None);
    }

    #[test]
    fn the_updater_of_a_program_is_found_whatever_its_version() {
        let running = vec![
            PathBuf::from(r"C:\Program Files\Google\Play Games Services\1\Service.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\GoogleUpdater\160.0.8193.0\updater.exe"),
        ];
        let own = vec![r"\google\googleupdater\".to_string()];
        assert_eq!(running_through(&own, &running), Some(&running[1]));
        assert_eq!(running_through(&own, &running[..1]), None);
        assert_eq!(running_through(&[], &running), None);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn the_running_programs_can_be_listed() {
        let running = running_executables().await.expect("list");
        assert!(running.len() > 1);
        let own = std::env::current_exe().unwrap();
        let found = |dir: &Path| {
            let folders = folders_of(dir);
            folders
                .iter()
                .any(|d| running_inside(d, &running).is_some())
        };
        let folder = own.parent().unwrap();
        assert!(found(folder), "this test is running, and from there");

        // The same folder by another name, as with `subst`.
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, folder])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        assert!(running_inside(&link, &running).is_none());
        assert!(found(&link));
        std::fs::remove_dir(&link).unwrap();
    }

    #[test]
    fn processor_architecture_is_mapped_to_catalog_names() {
        assert_eq!(arch_from_processor_architecture("AMD64"), "x64");
        assert_eq!(arch_from_processor_architecture("ARM64"), "arm64");
        assert_eq!(arch_from_processor_architecture("x86"), "x86");
        assert_eq!(arch_from_processor_architecture(""), "x64");
    }

    #[cfg(windows)]
    #[test]
    fn the_install_dir_falls_back_to_the_icon_then_the_uninstaller() {
        assert_eq!(
            install_dir_from(Some(r"C:\Program Files\Git\"), None, None),
            Some(PathBuf::from(r"C:\Program Files\Git\"))
        );
        // Notepad++ leaves InstallLocation empty.
        assert_eq!(
            install_dir_from(
                Some(""),
                Some(r"C:\Program Files\Notepad++\notepad++.exe,0"),
                None
            ),
            Some(PathBuf::from(r"C:\Program Files\Notepad++"))
        );
        assert_eq!(
            install_dir_from(
                None,
                None,
                Some(r#""C:\Program Files\Notepad++\uninstall.exe" /S"#)
            ),
            Some(PathBuf::from(r"C:\Program Files\Notepad++"))
        );
        // An MSI's uninstall string names msiexec, which is not the program.
        assert_eq!(
            install_dir_from(
                None,
                None,
                Some("MsiExec.exe /X{B268D2DF-B30F-4883-8866-22B3CFCC2387}")
            ),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_running_program_inside_the_install_dir_is_found() {
        let running = vec![
            PathBuf::from(r"C:\Windows\explorer.exe"),
            PathBuf::from(r"C:\Program Files\Notepad++\notepad++.exe"),
        ];
        assert_eq!(
            running_inside(Path::new(r"C:\Program Files\Notepad++"), &running),
            Some(&running[1])
        );
        assert_eq!(
            running_inside(Path::new(r"C:\Program Files\Git"), &running),
            None
        );
        // A sibling directory sharing a prefix is not inside.
        assert_eq!(
            running_inside(Path::new(r"C:\Program Files\Notepad"), &running),
            None
        );
    }

    /// A file that is nothing but the header of a program for `machine`.
    #[cfg(windows)]
    fn program(dir: &Path, name: &str, machine: u16) -> String {
        let mut bytes = vec![0u8; 0x40];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c] = 0x40;
        bytes.extend(b"PE\0\0");
        bytes.extend(machine.to_le_bytes());
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[cfg(windows)]
    #[test]
    fn a_32bit_installer_does_not_make_a_32bit_program() {
        let elsewhere = tempfile::tempdir().unwrap();
        let folders = ProgramFolders {
            native: Some(r"C:\Program Files".into()),
            x86: Some(r"C:\Program Files (x86)".into()),
        };
        let arch = |dir: &str, icon: Option<&str>| {
            arch_in_32bit_view(Some(Path::new(dir)), icon, &folders, "x64")
        };

        // OBS Studio and HandBrake: nothing to read here, the folder decides.
        assert_eq!(arch(r"C:\Program Files\obs-studio", None), "x64");
        assert_eq!(arch(r"c:\program files\HandBrake", None), "x64");
        assert_eq!(arch(r"C:\Program Files (x86)\Old", None), "x86");

        // Moonlight: a bundle, listed with an icon in the package cache.
        let cache = r"C:\ProgramData\Package Cache\{0b1}";
        let icon = format!(r"{cache}\MoonlightSetup.exe,0");
        assert_eq!(arch(cache, Some(&icon)), "x64");
        assert_eq!(arch(r"C:\Program Files (x86)\Old", Some(&icon)), "x86");

        // Anywhere else only the program knows.
        let dir = elsewhere.path();
        let at = dir.to_string_lossy();
        let new = program(dir, "new.exe", 0x8664);
        let old = program(dir, "old.exe", 0x014c);
        let uninstaller = program(dir, "uninstall.exe", 0x8664);
        assert_eq!(arch(&at, Some(&format!("{new},0"))), "x64");
        assert_eq!(arch(&at, Some(&old)), "x86");
        assert_eq!(arch(&at, Some(&uninstaller)), "x86");
        assert_eq!(arch(&at, None), "x86");
        // A 32-bit program that was put among the 64-bit ones stays one.
        assert_eq!(arch(r"C:\Program Files\Odd", Some(&old)), "x86");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_is_no_program_has_no_architecture() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.exe");
        assert_eq!(arch_of_executable(&path), None);
        std::fs::write(&path, b"MZ").unwrap();
        assert_eq!(arch_of_executable(&path), None);
        std::fs::write(&path, [0u8; 200]).unwrap();
        assert_eq!(arch_of_executable(&path), None);
    }
}
