//! Applies a plan and confirms each update actually landed.
//!
//! The runner is deliberately paranoid about one thing: a package manager
//! reporting exit code 0 does not prove the package changed. winget in
//! particular returns success for no-ops and for partially applied installs.
//! So every apply is followed by reading the installed version back, and an
//! update that did not converge is reported as a failure.
//!
//! It works in two passes. First everything is downloaded that its source can
//! download separately, then the installers run. A connection that breaks off
//! costs an update, not a half-updated computer.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::backend::{Backend, Prepared};
use crate::error::{Error, Result};
use crate::history::UpdateHistory;
use crate::kept_versions::KeepsVersions;
use crate::model::{ApplyOutcome, BackendKind, PlannedUpdate, SkipReason};
use crate::report::RunReport;
use crate::restore::RestorePointGuard;
use crate::said::Said;

/// Default number of retries when no explicit value is configured.
pub const DEFAULT_MAX_RETRIES: u32 = 2;

/// Often enough for a bar that moves, seldom enough to cost nothing.
const BYTES_EVERY: Duration = Duration::from_millis(250);

/// What the first pass leaves for the second.
enum Step {
    /// Nothing more to do. `record`: it was tried, so it belongs in the history.
    Settled {
        outcome: ApplyOutcome,
        why: Option<Said>,
        record: bool,
    },
    /// The source downloads and installs in one go.
    Apply,
    Install(Box<dyn Prepared>),
}

impl Step {
    fn skipped(reason: SkipReason) -> Self {
        Self::Settled {
            outcome: ApplyOutcome::Skipped { reason },
            why: None,
            record: false,
        }
    }

    fn failed(why: Said) -> Self {
        Self::Settled {
            outcome: ApplyOutcome::Failed {
                detail: why.en.clone(),
            },
            why: Some(why),
            record: false,
        }
    }
}

/// How far a run is. A download and an installation count the same, so the
/// bar never moves backwards.
struct Bar<'e> {
    emitter: Option<&'e dyn ProgressEmitter>,
    /// Updates, and how many of them are finished.
    total: usize,
    finished: usize,
    steps: usize,
    steps_done: usize,
}

impl Bar<'_> {
    fn emit(&self, package: &str, phase: &str, bytes: Option<(u64, Option<u64>)>) {
        let Some(emitter) = self.emitter else { return };
        let part = match bytes {
            Some((now, Some(all))) if all > 0 => (now as f64 / all as f64).min(1.0),
            _ => 0.0,
        };
        let percent = if self.steps == 0 {
            100.0
        } else {
            (self.steps_done as f64 + part) / self.steps as f64 * 100.0
        };
        emitter.emit_progress(ProgressEvent {
            package: package.to_string(),
            current: self.finished,
            total: self.total,
            phase: phase.to_string(),
            percent: Some(percent.round() as u8),
            bytes: bytes.map(|b| b.0),
            total_bytes: bytes.and_then(|b| b.1),
        });
    }
}

/// Applies planned updates using the supplied backends.
pub struct Runner<'a> {
    backends: HashMap<BackendKind, &'a dyn Backend>,
    dry_run: bool,
    history: Option<UpdateHistory>,
    max_retries: u32,
    cancel: Option<Arc<AtomicBool>>,
    gate: Option<&'a (dyn Fn() -> bool + Sync)>,
    keeper: Option<&'a dyn KeepsVersions>,
}

impl<'a> Runner<'a> {
    pub fn new(backends: impl IntoIterator<Item = &'a dyn Backend>, dry_run: bool) -> Self {
        Self {
            backends: backends.into_iter().map(|b| (b.kind(), b)).collect(),
            dry_run,
            history: None,
            max_retries: DEFAULT_MAX_RETRIES,
            cancel: None,
            gate: None,
            keeper: None,
        }
    }

    /// Stop early once `flag` is set.
    ///
    /// The package being installed is finished: interrupting an installer is
    /// how machines break. A download is broken off. Everything after it is
    /// reported as skipped.
    pub fn with_cancel(mut self, flag: Arc<AtomicBool>) -> Self {
        self.cancel = Some(flag);
        self
    }

    /// Ask `go_on` before each download and each installation, and stop like
    /// [`with_cancel`](Self::with_cancel) once it says no.
    pub fn with_gate(mut self, go_on: &'a (dyn Fn() -> bool + Sync)) -> Self {
        self.gate = Some(go_on);
        self
    }

    /// Have `keeper` keep what an update replaces.
    pub fn with_keeper(mut self, keeper: Option<&'a dyn KeepsVersions>) -> Self {
        self.keeper = keeper;
        self
    }

    /// Somebody pressed cancel.
    fn flagged(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Relaxed))
    }

    fn cancelled(&self) -> bool {
        self.flagged() || self.gate.is_some_and(|go_on| !go_on())
    }

    /// Enable persistent update history recording.
    pub fn with_history(mut self, history: UpdateHistory) -> Self {
        self.history = Some(history);
        self
    }

    /// Override how many times a retryable failure is retried.
    ///
    /// Wired to `Config::max_retries` so the setting in the UI has an effect.
    pub fn with_max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Apply every actionable entry in `plan`, in order.
    ///
    /// Blocked entries are recorded with their reason and never executed.
    /// A failure on one package does not stop the rest — an updater that gives
    /// up halfway leaves the machine in a less consistent state than one that
    /// finishes and reports.
    ///
    /// When `restore_point` is `true` and this is not a dry run, a system
    /// restore point is created before the first apply (Windows only).
    pub async fn run(
        &mut self,
        plan: &[PlannedUpdate],
        report: &mut RunReport,
        restore_point: bool,
    ) {
        self.run_with_progress(plan, report, restore_point, None::<&dyn ProgressEmitter>)
            .await;
    }

    /// Like [`run`](Self::run) but emits progress events via `emitter`.
    ///
    /// `emitter` is an optional trait object that the Tauri layer implements
    /// to forward progress to the frontend. When `None`, behaves identically
    /// to `run`.
    pub async fn run_with_progress(
        &mut self,
        plan: &[PlannedUpdate],
        report: &mut RunReport,
        restore_point: bool,
        emitter: Option<&dyn ProgressEmitter>,
    ) {
        let has_actionable = plan.iter().any(|p| p.is_actionable());
        let total = plan.iter().filter(|p| p.is_actionable()).count();
        let downloads = plan
            .iter()
            .filter(|p| p.is_actionable() && self.prepares(p))
            .count();
        let mut bar = Bar {
            emitter,
            total,
            finished: 0,
            steps: total + downloads,
            steps_done: 0,
        };

        let mut steps = Vec::with_capacity(plan.len());
        for planned in plan {
            steps.push(self.first_pass(planned, &mut bar).await);
        }

        // After the downloads: nothing was changed before, and if none of them
        // worked there is nothing to go back to.
        let installs = steps.iter().any(|s| !matches!(s, Step::Settled { .. }));
        if restore_point && installs {
            match RestorePointGuard::new("Odysync").await {
                Ok(guard) if guard.created() => {
                    tracing::info!("system restore point created before apply batch");
                }
                Ok(_) => {
                    tracing::info!("restore point not created (disabled or not elevated)");
                }
                Err(e) => {
                    tracing::warn!(error = %e, "restore point creation error");
                }
            }
        }

        for (planned, step) in plan.iter().zip(steps) {
            let candidate = &planned.candidate;
            let receipt = match &step {
                Step::Install(prepared) => prepared.receipt(),
                _ => None,
            };
            let (outcome, why, record) = self.second_pass(planned, step, &bar).await;

            if record {
                if !outcome.is_success() {
                    tracing::warn!(package = %candidate.id, ?outcome, "update did not succeed");
                }
                if let Some(history) = &mut self.history {
                    history.record(
                        &candidate.id,
                        &candidate.name,
                        candidate.installed.raw(),
                        candidate.available.raw(),
                        &outcome,
                        receipt.clone(),
                    );
                    // After every package, not once at the end: a run that is
                    // interrupted half-way must still leave a record of the
                    // half that happened.
                    if let Err(e) = history.save() {
                        tracing::warn!(error = %e, "failed to save update history");
                    }
                }
            }

            report.push_with(candidate.id.clone(), candidate.name.clone(), outcome, why);
            if let Some(entry) = report.entries.last_mut().filter(|_| record) {
                entry.receipt = receipt;
            }
            if planned.is_actionable() {
                // Finished ones only, so that the last one does not show 100%
                // while it is still installing.
                bar.finished += 1;
                bar.steps_done += 1;
                if record {
                    bar.emit(&candidate.name, "installing", None);
                }
            }
        }

        // Ask the OS whether it now wants a restart, rather than trusting a
        // backend to say so. `reboot_required` had three display sites and no
        // assignment anywhere, so the banners could never appear; asking here
        // covers every backend at once, including an installer that quietly
        // queued a pending file rename. A dry run changed nothing, so it
        // cannot have created a new reason to restart — but the machine may
        // already have been waiting on one before we started, and hiding that
        // would be the same omission in a smaller form.
        if !self.dry_run && has_actionable {
            report.reboot_required = crate::platform::reboot_pending();
        }

        // A terminal event so the UI can settle on "done" rather than being
        // left at whatever the last per-item update happened to be.
        bar.emit("", "done", None);

        report.finish();
    }

    fn prepares(&self, planned: &PlannedUpdate) -> bool {
        !self.dry_run
            && self
                .backends
                .get(&planned.candidate.id.backend)
                .is_some_and(|b| b.prepares())
    }

    /// Settle what will not be installed, and download the rest if its source
    /// can do that separately.
    async fn first_pass(&self, planned: &PlannedUpdate, bar: &mut Bar<'_>) -> Step {
        let candidate = &planned.candidate;
        if let Some(reason) = &planned.blocked_by {
            return Step::skipped(reason.clone());
        }
        let Some(backend) = self.backends.get(&candidate.id.backend) else {
            let detail = format!("no backend registered for {}", candidate.id.backend);
            let why = Said::new("apply.noBackend", &detail);
            return Step::failed(why.with("source", candidate.id.backend.id()));
        };
        if self.dry_run {
            if self.cancelled() {
                return Step::skipped(SkipReason::Cancelled);
            }
            return Step::Settled {
                outcome: ApplyOutcome::Updated {
                    from: candidate.installed.raw().to_string(),
                    to: candidate.available.raw().to_string(),
                },
                why: None,
                record: false,
            };
        }
        if !backend.prepares() {
            return Step::Apply;
        }
        let step = if self.cancelled() {
            Step::skipped(SkipReason::Cancelled)
        } else if let Some(why) = no_space(candidate.size_bytes) {
            Step::failed(why)
        } else {
            self.download(*backend, planned, bar).await
        };
        bar.steps_done += 1;
        step
    }

    async fn download(
        &self,
        backend: &dyn Backend,
        planned: &PlannedUpdate,
        bar: &Bar<'_>,
    ) -> Step {
        let candidate = &planned.candidate;
        tracing::info!(package = %candidate.id, to = %candidate.available, "downloading update");
        bar.emit(&candidate.name, "downloading", None);

        // Woken by the download itself, so nobody has to look at the flag at
        // intervals.
        let stop = tokio::sync::Notify::new();
        let last = std::sync::Mutex::new(None::<Instant>);
        let on_bytes = |now: u64, all: Option<u64>| {
            if self.flagged() {
                stop.notify_one();
                return;
            }
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_none_or(|t| t.elapsed() >= BYTES_EVERY) || Some(now) == all {
                *last = Some(Instant::now());
                bar.emit(&candidate.name, "downloading", Some((now, all)));
            }
        };

        let mut attempt = 0;
        loop {
            let result = tokio::select! {
                biased;
                () = stop.notified() => return Step::skipped(SkipReason::Cancelled),
                result = backend.prepare(candidate, &on_bytes) => result,
            };
            match result {
                Ok(prepared) => return Step::Install(prepared),
                // The next attempt would only be broken off again.
                Err(_) if self.flagged() => return Step::skipped(SkipReason::Cancelled),
                Err(e) => match self.retry_after(&e, attempt, planned) {
                    Some(delay) => tokio::time::sleep(delay).await,
                    None => {
                        return Step::Settled {
                            outcome: ApplyOutcome::Failed {
                                detail: e.sanitize(),
                            },
                            why: Some(e.said()),
                            record: true,
                        };
                    }
                },
            }
            attempt += 1;
        }
    }

    /// Install what is left. The flag says whether it was tried at all.
    async fn second_pass(
        &self,
        planned: &PlannedUpdate,
        step: Step,
        bar: &Bar<'_>,
    ) -> (ApplyOutcome, Option<Said>, bool) {
        let candidate = &planned.candidate;
        let (prepared, size) = match step {
            Step::Settled {
                outcome,
                why,
                record,
            } => return (outcome, why, record),
            Step::Apply => (None, candidate.size_bytes),
            // One of the three parts it needs is the file, and that is there.
            Step::Install(p) => (Some(p), candidate.size_bytes.map(|s| s - s / 3)),
        };
        if self.cancelled() {
            let reason = SkipReason::Cancelled;
            return (ApplyOutcome::Skipped { reason }, None, false);
        }
        // Checked before each one: the previous update may have used it up.
        if let Some(why) = no_space(size) {
            let detail = why.en.clone();
            return (ApplyOutcome::Failed { detail }, Some(why), false);
        }
        // Always there: the first pass settles what has no source.
        let Some(backend) = self.backends.get(&candidate.id.backend) else {
            let reason = SkipReason::Cancelled;
            return (ApplyOutcome::Skipped { reason }, None, false);
        };

        tracing::info!(
            package = %candidate.id,
            from = %candidate.installed,
            to = %candidate.available,
            "applying update"
        );
        bar.emit(&candidate.name, "installing", None);
        let result = match prepared {
            // Not repeated: what can fail for a moment is the download.
            Some(prepared) => {
                if let Some(keeper) = self.keeper {
                    keeper.before(candidate).await;
                }
                prepared.install().await
            }
            None => self.apply_with_retry(*backend, planned).await,
        };
        let (outcome, why) = self.settle(*backend, planned, result).await;
        if let Some(keeper) = self.keeper {
            keeper.after(candidate, &outcome).await;
        }
        (outcome, why, true)
    }

    /// Apply an update, retrying what failed before anything was changed.
    async fn apply_with_retry(&self, backend: &dyn Backend, planned: &PlannedUpdate) -> Result<()> {
        let mut attempt = 0;
        loop {
            let error = match backend.apply(&planned.candidate).await {
                Ok(()) => return Ok(()),
                Err(e) => e,
            };
            match self.retry_after(&error, attempt, planned) {
                Some(delay) => tokio::time::sleep(delay).await,
                None => return Err(error),
            }
            attempt += 1;
        }
    }

    /// How long to wait before trying again, if at all.
    ///
    /// Up to `self.max_retries` times with exponential backoff (1s, 2s, 4s,
    /// ...) when [`Error::is_retryable`] says so.
    fn retry_after(&self, e: &Error, attempt: u32, planned: &PlannedUpdate) -> Option<Duration> {
        if !e.is_retryable() || attempt >= self.max_retries {
            return None;
        }
        // Cap the shift so a large configured retry count cannot overflow into
        // a multi-hour sleep.
        let delay = Duration::from_secs(1u64 << attempt.min(6));
        tracing::warn!(
            package = %planned.candidate.id,
            attempt = attempt + 1,
            max_retries = self.max_retries,
            delay_secs = delay.as_secs(),
            error = %e.sanitize(),
            "retrying transient error"
        );
        Some(delay)
    }

    /// What came of it.
    ///
    /// A program that ran into its time limit was ended in the middle of its
    /// work and is never started again. It has failed even if the new version
    /// is entered already: many installers do that before they are done.
    async fn settle(
        &self,
        backend: &dyn Backend,
        planned: &PlannedUpdate,
        result: Result<()>,
    ) -> (ApplyOutcome, Option<Said>) {
        match result {
            Ok(()) => (self.confirm(backend, planned).await, None),
            Err(e @ Error::CommandTimeout { .. }) => {
                tracing::warn!(
                    package = %planned.candidate.id,
                    error = %e,
                    "time limit reached"
                );
                let detail = format!("{}; it was stopped and not started again", e.sanitize());
                let why = Said {
                    id: "apply.timeLimit".into(),
                    en: detail.clone(),
                    ..e.said()
                };
                (ApplyOutcome::Failed { detail }, Some(why))
            }
            Err(e) => {
                let detail = e.sanitize();
                (ApplyOutcome::Failed { detail }, Some(e.said()))
            }
        }
    }

    /// Read the installed version back and check it matches what we asked for.
    async fn confirm(&self, backend: &dyn Backend, planned: &PlannedUpdate) -> ApplyOutcome {
        let candidate = &planned.candidate;
        let expected = &candidate.available;

        let actual_raw = match backend.installed_version(candidate).await {
            Ok(Some(v)) => v,
            Ok(None) => {
                return ApplyOutcome::DidNotConverge {
                    expected: expected.raw().to_string(),
                    actual: "unreadable".to_string(),
                };
            }
            Err(e) => {
                return ApplyOutcome::DidNotConverge {
                    expected: expected.raw().to_string(),
                    actual: format!("could not read back: {e}"),
                };
            }
        };

        let actual = expected.parse_like(&actual_raw);

        // Accept "at least what we asked for": some installers normalise the
        // version string, and a package that jumped further ahead is still not
        // the failure mode we are guarding against.
        let converged = match expected.compare(&actual) {
            Some(std::cmp::Ordering::Equal) | Some(std::cmp::Ordering::Less) => true,
            Some(std::cmp::Ordering::Greater) => false,
            // Unparseable readback: fall back to an exact string match so we
            // do not fail a package whose versioning we simply cannot model.
            None => actual_raw.trim() == expected.raw().trim(),
        };

        if converged {
            ApplyOutcome::Updated {
                from: candidate.installed.raw().to_string(),
                to: actual_raw,
            }
        } else {
            ApplyOutcome::DidNotConverge {
                expected: expected.raw().to_string(),
                actual: actual_raw,
            }
        }
    }
}

/// Why an update of this size is not started, if the drive is too full for it.
pub fn no_space(size: Option<u64>) -> Option<Said> {
    crate::health::not_enough_space(size).map(|short| Said {
        en: format!("not started: {short}"),
        ..short
    })
}

/// A progress event emitted during apply, suitable for serialization to the frontend.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProgressEvent {
    pub package: String,
    /// Updates that are finished, of `total`.
    pub current: usize,
    pub total: usize,
    /// "downloading", "installing", and "done" once at the end.
    pub phase: String,
    /// Of the whole run, downloads included.
    pub percent: Option<u8>,
    /// Of the download that is running.
    pub bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

/// Trait for emitting progress events to the frontend.
///
/// The Tauri layer implements this to forward events via `app.emit()`.
pub trait ProgressEmitter: Send + Sync {
    fn emit_progress(&self, event: ProgressEvent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PackageId, UpdateCandidate};
    use crate::version::Version;
    use std::sync::atomic::AtomicUsize;

    /// A backend whose `apply` fails the way a test asks for, and which counts
    /// how often it was started.
    struct Fake {
        error: fn() -> Option<Error>,
        installed: &'static str,
        applies: AtomicUsize,
        cancel: Option<Arc<AtomicBool>>,
    }

    impl Fake {
        fn new(error: fn() -> Option<Error>, installed: &'static str) -> Self {
            Self {
                error,
                installed,
                applies: AtomicUsize::new(0),
                cancel: None,
            }
        }

        fn applies(&self) -> usize {
            self.applies.load(Ordering::Relaxed)
        }
    }

    #[async_trait::async_trait]
    impl Backend for Fake {
        fn kind(&self) -> BackendKind {
            BackendKind::Direct
        }
        fn display_name(&self) -> &str {
            "fake"
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
            Ok(Vec::new())
        }
        async fn apply(&self, _: &UpdateCandidate) -> Result<()> {
            self.applies.fetch_add(1, Ordering::Relaxed);
            if let Some(flag) = &self.cancel {
                flag.store(true, Ordering::Relaxed);
            }
            match (self.error)() {
                Some(e) => Err(e),
                None => Ok(()),
            }
        }
        async fn installed_version(&self, _: &UpdateCandidate) -> Result<Option<String>> {
            Ok(Some(self.installed.to_string()))
        }
    }

    /// Downloads and installs separately, and writes down what happens when.
    #[derive(Default)]
    struct TwoSteps {
        log: Arc<std::sync::Mutex<Vec<String>>>,
        /// This download fails for good.
        broken: &'static str,
        /// This one fails once, then works.
        flaky: &'static str,
        /// Set in the middle of the first download.
        cancel: Option<Arc<AtomicBool>>,
    }

    struct Loaded(Arc<std::sync::Mutex<Vec<String>>>, String);

    #[async_trait::async_trait]
    impl Prepared for Loaded {
        async fn install(self: Box<Self>) -> Result<()> {
            self.0.lock().unwrap().push(format!("install {}", self.1));
            Ok(())
        }
        fn receipt(&self) -> Option<crate::Receipt> {
            Some(crate::Receipt {
                url: format!("https://example.org/{}", self.1),
                ..Default::default()
            })
        }
    }

    impl Drop for Loaded {
        fn drop(&mut self) {
            self.0.lock().unwrap().push(format!("remove {}", self.1));
        }
    }

    #[async_trait::async_trait]
    impl Backend for TwoSteps {
        fn kind(&self) -> BackendKind {
            BackendKind::Direct
        }
        fn display_name(&self) -> &str {
            "two steps"
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
            Ok(Vec::new())
        }
        fn prepares(&self) -> bool {
            true
        }
        async fn prepare(
            &self,
            c: &UpdateCandidate,
            on_bytes: crate::backend::OnBytes<'_>,
        ) -> Result<Box<dyn Prepared>> {
            let load = format!("load {}", c.name);
            let again = self.log.lock().unwrap().contains(&load);
            self.log.lock().unwrap().push(load);
            on_bytes(50, Some(100));
            if let Some(flag) = &self.cancel {
                flag.store(true, Ordering::Relaxed);
                on_bytes(60, Some(100));
                // A connection that hangs from here on.
                std::future::pending::<()>().await;
            }
            if c.name == self.broken {
                return Err(Error::Said(Said::new("signature.checksum", "Broken.")));
            }
            if c.name == self.flaky && !again {
                return Err(Error::Transient {
                    backend: "direct".into(),
                    detail: "reset".into(),
                    attempt: 0,
                });
            }
            on_bytes(100, Some(100));
            Ok(Box::new(Loaded(Arc::clone(&self.log), c.name.clone())))
        }
        async fn apply(&self, _: &UpdateCandidate) -> Result<()> {
            panic!("it is downloaded first")
        }
        async fn installed_version(&self, _: &UpdateCandidate) -> Result<Option<String>> {
            Ok(Some("1.1".into()))
        }
    }

    #[derive(Default)]
    struct Heard(std::sync::Mutex<Vec<ProgressEvent>>);

    impl ProgressEmitter for Heard {
        fn emit_progress(&self, event: ProgressEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    /// The point of it all.
    #[tokio::test]
    async fn no_installer_starts_before_the_last_download() {
        let source = TwoSteps {
            broken: "b",
            flaky: "c",
            ..Default::default()
        };
        let heard = Heard::default();
        let plan = ["a", "b", "c"].map(planned);
        let mut report = RunReport::new();
        Runner::new([&source as &dyn Backend], false)
            .run_with_progress(&plan, &mut report, false, Some(&heard))
            .await;

        assert_eq!(
            *source.log.lock().unwrap(),
            [
                "load a",
                "load b",
                "load c",
                "load c",
                "install a",
                "remove a",
                "install c",
                "remove c"
            ]
        );
        // One broken download costs one update, and the order stays.
        assert_eq!((report.updated(), report.failed()), (2, 1));
        assert_eq!(report.entries[1].name, "b");
        assert_eq!(report.entries[1].said().unwrap().id, "signature.checksum");

        let events = heard.0.lock().unwrap();
        let percents: Vec<_> = events.iter().filter_map(|e| e.percent).collect();
        assert!(percents.is_sorted_by(|a, b| a <= b), "{percents:?}");
        assert_eq!(percents.last(), Some(&100));
        let first = events.iter().find(|e| e.bytes.is_some()).unwrap();
        assert_eq!((first.bytes, first.total_bytes), (Some(50), Some(100)));
        assert_eq!(
            (first.phase.as_str(), first.percent),
            ("downloading", Some(8))
        );
        let install = events.iter().position(|e| e.phase == "installing").unwrap();
        assert!(events[install..].iter().all(|e| e.phase != "downloading"));
    }

    #[tokio::test]
    async fn a_download_is_broken_off_when_somebody_cancels() {
        let flag = Arc::new(AtomicBool::new(false));
        let source = TwoSteps {
            cancel: Some(Arc::clone(&flag)),
            ..Default::default()
        };
        let mut report = RunReport::new();
        let plan = ["a", "b"].map(planned);
        let mut runner = Runner::new([&source as &dyn Backend], false).with_cancel(flag);
        let run = runner.run(&plan, &mut report, false);
        tokio::time::timeout(Duration::from_secs(10), run)
            .await
            .expect("it does not wait for a connection that hangs");
        assert_eq!(*source.log.lock().unwrap(), ["load a"]);
        assert_eq!(report.entries.len(), 2);
        for entry in &report.entries {
            assert_eq!(entry.said().unwrap().id, "reason.cancelled");
        }
    }

    /// Somebody comes back after the downloads: they go, nothing is installed.
    #[tokio::test]
    async fn a_gate_that_closes_after_the_downloads_leaves_nothing_behind() {
        let source = TwoSteps::default();
        let go_on = || source.log.lock().unwrap().len() < 2;
        let mut report = RunReport::new();
        Runner::new([&source as &dyn Backend], false)
            .with_gate(&go_on)
            .run(&["a", "b"].map(planned), &mut report, false)
            .await;
        let log = source.log.lock().unwrap();
        assert_eq!(*log, ["load a", "load b", "remove a", "remove b"]);
        assert_eq!(report.updated(), 0);
    }

    fn planned(name: &str) -> PlannedUpdate {
        PlannedUpdate {
            candidate: UpdateCandidate {
                id: PackageId::new(BackendKind::Direct, format!("user:{name}")),
                name: name.into(),
                installed: Version::parse("1.0"),
                available: Version::parse("1.1"),
                size_bytes: None,
                expected_sha256: None,
            },
            blocked_by: None,
        }
    }

    fn timed_out() -> Option<Error> {
        Some(Error::CommandTimeout {
            command: "installer".into(),
            seconds: 1,
        })
    }

    async fn run(fake: &Fake, plan: &[PlannedUpdate]) -> RunReport {
        let mut report = RunReport::new();
        Runner::new([fake as &dyn Backend], false)
            .run(plan, &mut report, false)
            .await;
        report
    }

    #[tokio::test]
    async fn an_installer_that_timed_out_is_not_started_again() {
        let fake = Fake::new(timed_out, "1.0");
        let report = run(&fake, &[planned("a")]).await;
        assert_eq!(fake.applies(), 1);
        match &report.entries[0].outcome {
            ApplyOutcome::Failed { detail } => assert!(detail.contains("not started again")),
            other => panic!("{other:?}"),
        }
    }

    /// Firefox enters its new version first and does the rest afterwards.
    #[tokio::test]
    async fn an_installer_that_was_stopped_has_failed_whatever_is_entered() {
        let fake = Fake::new(timed_out, "1.1");
        let report = run(&fake, &[planned("a")]).await;
        assert_eq!(fake.applies(), 1);
        assert_eq!((report.updated(), report.failed()), (0, 1));
        assert_eq!(report.entries[0].said().unwrap().id, "apply.timeLimit");
    }

    #[tokio::test]
    async fn a_failed_installer_stays_failed() {
        let fake = Fake::new(
            || {
                Some(Error::CommandFailed {
                    command: "installer".into(),
                    code: 143,
                    stderr: String::new(),
                })
            },
            "1.0",
        );
        let report = run(&fake, &[planned("a")]).await;
        assert_eq!(fake.applies(), 1);
        assert_eq!(report.failed(), 1);
    }

    #[tokio::test]
    async fn exit_code_zero_without_a_new_version_is_not_success() {
        let fake = Fake::new(|| None, "1.0");
        let report = run(&fake, &[planned("a")]).await;
        assert!(matches!(
            report.entries[0].outcome,
            ApplyOutcome::DidNotConverge { .. }
        ));
    }

    #[tokio::test]
    async fn cancelling_finishes_the_current_package_and_skips_the_rest() {
        let flag = Arc::new(AtomicBool::new(false));
        let mut fake = Fake::new(|| None, "1.1");
        fake.cancel = Some(Arc::clone(&flag));
        let mut report = RunReport::new();
        Runner::new([&fake as &dyn Backend], false)
            .with_cancel(flag)
            .run(&[planned("a"), planned("b")], &mut report, false)
            .await;
        assert_eq!(fake.applies(), 1);
        assert_eq!(report.updated(), 1);
        assert_eq!(
            report.entries[1].outcome,
            ApplyOutcome::Skipped {
                reason: SkipReason::Cancelled
            }
        );
    }

    /// A run that dies half-way must leave a record of the half that happened.
    #[tokio::test]
    async fn history_is_on_disk_after_every_package() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        struct Watcher(std::path::PathBuf, AtomicUsize);
        impl ProgressEmitter for Watcher {
            fn emit_progress(&self, event: ProgressEvent) {
                if event.phase == "installing" {
                    let n = UpdateHistory::load_from(self.0.clone()).entries().len();
                    self.1.fetch_max(n, Ordering::Relaxed);
                }
            }
        }
        let watcher = Watcher(path.clone(), AtomicUsize::new(0));
        let fake = Fake::new(|| None, "1.1");
        let mut report = RunReport::new();
        Runner::new([&fake as &dyn Backend], false)
            .with_history(UpdateHistory::load_from(path))
            .run_with_progress(
                &[planned("a"), planned("b")],
                &mut report,
                false,
                Some(&watcher),
            )
            .await;
        assert_eq!(watcher.1.load(Ordering::Relaxed), 2);
    }

    struct Keeper(Arc<std::sync::Mutex<Vec<String>>>);

    #[async_trait::async_trait]
    impl KeepsVersions for Keeper {
        async fn before(&self, c: &UpdateCandidate) {
            self.0.lock().unwrap().push(format!("keep {}", c.name));
        }
        async fn after(&self, c: &UpdateCandidate, outcome: &ApplyOutcome) {
            let done = outcome.is_success();
            self.0.lock().unwrap().push(format!("{} {done}", c.name));
        }
    }

    /// Kept right before its installer, and only what is installed. Where it
    /// came from is in the report and in the history.
    #[tokio::test]
    async fn the_old_version_is_kept_and_the_receipt_as_well() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let source = TwoSteps {
            broken: "b",
            ..Default::default()
        };
        let keeper = Keeper(Arc::clone(&source.log));
        let mut report = RunReport::new();
        Runner::new([&source as &dyn Backend], false)
            .with_history(UpdateHistory::load_from(path.clone()))
            .with_keeper(Some(&keeper))
            .run(&["a", "b"].map(planned), &mut report, false)
            .await;
        assert_eq!(
            *source.log.lock().unwrap(),
            [
                "load a",
                "load b",
                "keep a",
                "install a",
                "remove a",
                "a true"
            ]
        );
        let history = UpdateHistory::load_from(path);
        let [a, b] = history.entries() else {
            panic!("{:?}", history.entries());
        };
        assert_eq!(a.receipt.as_ref().unwrap().url, "https://example.org/a");
        assert_eq!(a.confirmed_version.as_deref(), Some("1.1"));
        assert_eq!(b.receipt, None);
        assert_eq!(report.entries[0].receipt, a.receipt);
        assert_eq!(report.entries[1].receipt, None);
    }

    /// The gate is asked before each package, never in the middle of one.
    #[tokio::test]
    async fn a_gate_that_closes_lets_the_current_package_finish() {
        let fake = Fake::new(|| None, "1.1");
        let go_on = || fake.applies() < 1;
        let mut report = RunReport::new();
        Runner::new([&fake as &dyn Backend], false)
            .with_gate(&go_on)
            .run(&[planned("a"), planned("b")], &mut report, false)
            .await;
        assert_eq!((fake.applies(), report.updated()), (1, 1));
        assert_eq!(report.entries[0].said(), None);
        assert_eq!(report.entries[1].said().unwrap().id, "reason.cancelled");
    }

    #[tokio::test]
    async fn a_failure_keeps_the_id_of_its_reason() {
        let revoked = || Some(Error::Said(Said::new("signature.revoked", "Revoked.")));
        let report = run(&Fake::new(revoked, "1.0"), &[planned("a")]).await;
        assert_eq!(report.entries[0].said().unwrap().id, "signature.revoked");

        let report = run(&Fake::new(timed_out, "1.0"), &[planned("a")]).await;
        let said = report.entries[0].said().unwrap();
        assert_eq!(said.id, "apply.timeLimit");
        assert_eq!(said.args["n"], 1);

        let report = run(&Fake::new(|| None, "1.0"), &[planned("a")]).await;
        let said = report.entries[0].said().unwrap();
        assert_eq!(said.id, "apply.notConfirmed");
    }
}
