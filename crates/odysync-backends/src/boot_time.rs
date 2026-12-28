//! How long the last starts of Windows took.
//!
//! Windows has a report of its own for this, `Diagnostics-Performance`, but
//! only administrators can read it. What is used here everybody can: the
//! moments at which the kernel, the sign-in and the desktop say in the event
//! log that they have come this far.
//!
//! The time somebody takes to enter a password is in none of the numbers.
//! With fast startup Windows resumes a stored kernel instead of starting one,
//! so such a start is another thing than a full one, and the two are never
//! mixed. Windows does not say when it was ready for the sign-in then.

use jiff::{SignedDuration, Timestamp};
#[cfg(windows)]
use odysync_core::error::Error;
use odysync_core::said::Said;
use serde::Serialize;

/// More than anybody compares, and the logs seldom go back further.
const KEPT: usize = 30;

/// Nothing here takes longer. If it seems to, the clock was set meanwhile.
const LONGEST: SignedDuration = SignedDuration::from_mins(10);

/// Commands that run later than this after the sign-in come from somewhere
/// else, such as an Explorer that was started again.
const STARTUP: SignedDuration = SignedDuration::from_mins(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StartKind {
    /// Everything was started anew, as after "Restart".
    Full,
    /// Fast startup: the kernel comes from the disk, as after "Shut down".
    Fast,
}

/// One start of Windows. What the log does not say is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Start {
    pub at: Timestamp,
    pub kind: StartKind,
    /// From the start of the kernel until somebody could sign in. Only known
    /// for a full start.
    pub windows_ms: Option<u64>,
    /// From the accepted sign-in until the desktop was set up.
    pub sign_in_ms: Option<u64>,
    /// From the accepted sign-in until Windows had launched the last startup
    /// program. It holds them back on purpose, so this is no waiting time.
    pub startup_ms: Option<u64>,
}

/// The medians of all starts of one kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypicalStart {
    pub starts: usize,
    pub windows_ms: Option<u64>,
    pub sign_in_ms: Option<u64>,
    pub startup_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StartTimes {
    /// Only Windows keeps such a record.
    pub supported: bool,
    /// The latest first.
    pub starts: Vec<Start>,
    pub full: Option<TypicalStart>,
    pub fast: Option<TypicalStart>,
    /// Why there are none.
    pub unreadable: Option<Said>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum What {
    /// The kernel runs, since the moment given.
    Kernel(Timestamp),
    /// What kind of start it is: 0 full, 1 fast, 2 out of hibernation.
    Kind(u32),
    /// Winlogon is up.
    Ready,
    SignedIn,
    Desktop,
    /// All commands of one `Run` key were launched.
    Commands,
}

type Event = (Timestamp, What);

#[cfg_attr(not(windows), allow(dead_code))]
fn starts(mut events: Vec<Event>) -> Vec<Start> {
    events.sort_by_key(|e| e.0);
    let is_start = |e: &Event| matches!(e.1, What::Kind(_));
    // Windows writes both events of the kernel at once, in any order.
    let kernels: Vec<Event> = events
        .iter()
        .filter(|e| matches!(e.1, What::Kernel(_)))
        .copied()
        .collect();
    let mut rest = &events[events.iter().position(is_start).unwrap_or(events.len())..];
    let mut starts = Vec::new();
    while let Some((&(at, What::Kind(kind)), after)) = rest.split_first() {
        let end = after.iter().position(is_start).unwrap_or(after.len());
        let (these, next) = after.split_at(end);
        rest = next;
        let kind = match kind {
            0 => StartKind::Full,
            1 => StartKind::Fast,
            // Whoever wakes a computer goes on where they were.
            _ => continue,
        };
        let first = |what, from| these.iter().find(|e| e.1 == what && e.0 >= from);
        let kernel = kernels.iter().find_map(|e| match e.1 {
            What::Kernel(since) if e.0.duration_since(at).abs() < SignedDuration::from_secs(5) => {
                Some(since)
            }
            _ => None,
        });
        let signed_in = first(What::SignedIn, at).map(|e| e.0);
        starts.push(Start {
            at,
            kind,
            windows_ms: (kind == StartKind::Full)
                .then_some(())
                .and_then(|()| between(kernel?, first(What::Ready, at)?.0)),
            sign_in_ms: signed_in.and_then(|t| between(t, first(What::Desktop, t)?.0)),
            startup_ms: signed_in.and_then(|t| {
                let in_time = |e: &&Event| {
                    e.1 == What::Commands && e.0 >= t && e.0.duration_since(t) <= STARTUP
                };
                between(t, these.iter().rev().find(in_time)?.0)
            }),
        });
    }
    starts.reverse();
    starts.truncate(KEPT);
    starts
}

fn between(from: Timestamp, to: Timestamp) -> Option<u64> {
    let took = to.duration_since(from);
    (took <= LONGEST)
        .then(|| u64::try_from(took.as_millis()).ok())
        .flatten()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn typical(starts: &[Start], kind: StartKind) -> Option<TypicalStart> {
    let these: Vec<&Start> = starts.iter().filter(|s| s.kind == kind).collect();
    let median = |of: fn(&Start) -> Option<u64>| {
        let mut known: Vec<u64> = these.iter().filter_map(|s| of(s)).collect();
        known.sort_unstable();
        known.get(known.len() / 2).copied()
    };
    (!these.is_empty()).then(|| TypicalStart {
        starts: these.len(),
        windows_ms: median(|s| s.windows_ms),
        sign_in_ms: median(|s| s.sign_in_ms),
        startup_ms: median(|s| s.startup_ms),
    })
}

/// Read the starts that Windows still remembers. Blocks for a moment.
pub fn read() -> StartTimes {
    #[cfg(windows)]
    {
        match imp::events() {
            Ok(events) => {
                let starts = starts(events);
                StartTimes {
                    supported: true,
                    full: typical(&starts, StartKind::Full),
                    fast: typical(&starts, StartKind::Fast),
                    starts,
                    unreadable: None,
                }
            }
            Err(e) => StartTimes {
                supported: true,
                unreadable: Some(Error::from(std::io::Error::from(e)).said()),
                ..StartTimes::default()
            },
        }
    }
    #[cfg(not(windows))]
    StartTimes::default()
}

#[cfg(windows)]
mod imp {
    use jiff::Timestamp;
    use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, FILETIME, SYSTEMTIME};
    use windows::Win32::System::EventLog::{
        EVT_HANDLE, EVT_VARIANT, EvtClose, EvtCreateRenderContext, EvtNext, EvtQuery,
        EvtQueryChannelPath, EvtQueryReverseDirection, EvtRender, EvtRenderContextValues,
        EvtRenderEventValues, EvtVarTypeFileTime, EvtVarTypeHexInt32, EvtVarTypeSysTime,
        EvtVarTypeUInt16, EvtVarTypeUInt32,
    };
    use windows::Win32::System::Time::SystemTimeToFileTime;
    use windows::core::{HSTRING, Result, w};

    use super::{Event, KEPT, What};

    const KERNEL: &str = "*[System[(Provider[@Name='Microsoft-Windows-Kernel-Boot'] and \
         EventID=27) or (Provider[@Name='Microsoft-Windows-Kernel-General'] and EventID=12)]]";
    /// 811: somebody was told about a sign-in, or that there can be one now.
    /// 2: an authentication ended, here the ones that went well.
    const WINLOGON: &str =
        "*[System[EventID=811] or (System[EventID=2] and EventData[Data[@Name='Win32Status']=0])]";
    const SHELL: &str = "*[System[EventID=9706] or (System[EventID=62171] and \
         EventData[Data[@Name='TaskName']='AllLogonTasks'])]";

    /// No log keeps more of what is asked for than this.
    const MOST: usize = 20_000;

    struct Handle(EVT_HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: a handle of the event log that nobody else closes.
            unsafe { _ = EvtClose(self.0) };
        }
    }

    pub(super) fn events() -> Result<Vec<Event>> {
        let mut all = query("System", KERNEL, 2 * KEPT)?;
        if all.is_empty() {
            return Ok(all);
        }
        // Both may be switched off or emptied. Then their part is not known.
        for (log, wanted) in [
            ("Microsoft-Windows-Winlogon/Operational", WINLOGON),
            ("Microsoft-Windows-Shell-Core/Operational", SHELL),
        ] {
            match query(log, wanted, MOST) {
                Ok(events) => all.extend(events),
                Err(e) => tracing::debug!(log, error = %e, "event log not read"),
            }
        }
        Ok(all)
    }

    /// The latest events of a log that match, the latest first.
    fn query(log: &str, wanted: &str, most: usize) -> Result<Vec<Event>> {
        let paths = [
            w!("Event/System/EventID"),
            w!("Event/System/TimeCreated/@SystemTime"),
            w!("Event/EventData/Data[@Name='BootType']"),
            w!("Event/EventData/Data[@Name='StartTime']"),
        ];
        let mut found = Vec::new();
        // SAFETY: strings and arrays live until the calls return, and every
        // handle is closed once, by `Handle`.
        unsafe {
            let values = Handle(EvtCreateRenderContext(
                Some(&paths),
                EvtRenderContextValues.0,
            )?);
            let events = Handle(EvtQuery(
                None,
                &HSTRING::from(log),
                &HSTRING::from(wanted),
                EvtQueryChannelPath.0 | EvtQueryReverseDirection.0,
            )?);
            while found.len() < most {
                let mut some = [0isize; 32];
                let mut count = 0;
                if let Err(e) = EvtNext(events.0, &mut some, u32::MAX, 0, &mut count) {
                    if e.code() == ERROR_NO_MORE_ITEMS.to_hresult() {
                        break;
                    }
                    return Err(e);
                }
                for event in &some[..count as usize] {
                    let event = Handle(EVT_HANDLE(*event));
                    found.extend(render(&values, &event));
                }
            }
        }
        Ok(found)
    }

    /// # Safety
    /// `values` must be a context for the four paths of `query`.
    unsafe fn render(values: &Handle, event: &Handle) -> Option<Event> {
        // None of the four is longer than its variant or a SYSTEMTIME.
        let mut buffer = [EVT_VARIANT::default(); 16];
        let (mut used, mut count) = (0, 0);
        // SAFETY: the buffer is as large as said and aligned for variants.
        unsafe {
            EvtRender(
                Some(values.0),
                event.0,
                EvtRenderEventValues.0,
                size_of_val(&buffer) as u32,
                Some(buffer.as_mut_ptr().cast()),
                &mut used,
                &mut count,
            )
            .ok()?;
        }
        if count != 4 {
            return None;
        }
        let at = time(&buffer[1])?;
        let what = match number(&buffer[0])? {
            27 => What::Kind(number(&buffer[2])?),
            12 => What::Kernel(time(&buffer[3])?),
            811 => What::Ready,
            2 => What::SignedIn,
            62171 => What::Desktop,
            9706 => What::Commands,
            _ => return None,
        };
        Some((at, what))
    }

    fn number(value: &EVT_VARIANT) -> Option<u32> {
        // SAFETY: the type says which member is set.
        unsafe {
            match value.Type as i32 {
                t if t == EvtVarTypeUInt16.0 => Some(value.Anonymous.UInt16Val.into()),
                t if t == EvtVarTypeUInt32.0 || t == EvtVarTypeHexInt32.0 => {
                    Some(value.Anonymous.UInt32Val)
                }
                _ => None,
            }
        }
    }

    fn time(value: &EVT_VARIANT) -> Option<Timestamp> {
        // SAFETY: as above, and the pointer leads into the rendered buffer.
        let ticks = unsafe {
            match value.Type as i32 {
                t if t == EvtVarTypeFileTime.0 => value.Anonymous.FileTimeVal,
                t if t == EvtVarTypeSysTime.0 => {
                    let mut file = FILETIME::default();
                    let system: *const SYSTEMTIME = value.Anonymous.SysTimeVal;
                    SystemTimeToFileTime(system, &mut file).ok()?;
                    u64::from(file.dwHighDateTime) << 32 | u64::from(file.dwLowDateTime)
                }
                _ => return None,
            }
        };
        /// Between 1601 and 1970, in the hundred nanoseconds of a FILETIME.
        const TO_UNIX: i128 = 116_444_736_000_000_000;
        Timestamp::from_nanosecond((i128::from(ticks) - TO_UNIX) * 100).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: f64) -> Timestamp {
        Timestamp::from_millisecond((seconds * 1000.0) as i64).unwrap()
    }

    /// The events of one start as Windows writes them, `t` being the kernel's.
    fn full(t: f64) -> Vec<Event> {
        vec![
            (at(t + 0.6), What::Kernel(at(t))),
            (at(t + 0.6), What::Kind(0)),
            (at(t + 19.0), What::Ready),
            // Half a minute until the password was entered.
            (at(t + 50.0), What::SignedIn),
            (at(t + 50.1), What::Ready),
            (at(t + 52.0), What::Desktop),
            (at(t + 60.0), What::Commands),
            (at(t + 70.0), What::Commands),
        ]
    }

    #[test]
    fn the_time_for_the_password_is_not_counted() {
        let found = starts(full(1000.0));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, StartKind::Full);
        assert_eq!(found[0].windows_ms, Some(19_000));
        assert_eq!(found[0].sign_in_ms, Some(2_000));
        assert_eq!(found[0].startup_ms, Some(20_000));
    }

    #[test]
    fn fast_and_full_starts_are_kept_apart() {
        let mut events = full(1000.0);
        events.extend([
            (at(5000.0), What::Kind(1)),
            (at(5009.0), What::SignedIn),
            (at(5009.1), What::Ready),
            (at(5010.0), What::Desktop),
            // Out of hibernation: no start, and its unlocking belongs to none.
            (at(7000.0), What::Kind(2)),
            (at(7001.0), What::SignedIn),
            (at(7002.0), What::Commands),
        ]);
        let found = starts(events);
        let kinds: Vec<_> = found.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [StartKind::Fast, StartKind::Full]);
        // When it was ready is only known together with the password.
        assert_eq!(found[0].windows_ms, None);
        assert_eq!(found[0].sign_in_ms, Some(1_000));
        assert_eq!(found[0].startup_ms, None);
        assert_eq!(typical(&found, StartKind::Fast).unwrap().starts, 1);
        assert_eq!(
            typical(&found, StartKind::Full).unwrap().windows_ms,
            Some(19_000)
        );
        assert_eq!(typical(&[], StartKind::Full), None);
    }

    #[test]
    fn what_the_log_lacks_is_unknown_and_not_zero() {
        // A clock that was set, a second sign-in, an Explorer started again.
        let events = vec![
            (at(1.0), What::Commands),
            (at(1000.0), What::Kernel(at(100.0))),
            (at(1000.0), What::Kind(0)),
            (at(1020.0), What::Ready),
            (at(1021.0), What::SignedIn),
            (at(1021.0 + 301.0), What::Commands),
        ];
        let found = starts(events);
        assert_eq!(found[0].windows_ms, None);
        assert_eq!(found[0].sign_in_ms, None);
        assert_eq!(found[0].startup_ms, None);
        assert!(starts(vec![(at(1.0), What::Ready)]).is_empty());
    }

    #[test]
    fn the_middle_of_several_starts_is_shown_and_not_their_mean() {
        let mut events = Vec::new();
        for (n, late) in [0.0, 1.0, 200.0].into_iter().enumerate() {
            let t = 10_000.0 * (n + 1) as f64;
            events.extend(full(t).into_iter().map(|(when, what)| match what {
                What::Desktop => (at(t + 51.0 + late), what),
                _ => (when, what),
            }));
        }
        let found = starts(events);
        assert!(found[0].at > found[2].at, "the latest first");
        let typical = typical(&found, StartKind::Full).unwrap();
        assert_eq!((typical.starts, typical.sign_in_ms), (3, Some(2_000)));
    }

    #[test]
    fn the_names_the_page_reads_stay() {
        let found = starts(full(1000.0));
        let report = StartTimes {
            supported: true,
            full: typical(&found, StartKind::Full),
            starts: found,
            ..StartTimes::default()
        };
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            serde_json::json!({
                "supported": true,
                "starts": [{
                    "at": "1970-01-01T00:16:40.6Z", "kind": "full",
                    "windows_ms": 19_000, "sign_in_ms": 2_000, "startup_ms": 20_000,
                }],
                "full": {
                    "starts": 1,
                    "windows_ms": 19_000, "sign_in_ms": 2_000, "startup_ms": 20_000,
                },
                "fast": null,
                "unreadable": null,
            })
        );
    }

    /// Reads the logs of this computer, whatever is in them.
    #[cfg(windows)]
    #[test]
    fn the_logs_can_be_read_without_special_rights() {
        let began = std::time::Instant::now();
        let report = read();
        println!("{:?}: {report:#?}", began.elapsed());
        assert_eq!(report.unreadable, None);
        assert!(report.starts.iter().all(|s| s.windows_ms != Some(0)));
    }
}
