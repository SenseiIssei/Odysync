//! Which processes there are, and what the Restart Manager says to them.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::oneshot;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_NO_MORE_FILES, ERROR_SUCCESS, FILETIME, HANDLE,
    INVALID_HANDLE_VALUE, WIN32_ERROR,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RM_UNIQUE_PROCESS, RmCancelCurrentTask, RmConsole,
    RmCritical, RmEndSession, RmExplorer, RmGetList, RmMainWindow, RmOtherWindow,
    RmRebootReasonNone, RmRegisterResources, RmRestart, RmService, RmShutdown, RmStartSession,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, INFINITE, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    RegisterWaitForSingleObject, UnregisterWaitEx, WT_EXECUTEONLYONCE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
use windows::core::PWSTR;

use odysync_core::{Error, Result, Said};

use super::{Options, no_window, not_yours, stays_open};
use crate::helper::call::Cancel;

/// Windows gives a program half a minute to answer; this is for one that
/// answers and then does not come to an end.
const ASK_LIMIT: Duration = Duration::from_secs(60);
/// For what a program leaves running for a moment after its window is gone.
const END_LIMIT: Duration = Duration::from_secs(15);

/// A process, held so that its number cannot come to mean another one.
#[derive(Debug)]
pub struct Process {
    id: RM_UNIQUE_PROCESS,
    handle: OwnedHandle,
    awaitable: bool,
}

impl Process {
    pub fn can_be_awaited(&self) -> bool {
        self.awaitable
    }

    pub fn id(&self) -> u32 {
        self.id.dwProcessId
    }

    pub(crate) fn has_ended(&self) -> bool {
        let [mut started, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: the handle is open.
        let known = unsafe {
            GetProcessTimes(
                HANDLE(self.handle.as_raw_handle()),
                &mut started,
                &mut ended,
                &mut kernel,
                &mut user,
            )
        };
        known.is_ok() && ended != FILETIME::default()
    }

    /// Of two processes with a number in common, only the older one can be the
    /// parent of the other.
    pub(crate) fn started_before(&self, other: &Self) -> bool {
        let at = |p: &Self| {
            let time = p.id.ProcessStartTime;
            (time.dwHighDateTime, time.dwLowDateTime)
        };
        at(self) <= at(other)
    }
}

/// The processes whose file `belongs`. Those Windows shows nobody are left
/// out, as they are when an update looks for open programs.
pub fn processes(belongs: impl Fn(&PathBuf) -> bool) -> Result<Vec<Process>> {
    let mut found = Vec::new();
    let mut path = vec![0u16; 32_768];
    each(|entry| {
        let pid = entry.th32ProcessID;
        // Never this one, whatever the catalog says.
        if pid != std::process::id()
            && let Some((process, exe)) = look_at(pid, &mut path)
            && belongs(&exe)
        {
            found.push(process);
        }
    })?;
    Ok(found)
}

/// Everything that runs, as Windows lists it.
pub(crate) fn each(mut see: impl FnMut(&PROCESSENTRY32W)) -> Result<()> {
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is closed below, and `entry` has its size set.
    let end = unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(unknown)?;
        let mut more = Process32FirstW(list, &mut entry);
        while more.is_ok() {
            see(&entry);
            more = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
        more
    };
    match end {
        Err(e) if e.code() != ERROR_NO_MORE_FILES.to_hresult() => Err(unknown(e)),
        _ => Ok(()),
    }
}

fn unknown(e: windows::core::Error) -> Error {
    let en = "could not tell which programs are running: {detail}";
    Error::Said(Said::new("apply.runningUnknown", en).with("detail", e.to_string()))
}

/// A process and its file. `path` is only room to work in.
pub(crate) fn look_at(pid: u32, path: &mut [u16]) -> Option<(Process, PathBuf)> {
    let open = |access: PROCESS_ACCESS_RIGHTS| {
        // SAFETY: a new handle, which is owned from here on.
        unsafe {
            OpenProcess(access, false, pid)
                .map(|h| OwnedHandle::from_raw_handle(h.0))
                .ok()
        }
    };
    let look = PROCESS_QUERY_LIMITED_INFORMATION;
    let (handle, awaitable) = match open(look | PROCESS_SYNCHRONIZE) {
        Some(handle) => (handle, true),
        None => (open(look)?, false),
    };
    let process = HANDLE(handle.as_raw_handle());
    let mut len = path.len() as u32;
    let mut started = FILETIME::default();
    let mut other = [FILETIME::default(); 3];
    let [ended, kernel, user] = &mut other;
    // SAFETY: the handle is open, and `len` is the size of the buffer.
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
        GetProcessTimes(process, &mut started, ended, kernel, user).ok()?;
    }
    let exe = PathBuf::from(OsString::from_wide(path.get(..len as usize)?));
    let process = Process {
        id: RM_UNIQUE_PROCESS {
            dwProcessId: pid,
            ProcessStartTime: started,
        },
        handle,
        awaitable,
    };
    Some((process, exe))
}

/// Returns once the process has ended. Nothing runs until then: a thread of
/// Windows' own pool, which waits for all of them, wakes this one up.
pub async fn wait(process: &Process) -> Result<()> {
    unsafe extern "system" fn ended(tell: *mut core::ffi::c_void, _: u8) {
        // SAFETY: `tell` is the box from below, which outlives the wait, and
        // this runs only once.
        let tell = unsafe { &mut *tell.cast::<Option<oneshot::Sender<()>>>() };
        if let Some(tell) = tell.take() {
            let _ = tell.send(());
        }
    }

    struct Wait {
        handle: HANDLE,
        tell: *mut Option<oneshot::Sender<()>>,
    }
    // SAFETY: only used to end the wait, from whichever thread drops it.
    unsafe impl Send for Wait {}
    impl Drop for Wait {
        fn drop(&mut self) {
            // SAFETY: this returns after `ended` did, or made sure that it
            // never runs. Only then is what it uses given back.
            unsafe {
                if !self.handle.is_invalid() {
                    let _ = UnregisterWaitEx(self.handle, Some(INVALID_HANDLE_VALUE));
                }
                drop(Box::from_raw(self.tell));
            }
        }
    }

    let (tell, told) = oneshot::channel();
    let mut wait = Wait {
        handle: HANDLE::default(),
        tell: Box::into_raw(Box::new(Some(tell))),
    };
    // SAFETY: the process handle is borrowed for longer than `wait` lives.
    unsafe {
        RegisterWaitForSingleObject(
            &mut wait.handle,
            HANDLE(process.handle.as_raw_handle()),
            Some(ended),
            Some(wait.tell.cast_const().cast()),
            INFINITE,
            WT_EXECUTEONLYONCE,
        )
    }
    .map_err(std::io::Error::from)?;
    let _ = told.await;
    Ok(())
}

/// Programs end by themselves then, and nothing may be installed.
pub fn is_shutting_down() -> bool {
    // SAFETY: only reads a number.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// A conversation with the Restart Manager.
#[derive(Debug)]
struct Session(u32);

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: a session of ours, ended once.
        unsafe {
            let _ = RmEndSession(self.0);
        }
    }
}

fn check(result: WIN32_ERROR) -> windows::core::Result<()> {
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(windows::core::Error::from(result.to_hresult()))
    }
}

impl Session {
    /// About these processes and no others.
    fn about(processes: &[RM_UNIQUE_PROCESS]) -> windows::core::Result<Self> {
        let mut number = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: the key has the length Windows asks for.
        unsafe {
            check(RmStartSession(&mut number, None, PWSTR(key.as_mut_ptr())))?;
            let session = Self(number);
            check(RmRegisterResources(number, None, Some(processes), None))?;
            Ok(session)
        }
    }

    /// What Windows makes of them. `false`: some are out of reach.
    fn list(&self) -> windows::core::Result<(Vec<RM_PROCESS_INFO>, bool)> {
        let mut list: Vec<RM_PROCESS_INFO> = Vec::new();
        // More may have come up between two questions.
        for _ in 0..5 {
            let mut needed = 0;
            let mut count = list.len() as u32;
            let mut reasons = 0;
            let buffer = (!list.is_empty()).then_some(list.as_mut_ptr());
            // SAFETY: `count` is how many fit into the buffer.
            let result =
                unsafe { RmGetList(self.0, &mut needed, &mut count, buffer, &mut reasons) };
            if result != ERROR_MORE_DATA {
                check(result)?;
                list.truncate(count as usize);
                return Ok((list, reasons == RmRebootReasonNone.0 as u32));
            }
            list = vec![RM_PROCESS_INFO::default(); needed as usize];
        }
        check(ERROR_MORE_DATA)?;
        Ok((list, false))
    }
}

fn not_closed(name: &str, e: windows::core::Error) -> Error {
    let en = "Windows could not close {name}: {detail}";
    let said = Said::new("openProgram.failed", en).with("name", name);
    Error::Said(said.with("detail", e.message()))
}

/// What Windows says about each of `processes`. `false`: some are out of reach.
pub(crate) fn described(name: &str, processes: &[Process]) -> Result<(Vec<RM_PROCESS_INFO>, bool)> {
    let ids: Vec<_> = processes.iter().map(|p| p.id).collect();
    Session::about(&ids)
        .and_then(|session| session.list())
        .map_err(|e| not_closed(name, e))
}

pub(crate) fn any_window(list: &[RM_PROCESS_INFO]) -> bool {
    list.iter()
        .any(|p| [RmMainWindow, RmOtherWindow].contains(&p.ApplicationType))
}

/// The processes with windows, if all of them can be asked to close.
fn windowed(name: &str, processes: &[Process]) -> Result<(Vec<RM_UNIQUE_PROCESS>, bool)> {
    let (list, in_reach) = described(name, processes)?;
    if !in_reach {
        return Err(not_yours(name));
    }
    // Behind a console there is often work that nobody would ask about.
    let never = [RmConsole, RmService, RmExplorer, RmCritical];
    if list.iter().any(|p| never.contains(&p.ApplicationType)) {
        return Err(no_window(name));
    }
    // The rest are helpers of those, and end with them.
    let asked: Vec<_> = list
        .iter()
        .filter(|p| [RmMainWindow, RmOtherWindow].contains(&p.ApplicationType))
        .collect();
    if asked.is_empty() {
        return Err(no_window(name));
    }
    // One that Odysync starts would inherit its rights.
    let restarts = asked.iter().any(|p| p.bRestartable.as_bool())
        && !odysync_core::platform::has_rights_the_user_lacks();
    Ok((asked.iter().map(|p| p.Process).collect(), restarts))
}

pub(super) fn options(name: &str, processes: &[Process]) -> Result<Options> {
    if processes.is_empty() {
        return Ok(Options::NOT_RUNNING);
    }
    let asked = windowed(name, processes);
    Ok(Options {
        running: true,
        can_close: asked.is_ok(),
        can_wait: processes.iter().all(Process::can_be_awaited),
        restarts: asked.as_ref().is_ok_and(|(_, restarts)| *restarts),
        why: asked.err().map(|e| e.said()),
    })
}

/// A program that did close. Windows remembers how to start it again.
#[derive(Debug)]
pub struct Closed {
    session: Session,
    restarts: bool,
}

impl Closed {
    /// Start it again, if it told Windows how. Returns whether it did.
    pub async fn restart(self) -> bool {
        if !self.restarts {
            return false;
        }
        tokio::task::spawn_blocking(move || {
            // SAFETY: the session in which it was closed.
            check(unsafe { RmRestart(self.session.0, None, None) })
                .inspect_err(|e| tracing::warn!(error = %e, "a program was not started again"))
                .is_ok()
        })
        .await
        .unwrap_or(false)
    }
}

/// Ask all of `processes`, which are one program, to close. An error means
/// that it is still open, at least in part.
pub async fn close(name: &str, processes: Vec<Process>, cancel: &Cancel) -> Result<Closed> {
    let (ids, restarts) = windowed(name, &processes)?;
    let session = Session::about(&ids).map_err(|e| not_closed(name, e))?;
    let number = session.0;
    let mut asking = tokio::task::spawn_blocking(move || {
        // Without `RmForceShutdown`, which would end it whatever it says.
        // SAFETY: the session lives until this has returned.
        let result = check(unsafe { RmShutdown(session.0, 0, None) });
        (session, result)
    });
    let answer = tokio::select! {
        answer = &mut asking => answer,
        () = async {
            tokio::select! {
                () = cancel.pressed() => {}
                () = tokio::time::sleep(ASK_LIMIT) => {}
            }
        } => {
            // SAFETY: only a number. If its session has just ended, Windows
            // says so and nothing happens.
            unsafe { let _ = RmCancelCurrentTask(number); }
            // Windows still waits for a window that does not answer, for up to
            // half a minute. Nobody else has to. What does close by then is
            // started again, because its update is off.
            tokio::spawn(async move {
                if let Ok((session, _)) = asking.await {
                    Closed { session, restarts }.restart().await;
                }
            });
            return Err(stays_open(name));
        }
    };
    let (session, result) = answer.map_err(std::io::Error::other)?;
    let closed = Closed { session, restarts };
    let ended = async {
        for process in processes.iter().filter(|p| p.can_be_awaited()) {
            wait(process).await?;
        }
        Ok::<_, Error>(())
    };
    let all_gone = match result {
        Ok(()) => tokio::time::timeout(END_LIMIT, ended).await.is_ok(),
        Err(e) => {
            tracing::info!(program = name, error = %e, "did not close");
            false
        }
    };
    if all_gone {
        return Ok(closed);
    }
    // One of several may have closed. It comes back.
    closed.restart().await;
    Err(stays_open(name))
}
