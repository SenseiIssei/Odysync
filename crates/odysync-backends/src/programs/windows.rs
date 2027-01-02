use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, Instant};

use odysync_core::changes::UninstallList;
use odysync_core::protected::{ANY_CHANGE, REPLACE, only_administrators_have};
use odysync_core::said::Said;
use windows::Win32::Foundation::{ERROR_CANCELLED, FILETIME, HANDLE, WAIT_FAILED, WAIT_TIMEOUT};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{HKEY, REG_NOTIFY_CHANGE_NAME, RegNotifyChangeKeyValue};
use windows::Win32::System::Threading::{
    CreateEventW, GetExitCodeProcess, GetProcessId, GetProcessTimes, INFINITE, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForMultipleObjects,
};
use windows::Win32::UI::Shell::{
    FOLDERID_System, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, Owned, PCWSTR, w};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, KEY_WOW64_64KEY};

use super::updater::{page, updater};
use super::{InstalledDetails, Outcome, Uninstalled, no_uninstaller};
use crate::com::Apartment;
use crate::direct::catalog::{InstalledApp, Scope};
use crate::startup_items::{expand, known_folder};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

pub(super) const LISTS: [(UninstallList, &str); 3] = [
    (UninstallList::User, "user"),
    (UninstallList::Machine, "machine"),
    (UninstallList::Machine32, "machine32"),
];

// ── What an entry says ──────────────────────────────────────────────────────

/// The part of an entry that matters here.
#[derive(Debug, Clone, Default)]
struct Entry {
    name: String,
    version: Option<String>,
    publisher: Option<String>,
    size_bytes: Option<u64>,
    installed_on: Option<String>,
    command: Option<String>,
    folder: Option<PathBuf>,
    page: Option<String>,
    /// The program asks not to be removed.
    no_remove: bool,
}

/// How a program is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    /// By the Windows Installer, which asks before it starts. The entry often
    /// says `/I`, which offers to change the program instead.
    Msi(String),
    Program {
        exe: PathBuf,
        args: String,
    },
}

/// Read a command as it stands in an entry. `None` when it is not clear which
/// program it means.
fn call(command: &str, is_file: &dyn Fn(&Path) -> bool) -> Option<Call> {
    let command = expand(command);
    let command = command.trim();
    if is_msiexec(command) {
        return product(command).map(Call::Msi);
    }
    let (exe, args) = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"')
            .filter(|(exe, _)| is_program(exe) && is_file(Path::new(exe)))?
    } else {
        // Without quotes, a path with spaces can end at any `.exe`. Windows
        // takes the first that exists, which lets `C:\Program.exe` stand in
        // for everything in `C:\Program Files`. Here only one may exist.
        let mut there = command
            .to_ascii_lowercase()
            .match_indices(".exe")
            .map(|(at, end)| command.split_at(at + end.len()))
            .filter(|(_, rest)| rest.is_empty() || rest.starts_with([' ', '\t']))
            .filter(|(exe, _)| is_program(exe) && is_file(Path::new(exe)))
            .collect::<Vec<_>>()
            .into_iter();
        let only = there.next()?;
        if there.next().is_some() {
            return None;
        }
        only
    };
    Some(Call::Program {
        exe: exe.into(),
        args: args.trim().into(),
    })
}

/// A full path on a drive, to a program and not to a script.
fn is_program(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 7
        && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == br":\"
        && path.to_ascii_lowercase().ends_with(".exe")
        && !path[3..].contains([':', '%', '"', '*', '?', '<', '>', '|', '/'])
        && !Path::new(path)
            .components()
            .any(|c| c == Component::ParentDir)
}

fn is_msiexec(command: &str) -> bool {
    let first = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => command.split([' ', '\t', '/']).next(),
    };
    let name = first.and_then(|f| f.rsplit('\\').next()).unwrap_or("");
    ["msiexec", "msiexec.exe"]
        .iter()
        .any(|m| name.eq_ignore_ascii_case(m))
}

/// The one product code in a command, such as
/// `{B268D2DF-B30F-4883-8866-22B3CFCC2387}`.
fn product(command: &str) -> Option<String> {
    let (_, rest) = command.split_once('{')?;
    let (code, rest) = rest.split_once('}')?;
    let groups: Vec<&str> = code.split('-').collect();
    let is_code = groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()));
    (is_code && !rest.contains('{')).then(|| format!("{{{code}}}"))
}

/// `20261224`, and `2026-12-24` with or without a time.
fn date(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let day: String = match raw.len() {
        8 => format!("{}-{}-{}", raw.get(..4)?, raw.get(4..6)?, raw.get(6..)?),
        _ => raw.split(' ').next()?.into(),
    };
    let parsed: jiff::civil::Date = day.parse().ok()?;
    (day.len() == 10 && parsed.year() >= 1990).then(|| parsed.to_string())
}

// ── This computer ───────────────────────────────────────────────────────────

pub(super) struct Machine {
    user: RegKey,
    pub(super) machine: RegKey,
    /// What this process starts gets rights the programs of the user lack.
    pub(super) more_rights: bool,
}

pub(super) fn here() -> Machine {
    Machine {
        user: RegKey::predef(HKEY_CURRENT_USER),
        machine: RegKey::predef(HKEY_LOCAL_MACHINE),
        more_rights: odysync_core::platform::has_rights_the_user_lacks(),
    }
}

impl Machine {
    pub(super) fn open(&self, list: UninstallList, rights: u32) -> std::io::Result<RegKey> {
        let (hive, path) = match list {
            UninstallList::User => (&self.user, UNINSTALL),
            UninstallList::Machine => (&self.machine, UNINSTALL),
            UninstallList::Machine32 => (&self.machine, UNINSTALL32),
        };
        hive.open_subkey_with_flags(path, rights | KEY_WOW64_64KEY)
    }

    pub(super) fn list(&self) -> Vec<InstalledDetails> {
        let mut out = Vec::new();
        let packages = crate::direct::installed_packages();
        for (list, place) in LISTS {
            let Ok(root) = self.open(list, KEY_READ) else {
                continue;
            };
            for key in root.enum_keys().flatten() {
                let Some(entry) = read(&root, &key) else {
                    continue;
                };
                out.push(InstalledDetails {
                    can_uninstall: self.how(list, &key, &entry).is_ok(),
                    key: format!(r"{place}\{key}"),
                    package: package_of(&packages, list, &entry),
                    updater: updater(entry.command.as_deref(), entry.folder.as_deref(), &|path| {
                        path.is_file()
                    }),
                    page: entry.page,
                    name: entry.name,
                    version: entry.version,
                    publisher: entry.publisher,
                    size_bytes: entry.size_bytes,
                    installed_on: entry.installed_on,
                });
            }
        }
        out.sort_by_cached_key(|p| p.name.to_lowercase());
        out
    }

    /// The publisher's page of one program, read anew.
    pub(super) fn page(&self, key: &str) -> Option<String> {
        let (list, name) = parse_key(key)?;
        read(&self.open(list, KEY_READ).ok()?, name)?.page
    }

    /// How to remove a program, or why not from here.
    fn how(&self, list: UninstallList, key: &str, entry: &Entry) -> Result<Call, Said> {
        // Odysync cannot remove itself while it runs, and its window is
        // drawn by WebView2.
        let ours = entry.name.eq_ignore_ascii_case("Odysync")
            || key.eq_ignore_ascii_case("Microsoft EdgeWebView");
        if ours || entry.no_remove {
            return Err(no_uninstaller());
        }
        let call = entry
            .command
            .as_deref()
            .and_then(|command| call(command, &|path| path.is_file()))
            .ok_or_else(no_uninstaller)?;
        // Any program of the user can write an entry of the user, and a file
        // where the user can write. Neither may get more rights that way.
        let trusted = list != UninstallList::User
            && match &call {
                Call::Msi(_) => true,
                Call::Program { exe, .. } => !self.more_rights || !replaceable(exe),
            };
        if self.more_rights && !trusted {
            return Err(Said::new(
                "uninstall.notWithAdmin",
                "Odysync runs with administrator rights and does not pass them on to this \
                 uninstaller. Start Odysync normally and try again.",
            ));
        }
        Ok(call)
    }

    pub(super) fn uninstall(&self, key: &str) -> Uninstalled {
        let Some((list, name)) = parse_key(key) else {
            return no_uninstaller().into();
        };
        // Before anything is read, so that no change is missed.
        let list_key = match self.open(list, KEY_READ | KEY_NOTIFY) {
            Ok(key) => Watched::new(key).ok(),
            // A user without programs of their own may have no list at all.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::Gone.into(),
            Err(_) => None,
        };
        let Some(list_key) = list_key else {
            return no_uninstaller().into();
        };
        if list_key.is_gone(name) {
            return Outcome::Gone.into();
        }
        let call = match read(&list_key.key, name) {
            Some(entry) => self.how(list, name, &entry),
            None => Err(no_uninstaller()),
        };
        let call = match call {
            Ok(call) => call,
            Err(why) => return why.into(),
        };
        let first = match start(&call) {
            Ok(first) => first,
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {
                return Outcome::Cancelled.into();
            }
            Err(e) => {
                return Said::new(
                    "uninstall.notStarted",
                    "The uninstaller could not be started: {detail}",
                )
                .with("detail", e.message())
                .into();
            }
        };
        let end = wait(first, &list_key, &|| list_key.is_gone(name), &LIMITS);
        /// What the Windows Installer says when the user stops it.
        const USER_EXIT: u32 = 1602;
        if end.gone {
            Outcome::Gone
        } else if matches!(call, Call::Msi(_)) && end.code == Some(USER_EXIT) {
            Outcome::Cancelled
        } else {
            Outcome::StillThere
        }
        .into()
    }
}

/// The package an entry belongs to. Both were read from the same key, so
/// everything has to be the same.
fn package_of(
    packages: &[(InstalledApp, String)],
    list: UninstallList,
    entry: &Entry,
) -> Option<String> {
    let scope = match list {
        UninstallList::User => Scope::User,
        UninstallList::Machine | UninstallList::Machine32 => Scope::Machine,
    };
    packages
        .iter()
        .find(|(app, _)| {
            app.scope == scope
                && app.display_name == entry.name
                && app.display_version == entry.version
                && app.publisher == entry.publisher
                && app.uninstall == entry.command
        })
        .map(|(_, id)| id.clone())
}

/// The list and the name of exactly one entry in it.
pub(super) fn parse_key(key: &str) -> Option<(UninstallList, &str)> {
    let (place, name) = key.split_once('\\')?;
    let (list, _) = LISTS.into_iter().find(|(_, p)| *p == place)?;
    let plain = !name.is_empty() && !name.contains(['\\', '\0']);
    plain.then_some((list, name))
}

/// `None` for what Windows does not show in its own list either.
fn read(root: &RegKey, key: &str) -> Option<Entry> {
    let key = root
        .open_subkey_with_flags(key, KEY_READ | KEY_WOW64_64KEY)
        .ok()?;
    let text = |name: &str| {
        key.get_value::<String, _>(name)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let number = |name: &str| {
        key.get_value::<u32, _>(name)
            .map(u64::from)
            .or_else(|_| key.get_value::<u64, _>(name))
            .ok()
            .filter(|n| *n != 0)
    };
    let is_part = number("SystemComponent").is_some()
        || text("ParentKeyName").is_some()
        || matches!(
            text("ReleaseType").as_deref(),
            Some("Update" | "Hotfix" | "Security Update")
        );
    if is_part {
        return None;
    }
    Some(Entry {
        name: text("DisplayName")?,
        version: text("DisplayVersion"),
        publisher: text("Publisher"),
        size_bytes: number("EstimatedSize").and_then(|kb| kb.checked_mul(1024)),
        installed_on: text("InstallDate").as_deref().and_then(date),
        command: text("UninstallString"),
        folder: text("InstallLocation").map(|f| PathBuf::from(f.trim_matches('"'))),
        page: ["URLUpdateInfo", "URLInfoAbout", "HelpLink"]
            .iter()
            .find_map(|name| page(&text(name)?)),
        no_remove: number("NoRemove").is_some(),
    })
}

/// Whether anybody but administrators could put something else in the place of
/// `program`. What cannot be told counts as replaceable.
fn replaceable(program: &Path) -> bool {
    let on_a_disk = matches!(
        program.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
    );
    let is_link = |p: &Path| std::fs::symlink_metadata(p).map_or(true, |m| m.is_symlink());
    let Some(dir) = program.parent() else {
        return true;
    };
    !on_a_disk
        || program.ancestors().any(is_link)
        || !only_administrators_have(program, ANY_CHANGE)
        || !only_administrators_have(dir, ANY_CHANGE)
        || !dir
            .ancestors()
            .skip(1)
            .all(|above| only_administrators_have(above, REPLACE))
}

// ── Starting it ─────────────────────────────────────────────────────────────

/// Start it the way Windows does, so that it can ask for administrator rights.
/// `None` when Windows does not say which process it became.
fn start(call: &Call) -> windows::core::Result<Option<Process>> {
    let system = known_folder(&FOLDERID_System)
        .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let (exe, args) = match call {
        Call::Msi(product) => (system.join("msiexec.exe"), format!("/X{product}")),
        Call::Program { exe, args } => (exe.clone(), args.clone()),
    };
    let _com = Apartment::enter()?;
    let (exe, args) = (HSTRING::from(exe.as_path()), HSTRING::from(args));
    // Not its own folder, which it could then not remove.
    let folder = HSTRING::from(system.as_path());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("open"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the texts live until after the call, and the handle it returns
    // is ours to close.
    unsafe {
        ShellExecuteExW(&mut info)?;
        Ok((!info.hProcess.is_invalid()).then(|| Process::new(Owned::new(info.hProcess))))
    }
}

// ── Waiting for it ──────────────────────────────────────────────────────────

/// A process somebody waits for. Its number is not given to another one as
/// long as this lives.
struct Process {
    id: u32,
    handle: Owned<HANDLE>,
}

impl Process {
    fn new(handle: Owned<HANDLE>) -> Self {
        // SAFETY: a handle that is open.
        let id = unsafe { GetProcessId(*handle) };
        Self { id, handle }
    }

    fn open(id: u32) -> Option<Self> {
        let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        // SAFETY: the handle is closed by its owner.
        let handle = unsafe { Owned::new(OpenProcess(rights, false, id).ok()?) };
        Some(Self { id, handle })
    }

    fn started(&self) -> Option<u64> {
        let mut times = [FILETIME::default(); 4];
        let [made, exit, kernel, user] = &mut times;
        // SAFETY: an open handle and four times of ours.
        unsafe { GetProcessTimes(*self.handle, made, exit, kernel, user) }.ok()?;
        Some(u64::from(made.dwHighDateTime) << 32 | u64::from(made.dwLowDateTime))
    }

    fn code(&self) -> Option<u32> {
        let mut code = 0;
        // SAFETY: an open handle and a number of ours.
        unsafe { GetExitCodeProcess(*self.handle, &mut code) }.ok()?;
        Some(code)
    }

    /// What it has started and is still running.
    fn children(&self) -> Vec<Self> {
        let mut ids = Vec::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: the snapshot is closed by its owner, and `entry` has its
        // size set.
        unsafe {
            let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Vec::new();
            };
            let list = Owned::new(list);
            let mut more = Process32FirstW(*list, &mut entry);
            while more.is_ok() {
                if entry.th32ParentProcessID == self.id && entry.th32ProcessID != self.id {
                    ids.push(entry.th32ProcessID);
                }
                more = Process32NextW(*list, &mut entry);
            }
        }
        let own = self.started();
        ids.into_iter()
            .filter_map(Self::open)
            // An older one belongs to somebody who had this number before.
            .filter(|child| own.is_some() && child.started() >= own)
            .collect()
    }
}

/// Something that is signalled when there may be news.
trait News {
    fn event(&self) -> HANDLE;
    /// Has to be called after every signal, before looking.
    fn again(&self);
}

/// One of the lists, and an event for entries that come and go.
struct Watched {
    key: RegKey,
    event: Owned<HANDLE>,
}

impl Watched {
    fn new(key: RegKey) -> windows::core::Result<Self> {
        // SAFETY: an event without a name, closed by its owner.
        let event = unsafe { Owned::new(CreateEventW(None, false, false, None)?) };
        let watched = Self { key, event };
        watched.again();
        Ok(watched)
    }

    /// Only when it is surely not there.
    fn is_gone(&self, name: &str) -> bool {
        self.key
            .open_subkey_with_flags(name, KEY_READ | KEY_WOW64_64KEY)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    }
}

impl News for Watched {
    fn event(&self) -> HANDLE {
        *self.event
    }

    fn again(&self) {
        // Without it, the end of the uninstaller is still noticed.
        // SAFETY: key and event are open as long as this lives, and the
        // request ends with the key.
        let _ = unsafe {
            RegNotifyChangeKeyValue(
                HKEY(self.key.raw_handle() as _),
                false,
                REG_NOTIFY_CHANGE_NAME,
                Some(*self.event),
                true,
            )
        };
    }
}

struct Limits {
    /// For the entry to go once nothing is running any more.
    idle: Duration,
    /// For the rest once the entry is gone: a page that says goodbye may stay
    /// open for hours.
    gone: Duration,
    /// For what the uninstaller has started and left running.
    rest: Duration,
}

const LIMITS: Limits = Limits {
    idle: Duration::from_secs(5),
    gone: Duration::from_secs(10),
    rest: Duration::from_secs(30 * 60),
};

struct End {
    gone: bool,
    /// The exit code of the first process.
    code: Option<u32>,
}

/// Wait for the uninstaller and for what it starts.
///
/// Many copy themselves, start the copy and end at once, because a program
/// cannot delete its own file. So when one ends, those it started are waited
/// for as well.
fn wait(
    first: Option<Process>,
    news: &dyn News,
    is_gone: &dyn Fn() -> bool,
    limits: &Limits,
) -> End {
    /// Windows waits for 64 things at most.
    const MOST: usize = 60;

    let first_id = first.as_ref().map(|p| p.id);
    let mut running: Vec<Process> = first.into_iter().collect();
    let mut code = None;
    let start = Instant::now();
    // When the first process ended, when the last one did, and when the entry
    // was first seen gone.
    let mut first_ended = running.is_empty().then_some(start);
    let mut idle_since = start;
    let mut gone_since = None;
    loop {
        let gone = is_gone();
        let now = Instant::now();
        if !gone {
            gone_since = None;
        }
        let until = match first_ended {
            // The user is being asked something.
            None => None,
            Some(_) if gone && running.is_empty() => return End { gone, code },
            Some(ended) if gone => Some(ended.max(*gone_since.get_or_insert(now)) + limits.gone),
            Some(_) if running.is_empty() => Some(idle_since + limits.idle),
            Some(ended) => Some(ended + limits.rest),
        };
        let left = until.map(|until| until.saturating_duration_since(now));
        if left.is_some_and(|left| left.is_zero()) {
            return End { gone, code };
        }
        // Rounded up, so that it does not wake just before the time.
        let milliseconds = left.map_or(INFINITE, |left| left.as_millis() as u32 + 1);

        let handles: Vec<HANDLE> = std::iter::once(news.event())
            .chain(running.iter().map(|p| *p.handle))
            .collect();
        // SAFETY: all of them are open until after the call.
        let woken = unsafe { WaitForMultipleObjects(&handles, false, milliseconds) };
        if woken == WAIT_FAILED {
            return End { gone, code };
        }
        if woken == WAIT_TIMEOUT {
            continue;
        }
        let Some(ended) = (woken.0 as usize).checked_sub(1) else {
            news.again();
            continue;
        };
        if ended >= running.len() {
            return End { gone, code };
        }
        let ended = running.remove(ended);
        for child in ended.children() {
            if running.len() < MOST && running.iter().all(|p| p.id != child.id) {
                running.push(child);
            }
        }
        idle_since = Instant::now();
        if Some(ended.id) == first_id && first_ended.is_none() {
            first_ended = Some(idle_since);
            code = ended.code();
        }
    }
}

#[cfg(test)]
mod tests;
