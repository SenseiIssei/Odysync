//! Does Windows look after the drives by itself?
//!
//! Windows trims SSDs and defragments hard disks about once a week, through a
//! scheduled task of its own. A second schedule beside it would help nobody,
//! so all there is to do is to look whether that one is on and runs. Nothing
//! here changes it.

use jiff::{SignedDuration, Timestamp};
use odysync_core::error::Result;
use odysync_core::said::Said;
use serde::Serialize;

use crate::device_health::HealthState;

/// Weekly, with room for a computer that was off or never idle for a while.
const LATE: SignedDuration = SignedDuration::from_hours(31 * 24);

/// `SCHED_S_TASK_RUNNING`: it is at it right now.
const RUNNING: u32 = 0x0004_1301;

/// How the optimization that belongs to Windows is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveSchedule {
    pub state: HealthState,
    pub said: Said,
    /// When it last started, whatever came of it.
    pub last_run: Option<Timestamp>,
}

/// What the task scheduler knows about the task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Task {
    enabled: bool,
    last_run: Option<Timestamp>,
    /// The exit code of the last run.
    result: u32,
}

/// `None` for the task is one that does not exist: programs that "tune"
/// Windows like to remove it.
#[cfg_attr(not(windows), allow(dead_code))]
fn judge(task: Option<Task>, now: Timestamp) -> DriveSchedule {
    let last_run = task.and_then(|t| t.last_run);
    let (state, said) = match (task, last_run) {
        (None | Some(Task { enabled: false, .. }), _) => (
            HealthState::Warning,
            Said::new(
                "disk.schedule.off",
                "Windows no longer optimizes the drives by itself: its schedule is switched off.",
            ),
        ),
        (Some(_), None) => (
            HealthState::Unknown,
            Said::new(
                "disk.schedule.never",
                "Windows optimizes the drives by itself, but has not done it yet.",
            ),
        ),
        (Some(_), Some(at)) if now.duration_since(at) > LATE => (
            HealthState::Warning,
            Said::new(
                "disk.schedule.late",
                "Windows is set to optimize the drives by itself, but has not done it for \
                 more than a month.",
            ),
        ),
        (Some(task), Some(_)) if task.result != 0 && task.result != RUNNING => (
            HealthState::Unknown,
            Said::new(
                "disk.schedule.unfinished",
                "Windows optimizes the drives by itself. The last time it did not finish \
                 (code {code}).",
            )
            .with("code", format!("0x{:08X}", task.result)),
        ),
        (Some(_), Some(_)) => (
            HealthState::Good,
            Said::new(
                "disk.schedule.on",
                "Windows optimizes the drives by itself, about once a week.",
            ),
        ),
    };
    DriveSchedule {
        state,
        said,
        last_run,
    }
}

/// How it is on this computer. `None` where the system has no such schedule.
#[cfg(windows)]
pub async fn drive_schedule() -> Result<Option<DriveSchedule>> {
    tokio::task::spawn_blocking(|| Ok(Some(judge(windows_task::read()?, Timestamp::now()))))
        .await
        .map_err(std::io::Error::other)?
}

#[cfg(not(windows))]
pub async fn drive_schedule() -> Result<Option<DriveSchedule>> {
    Ok(None)
}

#[cfg(windows)]
mod windows_task {
    use jiff::Timestamp;
    use jiff::civil::DateTime;
    use odysync_core::error::{Error, Result};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, SYSTEMTIME};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::TaskScheduler::{IRegisteredTask, ITaskService, TaskScheduler};
    use windows::Win32::System::Time::TzSpecificLocalTimeToSystemTime;
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::BSTR;

    use super::Task;

    const FOLDER: &str = r"\Microsoft\Windows\Defrag";
    const NAME: &str = "ScheduledDefrag";

    struct Entered(bool);

    impl Drop for Entered {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: as often as it was entered, after every object is gone.
                unsafe { CoUninitialize() };
            }
        }
    }

    fn find() -> windows::core::Result<IRegisteredTask> {
        let none = VARIANT::default();
        // SAFETY: plain calls on objects that were just created.
        unsafe {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
            service.Connect(&none, &none, &none, &none)?;
            service
                .GetFolder(&BSTR::from(FOLDER))?
                .GetTask(&BSTR::from(NAME))
        }
    }

    pub(super) fn read() -> Result<Option<Task>> {
        let told = |e: windows::core::Error| {
            Error::Io(std::io::Error::other(format!("task scheduler: {e}")))
        };
        // SAFETY: left again by `Entered`, which outlives the task.
        let _entered = Entered(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
        let task = match find() {
            Ok(task) => task,
            Err(e)
                if [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND]
                    .iter()
                    .any(|gone| e.code() == gone.to_hresult()) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(told(e)),
        };
        // SAFETY: the task is alive.
        unsafe {
            Ok(Some(Task {
                enabled: task.Enabled().map_err(told)?.as_bool(),
                last_run: task.LastRunTime().ok().and_then(from_local_days),
                result: task.LastTaskResult().map_err(told)? as u32,
            }))
        }
    }

    /// Windows gives the time as days since the end of 1899, on the clock of
    /// this computer. A task that never ran has a date long before Odysync.
    pub(super) fn from_local_days(days: f64) -> Option<Timestamp> {
        const START: DateTime = jiff::civil::date(1899, 12, 30).at(0, 0, 0, 0);
        let seconds = (days * 86_400.0).round() as i64;
        let at = START
            .checked_add(jiff::SignedDuration::from_secs(seconds))
            .ok()?;
        if at.year() < 2010 {
            return None;
        }
        let local = SYSTEMTIME {
            wYear: at.year() as u16,
            wMonth: at.month() as u16,
            wDay: at.day() as u16,
            wHour: at.hour() as u16,
            wMinute: at.minute() as u16,
            wSecond: at.second() as u16,
            ..Default::default()
        };
        let mut utc = SYSTEMTIME::default();
        // SAFETY: both structures live through the call; no zone is this one's.
        unsafe { TzSpecificLocalTimeToSystemTime(None, &local, &mut utc) }.ok()?;
        let utc = DateTime::new(
            utc.wYear as i16,
            utc.wMonth as i8,
            utc.wDay as i8,
            utc.wHour as i8,
            utc.wMinute as i8,
            utc.wSecond as i8,
            0,
        )
        .ok()?;
        jiff::tz::Offset::UTC.to_timestamp(utc).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 3600;

    fn now() -> Timestamp {
        Timestamp::from_second(1_800_000_000).unwrap()
    }

    fn task(enabled: bool, days_ago: Option<i64>, result: u32) -> Option<Task> {
        Some(Task {
            enabled,
            last_run: days_ago.map(|d| Timestamp::from_second(1_800_000_000 - d * DAY).unwrap()),
            result,
        })
    }

    #[test]
    fn a_schedule_that_does_not_run_is_noticed() {
        let id = |task| {
            let got = judge(task, now());
            (got.state, got.said.id)
        };
        let is = |state, id: &str| (state, id.to_string());
        use HealthState::{Good, Unknown, Warning};

        assert_eq!(id(task(true, Some(6), 0)), is(Good, "disk.schedule.on"));
        assert_eq!(
            id(task(true, Some(0), RUNNING)),
            is(Good, "disk.schedule.on")
        );
        assert_eq!(
            id(task(false, Some(1), 0)),
            is(Warning, "disk.schedule.off")
        );
        assert_eq!(id(None), is(Warning, "disk.schedule.off"));
        assert_eq!(
            id(task(true, Some(32), 0)),
            is(Warning, "disk.schedule.late")
        );
        // Longer ago weighs more than how that run ended.
        assert_eq!(
            id(task(true, Some(32), 5)),
            is(Warning, "disk.schedule.late")
        );
        assert_eq!(
            id(task(true, None, 0x0004_1303)),
            is(Unknown, "disk.schedule.never")
        );
        assert_eq!(
            id(task(true, Some(2), 5)),
            is(Unknown, "disk.schedule.unfinished")
        );
    }

    #[test]
    fn the_code_is_written_the_way_windows_does() {
        let got = judge(task(true, Some(2), 0x8007_042B), now());
        assert_eq!(got.said.args["code"], "0x8007042B");
        assert_eq!(got.last_run, task(true, Some(2), 0).unwrap().last_run);
    }

    #[cfg(windows)]
    #[test]
    fn a_date_of_windows_becomes_a_moment() {
        use super::windows_task::from_local_days;
        // 2026-12-22 06:24:16 on the clock here, wherever here is.
        let at = from_local_days(46378.0 + (6 * 3600 + 24 * 60 + 16) as f64 / 86_400.0).unwrap();
        let utc = Timestamp::from_second(1_797_920_656).unwrap();
        assert!(
            at.duration_since(utc).abs() <= SignedDuration::from_hours(14),
            "{at}"
        );
        assert_eq!(at.as_second() % 60, 16);
        // What a task that never ran says.
        assert_eq!(from_local_days(36_494.0), None);
        assert_eq!(from_local_days(0.0), None);
    }

    /// Only reads. A server or a stripped-down Windows may not have the task.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_schedule_of_this_computer_can_be_read() {
        let schedule = drive_schedule().await.unwrap().unwrap();
        assert!(!schedule.said.en.is_empty());
    }
}
