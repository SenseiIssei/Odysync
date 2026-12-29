//! What Windows knows about who uses a file.

use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use odysync_core::{Error, Result, Said};
use windows::Wdk::Storage::FileSystem::{
    FileProcessIdsUsingFileInformation, NtQueryInformationFile,
};
use windows::Win32::Foundation::{HANDLE, HWND, STATUS_INFO_LENGTH_MISMATCH};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, GetDriveTypeW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::IO::IO_STATUS_BLOCK;
use windows::Win32::System::RestartManager::{
    RM_PROCESS_INFO, RmConsole, RmCritical, RmExplorer, RmService,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::Shell::{
    FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS, FileOpenDialog,
    IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::PCWSTR;

use self::quick::{Mapped, may_be_loaded, no_handle};
use super::{Blocker, Closing, EXAMPLES, Found, Kind, Limits, Search};
use crate::helper::call::Cancel;
use crate::open_programs::windows::{Process, close as ask_to_close, described, each, look_at};
use crate::open_programs::{no_window, not_yours};

#[path = "quick.rs"]
mod quick;

/// The processes behind each number of a search.
pub type Held = HashMap<u32, Vec<Process>>;

/// Up to here every file is asked about. Only then is it worth finding out
/// what all the processes have in memory, which takes half a second.
const FEW: u32 = 150;

const DRIVE_REMOTE: u32 = 4;
/// The number of the process that is Windows' kernel.
const KERNEL: u32 = 4;

fn said(id: &'static str, en: &'static str, key: &'static str, value: &str) -> Said {
    Said::new(id, en).with(key, value)
}

/// Opened only to ask about it. Nobody is kept from anything by that, and a
/// file that lies in the cloud stays there.
fn open(path: &Path, follow: bool) -> std::io::Result<File> {
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if !follow {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(flags.0)
        .open(path)
}

/// Who uses this file. The answer is in `room`, which grows when it has to.
fn users<'a>(file: &File, room: &'a mut Vec<usize>) -> windows::core::Result<&'a [usize]> {
    loop {
        let mut status = IO_STATUS_BLOCK::default();
        // SAFETY: the handle is open, and the length is that of `room`.
        let result = unsafe {
            NtQueryInformationFile(
                HANDLE(file.as_raw_handle()),
                &mut status,
                room.as_mut_ptr().cast(),
                size_of_val(room.as_slice()) as u32,
                FileProcessIdsUsingFileInformation,
            )
        };
        if result == STATUS_INFO_LENGTH_MISMATCH && room.len() < 1 << 16 {
            room.resize(room.len() * 2, 0);
            continue;
        }
        result.ok()?;
        // A number of 32 bits, and then the processes, each as wide as a pointer.
        let count = room[0] as u32 as usize;
        return Ok(room.get(1..=count).unwrap_or_default());
    }
}

fn on_another_computer(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
            // SAFETY: ends with a zero.
            unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_REMOTE }
        }
        _ => false,
    }
}

/// The files one process uses.
#[derive(Default)]
struct Used {
    count: u32,
    examples: Vec<PathBuf>,
}

impl Used {
    fn add(&mut self, other: Self) {
        self.count += other.count;
        self.examples.extend(other.examples);
        self.examples.truncate(EXAMPLES);
    }
}

/// What one thread has asked about so far.
struct Asked {
    by_process: HashMap<u32, Used>,
    checked: u32,
    unchecked: u32,
    room: Vec<usize>,
}

impl Asked {
    fn new() -> Self {
        Self {
            by_process: HashMap::new(),
            checked: 0,
            unchecked: 0,
            room: vec![0; 64],
        }
    }

    fn ask(&mut self, path: &Path, file: &File) -> windows::core::Result<()> {
        for &pid in users(file, &mut self.room)? {
            let used = self.by_process.entry(pid as u32).or_default();
            used.count += 1;
            if used.examples.len() < EXAMPLES {
                used.examples.push(path.to_path_buf());
            }
        }
        self.checked += 1;
        Ok(())
    }

    fn look(&mut self, path: &Path) {
        match open(path, false).map(|file| self.ask(path, &file)) {
            Ok(Ok(())) => {}
            // Gone since the folder was read: nobody uses it.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => self.unchecked += 1,
        }
    }

    fn add(&mut self, other: Self) {
        self.checked += other.checked;
        self.unchecked += other.unchecked;
        for (pid, used) in other.by_process {
            self.by_process.entry(pid).or_default().add(used);
        }
    }
}

/// Everything below a folder, and whether that was all of it.
///
/// For each file Windows goes through everything that is open anywhere, which
/// takes it 4 to 20 ms. In a large folder only those are asked about that
/// somebody may use. Several threads ask at once, but not all the processor
/// has and after everybody else, and what is nearest to the folder comes first.
fn below(root: &Path, handle: &File, limits: Limits, stop: &AtomicBool) -> (Asked, bool) {
    let started = Instant::now();
    let cut = AtomicBool::new(false);
    let over = || {
        let over = started.elapsed() >= limits.time || stop.load(Ordering::Relaxed);
        if over {
            cut.store(true, Ordering::Relaxed);
        }
        over
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4));
    let files = AtomicU32::new(0);
    let mapped = OnceLock::new();
    let unused = |path: &Path| {
        files.fetch_add(1, Ordering::Relaxed) >= FEW
            && !may_be_loaded(path)
            && no_handle(path)
            && mapped
                .get_or_init(|| Mapped::below(root, handle))
                .as_ref()
                .is_some_and(|m| !m.has(path))
    };
    let (give, take) = sync_channel::<(PathBuf, bool)>(64);
    let take = Mutex::new(take);
    let mut all = Asked::new();
    std::thread::scope(|scope| {
        let work = || {
            // SAFETY: only about this thread, which ends with the search.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            let mut asked = Asked::new();
            loop {
                let next = take.lock().unwrap_or_else(PoisonError::into_inner).recv();
                let Ok((path, folder)) = next else {
                    return asked;
                };
                // Still taken off, so that the search below comes to its end.
                if over() {
                    continue;
                }
                if !folder && unused(&path) {
                    asked.checked += 1;
                } else {
                    asked.look(&path);
                }
            }
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();

        // The folder itself was the first.
        let mut seen = 1;
        let mut folders = VecDeque::from([root.to_path_buf()]);
        'search: while let Some(folder) = folders.pop_front() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                all.unchecked += 1;
                continue;
            };
            for entry in entries {
                if seen >= limits.entries {
                    cut.store(true, Ordering::Relaxed);
                    break 'search;
                }
                if over() {
                    break 'search;
                }
                seen += 1;
                let Ok(entry) = entry else {
                    all.unchecked += 1;
                    continue;
                };
                // A link counts as neither, so a search never leaves the folder.
                let folder = entry.file_type().is_ok_and(|t| t.is_dir());
                if folder {
                    folders.push_back(entry.path());
                }
                if give.send((entry.path(), folder)).is_err() {
                    break 'search;
                }
            }
        }
        drop(give);
        for worker in workers {
            match worker.join() {
                Ok(asked) => all.add(asked),
                Err(_) => cut.store(true, Ordering::Relaxed),
            }
        }
    });
    (all, !cut.load(Ordering::Relaxed))
}

pub fn find(path: &Path, limits: Limits, stop: &AtomicBool) -> Result<Search> {
    let shown = path.display().to_string();
    if on_another_computer(path) {
        let en = "{path} is on another computer. Only that one knows which programs use it.";
        return Err(Error::Said(said("blocked.network", en, "path", &shown)));
    }
    let not_found = || {
        let en = "{path} does not exist.";
        Error::Said(said("blocked.notFound", en, "path", &shown))
    };
    let unreadable = |detail: String| {
        let en = "Windows does not say who uses {path}: {detail}";
        let said = said("blocked.unreadable", en, "path", &shown);
        Error::Said(said.with("detail", detail))
    };
    if !path.is_absolute() {
        return Err(not_found());
    }
    let root = open(path, true).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => not_found(),
        _ => unreadable(e.to_string()),
    })?;
    let folder = root.metadata().is_ok_and(|m| m.is_dir());

    let mut asked = Asked::new();
    asked
        .ask(path, &root)
        .map_err(|e| unreadable(e.message()))?;
    let mut complete = true;
    if folder {
        let (all, everything) = below(path, &root, limits, stop);
        asked.add(all);
        complete = everything;
    }
    let Asked {
        by_process,
        checked,
        unchecked,
        ..
    } = asked;

    let (programs, held) = programs(by_process)?;
    Ok(Search {
        found: Found {
            path: path.to_path_buf(),
            folder,
            checked,
            unchecked,
            complete,
            programs,
        },
        held,
    })
}

/// Processes with the same file are one program.
struct Group {
    exe: Option<PathBuf>,
    /// For those Windows shows nobody.
    fallback: String,
    kernel: bool,
    count: u32,
    processes: Vec<Process>,
    used: Used,
}

fn programs(mut by_process: HashMap<u32, Used>) -> Result<(Vec<Blocker>, Held)> {
    // This one only looked.
    by_process.remove(&std::process::id());
    if by_process.is_empty() {
        return Ok((Vec::new(), Held::new()));
    }
    // Who started whom, for the windows of programs that consist of several.
    let mut parents = HashMap::new();
    let mut names = HashMap::new();
    each(|entry| {
        parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        if by_process.contains_key(&entry.th32ProcessID) {
            names.insert(entry.th32ProcessID, text(&entry.szExeFile));
        }
    })?;

    let mut path = vec![0u16; 32_768];
    let mut groups: HashMap<String, Group> = HashMap::new();
    for (pid, used) in by_process {
        let seen = look_at(pid, &mut path);
        let Some(name) = names.remove(&pid) else {
            // It has ended in the meantime.
            continue;
        };
        let (process, exe) = seen.unzip();
        let key = exe
            .as_ref()
            .map_or_else(|| name.clone(), |e| e.display().to_string());
        let group = groups.entry(key.to_lowercase()).or_insert_with(|| Group {
            exe,
            fallback: name,
            kernel: pid == KERNEL,
            count: 0,
            processes: Vec::new(),
            used: Used::default(),
        });
        group.count += 1;
        group.processes.extend(process);
        group.used.add(used);
    }

    let mut list = Vec::new();
    for (_, mut group) in groups {
        if let Some(exe) = &group.exe {
            with_parents(&mut group.processes, exe, &parents, &mut path);
        }
        list.push((judge(&group), group));
    }
    // What somebody can do something about comes first.
    list.sort_by_cached_key(|((name, _, why), _)| (why.is_some(), name.to_lowercase()));

    let mut held = Held::new();
    let programs = (0u32..)
        .zip(list)
        .map(|(number, ((name, kind, why), group))| {
            if why.is_none() {
                held.insert(number, group.processes);
            }
            Blocker {
                number,
                name,
                exe: group.exe,
                kind,
                processes: group.count,
                files: group.used.examples,
                file_count: group.used.count,
                can_close: why.is_none(),
                why,
            }
        })
        .collect();
    Ok((programs, held))
}

/// Add the processes that started these and are the same program: the window
/// of a browser belongs to another process than the one that uses the file.
fn with_parents(
    processes: &mut Vec<Process>,
    exe: &Path,
    parents: &HashMap<u32, u32>,
    path: &mut [u16],
) {
    let mut at = 0;
    while let Some(child) = processes.get(at) {
        at += 1;
        let Some(&parent) = parents.get(&child.id()) else {
            continue;
        };
        if processes.iter().any(|p| p.id() == parent) {
            continue;
        }
        if let Some((process, file)) = look_at(parent, path)
            && file == exe
            && process.started_before(child)
        {
            processes.push(process);
        }
    }
}

/// Its name, what it is, and why it is not to be closed.
fn judge(group: &Group) -> (String, Kind, Option<Said>) {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned());
    let plain = group.exe.as_deref().and_then(stem);
    let plain = plain.unwrap_or_else(|| group.fallback.clone());
    let system = |name: String| {
        let en = "{name} belongs to Windows and is not closed.";
        let why = said("blocked.system", en, "name", &name);
        (name, Kind::System, Some(why))
    };
    if group.kernel {
        return system("Windows".into());
    }
    if group.processes.is_empty() {
        let why = not_yours(&plain).said();
        return (plain, Kind::System, Some(why));
    }
    let (list, in_reach) = match described(&plain, &group.processes) {
        Ok(known) => known,
        Err(e) => return (plain, Kind::Program, Some(e.said())),
    };
    let name = list.iter().map(|p| text(&p.strAppName));
    let name = name.into_iter().find(|n| !n.is_empty()).unwrap_or(plain);
    let is = |kind| {
        list.iter()
            .any(|p: &RM_PROCESS_INFO| p.ApplicationType == kind)
    };
    if is(RmCritical) {
        return system(name);
    }
    let (kind, why) = if is(RmService) {
        let en = "{name} is a service. Odysync does not stop services.";
        (
            Kind::Service,
            Some(said("blocked.service", en, "name", &name)),
        )
    } else if is(RmExplorer) {
        let en = "Windows Explorer uses it. Close its window, or choose another folder there.";
        (Kind::Explorer, Some(Said::new("blocked.explorer", en)))
    } else if is(RmConsole) {
        let en = "{name} runs in a console, perhaps in the middle of its work. Close it yourself.";
        (
            Kind::Console,
            Some(said("blocked.console", en, "name", &name)),
        )
    } else if !in_reach {
        (Kind::Program, Some(not_yours(&name).said()))
    } else if !crate::open_programs::windows::any_window(&list) {
        (Kind::Program, Some(no_window(&name).said()))
    } else {
        (Kind::Program, None)
    };
    (name, kind, why)
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

pub async fn close(mut search: Search, numbers: &[u32], cancel: &Cancel) -> Vec<Closing> {
    let mut done = Vec::new();
    for program in search.found.programs {
        let number = program.number;
        if !numbers.contains(&number) {
            continue;
        }
        let why = match search.held.remove(&number) {
            None => program.why,
            Some(processes) => close_one(&program.name, processes, cancel)
                .await
                .err()
                .map(|e| match e.said() {
                    said if said.id == "openProgram.staysOpen" => stays_open(&program.name),
                    said => said,
                }),
        };
        done.push(Closing {
            number,
            name: program.name,
            closed: why.is_none(),
            why,
        });
    }
    done
}

fn stays_open(name: &str) -> Said {
    let en = "{name} stayed open, perhaps because of unsaved work.";
    said("blocked.staysOpen", en, "name", name)
}

async fn close_one(name: &str, mut processes: Vec<Process>, cancel: &Cancel) -> Result<()> {
    // Somebody may have closed it since the search.
    processes.retain(|p| !p.has_ended());
    if processes.is_empty() {
        return Ok(());
    }
    if cancel.is_pressed() {
        return Err(Error::Said(stays_open(name)));
    }
    // It is not started again: the file is what somebody wants.
    ask_to_close(name, processes, cancel).await.map(drop)
}

/// The dialog needs a thread that belongs to it alone.
pub fn pick(folder: bool, owner: isize) -> Result<Option<PathBuf>> {
    std::thread::spawn(move || {
        // SAFETY: opened and closed on this thread, with everything in between.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let picked = ask(folder, owner);
            CoUninitialize();
            picked
        }
    })
    .join()
    .map_err(|_| std::io::Error::other("the dialog ended"))?
    .map_err(|e| std::io::Error::from(e).into())
}

/// # Safety
/// COM has to be ready on this thread.
unsafe fn ask(folder: bool, owner: isize) -> windows::core::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    // ERROR_CANCELLED, as the dialog says it.
    const CLOSED: windows::core::HRESULT = windows::core::HRESULT(0x8007_04C7_u32 as i32);
    // SAFETY: the caller made COM ready, and the text is given back once.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut options =
            dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_DONTADDTORECENT;
        if folder {
            options |= FOS_PICKFOLDERS;
        }
        dialog.SetOptions(options)?;
        match dialog.Show(Some(HWND(owner as *mut _))) {
            Err(e) if e.code() == CLOSED => return Ok(None),
            shown => shown?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let picked = PathBuf::from(std::ffi::OsString::from_wide(path.as_wide()));
        CoTaskMemFree(Some(path.as_ptr().cast()));
        Ok(Some(picked))
    }
}
