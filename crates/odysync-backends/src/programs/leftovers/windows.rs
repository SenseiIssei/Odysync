use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use jiff::Timestamp;
use odysync_core::changes::UninstallList;
use odysync_core::protected::{REPLACE, only_administrators_have};
use odysync_core::said::Said;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
    FOLDERID_LocalAppDataLow, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile,
    FOLDERID_ProgramData, FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_Public,
    FOLDERID_RoamingAppData, FOLDERID_SavedGames, FOLDERID_UserProfiles, FOLDERID_Videos,
    FOLDERID_Windows,
};
use winreg::RegKey;
use winreg::enums::{KEY_READ, KEY_WOW64_64KEY};

use super::super::windows::{LISTS, Machine, here, parse_key};
use super::{Leftover, LeftoverKind, changed};
use crate::direct::inventory::executable_path;
use crate::files;
use crate::startup_items::{expand, is_plain_file_name, known_folder};

/// Paths without regard to case, folder by folder: `C:\App2` is not in `C:\App`.
fn is_in(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().all(|wanted| {
        parts
            .next()
            .is_some_and(|p| same(p.as_os_str(), wanted.as_os_str()))
    })
}

fn same(a: &OsStr, b: &OsStr) -> bool {
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

// ── What entries say ────────────────────────────────────────────────────────

/// What an entry says about where its program is and what it is called. Also
/// read for the parts Windows does not show: they can lie in a folder too.
#[derive(Debug, Clone)]
pub(super) struct Facts {
    list: UninstallList,
    entry: String,
    pub(super) name: String,
    version: Option<String>,
    publisher: Option<String>,
    /// Where it is, as far as it says so.
    folders: Vec<PathBuf>,
    /// The Windows Installer looks after it and knows its folders.
    by_installer: bool,
}

impl Facts {
    pub(super) fn is_same_entry(&self, other: &Self) -> bool {
        self.list == other.list && self.entry.eq_ignore_ascii_case(&other.entry)
    }

    pub(super) fn key(&self) -> String {
        let place = LISTS.into_iter().find(|(list, _)| *list == self.list);
        format!(r"{}\{}", place.map_or("", |(_, place)| place), self.entry)
    }

    fn read(list: UninstallList, root: &RegKey, entry: &str) -> std::io::Result<Self> {
        let key = root.open_subkey_with_flags(entry, KEY_READ | KEY_WOW64_64KEY)?;
        let text = |name: &str| {
            key.get_value::<String, _>(name)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let programs = ["DisplayIcon", "UninstallString", "QuietUninstallString"];
        let folders = text("InstallLocation")
            .map(|at| PathBuf::from(expand(at.trim_matches('"').trim())))
            .into_iter()
            .chain(
                programs
                    .iter()
                    .filter_map(|name| folder_of(&expand(&text(name)?))),
            )
            .filter(|folder| folder.is_absolute())
            .collect();
        Ok(Self {
            list,
            entry: entry.into(),
            name: text("DisplayName").unwrap_or_default(),
            version: text("DisplayVersion"),
            publisher: text("Publisher"),
            folders,
            by_installer: key.get_value::<u32, _>("WindowsInstaller").ok() == Some(1),
        })
    }

    /// What its folders can be called.
    fn names(&self) -> Vec<String> {
        let bare = bare_name(&self.name, self.version.as_deref());
        let mut names = vec![self.name.to_lowercase(), bare.to_lowercase()];
        names.dedup();
        names.retain(|name| !name.is_empty());
        names
    }

    fn publishers(&self) -> Vec<String> {
        let Some(publisher) = &self.publisher else {
            return Vec::new();
        };
        let mut names = vec![
            publisher.to_lowercase(),
            without_legal_form(publisher).to_lowercase(),
        ];
        names.dedup();
        names
    }

    fn is_from_microsoft(&self) -> bool {
        self.publishers().iter().any(|p| p == "microsoft")
    }
}

/// The folder of the program or picture a value names.
fn folder_of(value: &str) -> Option<PathBuf> {
    let path = match executable_path(value) {
        Some(program) => program,
        None => {
            let value = value.trim().trim_matches('"');
            // The number of a picture in the file.
            let path = match value.rsplit_once(',') {
                Some((path, number)) if number.trim().parse::<i32>().is_ok() => path,
                _ => value,
            };
            path.trim_matches('"').to_string()
        }
    };
    let path = PathBuf::from(path);
    path.is_absolute()
        .then(|| path.parent().map(Path::to_path_buf))?
}

/// `Blender 4.4 (64-bit)` is `Blender`, if its version starts with 4.4.
/// `3DMark 11` stays what it is: a number without a dot can be the name.
fn bare_name<'a>(name: &'a str, version: Option<&str>) -> &'a str {
    const BUILDS: [&str; 7] = ["x64", "x86", "64-bit", "32-bit", "64bit", "32bit", "arm64"];
    let mut name = name.trim();
    if let Some((before, inside)) = name.strip_suffix(')').and_then(|n| n.rsplit_once('('))
        && inside
            .split([' ', ','])
            .any(|word| BUILDS.iter().any(|b| word.eq_ignore_ascii_case(b)))
    {
        name = before.trim_end();
    }
    if let Some((before, last)) = name.rsplit_once(' ')
        && let Some(version) = version
    {
        let number = last.trim_start_matches(['v', 'V']);
        let is_version = number.contains('.')
            && version
                .strip_prefix(number)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        if is_version {
            name = before.trim_end();
            if let Some((before, word)) = name.rsplit_once(' ')
                && word.eq_ignore_ascii_case("version")
            {
                name = before.trim_end();
            }
        }
    }
    name
}

/// `Valve Corp.` is `Valve`.
fn without_legal_form(publisher: &str) -> &str {
    const FORMS: [&str; 14] = [
        "inc",
        "llc",
        "ltd",
        "limited",
        "gmbh",
        "corp",
        "corporation",
        "co",
        "ag",
        "kg",
        "s.a",
        "s.r.o",
        "b.v",
        "incorporated",
    ];
    let mut name = publisher.trim();
    while let Some((before, last)) = name.rsplit_once([' ', ',']) {
        let last = last.trim_end_matches('.').to_lowercase();
        if !last.is_empty() && !FORMS.contains(&last.as_str()) {
            break;
        }
        name = before.trim_end_matches([' ', ',']);
    }
    name
}

/// Names that say nothing about whose folder it is, and those of folders that
/// Windows or several programs of one maker share.
fn is_common(name: &str) -> bool {
    const COMMON: [&str; 78] = [
        "adobe",
        "amd",
        "app",
        "apple",
        "application",
        "application data",
        "applications",
        "apps",
        "assembly",
        "backup",
        "backups",
        "bin",
        "cache",
        "client",
        "comms",
        "common",
        "common files",
        "config",
        "crashdumps",
        "d3dscache",
        "data",
        "default",
        "desktop",
        "documents",
        "downloads",
        "driver",
        "drivers",
        "games",
        "google",
        "history",
        "install",
        "installer",
        "intel",
        "internet explorer",
        "java",
        "launcher",
        "lib",
        "local",
        "locallow",
        "logs",
        "microsoft",
        "mozilla",
        "nvidia",
        "nvidia corporation",
        "oracle",
        "package cache",
        "packages",
        "player",
        "plugins",
        "profile",
        "programs",
        "public",
        "publishers",
        "roaming",
        "server",
        "service",
        "services",
        "settings",
        "setup",
        "shared",
        "ssh",
        "start menu",
        "system",
        "temp",
        "templates",
        "tmp",
        "tools",
        "uninstall",
        "update",
        "updater",
        "updates",
        "user",
        "users",
        "virtualstore",
        "windows",
        "windows defender",
        "windows nt",
        "windowsapps",
    ];
    name.chars().count() < 3 || !name.chars().any(char::is_alphabetic) || COMMON.contains(&name)
}

/// Whether other programs could mean the same folder by this name.
fn is_shared(name: &str, others: &[Facts]) -> bool {
    others.iter().any(|other| {
        let longer = |theirs: &String| {
            theirs
                .strip_prefix(name)
                .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
        };
        other.names().iter().any(longer) || other.publishers().iter().any(|p| p == name)
    })
}

// ── Where folders can be ────────────────────────────────────────────────────

#[derive(Debug, Default)]
struct Places {
    /// Where programs keep settings.
    data: Vec<PathBuf>,
    /// Where they are installed.
    programs: Vec<PathBuf>,
    /// Where the user's own things are. Nothing in them is shown.
    personal: Vec<PathBuf>,
    /// Folders of Windows. None of them is shown, and nothing above them.
    fixed: Vec<PathBuf>,
    windows: Option<PathBuf>,
}

impl Places {
    /// `None` when Windows does not say where the important ones are.
    fn here() -> Option<Self> {
        let known = |ids: &[&windows::core::GUID]| -> Vec<PathBuf> {
            ids.iter().filter_map(|id| known_folder(id)).collect()
        };
        let data = known(&[
            &FOLDERID_RoamingAppData,
            &FOLDERID_LocalAppData,
            &FOLDERID_LocalAppDataLow,
            &FOLDERID_ProgramData,
        ]);
        let mut programs = known(&[&FOLDERID_ProgramFilesX64, &FOLDERID_ProgramFilesX86]);
        programs.push(known_folder(&FOLDERID_LocalAppData)?.join("Programs"));
        let mut personal = known(&[
            &FOLDERID_Desktop,
            &FOLDERID_Documents,
            &FOLDERID_Downloads,
            &FOLDERID_Music,
            &FOLDERID_Pictures,
            &FOLDERID_Videos,
            &FOLDERID_SavedGames,
        ]);
        personal.extend(
            ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"]
                .into_iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from),
        );
        let profile = known_folder(&FOLDERID_Profile)?;
        // Where they are without being moved to OneDrive.
        personal.extend(["Desktop", "Documents", "Downloads"].map(|name| profile.join(name)));
        let mut fixed = known(&[&FOLDERID_UserProfiles, &FOLDERID_Public]);
        fixed.push(profile);
        Some(Self {
            data,
            programs,
            personal,
            fixed,
            windows: Some(known_folder(&FOLDERID_Windows)?),
        })
    }

    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        [&self.data, &self.programs, &self.personal, &self.fixed]
            .into_iter()
            .flatten()
            .chain(&self.windows)
    }

    /// Too much lies in it for it to be the folder of one program.
    fn holds_more(&self, folder: &Path) -> bool {
        folder.parent().is_none() || self.all().any(|place| is_in(place, folder))
    }

    fn may_be_shown(&self, folder: &Path) -> bool {
        let on_a_drive = matches!(
            folder.components().next(),
            Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
        );
        on_a_drive
            && !folder.components().any(|c| c == Component::ParentDir)
            && !self.holds_more(folder)
            && !self
                .personal
                .iter()
                .chain(&self.windows)
                .any(|place| is_in(folder, place))
    }
}

/// Every folder that could be the program's by its name, whether it is there
/// or not.
fn candidates(
    program: &Facts,
    others: &[Facts],
    from_installer: &[PathBuf],
    places: &Places,
) -> Vec<(PathBuf, LeftoverKind)> {
    let mut names = program.names();
    // One that is also somebody else's says nothing, and then the longer or
    // shorter form of it does not either.
    if names
        .iter()
        .any(|name| is_shared(name, others) || is_common(name))
    {
        return Vec::new();
    }
    names.retain(|name| is_plain_file_name(name));

    let named = program.folders.iter().filter(|folder| {
        folder
            .file_name()
            .is_some_and(|n| names.iter().any(|name| same(n, OsStr::new(name))))
    });
    let mut found: Vec<_> = named
        .cloned()
        .map(|folder| (folder, LeftoverKind::Program))
        .collect();
    let mut makers = program.publishers();
    makers.retain(|maker| is_plain_file_name(maker));
    for (roots, kind) in [
        (&places.programs, LeftoverKind::Program),
        (&places.data, LeftoverKind::Data),
    ] {
        for root in roots {
            for name in &names {
                found.push((root.join(name), kind));
                found.extend(makers.iter().map(|m| (root.join(m).join(name), kind)));
            }
        }
    }
    let mut seen = HashSet::new();
    found.retain(|(folder, _)| {
        let is_used = others
            .iter()
            .flat_map(|other| &other.folders)
            // Some say `C:\` or `C:\Program Files`.
            .filter(|theirs| !places.holds_more(theirs))
            .any(|theirs| is_in(theirs, folder) || is_in(folder, theirs))
            || from_installer.iter().any(|theirs| is_in(theirs, folder));
        !is_used
            && places.may_be_shown(folder)
            && seen.insert(folder.to_string_lossy().to_lowercase())
    });
    found
}

// ── What is in them ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Contents {
    bytes: u64,
    files: u64,
    newest: Option<SystemTime>,
    /// There is something in it that can run.
    has_program: bool,
    /// There may be something in it that the user made.
    has_own: bool,
    /// Without it, what it is the key to is lost.
    has_wallet: bool,
}

/// `None` when not everything could be looked at. Links are not followed.
fn contents(folder: &Path) -> Option<Contents> {
    const MOST: usize = 500_000;
    const OWN_FOLDERS: [&str; 13] = [
        "backup",
        "backups",
        "documents",
        "notes",
        "projects",
        "save",
        "saved",
        "saved games",
        "savedata",
        "savegames",
        "saves",
        "screenshots",
        "worlds",
    ];
    const OWN_FILES: [&str; 14] = [
        "blend", "doc", "docx", "kdbx", "odt", "ods", "pdf", "ppt", "pptx", "psd", "sav", "save",
        "xls", "xlsx",
    ];
    let mut found = Contents::default();
    let mut waiting = vec![folder.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).ok()? {
            let entry = entry.ok()?;
            seen += 1;
            if seen > MOST {
                return None;
            }
            let meta = entry.metadata().ok()?;
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if meta.is_symlink() {
                continue;
            }
            found.has_wallet |= name.contains("wallet") || name.contains("keystore");
            if meta.is_dir() {
                found.has_own |= OWN_FOLDERS.contains(&name.as_str());
                waiting.push(entry.path());
                continue;
            }
            let end = name.rsplit_once('.').map_or("", |(_, end)| end);
            found.has_program |= ["exe", "dll", "sys", "com"].contains(&end);
            found.has_own |= OWN_FILES.contains(&end);
            found.bytes += meta.len();
            found.files += 1;
            found.newest = found.newest.max(meta.modified().ok());
        }
    }
    Some(found)
}

/// A folder the search has given a number.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) shown: Leftover,
    was: files::Identity,
}

/// All that has to be known to judge a folder.
pub(super) struct Computer {
    places: Places,
    /// Every entry there is now.
    others: Vec<Facts>,
    /// Folders the Windows Installer has put something in.
    from_installer: Vec<PathBuf>,
    /// Lower case.
    running: Vec<PathBuf>,
    elevated: bool,
    /// This process has rights the programs of the user lack.
    more_rights: bool,
}

pub(super) fn remember(key: &str) -> Option<Facts> {
    let (list, entry) = parse_key(key)?;
    let root = here().open(list, KEY_READ).ok()?;
    let facts = Facts::read(list, &root, entry).ok()?;
    (!facts.name.is_empty()).then_some(facts)
}

fn unclear() -> Said {
    Said::new(
        "leftover.unclear",
        "The list of programs could not be read completely, so nothing was searched.",
    )
}

/// Every entry, or an error when one could not be read: it could be the one
/// that speaks against a folder.
fn entries(machine: &Machine) -> std::io::Result<Vec<Facts>> {
    let is_gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let mut found = Vec::new();
    for (list, _) in LISTS {
        let root = match machine.open(list, KEY_READ) {
            Ok(root) => root,
            Err(e) if is_gone(&e) => continue,
            Err(e) => return Err(e),
        };
        for entry in root.enum_keys() {
            match Facts::read(list, &root, &entry?) {
                Ok(facts) => found.push(facts),
                Err(e) if is_gone(&e) => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(found)
}

impl Computer {
    /// As it is now, unless `program` is still installed.
    pub(super) fn here(program: &Facts) -> Result<Self, Said> {
        const FOLDERS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders";
        let machine = here();
        let others = entries(&machine).map_err(|_| unclear())?;
        if others.iter().any(|other| other.is_same_entry(program)) {
            let said = Said::new(
                "leftover.stillThere",
                "{name} is still in the list of programs, so nothing was searched.",
            );
            return Err(said.with("name", program.name.as_str()));
        }
        let from_installer = match machine
            .machine
            .open_subkey_with_flags(FOLDERS, KEY_READ | KEY_WOW64_64KEY)
        {
            Ok(key) => key
                .enum_values()
                .map(|value| value.map(|(name, _)| PathBuf::from(name)))
                .collect::<Result<_, _>>()
                .map_err(|_| unclear())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(_) => return Err(unclear()),
        };
        Ok(Self {
            places: Places::here().ok_or_else(unclear)?,
            others,
            from_installer,
            running: crate::startup_items::running_programs(),
            elevated: odysync_core::platform::is_elevated(),
            more_rights: machine.more_rights,
        })
    }

    pub(super) fn search(&self, program: &Facts) -> Vec<Seen> {
        // One that does not say where it is could be anywhere. The Windows
        // Installer has a list of its own for those it looks after, and
        // Microsoft's are not in the folder of another maker.
        let one_is_unknown = self.others.iter().any(|other| {
            other.folders.is_empty()
                && !(other.by_installer && other.list != UninstallList::User)
                && (!other.is_from_microsoft() || program.is_from_microsoft())
        });
        let mut found: Vec<Seen> =
            candidates(program, &self.others, &self.from_installer, &self.places)
                .into_iter()
                .filter_map(|(folder, kind)| self.look(folder, kind, one_is_unknown))
                .collect();
        found.sort_by_key(|seen| std::cmp::Reverse(seen.shown.bytes));
        found
    }

    fn look(&self, folder: PathBuf, kind: LeftoverKind, one_is_unknown: bool) -> Option<Seen> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        // Also when a folder above it is a link: then it lies somewhere else.
        let is_link = |p: &Path| std::fs::symlink_metadata(p).map_or(true, |m| m.is_symlink());
        if !std::fs::symlink_metadata(&folder).ok()?.is_dir() || folder.ancestors().any(is_link) {
            return None;
        }
        let was = files::Identity::of_folder(&folder).ok()?;
        let inside = contents(&folder)?;
        if inside.has_program && one_is_unknown {
            return None;
        }
        let changed = inside.newest.and_then(|at| Timestamp::try_from(at).ok());
        let mut cautions = Vec::new();
        if inside.has_wallet {
            cautions.push(Said::new(
                "leftover.caution.wallet",
                "May contain a digital wallet or keys. Without them, what they give access to is lost.",
            ));
        }
        if inside.has_own {
            cautions.push(Said::new(
                "leftover.caution.own",
                "May contain your own files, such as saved games or documents.",
            ));
        }
        if changed.is_some_and(is_today) {
            cautions.push(Said::new(
                "leftover.caution.recent",
                "Something in it was changed today.",
            ));
        }
        let folder = as_written(folder);
        Some(Seen {
            shown: Leftover {
                id: NEXT.fetch_add(1, Ordering::Relaxed),
                kind,
                bytes: inside.bytes,
                files: inside.files,
                changed,
                cautions,
                stays: self.stays(&folder, inside.bytes),
                path: folder,
            },
            was,
        })
    }

    fn stays(&self, folder: &Path, bytes: u64) -> Option<Said> {
        if self.running.iter().any(|program| is_in(program, folder)) {
            return Some(Said::new(
                "leftover.stays.running",
                "A program is running from this folder.",
            ));
        }
        // The shell is only given a path, which must not lead elsewhere by then.
        if self.more_rights && !crate::cleanup::stays_in_place(folder) {
            return Some(crate::cleanup::own_folders());
        }
        if !self.elevated && only_administrators_have(folder, REPLACE) {
            return Some(Said::new(
                "leftover.stays.admin",
                "Only administrators can remove this folder. Start Odysync as administrator \
                 for it.",
            ));
        }
        files::trash_takes(folder, bytes).is_err().then(|| {
            Said::new(
                "leftover.stays.bin",
                "It does not fit into the Recycle Bin, or its drive has none.",
            )
        })
    }
}

/// The path with the capital letters it has on the disk.
fn as_written(folder: PathBuf) -> PathBuf {
    let Ok(real) = std::fs::canonicalize(&folder) else {
        return folder;
    };
    let real = real.to_string_lossy();
    let real = Path::new(real.strip_prefix(r"\\?\").unwrap_or(&real));
    if is_in(real, &folder) && is_in(&folder, real) {
        real.to_path_buf()
    } else {
        folder
    }
}

fn is_today(at: Timestamp) -> bool {
    let Ok(now) = crate::scheduler::local_now() else {
        return true;
    };
    let since_midnight = now.duration_since(now.date().to_datetime(jiff::civil::Time::midnight()));
    Timestamp::now().duration_since(at) <= since_midnight
}

/// Move one of `seen` to the Recycle Bin, if a new search finds just the same.
pub(super) fn recycle(program: &Facts, seen: &mut Vec<Seen>, id: u32) -> (u64, Result<(), Said>) {
    let again = Computer::here(program).map(|computer| computer.search(program));
    recycle_with(again, seen, id, &files::put_in_trash)
}

fn recycle_with(
    again: Result<Vec<Seen>, Said>,
    seen: &mut Vec<Seen>,
    id: u32,
    put: &dyn Fn(&Path) -> Result<(), Said>,
) -> (u64, Result<(), Said>) {
    let Some(at) = seen.iter().position(|s| s.shown.id == id) else {
        return (0, Err(changed()));
    };
    let picked = &seen[at];
    let bytes = picked.shown.bytes;
    let result = again.and_then(|again| {
        let now = again
            .iter()
            .find(|now| {
                now.shown.path == picked.shown.path
                    && now.was == picked.was
                    && (now.shown.bytes, now.shown.files) == (bytes, picked.shown.files)
                    && now.shown.changed == picked.shown.changed
            })
            .ok_or_else(changed)?;
        match &now.shown.stays {
            Some(why) => Err(why.clone()),
            None => put(&now.shown.path),
        }
    });
    if result.is_ok() {
        seen.remove(at);
    }
    (bytes, result)
}

#[cfg(test)]
mod tests;
