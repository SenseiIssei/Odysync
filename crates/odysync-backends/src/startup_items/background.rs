//! Scheduled tasks and services that start with Windows or at the sign-in.
//!
//! Many updaters start this way and not as a startup entry. They are only
//! shown. What belongs to Windows is counted and not listed.

use std::path::{Path, PathBuf};

use odysync_core::said::Said;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundKind {
    Task,
    Service,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// With Windows, before anybody signs in.
    Boot,
    SignIn,
    /// A service that waits until the rush is over.
    Delayed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackgroundItem {
    pub kind: BackgroundKind,
    pub name: String,
    /// The full path of a task, or the short name of a service.
    pub path: String,
    pub when: When,
    pub program: Option<PathBuf>,
    /// What the program says about itself.
    pub publisher: Option<String>,
    pub running: bool,
    /// Its own memory right now. `None` when it is not running, or shares its
    /// process with others.
    pub memory_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BackgroundReport {
    /// The one with the most memory first.
    pub items: Vec<BackgroundItem>,
    /// Microsoft's own, which are not listed.
    pub hidden: usize,
    pub supported: bool,
    /// One of the lists could not be read. The rest is still there.
    pub problem: Option<Said>,
}

/// Look for them. Only reads, but blocks while it does.
pub fn background_items() -> BackgroundReport {
    #[cfg(windows)]
    {
        windows::find()
    }
    #[cfg(not(windows))]
    BackgroundReport::default()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn report(found: Vec<BackgroundItem>, own: &Own, problem: Option<Said>) -> BackgroundReport {
    let all = found.len();
    let mut items: Vec<_> = found.into_iter().filter(|i| !own.made(i)).collect();
    items.sort_by_cached_key(|i| {
        let memory = std::cmp::Reverse(i.memory_bytes.unwrap_or(0));
        (memory, i.name.to_lowercase())
    });
    BackgroundReport {
        hidden: all - items.len(),
        items,
        supported: true,
        problem,
    }
}

/// Folders in which only administrators can put a program.
#[cfg_attr(not(windows), allow(dead_code))]
struct Own {
    folders: Vec<PathBuf>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Own {
    /// Whether Microsoft made it. Any program can say so about itself, which
    /// is why only one that lies where not everybody can put it is believed.
    fn made(&self, item: &BackgroundItem) -> bool {
        let Some(program) = &item.program else {
            return false;
        };
        let says = item
            .publisher
            .as_deref()
            .is_some_and(|p| p.starts_with("Microsoft "));
        says && !runs_something_else(program) && self.folders.iter().any(|f| is_in(program, f))
    }
}

fn is_in(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().all(|wanted| {
        parts
            .next()
            .is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(wanted.as_os_str()))
    })
}

/// Windows' own programs that say nothing about who is behind it.
fn runs_something_else(program: &Path) -> bool {
    const HOSTS: [&str; 8] = [
        "cmd.exe",
        "cscript.exe",
        "msiexec.exe",
        "mshta.exe",
        "powershell.exe",
        "pwsh.exe",
        "rundll32.exe",
        "wscript.exe",
    ];
    let name = program.file_name().unwrap_or_default();
    HOSTS.iter().any(|host| name.eq_ignore_ascii_case(host))
}

#[cfg(windows)]
mod windows {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use odysync_core::said::Said;
    use windows::Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessInformation,
    };
    use windows::Win32::Foundation::{ERROR_MORE_DATA, STATUS_INFO_LENGTH_MISMATCH, VARIANT_BOOL};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::System::Services::{
        ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, SC_ENUM_PROCESS_INFO,
        SC_MANAGER_ENUMERATE_SERVICE, SERVICE_STATE_ALL, SERVICE_WIN32,
    };
    use windows::Win32::System::TaskScheduler::{
        IExecAction, IRegisteredTask, ITaskDefinition, ITaskFolder, ITaskService, TASK_ENUM_HIDDEN,
        TASK_STATE_RUNNING, TASK_TRIGGER_BOOT, TASK_TRIGGER_LOGON, TASK_TRIGGER_TYPE2,
        TaskScheduler,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
    use windows::core::{BSTR, Interface, Owned, PCWSTR};
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};

    use super::super::imp::{company_of, expand, program_of_command};
    use super::super::measure;
    use super::{BackgroundItem, BackgroundKind, BackgroundReport, Own, When, report};
    use crate::com::Apartment;

    pub(super) fn find() -> BackgroundReport {
        let mut items = Vec::new();
        let mut problem = None;
        for list in [tasks(&mut items), services(&mut items)] {
            if let Err(e) = list {
                problem = Some(
                    Said::new(
                        "background.incomplete",
                        "Windows did not give the whole list: {detail}",
                    )
                    .with("detail", e.message()),
                );
            }
        }
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let own = Own {
            folders: ["SystemRoot", "ProgramW6432", "ProgramFiles(x86)"]
                .into_iter()
                .filter_map(folder)
                // Defender keeps its newest version here.
                .chain(
                    folder("ProgramData")
                        .map(|data| data.join(r"Microsoft\Windows Defender\Platform")),
                )
                .collect(),
        };
        report(items, &own, problem)
    }

    // ── Tasks ───────────────────────────────────────────────────────────────

    fn tasks(items: &mut Vec<BackgroundItem>) -> windows::core::Result<()> {
        let _com = Apartment::enter()?;
        let none = VARIANT::default();
        // Programs of this user; what others run is not told.
        let running = measure::memory_by_program();
        // SAFETY: plain calls on objects that live until the end.
        unsafe {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
            service.Connect(&none, &none, &none, &none)?;
            look_in(&service.GetFolder(&BSTR::from("\\"))?, &running, items)
        }
    }

    /// The tasks of one folder and of all below it.
    ///
    /// # Safety
    /// COM has to be open.
    unsafe fn look_in(
        folder: &ITaskFolder,
        running: &HashMap<PathBuf, u64>,
        items: &mut Vec<BackgroundItem>,
    ) -> windows::core::Result<()> {
        // SAFETY: collections count from one, and every object is alive.
        unsafe {
            let tasks = folder.GetTasks(TASK_ENUM_HIDDEN.0)?;
            for i in 1..=tasks.Count()? {
                // One that cannot be read belongs to somebody else.
                if let Ok(task) = tasks.get_Item(&VARIANT::from(i))
                    && let Ok(Some(item)) = look_at(&task, running)
                {
                    items.push(item);
                }
            }
            let folders = folder.GetFolders(0)?;
            for i in 1..=folders.Count()? {
                let Ok(below) = folders.get_Item(&VARIANT::from(i)) else {
                    continue;
                };
                // Hundreds, and all of them Windows' own.
                if below.Path().is_ok_and(|p| p == "\\Microsoft") {
                    continue;
                }
                let _ = look_in(&below, running, items);
            }
        }
        Ok(())
    }

    /// # Safety
    /// COM has to be open.
    unsafe fn look_at(
        task: &IRegisteredTask,
        running: &HashMap<PathBuf, u64>,
    ) -> windows::core::Result<Option<BackgroundItem>> {
        // SAFETY: the task is alive.
        unsafe {
            if !task.Enabled()?.as_bool() {
                return Ok(None);
            }
            let definition = task.Definition()?;
            let Some(when) = starts(&definition)? else {
                return Ok(None);
            };
            let program = program(&definition);
            let memory_bytes = program
                .as_ref()
                .filter(|p| !super::runs_something_else(p))
                .and_then(|p| running.get(&lower(p)).copied());
            Ok(Some(BackgroundItem {
                kind: BackgroundKind::Task,
                name: String::from_utf16_lossy(&task.Name()?),
                path: String::from_utf16_lossy(&task.Path()?),
                when,
                publisher: program.as_deref().and_then(company_of),
                program,
                running: memory_bytes.is_some() || task.State()? == TASK_STATE_RUNNING,
                memory_bytes,
            }))
        }
    }

    /// Whether a task starts by itself with Windows or at the sign-in.
    ///
    /// # Safety
    /// COM has to be open.
    unsafe fn starts(definition: &ITaskDefinition) -> windows::core::Result<Option<When>> {
        let mut when = None;
        // SAFETY: collections count from one, and every object is alive.
        unsafe {
            let triggers = definition.Triggers()?;
            let mut count = 0;
            triggers.Count(&mut count)?;
            for i in 1..=count {
                let trigger = triggers.get_Item(i)?;
                let mut kind = TASK_TRIGGER_TYPE2::default();
                let mut enabled = VARIANT_BOOL::default();
                trigger.Type(&mut kind)?;
                trigger.Enabled(&mut enabled)?;
                match kind {
                    _ if !enabled.as_bool() => {}
                    TASK_TRIGGER_BOOT => return Ok(Some(When::Boot)),
                    TASK_TRIGGER_LOGON => when = Some(When::SignIn),
                    _ => {}
                }
            }
        }
        Ok(when)
    }

    /// The first program a task starts.
    ///
    /// # Safety
    /// COM has to be open.
    unsafe fn program(definition: &ITaskDefinition) -> Option<PathBuf> {
        // SAFETY: collections count from one, and every object is alive.
        unsafe {
            let actions = definition.Actions().ok()?;
            let mut count = 0;
            actions.Count(&mut count).ok()?;
            (1..=count).find_map(|i| {
                let action: IExecAction = actions.get_Item(i).ok()?.cast().ok()?;
                let mut path = BSTR::new();
                action.Path(&mut path).ok()?;
                let path = expand(String::from_utf16_lossy(&path).trim().trim_matches('"'));
                if path.is_empty() {
                    return None;
                }
                let path = PathBuf::from(path);
                // `powershell.exe` and the like go by their name alone.
                let system = PathBuf::from(expand(r"%SystemRoot%\System32")).join(&path);
                Some(if path.is_relative() && system.is_file() {
                    system
                } else {
                    path
                })
            })
        }
    }

    fn lower(path: &Path) -> PathBuf {
        path.to_string_lossy().to_lowercase().into()
    }

    // ── Services ────────────────────────────────────────────────────────────

    /// A service as Windows lists it, running or not.
    struct Listed {
        name: String,
        shown: String,
        /// Zero while it does not run.
        process: u32,
    }

    fn services(items: &mut Vec<BackgroundItem>) -> windows::core::Result<()> {
        let listed = list_services()?;
        let memory = memory_by_process();
        let mut in_process: HashMap<u32, usize> = HashMap::new();
        for service in &listed {
            *in_process.entry(service.process).or_default() += 1;
        }
        let all = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(
                r"SYSTEM\CurrentControlSet\Services",
                KEY_READ | KEY_WOW64_64KEY,
            )
            .map_err(windows::core::Error::from)?;
        for service in listed {
            let Ok(key) = all.open_subkey_with_flags(&service.name, KEY_READ) else {
                continue;
            };
            const AUTOMATIC: u32 = 2;
            if key.get_value::<u32, _>("Start").ok() != Some(AUTOMATIC) {
                continue;
            }
            let delayed = key.get_value::<u32, _>("DelayedAutostart").ok() == Some(1);
            let program = program_of_service(&key);
            let running = service.process != 0;
            let alone = running && in_process.get(&service.process) == Some(&1);
            items.push(BackgroundItem {
                kind: BackgroundKind::Service,
                name: service.shown,
                path: service.name,
                when: if delayed { When::Delayed } else { When::Boot },
                publisher: program.as_deref().and_then(company_of),
                program,
                running,
                memory_bytes: memory.get(&service.process).copied().filter(|_| alone),
            });
        }
        Ok(())
    }

    /// The file behind a service. Many share Windows' own host program and
    /// name a library instead, which says more.
    fn program_of_service(key: &RegKey) -> Option<PathBuf> {
        let library = |key: &RegKey| key.get_value::<String, _>("ServiceDll").ok();
        let command = key.get_value::<String, _>("ImagePath").ok()?;
        let program = program_of_command(&full_path(&command), &|path| path.is_file())?;
        let shared = program
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("svchost.exe"));
        let library = shared
            .then(|| {
                key.open_subkey_with_flags("Parameters", KEY_READ)
                    .ok()
                    .and_then(|key| library(&key))
                    .or_else(|| library(key))
            })
            .flatten();
        Some(library.map_or(program, |library| expand(&library).into()))
    }

    /// The ways a service can write its path that no other program would
    /// understand.
    pub(super) fn full_path(command: &str) -> String {
        let command = command.trim();
        let command = command.strip_prefix(r"\??\").unwrap_or(command);
        let starts = |with: &str| {
            command
                .get(..with.len())
                .filter(|start| start.eq_ignore_ascii_case(with))
                .map(|_| &command[with.len()..])
        };
        if let Some(rest) = starts(r"\SystemRoot\") {
            format!(r"%SystemRoot%\{rest}")
        } else if starts(r"system32\").is_some() {
            format!(r"%SystemRoot%\{command}")
        } else {
            command.to_string()
        }
    }

    fn list_services() -> windows::core::Result<Vec<Listed>> {
        /// The most Windows fills at once.
        const SIZE: usize = 256 * 1024;
        let mut listed = Vec::new();
        // Numbers of eight bytes, because the entries hold pointers.
        let mut buffer = vec![0u64; SIZE / 8];
        let mut resume = 0;
        // SAFETY: the handle is closed by its owner. Windows fills the buffer
        // with entries whose texts lie in the same buffer, and they are copied
        // before it is used again.
        unsafe {
            let manager = Owned::new(OpenSCManagerW(
                PCWSTR::null(),
                PCWSTR::null(),
                SC_MANAGER_ENUMERATE_SERVICE,
            )?);
            loop {
                let (mut missing, mut count) = (0, 0);
                let start = buffer.as_mut_ptr().cast::<u8>();
                let read = EnumServicesStatusExW(
                    *manager,
                    SC_ENUM_PROCESS_INFO,
                    SERVICE_WIN32,
                    SERVICE_STATE_ALL,
                    Some(std::slice::from_raw_parts_mut(start, SIZE)),
                    &mut missing,
                    &mut count,
                    Some(&mut resume),
                    PCWSTR::null(),
                );
                let more = match read {
                    Ok(()) => false,
                    Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() && count > 0 => true,
                    Err(e) => return Err(e),
                };
                let entries = std::slice::from_raw_parts(
                    start.cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                    count as usize,
                );
                listed.extend(entries.iter().map(|entry| Listed {
                    name: String::from_utf16_lossy(entry.lpServiceName.as_wide()),
                    shown: String::from_utf16_lossy(entry.lpDisplayName.as_wide()),
                    process: entry.ServiceStatusProcess.dwProcessId,
                }));
                if !more {
                    return Ok(listed);
                }
            }
        }
    }

    /// The private memory of every process. Asked this way because Windows
    /// does not let everybody open the process of a service. Empty when it
    /// cannot be told.
    fn memory_by_process() -> HashMap<u32, u64> {
        let mut found = HashMap::new();
        let mut buffer = vec![0u64; 64 * 1024];
        // It grows between two calls when a program starts.
        for _ in 0..5 {
            let mut needed = 0;
            // SAFETY: the buffer has the given size.
            let status = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * 8) as u32,
                    &mut needed,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                buffer.resize(needed as usize / 8 + 8 * 1024, 0);
                continue;
            }
            if status.is_err() {
                return found;
            }
            let mut at = 0usize;
            loop {
                // SAFETY: Windows has filled the buffer with entries, and the
                // next one is as far away as the entry says.
                let entry = unsafe {
                    buffer
                        .as_ptr()
                        .cast::<u8>()
                        .add(at)
                        .cast::<SYSTEM_PROCESS_INFORMATION>()
                        .read_unaligned()
                };
                let id = entry.UniqueProcessId.0 as usize as u32;
                found.insert(id, entry.PrivatePageCount as u64);
                if entry.NextEntryOffset == 0 {
                    return found;
                }
                at += entry.NextEntryOffset as usize;
            }
        }
        found
    }

    #[cfg(test)]
    #[test]
    fn this_process_is_among_those_with_memory() {
        let memory = memory_by_process();
        assert!(memory[&std::process::id()] > 100_000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, program: Option<&str>, publisher: Option<&str>) -> BackgroundItem {
        BackgroundItem {
            kind: BackgroundKind::Service,
            name: name.into(),
            path: name.into(),
            when: When::Boot,
            program: program.map(Into::into),
            publisher: publisher.map(Into::into),
            running: false,
            memory_bytes: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_what_is_surely_microsofts_is_hidden() {
        let own = Own {
            folders: vec![r"C:\Windows".into(), r"C:\Program Files".into()],
        };
        let microsoft = Some("Microsoft Corporation");
        for hidden in [
            r"C:\Windows\System32\wscsvc.dll",
            r"c:\WINDOWS\x.exe",
            r"C:\Program Files\Microsoft\Edge\u.exe",
        ] {
            assert!(own.made(&item("a", Some(hidden), microsoft)), "{hidden}");
        }
        for (shown, publisher) in [
            // Anybody can write that into a program of their own.
            (r"C:\Users\me\AppData\Local\u.exe", microsoft),
            (r"C:\Windows2\u.exe", microsoft),
            (r"C:\Windows\u.exe", Some("Microsofty")),
            (r"C:\Windows\u.exe", Some("Valve")),
            (r"C:\Windows\u.exe", None),
            // Says nothing about what it runs.
            (r"C:\Windows\System32\rundll32.exe", microsoft),
        ] {
            assert!(!own.made(&item("a", Some(shown), publisher)), "{shown}");
        }
        assert!(!own.made(&item("a", None, None)));
    }

    #[test]
    fn the_one_with_the_most_memory_is_first() {
        let with = |name: &str, memory_bytes| BackgroundItem {
            memory_bytes,
            ..item(name, None, None)
        };
        let found = vec![with("b", None), with("A", None), with("c", Some(5))];
        let report = report(
            found,
            &Own {
                folders: Vec::new(),
            },
            None,
        );
        let names: Vec<_> = report.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!((names, report.hidden), (vec!["c", "A", "b"], 0));
    }

    #[cfg(windows)]
    #[test]
    fn the_path_of_a_service_is_understood() {
        use super::windows::full_path;
        for (written, meant) in [
            (
                r"\SystemRoot\System32\a.exe -k",
                r"%SystemRoot%\System32\a.exe -k",
            ),
            (r"System32\a.exe", r"%SystemRoot%\System32\a.exe"),
            (r"\??\C:\a.exe", r"C:\a.exe"),
            (r#""C:\a b\c.exe" -x"#, r#""C:\a b\c.exe" -x"#),
            ("ä", "ä"),
        ] {
            assert_eq!(full_path(written), meant);
        }
    }

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        let report = BackgroundReport {
            items: vec![item("a", None, None)],
            hidden: 3,
            supported: true,
            problem: None,
        };
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            serde_json::json!({
                "items": [{
                    "kind": "service", "name": "a", "path": "a", "when": "boot", "program": null,
                    "publisher": null, "running": false, "memory_bytes": null,
                }],
                "hidden": 3,
                "supported": true,
                "problem": null,
            })
        );
        assert_eq!(serde_json::to_value(BackgroundKind::Task).unwrap(), "task");
        assert_eq!(serde_json::to_value(When::SignIn).unwrap(), "sign_in");
        assert_eq!(serde_json::to_value(When::Delayed).unwrap(), "delayed");
    }

    /// Reads only.
    #[test]
    fn this_computer_can_be_asked() {
        let start = std::time::Instant::now();
        let report = background_items();
        assert_eq!(report.supported, cfg!(windows));
        assert_eq!(report.problem, None);
        println!("{} hidden, {:?}", report.hidden, start.elapsed());
        for i in &report.items {
            println!("{i:?}");
        }
    }
}
