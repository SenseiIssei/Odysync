//! Startup entries on Windows: the `Run` keys and the Startup folders.
//!
//! An entry is switched the way Task Manager does it, by a mark next to it
//! under `StartupApproved`. The entry itself is never touched.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use odysync_core::changes::{StartupList, Step};
use odysync_core::error::{Error, Result};
use odysync_core::said::Said;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_BINARY};
use winreg::types::FromRegValue;
use winreg::{RegKey, RegValue};

use crate::orphans;
use crate::privacy;

use super::{Place, StartupItem, StartupSource, bad_name, gone, other_system, refused};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// What earlier versions of Odysync appended to a shortcut to switch it off.
const OLD_SUFFIX: &str = ".disabled";

/// The registry and folders the entries are in.
pub(super) struct Machine {
    user: RegKey,
    machine: RegKey,
    user_folder: Option<PathBuf>,
    common_folder: Option<PathBuf>,
    elevated: bool,
}

pub(super) fn here() -> Result<Machine> {
    use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};
    Ok(Machine {
        user: RegKey::predef(HKEY_CURRENT_USER),
        machine: RegKey::predef(HKEY_LOCAL_MACHINE),
        user_folder: known_folder(&FOLDERID_Startup),
        common_folder: known_folder(&FOLDERID_CommonStartup),
        elevated: odysync_core::platform::is_elevated(),
    })
}

pub(crate) fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: the returned string is ours, read once and then freed.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let read = path.to_string().ok();
        CoTaskMemFree(Some(path.as_ptr().cast()));
        read.map(PathBuf::from)
    }
}

/// A `Run` key that Windows goes through at sign-in.
struct RunKey {
    machine: bool,
    list: StartupList,
    key: &'static str,
    /// How the front-ends name it, and find it again.
    location: &'static str,
}

const RUN_KEYS: &[RunKey] = &[
    RunKey {
        machine: false,
        list: StartupList::Run,
        key: RUN,
        location: r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Run",
    },
    RunKey {
        machine: true,
        list: StartupList::Run,
        key: RUN,
        location: r"HKLM:\Software\Microsoft\Windows\CurrentVersion\Run",
    },
    RunKey {
        machine: true,
        list: StartupList::Run32,
        key: RUN32,
        location: r"HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
    },
];

/// Is an entry with this mark switched on? The lowest bit of the first byte
/// says so; without a mark it is on.
fn is_on(flag: Option<&[u8]>) -> bool {
    flag.and_then(<[u8]>::first).is_none_or(|b| b & 1 == 0)
}

/// The mark Task Manager would write: the state, and for an entry that is off
/// the moment it was switched off, in 100 ns since 1601.
fn flag_for(before: Option<&[u8]>, enable: bool) -> Vec<u8> {
    let kind = before.and_then(<[u8]>::first).copied().unwrap_or(0) | 2;
    let mut flag = vec![0u8; 12];
    if enable {
        flag[0] = kind & !1;
    } else {
        flag[0] = kind | 1;
        let since_1970 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let since_1601 = 116_444_736_000_000_000 + (since_1970.as_nanos() / 100) as u64;
        flag[4..].copy_from_slice(&since_1601.to_le_bytes());
    }
    flag
}

/// A name that stays inside the folder it is joined to.
pub(crate) fn is_plain_file_name(name: &str) -> bool {
    !name.contains([':', '/', '\\']) && Path::new(name).file_name() == Some(name.as_ref())
}

pub(crate) fn missing_is_none<T>(result: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Machine {
    fn hive(&self, machine: bool) -> &RegKey {
        if machine { &self.machine } else { &self.user }
    }

    fn folder(&self, machine: bool) -> Result<&Path> {
        let folder = if machine {
            &self.common_folder
        } else {
            &self.user_folder
        };
        folder
            .as_deref()
            .ok_or_else(|| refused("startup.noFolder", "Windows names no Startup folder."))
    }

    fn open(&self, machine: bool, key: &str) -> std::io::Result<Option<RegKey>> {
        missing_is_none(
            self.hive(machine)
                .open_subkey_with_flags(key, KEY_READ | KEY_WOW64_64KEY),
        )
    }

    fn flag(&self, machine: bool, list: StartupList, name: &str) -> Result<Option<Vec<u8>>> {
        let Some(key) = self.open(machine, &approved(list))? else {
            return Ok(None);
        };
        let Some(value) = missing_is_none(key.get_raw_value(name))? else {
            return Ok(None);
        };
        if value.vtype != REG_BINARY {
            let said = Said::new(
                "startup.foreignMark",
                "Whether {name} is on is not written down the way Windows does it.",
            );
            return Err(Error::Said(said.with("name", name)));
        }
        Ok(Some(value.bytes.to_vec()))
    }

    fn set_flag(
        &self,
        machine: bool,
        list: StartupList,
        name: &str,
        flag: Option<&[u8]>,
    ) -> Result<()> {
        let (key, _) = self.hive(machine).create_subkey_with_flags(
            approved(list),
            KEY_READ | winreg::enums::KEY_SET_VALUE | KEY_WOW64_64KEY,
        )?;
        match flag {
            Some(bytes) => key.set_raw_value(
                name,
                &RegValue {
                    bytes: bytes.to_vec().into(),
                    vtype: REG_BINARY,
                },
            )?,
            None => {
                missing_is_none(key.delete_value(name))?;
            }
        }
        Ok(())
    }

    pub(super) fn list(&self) -> Result<Vec<StartupItem>> {
        let mut items = Vec::new();
        for run in RUN_KEYS {
            let Some(key) = self.open(run.machine, run.key)? else {
                continue;
            };
            for value in key.enum_values() {
                let (name, value) = value?;
                let Ok(command) = String::from_reg_value(&value) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let flag = self.flag(run.machine, run.list, &name).unwrap_or_default();
                let program = program_of_command(&command, &|p| p.is_file());
                items.push(StartupItem {
                    label: None,
                    enabled: is_on(flag.as_deref()),
                    location: run.location.into(),
                    source: match run.list {
                        StartupList::Run32 => StartupSource::Run32,
                        _ => StartupSource::Run,
                    },
                    needs_admin: run.machine,
                    publisher: program.as_deref().and_then(company_of),
                    measured: None,
                    name,
                    command,
                });
            }
        }
        for machine in [false, true] {
            if let Ok(folder) = self.folder(machine) {
                self.list_folder(machine, folder, &mut items)?;
            }
        }
        Ok(items)
    }

    fn list_folder(
        &self,
        machine: bool,
        folder: &Path,
        items: &mut Vec<StartupItem>,
    ) -> Result<()> {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 2;
        let Some(entries) = missing_is_none(std::fs::read_dir(folder))? else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            // `desktop.ini`, which names the folder in the user's language.
            if meta.is_dir() || meta.file_attributes() & HIDDEN != 0 {
                continue;
            }
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            let name = file.strip_suffix(OLD_SUFFIX).unwrap_or(&file).to_string();
            let old = name != file;
            if old && folder.join(&name).exists() {
                continue;
            }
            let flag = self
                .flag(machine, StartupList::Folder, &name)
                .unwrap_or_default();
            let program = shortcut_target(&entry.path());
            items.push(StartupItem {
                label: Path::new(&name)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned()),
                command: program
                    .as_deref()
                    .unwrap_or(&entry.path())
                    .display()
                    .to_string(),
                location: folder.display().to_string(),
                enabled: !old && is_on(flag.as_deref()),
                source: StartupSource::Folder,
                needs_admin: machine,
                publisher: program.as_deref().and_then(company_of),
                measured: None,
                name,
            });
        }
        Ok(())
    }

    /// What switching this entry takes, and what to call it. No steps when it
    /// already is the way it should be.
    pub(super) fn steps_for(
        &self,
        name: &str,
        location: &str,
        enable: bool,
    ) -> Result<(String, Vec<Step>)> {
        let gone = || gone(name);
        let flag_step = |machine, list| -> Result<Option<Step>> {
            let before = self.flag(machine, list, name)?;
            Ok(
                (is_on(before.as_deref()) != enable).then(|| Step::StartupFlag {
                    machine,
                    list,
                    name: name.to_string(),
                    after: Some(flag_for(before.as_deref(), enable)),
                    before,
                }),
            )
        };

        if let Some(run) = RUN_KEYS
            .iter()
            .find(|run| run.location.eq_ignore_ascii_case(location))
        {
            let key = self.open(run.machine, run.key)?.ok_or_else(gone)?;
            missing_is_none(key.get_raw_value(name))?.ok_or_else(gone)?;
            let step = flag_step(run.machine, run.list)?;
            return Ok((name.to_string(), step.into_iter().collect()));
        }

        for machine in [false, true] {
            let Ok(folder) = self.folder(machine) else {
                continue;
            };
            if folder != Path::new(location) {
                continue;
            }
            if !is_plain_file_name(name) {
                return Err(bad_name(name));
            }
            let old = format!("{name}{OLD_SUFFIX}");
            let mut steps = Vec::new();
            if !folder.join(name).exists() {
                if !folder.join(&old).exists() {
                    return Err(gone());
                }
                if !enable {
                    return Ok((name.to_string(), steps));
                }
                steps.push(Step::StartupRename {
                    machine,
                    from: old,
                    to: name.to_string(),
                });
            }
            steps.extend(flag_step(machine, StartupList::Folder)?);
            let label = Path::new(name).file_stem().unwrap_or_default();
            return Ok((label.to_string_lossy().into_owned(), steps));
        }
        let said = Said::new(
            "startup.unknownPlace",
            "No startup entries are kept in {path}.",
        );
        Err(Error::Said(said.with("path", location)))
    }

    fn rename(&self, machine: bool, from: &str, to: &str) -> Result<()> {
        if let Some(bad) = [from, to]
            .into_iter()
            .find(|name| !is_plain_file_name(name))
        {
            return Err(bad_name(bad));
        }
        let folder = self.folder(machine)?;
        // `rename` would replace it.
        if folder.join(to).exists() {
            let said = Said::new("startup.exists", "{name} already exists.");
            return Err(Error::Said(said.with("name", to)));
        }
        odysync_core::files::rename(&folder.join(from), &folder.join(to), false)
    }
}

fn approved(list: StartupList) -> String {
    let list = match list {
        StartupList::Run => "Run",
        StartupList::Run32 => "Run32",
        StartupList::Folder => "StartupFolder",
    };
    format!(r"{APPROVED}\{list}")
}

impl Place for Machine {
    fn is_as_left(&self, step: &Step) -> Result<bool> {
        match step {
            Step::StartupFlag {
                machine,
                list,
                name,
                after,
                ..
            } => Ok(self.flag(*machine, *list, name)? == *after),
            Step::StartupRename { machine, from, to } => {
                let folder = self.folder(*machine)?;
                Ok(is_plain_file_name(from)
                    && is_plain_file_name(to)
                    && folder.join(to).exists()
                    && !folder.join(from).exists())
            }
            Step::Shortcut { .. } | Step::UninstallEntry { .. } => {
                orphans::place().is_as_left(step)
            }
            Step::Privacy { .. } => privacy::place().is_as_left(step),
            _ => Err(other_system()),
        }
    }

    fn make(&self, step: &Step) -> Result<()> {
        match step {
            Step::StartupFlag {
                machine,
                list,
                name,
                after,
                ..
            } => self.set_flag(*machine, *list, name, after.as_deref()),
            Step::StartupRename { machine, from, to } => self.rename(*machine, from, to),
            Step::Shortcut { .. } | Step::UninstallEntry { .. } => orphans::place().make(step),
            Step::Privacy { .. } => privacy::place().make(step),
            _ => Err(other_system()),
        }
    }

    fn unmake(&self, step: &Step) -> Result<()> {
        match step {
            Step::StartupFlag {
                machine,
                list,
                name,
                before,
                ..
            } => self.set_flag(*machine, *list, name, before.as_deref()),
            Step::StartupRename { machine, from, to } => self.rename(*machine, to, from),
            Step::Shortcut { .. } | Step::UninstallEntry { .. } => orphans::place().unmake(step),
            Step::Privacy { .. } => privacy::place().unmake(step),
            _ => Err(other_system()),
        }
    }

    fn allows(&self, step: &Step) -> bool {
        match step {
            Step::StartupFlag { machine, .. } | Step::StartupRename { machine, .. } => {
                self.elevated || !machine
            }
            Step::Shortcut { .. } | Step::UninstallEntry { .. } => orphans::place().allows(step),
            Step::Privacy { .. } => privacy::place().allows(step),
            _ => false,
        }
    }
}

// ── What an entry starts ────────────────────────────────────────────────────

/// Fill in `%NAME%`. A name that is not set stays as it is, like in Windows.
pub(crate) fn expand(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%') {
            Some((name, tail)) if std::env::var_os(name).is_some() => {
                out.push_str(&std::env::var(name).unwrap_or_default());
                rest = tail;
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The program a command line starts. Without quotes a path with spaces can
/// end at any of them, so the first one that is a file counts, as in Windows.
fn program_in(command: &str, is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        let path = PathBuf::from(quoted.split('"').next()?);
        return is_file(&path).then_some(path);
    }
    command
        .match_indices(' ')
        .map(|(end, _)| end)
        .chain([command.len()])
        .map(|end| &command[..end])
        .flat_map(|path| [PathBuf::from(path), PathBuf::from(format!("{path}.exe"))])
        .find(|path| path.is_absolute() && is_file(path))
}

/// The program a `Run` value starts, with its variables filled in.
pub(super) fn program_of_command(
    command: &str,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    program_in(&expand(command), is_file)
}

/// The file a shortcut leads to. It is read, never looked for: that would
/// change the shortcut.
fn shortcut_target(link: &Path) -> Option<PathBuf> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink};
    use windows::core::{HSTRING, Interface};

    if !link
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        return Some(link.to_path_buf());
    }
    // SAFETY: plain COM calls on objects that live until the end of the inner
    // block; COM is only closed when this call opened it.
    let target = unsafe {
        let opened = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let target = (|| {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = shell.cast()?;
            file.Load(&HSTRING::from(link), STGM_READ)?;
            let mut path = [0u16; 1024];
            shell.GetPath(&mut path, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
            let end = path.iter().position(|c| *c == 0).unwrap_or(path.len());
            windows::core::Result::Ok(String::from_utf16_lossy(&path[..end]))
        })();
        if opened {
            CoUninitialize();
        }
        target
    };
    let target = PathBuf::from(expand(&target.ok()?));
    target.is_file().then_some(target)
}

/// The company a program names in its own version details. Its own claim: only
/// a signature proves it.
pub(super) fn company_of(program: &Path) -> Option<String> {
    version_details(program, &["CompanyName"]).pop()
}

/// What a program says about itself under these names, without those it does
/// not have.
pub(crate) fn version_details(program: &Path, names: &[&str]) -> Vec<String> {
    read_details(program, names).unwrap_or_default()
}

fn read_details(program: &Path, names: &[&str]) -> Option<Vec<String>> {
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::core::HSTRING;

    let program = HSTRING::from(program);
    // SAFETY: `data` has the size Windows asked for and outlives every pointer
    // into it; both lengths come from the same calls as their pointers.
    unsafe {
        let size = GetFileVersionInfoSizeW(&program, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&program, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |what: &str| {
            let mut found = std::ptr::null_mut();
            let mut length = 0u32;
            VerQueryValueW(
                data.as_ptr().cast(),
                &HSTRING::from(what),
                &mut found,
                &mut length,
            )
            .as_bool()
            .then_some((found.cast::<u16>().cast_const(), length as usize))
            .filter(|(found, length)| !found.is_null() && *length > 0)
        };
        let (language, bytes) = query(r"\VarFileInfo\Translation")?;
        if bytes < 4 {
            return None;
        }
        let (language, codepage) = (language.read_unaligned(), language.add(1).read_unaligned());
        let texts = names.iter().filter_map(|name| {
            let (text, length) = query(&format!(
                r"\StringFileInfo\{language:04x}{codepage:04x}\{name}"
            ))?;
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            let text = text.trim_end_matches('\0').trim();
            (!text.is_empty()).then(|| text.to_string())
        });
        Some(texts.collect())
    }
}

#[cfg(test)]
mod tests {
    use odysync_core::changes::ChangeLog;

    use super::super::{carry_out, put_back, switched, view};
    use super::*;

    /// A stand-in for the machine: a registry key that exists only for this
    /// test, and folders that do.
    struct Fake {
        machine: Machine,
        log: ChangeLog,
        dir: tempfile::TempDir,
        key: String,
    }

    impl Fake {
        fn new(elevated: bool) -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let key = format!(
                r"Software\OdysyncTest-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            );
            let dir = tempfile::tempdir().unwrap();
            let root = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(&key)
                .unwrap()
                .0;
            let folder = |name: &str| {
                let folder = dir.path().join(name);
                std::fs::create_dir(&folder).unwrap();
                Some(folder)
            };
            Self {
                machine: Machine {
                    user: root.create_subkey("user").unwrap().0,
                    machine: root.create_subkey("machine").unwrap().0,
                    user_folder: folder("user"),
                    common_folder: folder("common"),
                    elevated,
                },
                log: ChangeLog::at(dir.path().join("changes.json")),
                dir,
                key,
            }
        }

        fn add(&self, machine: bool, key: &str, name: &str) {
            let (key, _) = self.machine.hive(machine).create_subkey(key).unwrap();
            key.set_value(name, &format!(r#""C:\nowhere\{name}.exe" --quiet"#))
                .unwrap();
        }

        fn switch(&self, name: &str, location: &str, enable: bool) -> Result<()> {
            let (label, steps) = self.machine.steps_for(name, location, enable)?;
            carry_out(&self.log, &self.machine, switched(&label, enable), steps)
        }

        fn is_on(&self, name: &str) -> bool {
            let items = self.machine.list().unwrap();
            items.iter().find(|i| i.name == name).unwrap().enabled
        }

        fn flag(&self, name: &str) -> Option<Vec<u8>> {
            self.machine.flag(false, StartupList::Run, name).unwrap()
        }

        fn last(&self) -> String {
            self.log.entries().unwrap().last().unwrap().id.clone()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            assert!(self.key.starts_with(r"Software\OdysyncTest-"));
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.key);
        }
    }

    const USER: &str = RUN_KEYS[0].location;

    #[test]
    fn every_place_is_listed_with_its_state() {
        let fake = Fake::new(false);
        fake.add(false, RUN, "mine");
        fake.add(true, RUN, "everyone");
        fake.add(true, RUN32, "old");
        std::fs::write(fake.dir.path().join("user").join("a.lnk"), b"x").unwrap();
        std::fs::write(fake.dir.path().join("common").join("b.cmd"), b"x").unwrap();
        // 06 and 07 are seen as well as 02 and 03.
        for (machine, list, name, first) in [
            (true, StartupList::Run, "everyone", 6),
            (true, StartupList::Run32, "old", 7),
            (false, StartupList::Folder, "a.lnk", 3),
        ] {
            fake.machine
                .set_flag(machine, list, name, Some(&[first, 0]))
                .unwrap();
        }

        let mut seen: Vec<_> = fake
            .machine
            .list()
            .unwrap()
            .into_iter()
            .map(|i| (i.name, i.source, i.needs_admin, i.enabled))
            .collect();
        seen.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            seen,
            [
                ("a.lnk".into(), StartupSource::Folder, false, false),
                ("b.cmd".into(), StartupSource::Folder, true, true),
                ("everyone".into(), StartupSource::Run, true, true),
                ("mine".into(), StartupSource::Run, false, true),
                ("old".into(), StartupSource::Run32, true, false),
            ]
        );
    }

    #[test]
    fn switching_off_only_sets_the_mark_and_can_be_undone() {
        let fake = Fake::new(false);
        fake.add(false, RUN, "app");
        let command = || fake.machine.list().unwrap()[0].command.clone();
        let before = command();

        fake.switch("app", USER, false).unwrap();
        assert!(!fake.is_on("app"));
        assert_eq!(command(), before);
        let flag = fake.flag("app").unwrap();
        assert_eq!((flag.len(), flag[0]), (12, 3));
        let when = u64::from_le_bytes(flag[4..].try_into().unwrap());
        // Between 2025 and 2100.
        assert!((133_800_000_000_000_000..157_500_000_000_000_000).contains(&when));

        put_back(&fake.log, &fake.machine, &fake.last(), false).unwrap();
        assert!(fake.is_on("app"));
        assert_eq!(fake.flag("app"), None, "there was no mark before");
        assert!(put_back(&fake.log, &fake.machine, &fake.last(), false).is_err());
    }

    #[test]
    fn undoing_restores_the_very_bytes() {
        let fake = Fake::new(false);
        fake.add(false, RUN, "app");
        let before = [7, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        fake.machine
            .set_flag(false, StartupList::Run, "app", Some(&before))
            .unwrap();
        fake.switch("app", USER, true).unwrap();
        assert_eq!(
            fake.flag("app").unwrap(),
            [6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        put_back(&fake.log, &fake.machine, &fake.last(), false).unwrap();
        assert_eq!(fake.flag("app").unwrap(), before);
    }

    #[test]
    fn what_somebody_else_changed_since_is_theirs() {
        let fake = Fake::new(false);
        fake.add(false, RUN, "app");
        fake.switch("app", USER, false).unwrap();
        let theirs = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9];
        fake.machine
            .set_flag(false, StartupList::Run, "app", Some(&theirs))
            .unwrap();

        let id = fake.last();
        let shown = view(fake.log.find(&id).unwrap(), &fake.machine);
        assert!(shown.changed_since && !shown.undoable);
        assert!(put_back(&fake.log, &fake.machine, &id, false).is_err());
        assert_eq!(fake.flag("app").unwrap(), theirs);
        put_back(&fake.log, &fake.machine, &id, true).unwrap();
        assert_eq!(fake.flag("app"), None);
    }

    #[test]
    fn entries_for_all_users_are_only_shown_without_the_rights() {
        let fake = Fake::new(false);
        fake.add(true, RUN, "app");
        fake.add(true, RUN32, "old");
        std::fs::write(fake.dir.path().join("common").join("c.lnk"), b"x").unwrap();
        let common = fake.dir.path().join("common").display().to_string();
        for (name, location) in [
            ("app", RUN_KEYS[1].location),
            ("old", RUN_KEYS[2].location),
            ("c.lnk", common.as_str()),
        ] {
            assert!(fake.switch(name, location, false).is_err());
            assert!(fake.is_on(name));
        }
        assert!(fake.log.entries().unwrap().is_empty());
    }

    #[test]
    fn nothing_is_changed_that_cannot_be_written_down() {
        let fake = Fake::new(false);
        fake.add(false, RUN, "app");
        std::fs::write(fake.dir.path().join("changes.json"), "{ broken").unwrap();
        assert!(fake.switch("app", USER, false).is_err());
        assert_eq!(fake.flag("app"), None);
    }

    #[test]
    fn switching_to_what_it_is_changes_nothing() {
        let fake = Fake::new(false);
        fake.add(false, RUN, "app");
        fake.switch("app", USER, true).unwrap();
        assert_eq!(fake.flag("app"), None);
        assert!(fake.log.entries().unwrap().is_empty());
        assert!(fake.switch("gone", USER, false).is_err());
        assert!(fake.switch("app", r"HKCU:\Software\Other", false).is_err());
    }

    #[test]
    fn a_shortcut_an_earlier_version_switched_off_comes_back() {
        let fake = Fake::new(false);
        let folder = fake.dir.path().join("user");
        std::fs::write(folder.join("a.lnk.disabled"), b"x").unwrap();
        assert!(!fake.is_on("a.lnk"));

        fake.switch("a.lnk", &folder.display().to_string(), true)
            .unwrap();
        assert!(folder.join("a.lnk").exists());
        assert!(fake.is_on("a.lnk"));

        put_back(&fake.log, &fake.machine, &fake.last(), false).unwrap();
        assert!(folder.join("a.lnk.disabled").exists());
        assert!(!folder.join("a.lnk").exists());
    }

    /// The front-ends translate by the id; the values travel raw.
    #[test]
    fn every_refusal_has_an_id() {
        let fake = Fake::new(false);
        let id = |result: Result<()>| result.unwrap_err().said().id;
        fake.add(false, RUN, "app");
        fake.add(true, RUN, "everyone");
        let folder = fake.dir.path().join("user").display().to_string();

        let gone = fake.switch("other", USER, false).unwrap_err().said();
        assert_eq!(
            (gone.id.as_str(), &gone.args["name"]),
            ("startup.gone", &"other".into())
        );
        let everyone = RUN_KEYS[1].location;
        assert_eq!(
            id(fake.switch("everyone", everyone, false)),
            "startup.needsAdmin"
        );
        assert_eq!(
            id(fake.switch("app", "elsewhere", false)),
            "startup.unknownPlace"
        );
        assert_eq!(id(fake.switch(r"..\x", &folder, false)), "startup.badName");

        fake.switch("app", USER, false).unwrap();
        let change = fake.last();
        let undo = |id: &str| put_back(&fake.log, &fake.machine, id, false);
        fake.machine
            .set_flag(false, StartupList::Run, "app", Some(&[2]))
            .unwrap();
        assert_eq!(id(undo(&change)), "change.changedSince");
        put_back(&fake.log, &fake.machine, &change, true).unwrap();
        assert_eq!(id(undo(&change)), "change.alreadyUndone");
        assert_eq!(id(undo("0")), "change.gone");
        let foreign = Step::LaunchAgent {
            label: "x".into(),
            enabled: false,
        };
        assert_eq!(id(fake.machine.make(&foreign)), "change.otherSystem");

        std::fs::write(fake.dir.path().join("changes.json"), "{").unwrap();
        assert_eq!(id(fake.switch("app", USER, false)), "change.unreadable");
    }

    /// The log is a file any program of the user can write to.
    #[test]
    fn a_forged_log_reaches_nothing_outside_the_folder() {
        let fake = Fake::new(false);
        let outside = fake.dir.path().join("outside.txt");
        std::fs::write(&outside, b"x").unwrap();
        for (from, to) in [
            ("b.txt", r"..\outside.txt"),
            (r"..\b.txt", r"..\outside.txt"),
            ("b.txt", outside.to_str().unwrap()),
        ] {
            let steps = vec![Step::StartupRename {
                machine: false,
                from: from.into(),
                to: to.into(),
            }];
            let id = fake.log.record(Default::default(), steps).unwrap();
            assert!(put_back(&fake.log, &fake.machine, &id, true).is_err());
            assert!(outside.exists());
        }
    }

    #[test]
    fn a_failed_second_step_takes_the_first_back() {
        let fake = Fake::new(false);
        let steps = vec![
            Step::StartupFlag {
                machine: false,
                list: StartupList::Run,
                name: "app".into(),
                before: None,
                after: Some(vec![3]),
            },
            Step::StartupRename {
                machine: false,
                from: "missing".into(),
                to: "x".into(),
            },
        ];
        assert!(carry_out(&fake.log, &fake.machine, Default::default(), steps).is_err());
        assert_eq!(fake.flag("app"), None);
        assert!(fake.log.entries().unwrap().is_empty());
    }

    #[test]
    fn the_program_is_found_in_a_command_line() {
        let files = [
            r"C:\Program Files\App\app.exe",
            r"C:\tools\run.exe",
            r"C:\Program Files\App\my helper.exe",
        ];
        let found = |command: &str| {
            program_in(command, &|p| files.iter().any(|f| Path::new(f) == p))
                .map(|p| p.display().to_string())
        };
        assert_eq!(
            found(r#""C:\Program Files\App\app.exe" --min"#).as_deref(),
            Some(files[0])
        );
        assert_eq!(
            found(r"C:\Program Files\App\my helper.exe -x").as_deref(),
            Some(files[2])
        );
        assert_eq!(found(r"C:\tools\run -x").as_deref(), Some(files[1]));
        assert_eq!(found("app.exe"), None);
        assert_eq!(found(""), None);
    }

    #[test]
    fn a_program_says_which_company_made_it() {
        let windows = std::env::var("SystemRoot").unwrap();
        let program = Path::new(&windows).join(r"System32\cmd.exe");
        assert_eq!(
            company_of(&program).as_deref(),
            Some("Microsoft Corporation")
        );
        assert_eq!(expand(r"%SystemRoot%\x 100%"), format!(r"{windows}\x 100%"));
    }
}
