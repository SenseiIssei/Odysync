use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use odysync_core::changes::{ChangeLog, RegistryValue, ShortcutPlace, Step, UninstallList};
use odysync_core::error::{Error, Result};
use odysync_core::files;
use odysync_core::said::Said;
use sha2::{Digest, Sha256};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonStartMenu, FOLDERID_Desktop, FOLDERID_PublicDesktop, FOLDERID_StartMenu,
    IShellLinkW, SLGP_RAWPATH, ShellLink,
};
use windows::core::{HSTRING, Interface};
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY,
    RegDisposition, RegType,
};
use winreg::{RegKey, RegValue};

use super::{BrokenShortcut, Found, Item, LeftoverEntry, Orphans, Removed, stays};
use crate::com::Apartment;
use crate::direct::inventory::executable_path;
use crate::startup_items::{
    Place, carry_out, expand, is_plain_file_name, known_folder, missing_is_none, other_system,
};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// Only administrators can write here. See [`Machine::may_put_back`].
const SEALS: &str = r"SOFTWARE\Odysync\Removed";

/// Real ones have one to four kilobytes.
const MAX_SHORTCUT: u64 = 64 * 1024;
const MAX_SHORTCUTS: usize = 10_000;

// ── Is it really gone? ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    There,
    Missing,
    /// A link to somewhere else, or not allowed to look.
    Unclear,
}

/// The drives of a computer, or in a test a stand-in for them.
trait Disk {
    /// The serial number of a drive such as `C:\`. `None` when it is not
    /// there, locked, or not a fixed drive.
    fn serial(&self, root: &str) -> Option<u32>;
    fn look(&self, path: &Path) -> Seen;
}

struct RealDisk;

impl Disk for RealDisk {
    fn serial(&self, root: &str) -> Option<u32> {
        const DRIVE_FIXED: u32 = 3;
        let root = HSTRING::from(root);
        let mut serial = 0;
        // SAFETY: a terminated string and a number of ours.
        unsafe {
            if GetDriveTypeW(&root) != DRIVE_FIXED {
                return None;
            }
            GetVolumeInformationW(&root, None, Some(&mut serial), None, None, None).ok()?;
        }
        Some(serial)
    }

    fn look(&self, path: &Path) -> Seen {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_symlink() => Seen::Unclear,
            Ok(_) => Seen::There,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Seen::Missing,
            Err(_) => Seen::Unclear,
        }
    }
}

/// Folders that say little about this computer alone, and folders that stand
/// for each other.
#[derive(Default)]
struct Known {
    /// Shared with other computers.
    synced: Vec<PathBuf>,
    /// A 32-bit program and a 64-bit one do not mean the same by "Program
    /// Files", and shortcuts mix the two up.
    twins: Vec<(PathBuf, PathBuf)>,
}

impl Known {
    fn here() -> Self {
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let mut twins = Vec::new();
        if let (Some(native), Some(x86)) = (folder("ProgramW6432"), folder("ProgramFiles(x86)")) {
            twins.push((native, x86));
        }
        if let Some(windows) = folder("SystemRoot") {
            twins.push((windows.join("System32"), windows.join("SysWOW64")));
        }
        Self {
            synced: ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"]
                .into_iter()
                .filter_map(folder)
                .collect(),
            twins,
        }
    }

    fn is_synced(&self, path: &Path) -> bool {
        self.synced.iter().any(|f| inside(path, f).is_some())
    }

    fn twin(&self, path: &Path) -> Option<PathBuf> {
        self.twins.iter().find_map(|(a, b)| {
            let other = |from, to: &PathBuf| Some(to.join(inside(path, from)?));
            other(a, b).or_else(|| other(b, a))
        })
    }
}

/// The part of `path` below `folder`, whatever the case of either.
fn inside(path: &Path, folder: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    for wanted in folder.components() {
        if !parts
            .next()?
            .as_os_str()
            .eq_ignore_ascii_case(wanted.as_os_str())
        {
            return None;
        }
    }
    Some(parts.as_path().to_path_buf())
}

/// The drive a plain full path such as `C:\Games\x.exe` begins with. `None`
/// for a share, a path that is not complete, and one with a hole in it.
fn drive_of(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    let bytes = text.as_bytes();
    let plain = bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == br":\"
        && !text.contains(['%', '*', '?', '"', '<', '>', '|', '/'])
        && !text[3..].contains(':')
        && !path.components().any(|c| c == Component::ParentDir);
    plain.then(|| text[..3].to_string())
}

/// Whether `path` is surely gone: its drive is there, a fixed one and the same
/// as before, and nothing on the way leads elsewhere.
fn is_gone(path: &Path, serial: Option<u32>, disk: &dyn Disk, known: &Known) -> bool {
    let missing = |path: &Path| {
        let mut on_the_way: Vec<&Path> = path.ancestors().collect();
        on_the_way.pop();
        on_the_way
            .into_iter()
            .rev()
            .map(|p| disk.look(p))
            .find(|seen| *seen != Seen::There)
            == Some(Seen::Missing)
    };
    let Some(now) = drive_of(path).and_then(|root| disk.serial(&root)) else {
        return false;
    };
    serial.is_none_or(|then| then == now)
        && !known.is_synced(path)
        && missing(path)
        && known.twin(path).is_none_or(|twin| missing(&twin))
}

// ── Shortcuts ───────────────────────────────────────────────────────────────

/// What the beginning of a shortcut file says, as far as it matters here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Header {
    /// The Windows Installer finds, or repairs, what it leads to.
    msi: bool,
    network: bool,
    /// Kind and serial number of the drive it was made for.
    drive: Option<(u32, u32)>,
}

/// Read the header, as laid out in \[MS-SHLLINK\].
fn header(file: &[u8]) -> Option<Header> {
    const HAS_ID_LIST: u32 = 1;
    const HAS_LINK_INFO: u32 = 1 << 1;
    const HAS_DARWIN_ID: u32 = 1 << 12;
    const VOLUME: u32 = 1;
    const NETWORK: u32 = 1 << 1;
    const SIZE: usize = 0x4c;

    let number = |at: usize| -> Option<u32> {
        let bytes = file.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    if number(0)? as usize != SIZE {
        return None;
    }
    let flags = number(20)?;
    let mut header = Header {
        msi: flags & HAS_DARWIN_ID != 0,
        network: false,
        drive: None,
    };
    if flags & HAS_LINK_INFO != 0 {
        let mut info = SIZE;
        if flags & HAS_ID_LIST != 0 {
            let length = file.get(info..info + 2)?;
            info += 2 + usize::from(u16::from_le_bytes(length.try_into().ok()?));
        }
        let kinds = number(info + 8)?;
        header.network = kinds & NETWORK != 0;
        if kinds & VOLUME != 0 {
            let volume = info.checked_add(number(info + 12)? as usize)?;
            header.drive = Some((number(volume + 4)?, number(volume + 8)?));
        }
    }
    Some(header)
}

/// Where a shortcut leads, if that is surely gone.
fn broken(header: Header, target: &str, disk: &dyn Disk, known: &Known) -> Option<PathBuf> {
    const FIXED: u32 = 3;
    if header.msi || header.network || header.drive.is_some_and(|(kind, _)| kind != FIXED) {
        return None;
    }
    // Empty for Store apps and for places that are no file.
    let target = PathBuf::from(expand(target));
    let serial = header.drive.map(|(_, serial)| serial);
    is_gone(&target, serial, disk, known).then_some(target)
}

/// The path in a shortcut. It is read and never resolved: that would search
/// for the target and change the shortcut.
fn path_in(link: &Path, _com: &Apartment) -> Option<String> {
    let mut path = [0u16; 1024];
    // SAFETY: COM is open, and everything lives until the end of the block.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = shell.cast().ok()?;
        file.Load(&HSTRING::from(link), STGM_READ).ok()?;
        shell
            .GetPath(&mut path, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
    }
    let end = path.iter().position(|c| *c == 0)?;
    String::from_utf16(&path[..end]).ok()
}

/// The shortcuts in a folder, relative to it.
fn shortcuts_in(root: &Path, deep: bool) -> Vec<String> {
    const HIDDEN_OR_SYSTEM: u32 = 2 | 4;
    let mut found = Vec::new();
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = if folder.is_empty() {
                name
            } else {
                format!(r"{folder}\{name}")
            };
            if meta.is_symlink() {
                continue;
            } else if meta.is_dir() {
                if deep {
                    folders.push(path);
                }
            } else if meta.file_attributes() & HIDDEN_OR_SYSTEM == 0
                && meta.len() <= MAX_SHORTCUT
                && !crate::files::is_only_in_the_cloud(&meta)
                && is_shortcut(&path)
            {
                found.push(path);
                if found.len() >= MAX_SHORTCUTS {
                    return found;
                }
            }
        }
    }
    found
}

fn is_shortcut(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

fn stem(path: &str) -> String {
    let stem = Path::new(path).file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

// ── Entries in the list of programs ─────────────────────────────────────────

/// One key below `Uninstall`, as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Entry {
    values: Vec<RegistryValue>,
    has_keys: bool,
}

const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const REG_DWORD: u32 = 4;

impl Entry {
    fn value(&self, name: &str) -> Option<(u32, Vec<u8>)> {
        let value = self
            .values
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))?;
        Some((value.kind, hex::decode(&value.data).ok()?))
    }

    fn text(&self, name: &str) -> Option<String> {
        let (kind, bytes) = self.value(name)?;
        if ![REG_SZ, REG_EXPAND_SZ].contains(&kind) {
            return None;
        }
        let wide: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .take_while(|c| *c != 0)
            .collect();
        let text = String::from_utf16(&wide).ok()?.trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    fn is_set(&self, name: &str) -> bool {
        matches!(self.value(name), Some((REG_DWORD, bytes)) if bytes.iter().any(|b| *b != 0))
    }
}

/// Where the program of an entry was, if program and uninstaller are both
/// surely gone.
fn leftover(name: &str, entry: &Entry, disk: &dyn Disk, known: &Known) -> Option<PathBuf> {
    let commands: Vec<String> = ["UninstallString", "QuietUninstallString", "ModifyPath"]
        .into_iter()
        .filter_map(|value| entry.text(value))
        .collect();
    // The Windows Installer keeps books of its own, and names its keys so.
    let msi = entry.is_set("WindowsInstaller")
        || (name.starts_with('{') && name.ends_with('}'))
        || commands
            .iter()
            .any(|c| c.to_ascii_lowercase().contains("msiexec"));
    // Not shown in the list, or a part of something else.
    let hidden = entry.text("DisplayName").is_none()
        || entry.is_set("SystemComponent")
        || entry.text("ParentKeyName").is_some()
        || entry.text("ReleaseType").is_some();
    if msi || hidden || entry.has_keys {
        return None;
    }
    entry.text("UninstallString")?;
    let gone = |path: &str| is_gone(Path::new(&expand(path)), None, disk, known);
    let uninstallers_gone = commands
        .iter()
        .all(|c| executable_path(c).is_some_and(|path| gone(&path)));
    let program_gone = entry
        .text("DisplayIcon")
        .and_then(|icon| executable_path(&icon))
        .is_none_or(|path| gone(&path));
    let folder = entry.text("InstallLocation")?;
    let folder = folder.trim_matches('"');
    (gone(folder) && uninstallers_gone && program_gone).then(|| PathBuf::from(expand(folder)))
}

// ── This computer ───────────────────────────────────────────────────────────

pub(super) struct Machine {
    folders: Vec<(ShortcutPlace, PathBuf)>,
    user: RegKey,
    machine: RegKey,
    elevated: bool,
}

pub(super) fn here() -> Machine {
    let folders = [
        (ShortcutPlace::Desktop, &FOLDERID_Desktop),
        (ShortcutPlace::PublicDesktop, &FOLDERID_PublicDesktop),
        (ShortcutPlace::StartMenu, &FOLDERID_StartMenu),
        (ShortcutPlace::CommonStartMenu, &FOLDERID_CommonStartMenu),
    ];
    Machine {
        folders: folders
            .into_iter()
            .filter_map(|(place, id)| Some((place, known_folder(id)?)))
            .collect(),
        user: RegKey::predef(HKEY_CURRENT_USER),
        machine: RegKey::predef(HKEY_LOCAL_MACHINE),
        elevated: odysync_core::platform::is_elevated(),
    }
}

const LISTS: [UninstallList; 3] = [
    UninstallList::User,
    UninstallList::Machine,
    UninstallList::Machine32,
];

fn is_for_all(step: &Step) -> bool {
    match step {
        Step::Shortcut { place, .. } => {
            matches!(
                place,
                ShortcutPlace::PublicDesktop | ShortcutPlace::CommonStartMenu
            )
        }
        Step::UninstallEntry { list, .. } => *list != UninstallList::User,
        _ => true,
    }
}

fn exists(name: &str) -> Error {
    let said = Said::new("startup.exists", "{name} already exists.");
    Error::Said(said.with("name", name))
}

/// A name of exactly one key, not a way through several.
fn is_plain_key_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 255 && !name.contains(['\\', '\0'])
}

fn kind_of(number: u32) -> Option<RegType> {
    use winreg::enums::*;
    Some(match number {
        0 => REG_NONE,
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        3 => REG_BINARY,
        4 => REG_DWORD,
        5 => REG_DWORD_BIG_ENDIAN,
        6 => REG_LINK,
        7 => REG_MULTI_SZ,
        8 => REG_RESOURCE_LIST,
        9 => REG_FULL_RESOURCE_DESCRIPTOR,
        10 => REG_RESOURCE_REQUIREMENTS_LIST,
        11 => REG_QWORD,
        _ => return None,
    })
}

impl Machine {
    pub(super) fn find(&self) -> (Orphans, Found) {
        self.find_with(&RealDisk, &Known::here())
    }

    fn find_with(&self, disk: &dyn Disk, known: &Known) -> (Orphans, Found) {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let mut orphans = Orphans::default();
        let mut found = Found::default();
        let mut keep = |name: &str, step: Step| {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let needs_admin = is_for_all(&step);
            found.items.push(Item {
                id,
                name: name.to_string(),
                step,
            });
            (id, needs_admin)
        };

        if let Ok(com) = Apartment::enter() {
            for (place, root) in &self.folders {
                // On a shared desktop it may well lead somewhere elsewhere.
                if known.is_synced(root) || drive_of(root).and_then(|d| disk.serial(&d)).is_none() {
                    continue;
                }
                let deep = matches!(
                    place,
                    ShortcutPlace::StartMenu | ShortcutPlace::CommonStartMenu
                );
                for path in shortcuts_in(root, deep) {
                    orphans.shortcuts_seen += 1;
                    let Some((step, target)) =
                        self.shortcut(*place, root, &path, &com, disk, known)
                    else {
                        continue;
                    };
                    let name = stem(&path);
                    let (id, needs_admin) = keep(&name, step);
                    orphans.shortcuts.push(BrokenShortcut {
                        id,
                        name,
                        path: root.join(&path),
                        target,
                        needs_admin,
                    });
                }
            }
        }
        for list in LISTS {
            for key in self.entries(list) {
                orphans.programs_seen += 1;
                let Some((entry, folder)) = self.entry_left_over(list, &key, disk, known) else {
                    continue;
                };
                let name = entry.text("DisplayName").unwrap_or_else(|| key.clone());
                let (version, publisher) = (entry.text("DisplayVersion"), entry.text("Publisher"));
                let step = Step::UninstallEntry {
                    list,
                    name: key,
                    values: entry.values,
                };
                let (id, needs_admin) = keep(&name, step);
                orphans.programs.push(LeftoverEntry {
                    id,
                    name,
                    version,
                    publisher,
                    folder,
                    needs_admin,
                });
            }
        }
        let by_name = |a: &str, b: &str| a.to_lowercase().cmp(&b.to_lowercase());
        orphans.shortcuts.sort_by(|a, b| by_name(&a.name, &b.name));
        orphans.programs.sort_by(|a, b| by_name(&a.name, &b.name));
        (orphans, found)
    }

    /// The step that removes a shortcut, if it is broken.
    fn shortcut(
        &self,
        place: ShortcutPlace,
        root: &Path,
        path: &str,
        com: &Apartment,
        disk: &dyn Disk,
        known: &Known,
    ) -> Option<(Step, PathBuf)> {
        let file = root.join(path);
        let content = std::fs::read(&file).ok()?;
        let target = broken(header(&content)?, &path_in(&file, com)?, disk, known)?;
        let step = Step::Shortcut {
            place,
            path: path.to_string(),
            content: hex::encode(content),
        };
        Some((step, target))
    }

    fn entry_left_over(
        &self,
        list: UninstallList,
        key: &str,
        disk: &dyn Disk,
        known: &Known,
    ) -> Option<(Entry, PathBuf)> {
        let entry = self.entry(list, key).ok()??;
        let folder = leftover(key, &entry, disk, known)?;
        Some((entry, folder))
    }

    pub(super) fn remove(&self, found: &mut Found, log: &ChangeLog, ids: &[u32]) -> Vec<Removed> {
        self.remove_with(found, log, ids, &RealDisk, &Known::here())
    }

    fn remove_with(
        &self,
        found: &mut Found,
        log: &ChangeLog,
        ids: &[u32],
        disk: &dyn Disk,
        known: &Known,
    ) -> Vec<Removed> {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .map(|id| {
                let result = match found.items.iter().position(|i| i.id == id) {
                    None => Err(stays()),
                    Some(at) => self
                        .remove_one(&found.items[at], log, disk, known)
                        .map(|()| drop(found.items.remove(at)))
                        .map_err(|e| e.said()),
                };
                Removed {
                    id,
                    stays: result.err(),
                }
            })
            .collect()
    }

    fn remove_one(
        &self,
        item: &Item,
        log: &ChangeLog,
        disk: &dyn Disk,
        known: &Known,
    ) -> Result<()> {
        // It may have been repaired or installed again since.
        let (now, said) = match &item.step {
            Step::Shortcut { place, path, .. } => (
                Apartment::enter().ok().and_then(|com| {
                    let root = self.folder(*place).ok()?;
                    Some(self.shortcut(*place, root, path, &com, disk, known)?.0)
                }),
                Said::new("change.shortcutRemoved", "{name}: broken shortcut removed"),
            ),
            Step::UninstallEntry { list, name, .. } => (
                self.entry_left_over(*list, name, disk, known)
                    .map(|(entry, _)| Step::UninstallEntry {
                        list: *list,
                        name: name.clone(),
                        values: entry.values,
                    }),
                Said::new(
                    "change.entryRemoved",
                    "{name}: leftover entry in the list of programs removed",
                ),
            ),
            _ => return Err(other_system()),
        };
        if now.as_ref() != Some(&item.step) {
            return Err(Error::Said(stays()));
        }
        carry_out(
            log,
            self,
            said.with("name", item.name.as_str()),
            vec![item.step.clone()],
        )
    }

    // Shortcuts

    fn folder(&self, place: ShortcutPlace) -> Result<&Path> {
        self.folders
            .iter()
            .find(|(p, _)| *p == place)
            .map(|(_, folder)| folder.as_path())
            .ok_or_else(|| Error::Said(stays()))
    }

    /// The file a step means. The path in it comes from a file any program of
    /// the user can write, so it must not lead out of the folder.
    fn file(&self, place: ShortcutPlace, path: &str) -> Result<PathBuf> {
        let mut file = self.folder(place)?.to_path_buf();
        let plain = is_shortcut(path) && path.split('\\').all(is_plain_file_name);
        for part in path.split('\\').filter(|_| plain) {
            file.push(part);
            if std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_symlink()) {
                return Err(Error::Said(stays()));
            }
        }
        if plain {
            Ok(file)
        } else {
            Err(Error::Said(stays()))
        }
    }

    // Registry

    fn list(&self, list: UninstallList) -> (&RegKey, &'static str) {
        match list {
            UninstallList::User => (&self.user, UNINSTALL),
            UninstallList::Machine => (&self.machine, UNINSTALL),
            UninstallList::Machine32 => (&self.machine, UNINSTALL32),
        }
    }

    fn entries(&self, list: UninstallList) -> Vec<String> {
        let (hive, path) = self.list(list);
        hive.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY)
            .map(|key| key.enum_keys().flatten().collect())
            .unwrap_or_default()
    }

    /// One entry with everything in it, or an error when not all of it could
    /// be read. `None` when it is not there.
    fn entry(&self, list: UninstallList, name: &str) -> Result<Option<Entry>> {
        let path = self.key_path(list, name)?;
        let (hive, _) = self.list(list);
        let Some(key) =
            missing_is_none(hive.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY))?
        else {
            return Ok(None);
        };
        let mut values = Vec::new();
        for value in key.enum_values() {
            let (name, value) = value?;
            // It would be put back under another name.
            if name.contains('\u{fffd}') {
                return Err(Error::Said(stays()));
            }
            values.push(RegistryValue {
                name,
                kind: value.vtype.clone() as u32,
                data: hex::encode(&value.bytes),
            });
        }
        values.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Some(Entry {
            values,
            has_keys: key.enum_keys().next().is_some(),
        }))
    }

    /// Always directly below one of the three lists.
    fn key_path(&self, list: UninstallList, name: &str) -> Result<String> {
        if !is_plain_key_name(name) {
            return Err(Error::Said(stays()));
        }
        Ok(format!(r"{}\{name}", self.list(list).1))
    }

    fn create_entry(
        &self,
        list: UninstallList,
        name: &str,
        values: &[RegistryValue],
    ) -> Result<()> {
        let path = self.key_path(list, name)?;
        let (hive, _) = self.list(list);
        let (key, how) =
            hive.create_subkey_with_flags(&path, KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY)?;
        if how == RegDisposition::REG_OPENED_EXISTING_KEY {
            return Err(exists(name));
        }
        let bad = |what: String| Error::Io(std::io::Error::other(what));
        let filled = (|| {
            for value in values {
                let bytes = hex::decode(&value.data).map_err(|e| bad(e.to_string()))?;
                let vtype = kind_of(value.kind).ok_or_else(|| bad(value.kind.to_string()))?;
                key.set_raw_value(
                    &value.name,
                    &RegValue {
                        bytes: bytes.into(),
                        vtype,
                    },
                )?;
            }
            match self.entry(list, name)? {
                Some(now) if now.values == values => Ok(()),
                _ => Err(bad(format!("{name} was not written completely"))),
            }
        })();
        if filled.is_err() {
            // Half an entry is worse than none.
            let _ = hive.delete_subkey_with_flags(&path, KEY_WOW64_64KEY);
        }
        filled
    }

    // Seals

    /// The list of changes is a file any program of the user can write to.
    /// With administrator rights, what it says could be put where only
    /// administrators may. So what was removed with these rights leaves a
    /// fingerprint only they can write, and nothing else is put back.
    fn may_put_back(&self, step: &Step) -> Result<()> {
        if !self.needs_seal(step) {
            return Ok(());
        }
        let sealed = self
            .machine
            .open_subkey_with_flags(SEALS, KEY_READ | KEY_WOW64_64KEY)
            .and_then(|key| key.get_raw_value(fingerprint(step)?));
        match missing_is_none(sealed)? {
            Some(_) => Ok(()),
            None => Err(Error::Said(Said::new(
                "change.notConfirmed",
                "This was not removed with administrator rights, so it is not put back with them.",
            ))),
        }
    }

    fn needs_seal(&self, step: &Step) -> bool {
        // The user's own part of the registry is theirs anyway.
        let own = matches!(
            step,
            Step::UninstallEntry {
                list: UninstallList::User,
                ..
            }
        );
        self.elevated && !own
    }

    fn set_seal(&self, step: &Step, sealed: bool) -> Result<()> {
        if !self.needs_seal(step) {
            return Ok(());
        }
        let (key, _) = self
            .machine
            .create_subkey_with_flags(SEALS, KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY)?;
        let name = fingerprint(step)?;
        if sealed {
            key.set_value(name, &1u32)?;
        } else {
            missing_is_none(key.delete_value(name))?;
        }
        Ok(())
    }
}

fn fingerprint(step: &Step) -> std::io::Result<String> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(step)?)))
}

impl Place for Machine {
    fn is_as_left(&self, step: &Step) -> Result<bool> {
        match step {
            Step::Shortcut { place, path, .. } => {
                Ok(missing_is_none(std::fs::symlink_metadata(self.file(*place, path)?))?.is_none())
            }
            Step::UninstallEntry { list, name, .. } => Ok(self.entry(*list, name)?.is_none()),
            _ => Err(other_system()),
        }
    }

    fn make(&self, step: &Step) -> Result<()> {
        let mut held = None;
        // Only what is written down goes.
        let unchanged = match step {
            Step::Shortcut {
                place,
                path,
                content,
            } => {
                let mut file = files::hold(&self.file(*place, path)?)?;
                let mut now = Vec::new();
                file.read_to_end(&mut now)?;
                held = Some(file);
                hex::encode(now) == *content
            }
            Step::UninstallEntry { list, name, values } => self
                .entry(*list, name)?
                .is_some_and(|now| !now.has_keys && now.values == *values),
            _ => return Err(other_system()),
        };
        if !unchanged {
            return Err(Error::Said(stays()));
        }
        self.set_seal(step, true)?;
        let removed = match step {
            Step::Shortcut { .. } => held.as_ref().map_or(Ok(()), files::remove_open),
            Step::UninstallEntry { list, name, .. } => {
                let path = self.key_path(*list, name)?;
                // Refuses a key that has others below it.
                self.list(*list)
                    .0
                    .delete_subkey_with_flags(path, KEY_WOW64_64KEY)
            }
            _ => return Err(other_system()),
        };
        if removed.is_err() {
            let _ = self.set_seal(step, false);
        }
        Ok(removed?)
    }

    fn unmake(&self, step: &Step) -> Result<()> {
        self.may_put_back(step)?;
        match step {
            Step::Shortcut {
                place,
                path,
                content,
            } => {
                let file = self.file(*place, path)?;
                let content = hex::decode(content).map_err(std::io::Error::other)?;
                // What is there by now stays.
                let mut as_new = std::fs::File::options();
                as_new.write(true).create_new(true);
                let mut new = match files::open(&file, &mut as_new) {
                    Ok(new) => new,
                    Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        return Err(exists(&stem(path)));
                    }
                    Err(e) => return Err(e),
                };
                if let Err(e) = new.write_all(&content) {
                    drop(new);
                    let _ = std::fs::remove_file(&file);
                    return Err(e.into());
                }
            }
            Step::UninstallEntry { list, name, values } => {
                self.create_entry(*list, name, values)?
            }
            _ => return Err(other_system()),
        }
        // It is back; a seal that could not be taken away does no harm.
        let _ = self.set_seal(step, false);
        Ok(())
    }

    fn allows(&self, step: &Step) -> bool {
        self.elevated || !is_for_all(step)
    }
}

#[cfg(test)]
mod tests;
