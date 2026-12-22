//! Is this a good moment?
//!
//! [`Surroundings::read`] asks Windows, [`before_start`] and [`may_go_on`]
//! decide. The deciding half knows no Windows, so every rule can be tested by
//! itself.

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::store::{Frequency, Settings};

/// Nobody touched the computer for this long: nobody is there.
///
/// Windows starts the task after about as long, so this must not be longer.
pub const AWAY_AFTER: Duration = Duration::from_secs(3 * 60);

/// With somebody at the computer care waits, but not for ever.
const PATIENCE: Duration = Duration::from_secs(3 * 24 * 3600);

/// How a run ended, or why it did not begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    Complete,
    /// The last complete run is recent enough.
    NotDue,
    Paused,
    /// On battery, or saving energy.
    Battery,
    /// A game, a film or a presentation.
    Fullscreen,
    /// The connection costs money.
    Metered,
    /// Somebody is at the computer, or came back.
    UserReturned,
    /// Another Odysync is installing.
    Busy,
    /// No source could be reached.
    Offline,
    /// The settings cannot be read. Without them, holds would be ignored.
    SettingsUnreadable,
}

/// What matters about the computer right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surroundings {
    pub saving_power: bool,
    pub fullscreen: bool,
    pub metered: bool,
    /// Since the last key press or mouse movement. `None` when Windows does not
    /// say, which counts as somebody being there.
    pub untouched: Option<Duration>,
}

impl Surroundings {
    pub fn somebody_there(&self) -> bool {
        self.untouched.is_none_or(|t| t < AWAY_AFTER)
    }

    /// The part that holds whoever started the run.
    fn unsuitable(&self) -> Option<End> {
        if self.saving_power {
            Some(End::Battery)
        } else if self.fullscreen {
            Some(End::Fullscreen)
        } else if self.metered {
            Some(End::Metered)
        } else {
            None
        }
    }
}

/// Why not to begin, if so. The cheapest question comes first; `surroundings`
/// is only read when the calendar allows a run.
pub fn before_start(
    settings: &Settings,
    last_complete: Option<Timestamp>,
    now: Timestamp,
    surroundings: impl FnOnce() -> Surroundings,
) -> Result<Surroundings, End> {
    if settings.paused_until.is_some_and(|until| now < until) {
        return Err(End::Paused);
    }
    if last_complete.is_some_and(|last| age(last, now) < due_after(settings.frequency)) {
        return Err(End::NotDue);
    }
    let here = surroundings();
    if let Some(end) = here.unsuitable() {
        return Err(end);
    }
    // Counted from the day it was switched on when nothing ran yet, so that
    // the first run does not start under somebody's hands either.
    let waited = last_complete
        .max(settings.since)
        .is_none_or(|from| age(from, now) >= PATIENCE);
    if here.somebody_there() && !waited {
        return Err(End::UserReturned);
    }
    Ok(here)
}

/// Why to stop, if so. Asked before every download and every installation.
///
/// `alone`: nobody was there when the run began. If somebody was, it runs
/// because it could wait no longer, and their presence is no news.
pub fn may_go_on(paused: bool, here: Surroundings, alone: bool) -> Option<End> {
    if paused {
        return Some(End::Paused);
    }
    here.unsuitable()
        .or_else(|| (alone && here.somebody_there()).then_some(End::UserReturned))
}

/// A little less than a day and a week: a run that takes ten minutes must not
/// push the next one a day further.
fn due_after(frequency: Frequency) -> Duration {
    match frequency {
        Frequency::Daily => Duration::from_secs(20 * 3600),
        Frequency::Weekly => Duration::from_secs(156 * 3600),
    }
}

/// A date in the future comes from a clock that was wrong. It must not keep
/// care away until that day.
fn age(from: Timestamp, now: Timestamp) -> Duration {
    Duration::try_from(now.duration_since(from)).unwrap_or(Duration::MAX)
}

#[cfg(not(windows))]
impl Surroundings {
    /// Only the power source is known here so far.
    pub fn read() -> Self {
        Self {
            saving_power: !odysync_core::platform::power_source().allows_background_work(),
            fullscreen: false,
            metered: false,
            untouched: None,
        }
    }
}

#[cfg(windows)]
impl Surroundings {
    /// Ask Windows. What it does not answer does not stand in the way, except
    /// whether somebody is there.
    pub fn read() -> Self {
        Self {
            saving_power: windows_says::saving_power(),
            fullscreen: windows_says::fullscreen(),
            metered: windows_says::metered(),
            untouched: windows_says::untouched(),
        }
    }
}

#[cfg(windows)]
mod windows_says {
    use std::time::Duration;

    use windows::Win32::Networking::NetworkListManager::{
        INetworkCostManager, NLM_CONNECTION_COST_APPROACHINGDATALIMIT, NLM_CONNECTION_COST_FIXED,
        NLM_CONNECTION_COST_OVERDATALIMIT, NLM_CONNECTION_COST_ROAMING,
        NLM_CONNECTION_COST_VARIABLE, NetworkListManager,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::Shell::{
        QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };

    pub fn saving_power() -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid, correctly sized out-param.
        let known = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
        // The flag is Windows' energy saver, which a desktop has as well.
        known
            && (status.SystemStatusFlag == 1
                || !odysync_core::platform::power_source().allows_background_work())
    }

    pub fn fullscreen() -> bool {
        // SAFETY: takes nothing and returns a number.
        unsafe { SHQueryUserNotificationState() }.is_ok_and(is_fullscreen)
    }

    pub fn is_fullscreen(state: QUERY_USER_NOTIFICATION_STATE) -> bool {
        [
            QUNS_BUSY,
            QUNS_RUNNING_D3D_FULL_SCREEN,
            QUNS_PRESENTATION_MODE,
        ]
        .contains(&state)
    }

    pub fn metered() -> bool {
        // SAFETY: COM is left as often as it was entered, after the last use of
        // the object, which is dropped inside the block.
        unsafe {
            let entered = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let cost = {
                let manager: windows::core::Result<INetworkCostManager> =
                    CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL);
                manager.and_then(|m| {
                    let mut cost = 0;
                    // No address: the connection to the internet.
                    m.GetCost(&mut cost, std::ptr::null()).map(|()| cost)
                })
            };
            if entered {
                CoUninitialize();
            }
            cost.is_ok_and(costs_money)
        }
    }

    pub fn costs_money(cost: u32) -> bool {
        let expensive = NLM_CONNECTION_COST_FIXED.0
            | NLM_CONNECTION_COST_VARIABLE.0
            | NLM_CONNECTION_COST_OVERDATALIMIT.0
            | NLM_CONNECTION_COST_ROAMING.0
            | NLM_CONNECTION_COST_APPROACHINGDATALIMIT.0;
        cost & expensive as u32 != 0
    }

    pub fn untouched() -> Option<Duration> {
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `last` has its size set. Both clocks wrap after 49 days, and
        // so does the subtraction.
        unsafe {
            GetLastInputInfo(&mut last)
                .as_bool()
                .then(|| Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime).into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: Surroundings = Surroundings {
        saving_power: false,
        fullscreen: false,
        metered: false,
        untouched: Some(Duration::from_secs(600)),
    };
    const WORKING: Surroundings = Surroundings {
        untouched: Some(Duration::from_secs(5)),
        ..GOOD
    };

    fn now() -> Timestamp {
        "2026-12-22T12:00:00Z".parse().unwrap()
    }

    fn hours_ago(hours: i64) -> Option<Timestamp> {
        Some(now() - jiff::SignedDuration::from_hours(hours))
    }

    fn start(settings: Settings, last: Option<Timestamp>, here: Surroundings) -> Option<End> {
        before_start(&settings, last, now(), || here).err()
    }

    fn weekly() -> Settings {
        Settings {
            frequency: Frequency::Weekly,
            ..Settings::default()
        }
    }

    #[test]
    fn a_quiet_computer_is_a_good_moment() {
        assert_eq!(start(Settings::default(), None, GOOD), None);
        assert_eq!(start(Settings::default(), hours_ago(24), GOOD), None);
    }

    #[test]
    fn once_a_day_or_once_a_week() {
        let due = |s: Settings, h| start(s, hours_ago(h), GOOD) != Some(End::NotDue);
        assert!(!due(Settings::default(), 19));
        assert!(due(Settings::default(), 21));
        assert!(!due(weekly(), 6 * 24));
        assert!(due(weekly(), 7 * 24));
    }

    #[test]
    fn nothing_is_asked_of_windows_when_no_run_is_due() {
        let asked = || panic!("asked");
        let end = before_start(&Settings::default(), hours_ago(1), now(), asked);
        assert_eq!(end, Err(End::NotDue));
    }

    #[test]
    fn a_run_from_the_future_does_not_block() {
        assert_eq!(start(Settings::default(), hours_ago(-500), GOOD), None);
    }

    #[test]
    fn a_pause_ends_by_itself() {
        let paused = |h: i64| Settings {
            paused_until: hours_ago(-h),
            ..Settings::default()
        };
        assert_eq!(start(paused(1), None, GOOD), Some(End::Paused));
        assert_eq!(start(paused(-1), None, GOOD), None);
    }

    #[test]
    fn battery_fullscreen_and_metered_each_stand_in_the_way() {
        let cases = [
            (
                Surroundings {
                    saving_power: true,
                    ..GOOD
                },
                End::Battery,
            ),
            (
                Surroundings {
                    fullscreen: true,
                    ..GOOD
                },
                End::Fullscreen,
            ),
            (
                Surroundings {
                    metered: true,
                    ..GOOD
                },
                End::Metered,
            ),
        ];
        for (here, end) in cases {
            assert_eq!(start(Settings::default(), None, here), Some(end));
            // However long the last run is ago.
            assert_eq!(start(Settings::default(), hours_ago(999), here), Some(end));
            assert_eq!(may_go_on(false, here, true), Some(end));
            assert_eq!(may_go_on(false, here, false), Some(end));
        }
    }

    #[test]
    fn somebody_working_is_left_alone_for_three_days() {
        let end = |last| start(Settings::default(), last, WORKING);
        assert_eq!(end(hours_ago(30)), Some(End::UserReturned));
        assert_eq!(end(hours_ago(71)), Some(End::UserReturned));
        assert_eq!(end(hours_ago(73)), None);
    }

    #[test]
    fn the_first_run_waits_three_days_as_well() {
        let since = |h| Settings {
            since: hours_ago(h),
            ..Settings::default()
        };
        assert_eq!(start(since(2), None, WORKING), Some(End::UserReturned));
        assert_eq!(start(since(80), None, WORKING), None);
    }

    #[test]
    fn not_knowing_whether_somebody_is_there_means_yes() {
        let unknown = Surroundings {
            untouched: None,
            ..GOOD
        };
        assert!(unknown.somebody_there());
        assert_eq!(
            start(Settings::default(), hours_ago(30), unknown),
            Some(End::UserReturned)
        );
    }

    #[test]
    fn whoever_comes_back_gets_the_computer() {
        assert_eq!(may_go_on(false, GOOD, true), None);
        assert_eq!(may_go_on(false, WORKING, true), Some(End::UserReturned));
        // They were there all along, and the run was overdue.
        assert_eq!(may_go_on(false, WORKING, false), None);
        assert_eq!(may_go_on(true, GOOD, true), Some(End::Paused));
    }

    #[cfg(windows)]
    #[test]
    fn windows_answers_are_read_correctly() {
        use super::windows_says::{costs_money, is_fullscreen};
        use windows::Win32::UI::Shell::QUERY_USER_NOTIFICATION_STATE as State;

        // Unknown, unrestricted, congested.
        for free in [0, 1, 0x20000, 0x20001] {
            assert!(!costs_money(free), "{free:#x}");
        }
        // Fixed, variable, over the limit, roaming, close to the limit.
        for paid in [2, 4, 0x10002, 0x40001, 0x80002] {
            assert!(costs_money(paid), "{paid:#x}");
        }
        let blocking: Vec<i32> = (1..=7).filter(|s| is_fullscreen(State(*s))).collect();
        assert_eq!(blocking, [2, 3, 4]);

        // Whatever the answers are here, asking works.
        assert!(Surroundings::read().untouched.is_some());
    }
}
