//! One unattended run, from the first question to the report.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::Result;
use jiff::Timestamp;
use odysync_backends::scan::{ScanCancel, scan_sources};
use odysync_core::config::Config;
use odysync_core::model::{ApplyOutcome, PlannedUpdate, SkipReason};
use odysync_core::{ApplyLock, Backend, RunReport, Runner, UpdateHistory};

use crate::care::{self, CarePlan};
use crate::moment::{End, Surroundings, before_start, may_go_on};
use crate::store::{AutoReport, Left, Store, Updated};
use crate::undo::Undo;

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Look and plan, but install and delete nothing.
    pub dry_run: bool,
    /// Somebody asked for it: neither the calendar nor their presence counts.
    pub now: bool,
    /// Whoever asked shows the result, so no notification is needed.
    pub silent: bool,
    /// Keep configuration, reports and history here instead of in the user's
    /// configuration directory.
    pub dir: Option<PathBuf>,
}

/// What a run asks the computer, so that a test can answer instead.
struct Computer<'a> {
    surroundings: &'a (dyn Fn() -> Surroundings + Sync),
    /// One lock for the whole computer, whichever Odysync asks.
    lock: &'a (dyn Fn() -> odysync_core::Result<ApplyLock> + Sync),
    /// Keeps what an update replaces.
    undo: Option<&'a Undo>,
}

/// Run once. Decides on the spot whether to work at all; that part starts no
/// thread, no process and no connection.
pub fn run(options: &Options) -> Result<(End, Option<AutoReport>)> {
    let undo = Undo::here();
    let computer = Computer {
        surroundings: &Surroundings::read,
        lock: &ApplyLock::acquire,
        undo: undo.as_ref(),
    };
    run_on(&computer, options)
}

pub(crate) fn config_and_store(options: &Options) -> Result<(odysync_core::Result<Config>, Store)> {
    let file = match &options.dir {
        Some(dir) => dir.join("config.json"),
        None => Config::default_path()?,
    };
    let store = Store::at(file.parent().unwrap_or(&file));
    Ok((Config::load(&file), store))
}

fn run_on(computer: &Computer, options: &Options) -> Result<(End, Option<AutoReport>)> {
    let started = Timestamp::now();
    let (config, store) = config_and_store(options)?;
    // A dry run leaves no trace, except in a directory made for it.
    let keep = !options.dry_run || options.dir.is_some();

    let (mut config, settings) = match (config, store.settings()) {
        (Ok(config), Ok(settings)) => (config, settings),
        _ => {
            let report = nothing_done(started, End::SettingsUnreadable, options.dry_run);
            let mut log = store.log();
            // Once is enough: the task tries again whenever the computer rests.
            if keep && log.runs.first().is_none_or(|r| r.end != report.end) {
                log.add(report.clone());
                store.save_log(&log)?;
            }
            return Ok((report.end, Some(report)));
        }
    };

    // Somebody who asked for it now is told why nothing happens. A task that
    // came at the wrong moment is no news.
    let not_begun = |end| {
        if !options.now {
            return Ok((end, None));
        }
        let report = nothing_done(started, end, options.dry_run);
        if keep {
            let mut log = store.log();
            log.add(report.clone());
            store.save_log(&log)?;
        }
        Ok((end, Some(report)))
    };

    let here = if options.now {
        let here = (computer.surroundings)();
        may_go_on(false, here, false).map_or(Ok(here), Err)
    } else {
        let last = store.log().last_complete;
        before_start(&settings, last, started, computer.surroundings)
    };
    let here = match here {
        Ok(here) => here,
        Err(end) => return not_begun(end),
    };
    // Only a look: the scan takes minutes, and somebody who wants to install
    // something meanwhile shall not have to wait for it.
    if (computer.lock)().is_err() {
        return not_begun(End::Busy);
    }

    config.policy.elevated = odysync_core::platform::is_elevated();
    odysync_backends::direct::http::set_proxy(config.proxy_url.as_deref());

    let alone = !options.now && !here.somebody_there();
    let stopped = Mutex::new(None);
    let go_on = || {
        let mut stopped = stopped.lock().unwrap_or_else(|e| e.into_inner());
        if stopped.is_none() {
            // Settings that became unreadable count as a pause.
            let paused = !options.now
                && store.settings().map_or(true, |s| {
                    s.paused_until.is_some_and(|until| Timestamp::now() < until)
                });
            *stopped = may_go_on(paused, (computer.surroundings)(), alone);
        }
        stopped.is_none()
    };

    // One thread is plenty for waiting on child processes and downloads.
    let work = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work(computer, &config, &store, options, keep, &go_on));

    let stopped = stopped.into_inner().unwrap_or_else(|e| e.into_inner());
    let end = match (stopped, work.end) {
        (Some(stopped), _) => stopped,
        (None, end) => end,
    };
    let mut report = summarise(started, end, options.dry_run, work);
    // Now, when what was cleaned away no longer counts.
    report.full_drives = odysync_backends::full_drives::check();
    if keep {
        let mut log = store.log();
        log.add(report.clone());
        store.save_log(&log)?;
    }
    Ok((end, Some(report)))
}

/// What came of the work itself.
struct Work {
    end: End,
    report: RunReport,
    unreachable: Vec<Left>,
    reclaimed_bytes: u64,
}

async fn work(
    computer: &Computer<'_>,
    config: &Config,
    store: &Store,
    options: &Options,
    keep: bool,
    go_on: &(dyn Fn() -> bool + Sync),
) -> Work {
    let dry_run = options.dry_run;
    let mut backends = odysync_backends::detect_backends(config).await;
    backends.retain(|b| b.kind().in_unattended_care());
    let sources: Vec<&dyn Backend> = backends.iter().map(|b| b.as_ref()).collect();

    let limit = Duration::from_secs(u64::from(config.backend_timeout_secs.max(10)));
    let answers = scan_sources(&sources, limit, &ScanCancel::new(), &|_| {}).await;
    let mut candidates = Vec::new();
    let mut unreachable = Vec::new();
    let mut failed = Vec::new();
    let asked = answers.len();
    for source in answers {
        match source.result {
            Ok(found) => candidates.extend(found),
            Err(e) => {
                failed.push(source.kind);
                unreachable.push(Left {
                    name: source.name,
                    reason: e.said().into(),
                });
            }
        }
    }
    let mut end = if asked > 0 && unreachable.len() == asked {
        End::Offline
    } else {
        End::Complete
    };

    // Also on days without an update, or old versions would stay for ever.
    if !dry_run
        && let Some(undo) = computer.undo
        && let Ok(_lock) = (computer.lock)()
    {
        undo.kept().tidy(0);
    }

    let findings = odysync_backends::cleanup::scan().await;
    let ages = care::learn_ages(store.dir(), &sources, &failed, &candidates, keep);
    let mut plan = CarePlan::new(config, candidates, &findings);
    if !options.now {
        plan.wait_for_new(config, &ages, Timestamp::now());
    }

    let report = match install(
        computer,
        config,
        store,
        &sources,
        &plan.updates,
        dry_run,
        go_on,
    )
    .await
    {
        Ok(report) => report,
        Err(_) => {
            // Somebody started installing during the scan.
            end = End::Busy;
            RunReport::new()
        }
    };

    let reclaimed_bytes = if dry_run {
        plan.reclaimable_bytes
    } else if plan.to_clean.is_empty() || !go_on() {
        0
    } else {
        let done = odysync_backends::cleanup::clean_parts(plan.to_clean, Some(plan.programs)).await;
        done.iter().map(|(_, o)| o.removed_bytes).sum()
    };

    Work {
        end,
        report,
        unreachable,
        reclaimed_bytes,
    }
}

async fn install(
    computer: &Computer<'_>,
    config: &Config,
    store: &Store,
    sources: &[&dyn Backend],
    updates: &[PlannedUpdate],
    dry_run: bool,
    go_on: &(dyn Fn() -> bool + Sync),
) -> odysync_core::Result<RunReport> {
    let real = !dry_run && updates.iter().any(|u| u.is_actionable());
    let _lock = real.then(computer.lock).transpose()?;

    let mut runner =
        Runner::new(sources.iter().copied(), dry_run).with_max_retries(config.max_retries);
    if real {
        runner = runner
            .with_keeper(computer.undo.map(|u| u as _))
            .with_gate(go_on)
            .with_history(UpdateHistory::load_from(store.dir().join("history.json")));
    }
    let mut report = RunReport::new();
    runner
        .run(updates, &mut report, config.restore_point && real)
        .await;
    Ok(report)
}

fn nothing_done(started: Timestamp, end: End, dry_run: bool) -> AutoReport {
    AutoReport {
        started,
        finished: Timestamp::now(),
        end,
        dry_run,
        updated: Vec::new(),
        waiting: Vec::new(),
        failed: Vec::new(),
        unreachable: Vec::new(),
        reclaimed_bytes: 0,
        reboot_required: false,
        full_drives: Vec::new(),
    }
}

/// Reasons that solve themselves: the next run finds the program closed,
/// or its own updater done.
const LATER: [&str; 4] = [
    "apply.running",
    "apply.updatingItself",
    "apply.installerBusy",
    "apply.windowsBusy",
];

fn summarise(started: Timestamp, end: End, dry_run: bool, work: Work) -> AutoReport {
    let mut auto = nothing_done(started, end, dry_run);
    auto.unreachable = work.unreachable;
    auto.reclaimed_bytes = work.reclaimed_bytes;
    auto.reboot_required = work.report.reboot_required;
    for entry in work.report.entries {
        match (&entry.outcome, entry.said()) {
            (ApplyOutcome::Updated { from, to }, _) => auto.updated.push(Updated {
                name: entry.name,
                from: from.clone(),
                to: to.clone(),
            }),
            // What the user decided, and what is no update, is no news.
            (
                ApplyOutcome::Skipped {
                    reason:
                        SkipReason::Excluded | SkipReason::NotAnUpgrade | SkipReason::TakenBack { .. },
                },
                _,
            )
            | (_, None) => {}
            (outcome, Some(said)) => {
                let later = matches!(outcome, ApplyOutcome::Skipped { .. })
                    || LATER.contains(&said.id.as_str());
                let left = Left {
                    name: entry.name,
                    reason: said.into(),
                };
                if later {
                    auto.waiting.push(left);
                } else {
                    auto.failed.push(left);
                }
            }
        }
    }
    auto
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::Said;
    use odysync_core::model::{BackendKind, PackageId};

    fn summary_of(entries: Vec<(ApplyOutcome, Option<Said>)>) -> AutoReport {
        let mut report = RunReport::new();
        for (n, (outcome, why)) in entries.into_iter().enumerate() {
            let id = PackageId::new(BackendKind::Direct, format!("app-{n}"));
            report.push_with(id, format!("App {n}"), outcome, why);
        }
        let work = Work {
            end: End::Complete,
            report,
            unreachable: Vec::new(),
            reclaimed_bytes: 7,
        };
        summarise(Timestamp::now(), End::Complete, false, work)
    }

    fn failed(id: &str) -> (ApplyOutcome, Option<Said>) {
        let detail = "whatever".to_string();
        (ApplyOutcome::Failed { detail }, Some(Said::new(id, "")))
    }

    fn skipped(reason: SkipReason) -> (ApplyOutcome, Option<Said>) {
        (ApplyOutcome::Skipped { reason }, None)
    }

    #[test]
    fn done_waiting_and_failed_are_told_apart() {
        let auto = summary_of(vec![
            (
                ApplyOutcome::Updated {
                    from: "1".into(),
                    to: "2".into(),
                },
                None,
            ),
            skipped(SkipReason::RequiresElevation),
            failed("apply.running"),
            failed("apply.installerBusy"),
            failed("apply.updatingItself"),
            failed("apply.windowsBusy"),
            failed("signature.changed"),
            skipped(SkipReason::Excluded),
            skipped(SkipReason::NotAnUpgrade),
        ]);
        let ids =
            |left: &[Left]| -> Vec<String> { left.iter().map(|l| l.reason.id.clone()).collect() };
        assert_eq!(auto.updated.len(), 1);
        assert_eq!(
            ids(&auto.waiting),
            [
                "reason.admin",
                "apply.running",
                "apply.installerBusy",
                "apply.updatingItself",
                "apply.windowsBusy"
            ]
        );
        assert_eq!(ids(&auto.failed), ["signature.changed"]);
        assert_eq!(auto.reclaimed_bytes, 7);
    }

    /// The report is read later, perhaps in another language.
    #[test]
    fn no_english_sentence_ends_up_in_the_file() {
        let auto = summary_of(vec![
            skipped(SkipReason::RequiresElevation),
            failed("signature.changed"),
        ]);
        let text = serde_json::to_string(&auto).unwrap();
        for english in ["administrator", "whatever", "\"en\""] {
            assert!(!text.contains(english), "{english} in {text}");
        }
    }

    #[test]
    fn damaged_settings_stop_the_run_and_are_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.json"), "{ holds").unwrap();
        let options = Options {
            now: true,
            dir: Some(dir.path().into()),
            ..Options::default()
        };
        for _ in 0..3 {
            assert_eq!(run(&options).unwrap().0, End::SettingsUnreadable);
        }
        assert_eq!(Store::at(dir.path()).log().runs.len(), 1);
    }

    const QUIET: Surroundings = Surroundings {
        saving_power: false,
        fullscreen: false,
        metered: false,
        untouched: Some(Duration::from_secs(3600)),
    };

    /// Not a test by itself: the other Odysync of the test below. It installs
    /// until its standard input closes.
    #[test]
    fn another_odysync() {
        let Some(file) = std::env::var_os("ODYSYNC_TEST_LOCK") else {
            return;
        };
        let _lock = ApplyLock::acquire_at(file.as_ref()).unwrap();
        std::fs::write(std::path::Path::new(&file).with_extension("held"), "").unwrap();
        let _ = std::io::stdin().read_line(&mut String::new());
    }

    #[test]
    fn another_odysync_that_is_installing_is_noticed_and_left_alone() {
        use std::process::{Command, Stdio};

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("apply.lock");
        let mut other = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "run::tests::another_odysync"])
            .env("ODYSYNC_TEST_LOCK", &file)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(30);
        while !file.with_extension("held").exists() {
            assert!(std::time::Instant::now() < until, "the other never started");
            std::thread::sleep(Duration::from_millis(20));
        }

        let computer = Computer {
            surroundings: &|| QUIET,
            lock: &|| ApplyLock::acquire_at(&file),
            undo: None,
        };
        let options = Options {
            dry_run: true,
            dir: Some(dir.path().join("data")),
            ..Options::default()
        };
        let seen = run_on(&computer, &options).unwrap();
        assert_eq!(seen, (End::Busy, None));
        assert!(!dir.path().join("data").exists(), "nothing is written");

        // Somebody who asked for it gets an answer.
        let asked = Options {
            now: true,
            ..options
        };
        let (end, report) = run_on(&computer, &asked).unwrap();
        assert_eq!((end, report.unwrap().end), (End::Busy, End::Busy));
        let log = Store::at(dir.path().join("data")).log();
        assert_eq!(log.runs.len(), 1);
        assert_eq!(log.last_complete, None);

        // It starts installing only after our scan: the last moment counts.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let config = Config::default();
        let store = Store::at(dir.path());
        let update = PlannedUpdate {
            candidate: odysync_core::UpdateCandidate {
                id: PackageId::new(BackendKind::Direct, "user:app"),
                name: "App".into(),
                installed: odysync_core::Version::parse("1.0"),
                available: odysync_core::Version::parse("1.1"),
                size_bytes: None,
                expected_sha256: None,
            },
            blocked_by: None,
        };
        let updates = [update];
        // No source is registered, so nothing could be installed in any case.
        let attempt = || {
            let work = install(&computer, &config, &store, &[], &updates, false, &|| true);
            runtime.block_on(work)
        };
        assert!(attempt().is_err());

        // Once the other is done, or was killed, the way is free.
        drop(other.stdin.take());
        other.wait().unwrap();
        assert!(attempt().is_ok());
    }
}
