//! Automatic care, seen from the app: whether it is on, when it runs, what it
//! did, and how to start or pause it.
//!
//! Where the program without a window is missing, on macOS and Linux and in a
//! development build, the command line does the work as before. Then there are
//! no reports and no pause, and [`AutomationStatus::quiet`] says so.
//!
//! What goes wrong is a [`Said`]: an id with values.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use jiff::Timestamp;
use odysync_auto::store::{AutoReport, Frequency, Settings, Store};
use odysync_backends::scheduler;
use odysync_core::Said;
use odysync_core::config::Config;
use odysync_core::error::{Error, Result as CoreResult};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

type Result<T> = std::result::Result<T, Said>;

/// Sent whenever something here changed, also from the tray.
pub const CHANGED: &str = "automation-changed";

const CARE_TASK: &str = "OdysyncCare";
const DEFAULT_TIME: &str = "12:00";

#[derive(Debug, Clone, Serialize)]
pub struct AutomationStatus {
    pub enabled: bool,
    pub frequency: Frequency,
    /// "12:00", in local time.
    pub time: String,
    /// Reports, a pause and "care now" exist. Without it care is only a
    /// schedule for the command line.
    pub quiet: bool,
    /// `None` when it is not paused, or no longer.
    pub paused_until: Option<Timestamp>,
    /// The last run that got to its end.
    pub last_run: Option<Timestamp>,
    /// What needs a look, such as a task of an older version that could not be
    /// brought up to date. Usually empty.
    pub problems: Vec<Said>,
}

fn store() -> CoreResult<Store> {
    let file = Config::default_path()?;
    Ok(Store::at(file.parent().unwrap_or(&file)))
}

/// The program without a window, next to the command line.
pub fn quiet_program(cli: &Path) -> Option<PathBuf> {
    let program = cli.with_file_name("odysync-background.exe");
    (cfg!(windows) && program.is_file()).then_some(program)
}

fn quiet(app: &AppHandle) -> Option<PathBuf> {
    crate::commands::bundled_cli(app).and_then(|cli| quiet_program(&cli))
}

/// One question to the task scheduler and the files at a time, and not on a
/// thread that has other things to do.
async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> CoreResult<T> + Send + 'static,
) -> Result<T> {
    static ONE: Mutex<()> = Mutex::new(());
    tauri::async_runtime::spawn_blocking(move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        work()
    })
    .await
    .unwrap_or_else(|e| Err(Error::Config(e.to_string())))
    .map_err(|e| e.said())
}

/// Bring the tasks of an older version up to date, once per start and beside
/// everything else.
pub fn move_old_tasks() {
    #[cfg(windows)]
    tauri::async_runtime::spawn(async {
        if let Err(e) = aside(|| odysync_auto::task::move_old_tasks(&store()?)).await {
            tracing::warn!(error = %e, "old scheduled tasks could not be looked at");
        }
    });
}

/// The answer from its parts.
fn assemble(
    task: Option<(bool, Option<String>)>,
    settings: Settings,
    last_run: Option<Timestamp>,
    quiet: bool,
    problems: Vec<Said>,
) -> AutomationStatus {
    let (enabled, time) = task.unwrap_or_default();
    AutomationStatus {
        enabled,
        frequency: settings.frequency,
        time: time
            .or(settings.time)
            .unwrap_or_else(|| DEFAULT_TIME.into()),
        quiet,
        paused_until: settings
            .paused_until
            .filter(|until| *until > Timestamp::now()),
        last_run,
        problems,
    }
}

/// The settings, or the defaults and what to say about it.
fn settings(store: &Store, problems: &mut Vec<Said>) -> Settings {
    store.settings().unwrap_or_else(|_| {
        problems.push(Said::new(
            "automation.settingsUnreadable",
            "The settings of automatic care cannot be read, so it does not run. Switch it on again \
             to write them anew.",
        ));
        Settings::default()
    })
}

#[cfg(windows)]
fn quiet_status() -> CoreResult<AutomationStatus> {
    use odysync_auto::task;
    let store = store()?;
    let mut problems = Vec::new();
    // Tried again each time somebody looks: whatever was in the way may be
    // gone, and otherwise this says what it is.
    let moved = task::move_old_tasks(&store)?;
    let settings = settings(&store, &mut problems);
    problems.extend(told(&moved));
    let care = task::care_task()?;
    if problems.is_empty() && care.as_ref().is_some_and(|c| !c.quiet) {
        problems.push(Said::new(
            "automation.startNormally",
            "The schedule of an older version is still in use. Start Odysync once without \
             administrator rights to bring it up to date.",
        ));
    }
    let last = store.log().last_complete;
    let care = care.map(|c| (c.enabled, c.time));
    Ok(assemble(care, settings, last, true, problems))
}

/// What became of old tasks, as far as somebody should know.
#[cfg(windows)]
fn told(moved: &odysync_auto::task::Moved) -> Vec<Said> {
    let name = |path: &str| path.trim_start_matches('\\').to_string();
    let failed = moved.failed.iter().map(|(path, detail)| {
        Said::new(
            "automation.notUpdated",
            "The schedule {task} of an older version could not be brought up to date and runs as \
             before: {detail}",
        )
        .with("task", name(path))
        .with("detail", detail.as_str())
    });
    // A plain update schedule with arguments of its own is nobody's mistake.
    let by_hand = moved
        .foreign
        .iter()
        .filter(|path| odysync_auto::task::is_care(path))
        .map(|path| {
            Said::new(
                "automation.changedByHand",
                "The schedule {task} was changed by hand and is left alone. Switch automatic care \
                 off and on again to replace it.",
            )
            .with("task", name(path))
        });
    failed.chain(by_hand).collect()
}

pub async fn status(app: &AppHandle) -> Result<AutomationStatus> {
    #[cfg(windows)]
    if quiet(app).is_some() {
        return aside(quiet_status).await;
    }
    let _ = app;
    let there = scheduler::schedule_exists(CARE_TASK).await;
    aside(move || {
        let mut problems = Vec::new();
        let settings = settings(&store()?, &mut problems);
        let task = there.then_some((true, None));
        Ok(assemble(task, settings, None, false, problems))
    })
    .await
}

pub async fn set(
    app: &AppHandle,
    enabled: bool,
    frequency: Frequency,
    time: String,
) -> Result<AutomationStatus> {
    scheduler::parse_time(&time).map_err(|_| {
        Said::new(
            "automation.badTime",
            "{time} is not a time of day such as 09:00.",
        )
        .with("time", time.as_str())
    })?;
    let before = status(app).await?;
    aside({
        let time = time.clone();
        move || {
            let store = store()?;
            // Somebody decides anew: damaged settings are in the way no longer.
            if store.settings().is_err() {
                store.save_settings(&Settings::default())?;
            }
            let mut settings = store.settings()?;
            settings.frequency = frequency;
            settings.time = Some(time);
            if enabled && !before.enabled {
                settings.since = Some(Timestamp::now());
            }
            Ok(store.save_settings(&settings)?)
        }
    })
    .await?;

    let cli = crate::commands::bundled_cli(app);
    if !enabled {
        let there = scheduler::schedule_exists(CARE_TASK).await;
        if there {
            scheduler::remove_schedule(CARE_TASK)
                .await
                .map_err(|e| e.said())?;
        }
    } else if let Some(cli) = cli {
        switch_on(cli, frequency, time).await?;
    } else {
        return Err(Said::new(
            "automation.programMissing",
            "The odysync command-line tool is not installed next to the app, so a schedule would \
             have nothing to run.",
        ));
    }
    changed(app).await
}

async fn switch_on(cli: PathBuf, frequency: Frequency, time: String) -> Result<()> {
    #[cfg(windows)]
    if quiet_program(&cli).is_some() {
        return aside(move || {
            let dir = cli.parent().unwrap_or(Path::new(""));
            odysync_auto::task::turn_on(&store()?, dir, frequency, &time)
        })
        .await;
    }
    let spec = scheduler::ScheduleSpec {
        frequency: match frequency {
            Frequency::Daily => scheduler::ScheduleFrequency::Daily,
            Frequency::Weekly => scheduler::ScheduleFrequency::Weekly,
        },
        time,
        task_name: CARE_TASK.into(),
        extra_args: Vec::new(),
        program: Some(cli.to_string_lossy().into_owned()),
        command: scheduler::ScheduledCommand::Care,
    };
    scheduler::create_schedule(&spec)
        .await
        .map_err(|e| e.said())
}

fn unsupported() -> Said {
    Said::new(
        "automation.notHere",
        "This is not available in this version of Odysync.",
    )
}

/// Pause until a moment, or go on with `None`. The task stays and ends at once
/// while the pause lasts.
pub async fn pause(app: &AppHandle, until: Option<Timestamp>) -> Result<AutomationStatus> {
    if quiet(app).is_none() {
        return Err(unsupported());
    }
    aside(move || {
        let store = store()?;
        let mut settings = store.settings()?;
        settings.paused_until = until;
        Ok(store.save_settings(&settings)?)
    })
    .await?;
    changed(app).await
}

async fn changed(app: &AppHandle) -> Result<AutomationStatus> {
    let status = status(app).await?;
    let _ = app.emit(CHANGED, &status);
    Ok(status)
}

/// One run from the app at a time, whether the page or the tray asked.
#[derive(Debug)]
struct Running;

static RUNNING: AtomicBool = AtomicBool::new(false);

impl Running {
    fn begin() -> Result<Self> {
        if RUNNING.swap(true, Ordering::AcqRel) {
            return Err(Said::new(
                "automation.alreadyRunning",
                "Automatic care is already running.",
            ));
        }
        Ok(Self)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

/// Care now, whoever is at the computer. Returns when it has ended, which can
/// take minutes, with what it did or why it did not begin.
///
/// In a process of its own: closing the app must not cut an installer short.
pub async fn run_now(app: &AppHandle) -> Result<AutoReport> {
    let program = quiet(app).ok_or_else(unsupported)?;
    let _running = Running::begin()?;
    let started = Timestamp::now();
    let mut command = tokio::process::Command::new(program);
    command.arg("--now");
    // The page shows the result. Without a window a notification does.
    if crate::window::is_visible(app) {
        command.arg("--silent");
    }
    let ended = command.status().await;
    let newest = aside(|| Ok(store()?.log().runs.into_iter().next())).await?;
    let _ = changed(app).await;
    newest
        .filter(|report| report.started >= started)
        .ok_or_else(|| {
            let detail = match ended {
                Ok(status) => status.to_string(),
                Err(e) => e.to_string(),
            };
            Said::new(
                "automation.didNotRun",
                "Automatic care could not be started: {detail}",
            )
            .with("detail", detail)
        })
}

// ── Commands ────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn automation_status(app: AppHandle) -> Result<AutomationStatus> {
    status(&app).await
}

#[tauri::command]
pub async fn automation_set(
    app: AppHandle,
    enabled: bool,
    frequency: Frequency,
    time: String,
) -> Result<AutomationStatus> {
    set(&app, enabled, frequency, time).await
}

#[tauri::command]
pub async fn automation_pause(
    app: AppHandle,
    until: Option<Timestamp>,
) -> Result<AutomationStatus> {
    pause(&app, until).await
}

/// The last ten runs, newest first.
#[tauri::command]
pub async fn automation_reports() -> Result<Vec<AutoReport>> {
    aside(|| Ok(store()?.log().runs)).await
}

#[tauri::command]
pub async fn automation_run_now(app: AppHandle) -> Result<AutoReport> {
    run_now(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quiet_program_is_only_used_where_it_is() {
        let dir = std::env::temp_dir().join(format!("odysync-quiet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cli = dir.join("odysync.exe");
        assert!(quiet_program(&cli).is_none());
        std::fs::write(dir.join("odysync-background.exe"), "").unwrap();
        assert_eq!(quiet_program(&cli).is_some(), cfg!(windows));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_task_has_the_last_word_and_the_settings_fill_in() {
        let now = Timestamp::now();
        let hour = jiff::SignedDuration::from_hours(1);
        let settings = |paused| Settings {
            frequency: Frequency::Weekly,
            time: Some("08:30".into()),
            paused_until: Some(paused),
            since: None,
        };
        let on = Some((true, Some("12:00".to_string())));
        let status = assemble(on, settings(now + hour), None, true, Vec::new());
        assert_eq!((status.enabled, status.time.as_str()), (true, "12:00"));
        assert_eq!(status.paused_until, Some(now + hour));

        let off = assemble(None, settings(now - hour), None, true, Vec::new());
        assert_eq!((off.enabled, off.time.as_str()), (false, "08:30"));
        assert_eq!(off.paused_until, None, "a pause that is over is none");
        let fresh = assemble(None, Settings::default(), None, false, Vec::new());
        assert_eq!(fresh.time, DEFAULT_TIME);
        // What the page gets.
        let json = serde_json::to_value(&off).unwrap();
        assert_eq!(json["frequency"], "weekly");
        assert_eq!(json["paused_until"], serde_json::Value::Null);
    }

    #[test]
    fn a_second_click_starts_no_second_run() {
        let first = Running::begin().unwrap();
        assert_eq!(
            Running::begin().unwrap_err().id,
            "automation.alreadyRunning"
        );
        drop(first);
        assert!(Running::begin().is_ok());
    }

    #[test]
    fn damaged_settings_are_said_and_not_hidden() {
        let dir = std::env::temp_dir().join(format!("odysync-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("automation.json"), "{").unwrap();
        let mut problems = Vec::new();
        assert_eq!(
            settings(&Store::at(&dir), &mut problems),
            Settings::default()
        );
        assert_eq!(problems[0].id, "automation.settingsUnreadable");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_task_that_could_not_be_moved_is_named() {
        let moved = odysync_auto::task::Moved {
            changed: vec![r"\fine".into()],
            foreign: vec![r"\OdysyncCare".into(), r"\my updates".into()],
            failed: vec![(r"\Odysync".into(), "access denied".into())],
        };
        let told = told(&moved);
        let ids: Vec<_> = told.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["automation.notUpdated", "automation.changedByHand"]);
        assert_eq!(told[0].args["task"], "Odysync");
        assert_eq!(told[0].args["detail"], "access denied");
    }
}
