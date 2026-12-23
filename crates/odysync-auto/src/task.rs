//! The scheduled task that starts unattended care, and the way there from the
//! tasks older versions left behind.
//!
//! Version 3.1.1 had `odysync care --yes` run at noon, with a console window.
//! The task keeps its name, its hour and whether it is switched off; only what
//! it starts and when changes. A task somebody changed by hand is not touched.
//!
//! Tasks have the rights of the user and nothing more.

use std::io;
use std::path::Path;

use jiff::Timestamp;
use jiff::civil::DateTime;
use odysync_backends::scheduler::{next_start, xml_text};
use odysync_core::error::{Error, Result};

use crate::store::{Frequency, Store};

/// The name since 3.1.1, so that there is never a second task beside it.
pub const CARE_TASK: &str = "OdysyncCare";

/// What the task starts, next to the other programs of Odysync.
pub const PROGRAM: &str = "odysync-background.exe";
const CLI: &str = "odysync.exe";

/// How Windows notices a good moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wake {
    /// It says when nobody is there.
    Idle,
    /// For accounts that may not ask for that: look every half hour. The
    /// program ends within milliseconds when the moment is not right.
    HalfHourly,
}

/// A scheduled task: where it is, and its definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub path: String,
    pub xml: String,
}

/// The task scheduler, so that a test can stand in for it.
trait Scheduler {
    /// The tasks directly in the root, where Odysync has always put its own.
    fn own_level(&self) -> Result<Vec<Task>>;
    /// The tasks of all folders except those of Windows itself.
    fn everywhere(&self) -> Result<Vec<Task>>;
    /// Write a definition, in one step: when it fails, the old one stays.
    fn write(&self, path: &str, xml: &str, exists: bool) -> Result<()>;
    fn delete(&self, path: &str) -> Result<()>;
}

/// What an existing task does, as far as it matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Existing {
    program: String,
    arguments: String,
    user: Option<String>,
    enabled: bool,
    /// Somebody gave it administrator rights. Odysync never does.
    raised: bool,
    /// Hour and minute, and how often, if it is one of the schedules Odysync
    /// itself writes.
    when: Option<(i32, i32, Frequency)>,
}

/// What became of the tasks of an older version.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moved {
    /// Now up to date.
    pub changed: Vec<String>,
    /// They start our program, but in a way Odysync never wrote: left alone.
    pub foreign: Vec<String>,
    /// Should have been changed and were not. They work as before.
    pub failed: Vec<(String, String)>,
}

pub fn is_care(path: &str) -> bool {
    path.trim_start_matches('\\')
        .eq_ignore_ascii_case(CARE_TASK)
}

/// `\\?\C:\x` and `"C:\x"` name the same file as `C:\x`, and all three stand in
/// real tasks.
fn plain(path: &str) -> String {
    let path = path.trim().trim_matches('"');
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path.replace('/', "\\").to_lowercase()
}

fn same_file(a: &str, b: &Path) -> bool {
    plain(a) == plain(&b.to_string_lossy())
}

fn is_in(program: &str, dir: &Path) -> bool {
    let dir = plain(&dir.to_string_lossy());
    let dir = dir.trim_end_matches('\\');
    plain(program)
        .rsplit_once('\\')
        .is_some_and(|(parent, _)| parent == dir)
}

fn unreadable(e: impl std::fmt::Display) -> Error {
    Error::Config(format!("the scheduled task could not be read: {e}"))
}

/// `None` when the task does not start exactly one program.
fn read(xml: &str) -> Result<Option<Existing>> {
    let doc = roxmltree::Document::parse(xml).map_err(unreadable)?;
    let root = doc.root_element();
    let actions: Vec<_> = find(root, "Actions")
        .into_iter()
        .flat_map(|a| a.children())
        .filter(roxmltree::Node::is_element)
        .collect();
    let [action] = actions[..] else {
        return Ok(None);
    };
    let text = |parent, name| {
        find(parent, name)
            .and_then(|n| n.text())
            .map(|t| t.trim().to_string())
    };
    let Some(program) = text(action, "Command") else {
        return Ok(None);
    };
    let settings = root.children().find(|n| n.tag_name().name() == "Settings");
    let enabled = settings.is_none_or(|settings| {
        settings
            .children()
            .find(|n| n.tag_name().name() == "Enabled")
            .and_then(|n| n.text())
            .is_none_or(|t| t.trim() != "false")
    });
    let triggers: Vec<_> = find(root, "Triggers")
        .into_iter()
        .flat_map(|t| t.children())
        .filter(|n| n.tag_name().name() == "CalendarTrigger")
        .collect();
    let when = match triggers[..] {
        [trigger] => {
            // Every second day is a choice somebody made by hand.
            let every = |schedule, interval| {
                find(trigger, schedule)
                    .is_some_and(|s| text(s, interval).is_none_or(|count| count == "1"))
            };
            let often = if every("ScheduleByWeek", "WeeksInterval") {
                Some(Frequency::Weekly)
            } else if every("ScheduleByDay", "DaysInterval") {
                Some(Frequency::Daily)
            } else {
                None
            };
            // "2026-10-30T12:00:00", sometimes with a time zone behind it.
            let clock = text(trigger, "StartBoundary")
                .and_then(|t| t.get(..19)?.parse::<DateTime>().ok())
                .map(|t| (i32::from(t.hour()), i32::from(t.minute())));
            clock.zip(often).map(|((h, m), often)| (h, m, often))
        }
        _ => None,
    };
    Ok(Some(Existing {
        program,
        arguments: text(action, "Arguments").unwrap_or_default(),
        user: find(root, "Principals").and_then(|p| text(p, "UserId")),
        enabled,
        raised: find(root, "Principals")
            .and_then(|p| text(p, "RunLevel"))
            .is_some_and(|level| level == "HighestAvailable"),
        when,
    }))
}

/// The first element called `name` below `parent`.
fn find<'a, 'x>(parent: roxmltree::Node<'a, 'x>, name: &str) -> Option<roxmltree::Node<'a, 'x>> {
    parent
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

/// The definition of the care task.
///
/// Daily even when care is weekly: whether a run is due is decided by the
/// program, and a chance missed on Monday must not cost a week.
fn definition(program: &Path, start: DateTime, enabled: bool, wake: Wake) -> String {
    let program = program.to_string_lossy();
    let program = program.strip_prefix(r"\\?\").unwrap_or(&program);
    let (idle, repeat) = match wake {
        Wake::Idle => ("<IdleTrigger><Enabled>true</Enabled></IdleTrigger>", ""),
        Wake::HalfHourly => (
            "",
            "<Repetition><Interval>PT30M</Interval><Duration>P1D</Duration>\
             <StopAtDurationEnd>false</StopAtDurationEnd></Repetition>",
        ),
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Odysync automatic care</Description></RegistrationInfo>
  <Triggers>
    {idle}
    <CalendarTrigger>
      {repeat}
      <StartBoundary>{start}</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>true</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <Enabled>{enabled}</Enabled>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{program}</Command></Exec>
  </Actions>
</Task>"#,
        start = start.strftime("%Y-%m-%dT%H:%M:%S"),
        program = xml_text(program),
    )
}

/// The same definition with other arguments, everything else as it was.
fn with_arguments(xml: &str, arguments: &str) -> Result<String> {
    let doc = roxmltree::Document::parse(xml).map_err(unreadable)?;
    let old = doc
        .descendants()
        .find(|n| n.tag_name().name() == "Arguments")
        .and_then(|n| n.first_child())
        .ok_or_else(|| unreadable("it has no arguments"))?
        .range();
    Ok(format!(
        "{}{}{}",
        &xml[..old.start],
        xml_text(arguments),
        &xml[old.end..]
    ))
}

fn write_care(
    scheduler: &impl Scheduler,
    path: &str,
    program: &Path,
    start: DateTime,
    enabled: bool,
    exists: bool,
) -> Result<()> {
    let write = |wake| {
        let xml = definition(program, start, enabled, wake);
        scheduler.write(path, &xml, exists)
    };
    write(Wake::Idle).or_else(|e| match &e {
        Error::Io(io) if io.kind() == io::ErrorKind::PermissionDenied => write(Wake::HalfHourly),
        _ => Err(e),
    })
}

/// Remember how often and when, before the task exists that asks. `afresh`:
/// care was off until now.
pub fn remember(store: &Store, frequency: Frequency, time: &str, afresh: bool) -> Result<()> {
    let now = Timestamp::now();
    let mut settings = store.settings()?;
    settings.frequency = frequency;
    settings.time = Some(time.to_string());
    if afresh || settings.since.is_none() {
        settings.since = Some(now);
    }
    store.save_settings(&settings)?;
    Ok(())
}

/// Bring the tasks an older version left for `me` up to date.
///
/// `dir` is where this Odysync is installed. Only a task that starts the
/// `odysync.exe` there, with exactly the arguments Odysync wrote, is changed.
fn move_tasks(
    scheduler: &impl Scheduler,
    store: &Store,
    dir: &Path,
    me: &[String],
    now: DateTime,
) -> Result<Moved> {
    let program = dir.join(PROGRAM);
    let mut moved = Moved::default();
    // Without the new program there is nothing to change to.
    if !program.is_file() {
        return Ok(moved);
    }
    for task in scheduler.own_level()? {
        let Ok(Some(old)) = read(&task.xml) else {
            continue;
        };
        let mine = old
            .user
            .as_ref()
            .is_none_or(|user| me.iter().any(|m| m.eq_ignore_ascii_case(user)));
        if !mine || !same_file(&old.program, &dir.join(CLI)) {
            continue;
        }
        let is_care = is_care(&task.path);
        let done = match (old.arguments.as_str(), old.when) {
            ("care --yes", Some((h, m, often))) if is_care && !old.raised => next_start(now, h, m)
                .and_then(|start| {
                    remember(store, often, &format!("{h:02}:{m:02}"), false)?;
                    write_care(scheduler, &task.path, &program, start, old.enabled, true)
                }),
            // Before `--unattended` it took developer packages along.
            ("apply --yes", _) => with_arguments(&task.xml, "apply --yes --unattended")
                .and_then(|xml| scheduler.write(&task.path, &xml, true)),
            // What this version writes, and care under a name of its own.
            ("apply --yes --unattended", _) => continue,
            ("care --yes", _) if !is_care => continue,
            _ => {
                moved.foreign.push(task.path);
                continue;
            }
        };
        match done {
            Ok(()) => moved.changed.push(task.path),
            Err(e) => moved.failed.push((task.path, e.to_string())),
        }
    }
    Ok(moved)
}

/// Remove every task that starts something in `dir`, whoever it belongs to.
/// For the uninstaller: afterwards they would start nothing.
fn remove_tasks(scheduler: &impl Scheduler, dir: &Path) -> Result<usize> {
    let mut removed = 0;
    let mut problem = None;
    for task in scheduler.everywhere()? {
        let ours = matches!(read(&task.xml), Ok(Some(t)) if is_in(&t.program, dir));
        if ours {
            match scheduler.delete(&task.path) {
                Ok(()) => removed += 1,
                Err(e) => problem = Some(e),
            }
        }
    }
    problem.map_or(Ok(removed), Err)
}

/// Switch unattended care on, or change its hour or how often it runs.
pub fn turn_on(store: &Store, dir: &Path, frequency: Frequency, time: &str) -> Result<()> {
    let (h, m) = odysync_backends::scheduler::parse_time(time)?;
    let start = next_start(odysync_backends::scheduler::local_now()?, h, m)?;
    windows_tasks::with(|tasks| {
        let path = format!("\\{CARE_TASK}");
        let exists = tasks.own_level()?.iter().any(|t| is_care(&t.path));
        remember(store, frequency, time, !exists)?;
        write_care(tasks, &path, &dir.join(PROGRAM), start, true, exists)
    })
}

/// The care task as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CareTask {
    pub enabled: bool,
    /// It starts the program without a window.
    pub quiet: bool,
    /// "12:00", unless somebody gave it another kind of trigger.
    pub time: Option<String>,
}

fn care_in(scheduler: &impl Scheduler) -> Result<Option<CareTask>> {
    let tasks = scheduler.own_level()?;
    let Some(task) = tasks.iter().find(|t| is_care(&t.path)) else {
        return Ok(None);
    };
    Ok(read(&task.xml)?.map(|t| CareTask {
        enabled: t.enabled,
        quiet: plain(&t.program).ends_with(&format!("\\{PROGRAM}")),
        time: t.when.map(|(h, m, _)| format!("{h:02}:{m:02}")),
    }))
}

pub fn care_task() -> Result<Option<CareTask>> {
    windows_tasks::with(care_in)
}

/// Switch unattended care off. The settings stay for the next time.
pub fn turn_off() -> Result<()> {
    windows_tasks::with(|tasks| {
        if tasks.own_level()?.iter().any(|t| is_care(&t.path)) {
            tasks.delete(&format!("\\{CARE_TASK}"))?;
        }
        Ok(())
    })
}

/// [`move_tasks`] for the Odysync this program belongs to. Quick, and without
/// effect when there is nothing old.
pub fn move_old_tasks(store: &Store) -> Result<Moved> {
    let dir = own_dir()?;
    // Before asking anything: only an installation has the new program.
    if !dir.join(PROGRAM).is_file() {
        return Ok(Moved::default());
    }
    // A task written with raised rights could later not be switched off
    // without them. The next ordinary start does it.
    if windows_tasks::raised() {
        return Ok(Moved::default());
    }
    let now = odysync_backends::scheduler::local_now()?;
    let moved =
        windows_tasks::with(|tasks| move_tasks(tasks, store, &dir, &windows_tasks::me()?, now))?;
    for path in &moved.changed {
        tracing::info!(task = path, "scheduled task brought up to date");
    }
    for path in &moved.foreign {
        tracing::info!(
            task = path,
            "scheduled task was changed by hand, left alone"
        );
    }
    for (path, error) in &moved.failed {
        tracing::warn!(task = path, error, "scheduled task stays as it was");
    }
    Ok(moved)
}

/// [`remove_tasks`] for the Odysync this program belongs to.
pub fn remove_own_tasks() -> Result<usize> {
    let dir = own_dir()?;
    windows_tasks::with(|tasks| remove_tasks(tasks, &dir))
}

fn own_dir() -> Result<std::path::PathBuf> {
    let program = std::env::current_exe()?;
    program
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::Config("this program is in no directory".into()))
}

pub(crate) use windows_tasks::me;

/// The real task scheduler, asked directly: no process, no temporary file.
mod windows_tasks {
    use super::{Error, Result, Scheduler, Task, io};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION_TYPE, TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
        TOKEN_USER, TokenElevationType, TokenElevationTypeFull, TokenUser,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::TaskScheduler::{
        ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_ENUM_HIDDEN,
        TASK_LOGON_INTERACTIVE_TOKEN, TASK_UPDATE, TaskScheduler,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::{BSTR, PWSTR};

    pub struct Tasks {
        pub service: ITaskService,
    }

    /// An error Windows gave. Missing rights stay recognisable.
    pub fn told(e: windows::core::Error) -> Error {
        const E_ACCESSDENIED: i32 = 0x8007_0005_u32 as i32;
        let kind = if e.code().0 == E_ACCESSDENIED {
            io::ErrorKind::PermissionDenied
        } else {
            io::ErrorKind::Other
        };
        Error::Io(io::Error::new(kind, format!("task scheduler: {e}")))
    }

    /// Ask the task scheduler of this computer.
    pub fn with<T>(ask: impl FnOnce(&Tasks) -> Result<T>) -> Result<T> {
        struct Entered(bool);
        impl Drop for Entered {
            fn drop(&mut self) {
                if self.0 {
                    // SAFETY: as often as it was entered, after the service is
                    // gone.
                    unsafe { CoUninitialize() };
                }
            }
        }
        // SAFETY: left again by `Entered`, which outlives the service.
        let _entered = Entered(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
        let none = VARIANT::default();
        // SAFETY: plain calls on an object that was just created.
        let service: ITaskService = unsafe {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL).map_err(told)?;
            service.Connect(&none, &none, &none, &none).map_err(told)?;
            service
        };
        ask(&Tasks { service })
    }

    impl Tasks {
        fn root(&self) -> Result<ITaskFolder> {
            // SAFETY: a connected service.
            unsafe { self.service.GetFolder(&BSTR::from("\\")) }.map_err(told)
        }
    }

    /// The tasks of one folder. One that cannot be read belongs to somebody
    /// else and is left out.
    fn tasks_in(folder: &ITaskFolder, into: &mut Vec<Task>) -> Result<()> {
        // SAFETY: collections count from one, and every object is alive.
        unsafe {
            let tasks = folder.GetTasks(TASK_ENUM_HIDDEN.0).map_err(told)?;
            for i in 1..=tasks.Count().map_err(told)? {
                let task = tasks
                    .get_Item(&VARIANT::from(i))
                    .and_then(|t| Ok((t.Path()?, t.Xml()?)));
                if let Ok((path, xml)) = task {
                    into.push(Task {
                        path: String::from_utf16_lossy(&path),
                        xml: String::from_utf16_lossy(&xml),
                    });
                }
            }
        }
        Ok(())
    }

    fn folders_below(folder: &ITaskFolder, into: &mut Vec<Task>) -> Result<()> {
        // SAFETY: as above.
        unsafe {
            let folders = folder.GetFolders(0).map_err(told)?;
            for i in 1..=folders.Count().map_err(told)? {
                let Ok(below) = folders.get_Item(&VARIANT::from(i)) else {
                    continue;
                };
                // Hundreds, and all of them Windows' own.
                if below.Path().is_ok_and(|p| p == "\\Microsoft") {
                    continue;
                }
                // A folder that keeps its tasks to itself holds none of ours.
                let _ = tasks_in(&below, into);
                let _ = folders_below(&below, into);
            }
        }
        Ok(())
    }

    impl Scheduler for Tasks {
        fn own_level(&self) -> Result<Vec<Task>> {
            let mut tasks = Vec::new();
            tasks_in(&self.root()?, &mut tasks)?;
            Ok(tasks)
        }

        fn everywhere(&self) -> Result<Vec<Task>> {
            let mut tasks = self.own_level()?;
            folders_below(&self.root()?, &mut tasks)?;
            Ok(tasks)
        }

        fn write(&self, path: &str, xml: &str, exists: bool) -> Result<()> {
            let none = VARIANT::default();
            // An update must not bring back a task somebody just removed.
            let how = if exists {
                TASK_UPDATE
            } else {
                TASK_CREATE_OR_UPDATE
            };
            // SAFETY: a connected service, and strings that live through the
            // call.
            unsafe {
                self.root()?
                    .RegisterTask(
                        &BSTR::from(path),
                        &BSTR::from(xml),
                        how.0,
                        &none,
                        &none,
                        TASK_LOGON_INTERACTIVE_TOKEN,
                        &none,
                    )
                    .map_err(told)?;
            }
            Ok(())
        }

        fn delete(&self, path: &str) -> Result<()> {
            // SAFETY: a connected service.
            unsafe { self.root()?.DeleteTask(&BSTR::from(path), 0) }.map_err(told)
        }
    }

    /// Ask the token of this process. The answer is aligned for any structure
    /// a token gives.
    fn token(what: TOKEN_INFORMATION_CLASS) -> Result<Vec<u64>> {
        // SAFETY: the handle is closed on every way out, and the buffer is as
        // large as Windows is told.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(told)?;
            let mut buffer = vec![0u64; 32];
            let mut used = 0;
            let answer = GetTokenInformation(
                token,
                what,
                Some(buffer.as_mut_ptr().cast()),
                size_of_val(&buffer[..]) as u32,
                &mut used,
            );
            _ = CloseHandle(token);
            answer.map_err(told)?;
            Ok(buffer)
        }
    }

    /// Whether these are raised rights of a user who normally has fewer. False
    /// for an account without that difference.
    pub fn raised() -> bool {
        // SAFETY: for this question the answer is a `TOKEN_ELEVATION_TYPE`.
        token(TokenElevationType).is_ok_and(|b| unsafe {
            b.as_ptr().cast::<TOKEN_ELEVATION_TYPE>().read() == TokenElevationTypeFull
        })
    }

    /// The names a task can have for the user running this.
    pub fn me() -> Result<Vec<String>> {
        let buffer = token(TokenUser)?;
        let mut names = Vec::new();
        // SAFETY: for this question the answer starts with a `TOKEN_USER`,
        // whose identifier lies in the same buffer. The text is Windows' and
        // freed after copying.
        unsafe {
            let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            let mut text = PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut text).map_err(told)?;
            names.push(text.to_string().unwrap_or_default());
            LocalFree(Some(HLOCAL(text.0.cast())));
        }
        if let Some(name) = std::env::var_os("USERNAME").and_then(|n| n.into_string().ok()) {
            if let Some(domain) = std::env::var_os("USERDOMAIN").and_then(|d| d.into_string().ok())
            {
                names.push(format!("{domain}\\{name}"));
            }
            names.push(name);
        }
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::PathBuf;

    /// The task 3.1.1 left on a real computer, without its names.
    const FROM_3_1_1: &str = include_str!("../tests/task-3.1.1.xml");
    const ME: &str = "S-1-5-21-1-2-3-1001";

    /// Tasks in memory. `refuse` answers a write the way Windows would.
    struct Fake {
        tasks: RefCell<Vec<Task>>,
        refuse: fn(&str) -> Option<io::ErrorKind>,
    }

    impl Fake {
        fn new(tasks: &[(&str, &str)]) -> Self {
            let tasks = tasks.iter().map(|(path, xml)| Task {
                path: (*path).into(),
                xml: (*xml).into(),
            });
            Self {
                tasks: RefCell::new(tasks.collect()),
                refuse: |_| None,
            }
        }

        fn xml(&self, path: &str) -> String {
            let tasks = self.tasks.borrow();
            tasks.iter().find(|t| t.path == path).unwrap().xml.clone()
        }
    }

    impl Scheduler for Fake {
        fn own_level(&self) -> Result<Vec<Task>> {
            let tasks = self.tasks.borrow();
            let level = tasks.iter().filter(|t| t.path.rfind('\\') == Some(0));
            Ok(level.cloned().collect())
        }
        fn everywhere(&self) -> Result<Vec<Task>> {
            Ok(self.tasks.borrow().clone())
        }
        fn write(&self, path: &str, xml: &str, _exists: bool) -> Result<()> {
            if let Some(kind) = (self.refuse)(xml) {
                return Err(Error::Io(kind.into()));
            }
            let mut tasks = self.tasks.borrow_mut();
            tasks.retain(|t| t.path != path);
            tasks.push(Task {
                path: path.into(),
                xml: xml.into(),
            });
            Ok(())
        }
        fn delete(&self, path: &str) -> Result<()> {
            self.tasks.borrow_mut().retain(|t| t.path != path);
            Ok(())
        }
    }

    /// An installation in a throw-away directory, and the old task for it.
    struct Installed {
        dir: tempfile::TempDir,
    }

    impl Installed {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join(PROGRAM), "").unwrap();
            Self { dir }
        }
        fn path(&self) -> PathBuf {
            self.dir.path().to_path_buf()
        }
        fn store(&self) -> Store {
            Store::at(self.dir.path().join("data"))
        }
        fn old_task(&self) -> String {
            FROM_3_1_1.replace(
                r"C:\Program Files\Odysync",
                &self.path().display().to_string(),
            )
        }
        fn move_all(&self, scheduler: &Fake) -> Moved {
            let now = "2026-12-22T15:00:00".parse().unwrap();
            let me = [ME.to_string()];
            move_tasks(scheduler, &self.store(), &self.path(), &me, now).unwrap()
        }
    }

    fn parsed(xml: &str) -> Existing {
        read(xml).unwrap().unwrap()
    }

    #[test]
    fn the_task_of_3_1_1_is_understood() {
        let old = parsed(FROM_3_1_1);
        assert_eq!(old.arguments, "care --yes");
        assert_eq!(old.user.as_deref(), Some(ME));
        assert!(old.enabled);
        assert_eq!(old.when, Some((12, 0, Frequency::Daily)));
        assert!(same_file(
            &old.program,
            Path::new(r"C:\Program Files\Odysync\odysync.exe")
        ));
        assert!(is_in(
            &old.program,
            Path::new(r"\\?\c:\program files\odysync\")
        ));
        assert!(!is_in(&old.program, Path::new(r"C:\Program Files")));
        assert!(!is_in(&old.program, Path::new(r"C:\Program Files\Ody")));
    }

    #[test]
    fn the_old_care_task_starts_the_quiet_program_at_the_same_hour() {
        let here = Installed::new();
        let weekly = here
            .old_task()
            .replace("ScheduleByDay>", "ScheduleByWeek>")
            .replace(
                "<DaysInterval>1</DaysInterval>",
                "<WeeksInterval>1</WeeksInterval>",
            );
        for (old, often) in [
            (here.old_task(), Frequency::Daily),
            (weekly, Frequency::Weekly),
        ] {
            let tasks = Fake::new(&[(r"\OdysyncCare", &old)]);
            assert_eq!(here.move_all(&tasks).changed, [r"\OdysyncCare"]);
            let new = parsed(&tasks.xml(r"\OdysyncCare"));
            assert!(same_file(&new.program, &here.path().join(PROGRAM)));
            assert!(!new.program.starts_with('"') && new.arguments.is_empty());
            assert_eq!(new.when, Some((12, 0, Frequency::Daily)));
            assert!(new.enabled);
            let settings = here.store().settings().unwrap();
            assert_eq!(settings.frequency, often);
            assert_eq!(settings.time.as_deref(), Some("12:00"));
            assert!(settings.since.is_some());
            // The second time there is nothing left to do.
            assert_eq!(here.move_all(&tasks), Moved::default());
        }
    }

    #[test]
    fn the_app_sees_what_the_task_is() {
        let here = Installed::new();
        assert_eq!(care_in(&Fake::new(&[])).unwrap(), None);
        let tasks = Fake::new(&[(r"\OdysyncCare", &here.old_task())]);
        let seen = |quiet| CareTask {
            enabled: true,
            quiet,
            time: Some("12:00".into()),
        };
        assert_eq!(care_in(&tasks).unwrap(), Some(seen(false)));
        here.move_all(&tasks);
        assert_eq!(care_in(&tasks).unwrap(), Some(seen(true)));
    }

    #[test]
    fn a_task_that_was_switched_off_stays_off() {
        let here = Installed::new();
        let off = here
            .old_task()
            .replace("<Settings>", "<Settings><Enabled>false</Enabled>");
        let tasks = Fake::new(&[(r"\OdysyncCare", &off)]);
        assert_eq!(here.move_all(&tasks).changed.len(), 1);
        assert!(!parsed(&tasks.xml(r"\OdysyncCare")).enabled);
    }

    #[test]
    fn an_old_update_task_leaves_developer_packages_alone_from_now_on() {
        let here = Installed::new();
        let old = here.old_task().replace("care --yes", "apply --yes");
        let tasks = Fake::new(&[(r"\My updates", &old)]);
        assert_eq!(here.move_all(&tasks).changed, [r"\My updates"]);
        // Nothing but the arguments is different.
        assert_eq!(
            tasks.xml(r"\My updates"),
            old.replace("apply --yes", "apply --yes --unattended")
        );
        assert_eq!(here.move_all(&tasks), Moved::default());
    }

    #[test]
    fn what_is_not_ours_or_was_changed_by_hand_is_not_touched() {
        let here = Installed::new();
        let old = here.old_task();
        let by_hand = old.replace("care --yes", "care --yes --json");
        let elsewhere = FROM_3_1_1.replace("Program Files", "Other");
        let other_user = old.replace(ME, "S-1-5-21-1-2-3-1002");
        let own_program = old.replace("odysync.exe", "script.exe");
        let own_name = old.clone();
        let own_trigger = old.replace("CalendarTrigger", "LogonTrigger");
        let before = [
            (r"\OdysyncCare", by_hand.as_str()),
            (r"\elsewhere", &elsewhere),
            (r"\other user", &other_user),
            (r"\own program", &own_program),
            (r"\own name", &own_name),
            (r"\broken", "<Task"),
        ];
        let tasks = Fake::new(&before);
        let moved = here.move_all(&tasks);
        assert_eq!(moved.foreign, [r"\OdysyncCare"]);
        assert!(moved.changed.is_empty() && moved.failed.is_empty());
        for (path, xml) in before {
            assert_eq!(tasks.xml(path), xml, "{path}");
        }
        let second_day = old.replace("<DaysInterval>1", "<DaysInterval>2");
        let raised = old.replace(
            "</Principal>",
            "<RunLevel>HighestAvailable</RunLevel></Principal>",
        );
        for by_hand in [own_trigger, second_day, raised] {
            assert_ne!(by_hand, old);
            let tasks = Fake::new(&[(r"\OdysyncCare", &by_hand)]);
            assert_eq!(here.move_all(&tasks).foreign.len(), 1);
            assert_eq!(tasks.xml(r"\OdysyncCare"), by_hand);
        }
    }

    #[test]
    fn when_it_cannot_be_changed_the_old_task_stays() {
        let here = Installed::new();
        let mut tasks = Fake::new(&[(r"\OdysyncCare", &here.old_task())]);
        tasks.refuse = |_| Some(io::ErrorKind::Other);
        let moved = here.move_all(&tasks);
        assert_eq!(moved.failed.len(), 1);
        assert_eq!(tasks.xml(r"\OdysyncCare"), here.old_task());

        // The program the new task would start is missing.
        std::fs::remove_file(here.path().join(PROGRAM)).unwrap();
        tasks.refuse = |_| None;
        assert_eq!(here.move_all(&tasks), Moved::default());
        assert_eq!(tasks.xml(r"\OdysyncCare"), here.old_task());
    }

    #[test]
    fn settings_that_cannot_be_read_are_not_overwritten() {
        let here = Installed::new();
        let file = here.path().join("data").join("automation.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{").unwrap();
        let tasks = Fake::new(&[(r"\OdysyncCare", &here.old_task())]);
        assert_eq!(here.move_all(&tasks).failed.len(), 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{");
        assert_eq!(tasks.xml(r"\OdysyncCare"), here.old_task());
    }

    #[test]
    fn an_account_that_may_not_ask_for_idle_looks_every_half_hour() {
        let here = Installed::new();
        let mut tasks = Fake::new(&[(r"\OdysyncCare", &here.old_task())]);
        tasks.refuse = |xml| {
            xml.contains("IdleTrigger")
                .then_some(io::ErrorKind::PermissionDenied)
        };
        assert_eq!(here.move_all(&tasks).changed.len(), 1);
        assert!(tasks.xml(r"\OdysyncCare").contains("PT30M"));
    }

    #[test]
    fn uninstalling_takes_every_task_of_this_folder_and_no_other() {
        let here = Installed::new();
        let old = here.old_task();
        let now = "2026-12-22T15:00:00".parse().unwrap();
        let new = definition(&here.path().join(PROGRAM), now, true, Wake::Idle);
        let tasks = Fake::new(&[
            (r"\OdysyncCare", &new),
            (r"\folder\of another user", &old.replace(ME, "S-1-5-21-9")),
            (r"\elsewhere", FROM_3_1_1),
            (r"\broken", "<Task"),
        ]);
        assert_eq!(remove_tasks(&tasks, &here.path()).unwrap(), 2);
        let left: Vec<_> = tasks
            .tasks
            .borrow()
            .iter()
            .map(|t| t.path.clone())
            .collect();
        assert_eq!(left, [r"\elsewhere", r"\broken"]);
    }

    /// Windows reads both definitions. They are only held in memory: nothing
    /// is registered.
    #[test]
    fn windows_understands_the_definitions() {
        use windows::Win32::System::Com::IDispatch;
        use windows::core::{BSTR, Interface};

        let start = "2026-12-23T12:00:00".parse().unwrap();
        let program = Path::new(r"\\?\C:\R&D <x>\odysync-background.exe");
        windows_tasks::with(|tasks| {
            for wake in [Wake::Idle, Wake::HalfHourly] {
                for enabled in [true, false] {
                    let xml = definition(program, start, enabled, wake);
                    // SAFETY: a connected service and a definition of its own.
                    let back = unsafe {
                        let new = tasks.service.NewTask(0).map_err(windows_tasks::told)?;
                        new.SetXmlText(&BSTR::from(&xml))
                            .map_err(windows_tasks::told)?;
                        let mut back = BSTR::new();
                        new.XmlText(&mut back).map_err(windows_tasks::told)?;
                        let _: IDispatch = new.cast().map_err(windows_tasks::told)?;
                        String::from_utf16_lossy(&back)
                    };
                    let task = parsed(&back);
                    assert_eq!(task.program, r"C:\R&D <x>\odysync-background.exe");
                    assert_eq!(task.enabled, enabled);
                    assert_eq!(task.when, Some((12, 0, Frequency::Daily)));
                    assert_eq!(back.contains("IdleTrigger"), wake == Wake::Idle);
                    assert_eq!(back.contains("PT30M"), wake == Wake::HalfHourly);
                    assert!(!back.contains("HighestAvailable"));
                    for off in ["StopOnIdleEnd", "StopIfGoingOnBatteries"] {
                        assert!(back.contains(&format!("<{off}>false</{off}>")), "{off}");
                    }
                }
            }
            Ok(())
        })
        .unwrap();
        assert!(windows_tasks::me().unwrap()[0].starts_with("S-1-5-"));
    }
}
