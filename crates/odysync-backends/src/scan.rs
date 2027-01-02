//! Asking every source at once, with a time limit each and a way to stop.
//!
//! The command line, the daemon and the app each had their own copy of this
//! loop, and all three shared its weaknesses: the slowest source decided how
//! long anyone waited, nothing was shown until all of them had answered, a
//! source that hung was waited for, and a scan could not be stopped.

use std::time::{Duration, Instant};

use odysync_core::backend::Backend;
use odysync_core::error::{Error, Result};
use odysync_core::model::{BackendKind, UpdateCandidate};
use tokio::sync::watch;

use crate::scan_cache::{self, ScanCache};

/// Windows Update may need minutes for its first search after a start. Cutting
/// it off at the general limit would hide security updates exactly on the
/// machines that were off for a while, so it has a floor of its own.
const WINDOWS_UPDATE_MIN: Duration = Duration::from_secs(5 * 60);

/// Managers that fetch a package index, or ask one for every package, before
/// they can answer. pip needs about 25 s for 60 packages on a fast line.
const INDEX_MIN: Duration = Duration::from_secs(3 * 60);

/// What one source answered.
pub struct SourceScan {
    pub kind: BackendKind,
    pub name: String,
    pub elapsed: Duration,
    /// When it was asked, in seconds since 1970; earlier than this scan for an
    /// answer that was [`reused`](Self::reused).
    pub checked_at: u64,
    /// What [`scan_cache::local_state`] said right before it was asked.
    pub(crate) state: Option<u64>,
    /// Taken from the last scan instead of asking again.
    pub reused: bool,
    pub result: Result<Vec<UpdateCandidate>>,
}

/// What a source knows without asking anybody else, before its real answer.
pub struct EarlyAnswer<'a> {
    pub kind: BackendKind,
    pub name: &'a str,
    pub candidates: Vec<UpdateCandidate>,
}

/// Which answers of an earlier scan may stand in for asking again.
#[derive(Default)]
pub struct Reuse {
    pub cache: ScanCache,
    /// When something was last installed, see [`scan_cache::last_install`].
    pub changed_at: Option<u64>,
}

/// Told about each source as soon as there is something to say.
pub trait ScanWatcher: Sync {
    fn progress(&self, _step: ScanProgress) {}
    /// Whether a preliminary answer from `kind` is worth asking for. Not where
    /// nobody looks before the scan has ended, or where one is shown already:
    /// the real question waits for it.
    fn wants_early(&self, _kind: BackendKind) -> bool {
        false
    }
    /// A preliminary answer; [`answered`](Self::answered) follows.
    fn early(&self, _answer: EarlyAnswer<'_>) {}
    fn answered(&self, _source: &SourceScan) {}
}

/// Passes on the progress and nothing else.
struct ProgressOnly<'a>(&'a (dyn Fn(ScanProgress) + Sync));

impl ScanWatcher for ProgressOnly<'_> {
    fn progress(&self, step: ScanProgress) {
        (self.0)(step);
    }
}

/// Where a source is right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceState {
    Started,
    Done,
    Failed,
}

/// One step of a scan, for a progress display.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScanProgress {
    pub backend: String,
    pub name: String,
    pub state: SourceState,
    /// Updates this source reported.
    pub found: usize,
    /// Sources finished so far, this one included once it is.
    pub done: usize,
    pub total: usize,
}

/// Stops a scan from outside it. Cheap to clone.
#[derive(Clone)]
pub struct ScanCancel(watch::Sender<bool>);

impl ScanCancel {
    pub fn new() -> Self {
        Self(watch::Sender::new(false))
    }

    pub fn cancel(&self) {
        self.0.send_replace(true);
    }

    /// Resolves once [`cancel`](Self::cancel) was called.
    async fn cancelled(&self) {
        let mut rx = self.0.subscribe();
        // Fails only when every sender is gone, and `self` is one.
        let _ = rx.wait_for(|c| *c).await;
    }
}

impl Default for ScanCancel {
    fn default() -> Self {
        Self::new()
    }
}

/// How long `kind` may take when the general limit is `general`.
pub fn time_limit(kind: BackendKind, general: Duration) -> Duration {
    match kind {
        BackendKind::WindowsUpdate
        | BackendKind::WindowsDefenderUpdate
        | BackendKind::WindowsFeatureUpdate
        | BackendKind::WindowsDrivers => general.max(WINDOWS_UPDATE_MIN),
        BackendKind::Pip
        | BackendKind::Homebrew
        | BackendKind::MacPorts
        | BackendKind::MacAppStore
        | BackendKind::Nix
        | BackendKind::Chocolatey
        | BackendKind::Apt
        | BackendKind::Dnf
        | BackendKind::Zypper
        | BackendKind::Pacman
        | BackendKind::MacSoftwareUpdate
        | BackendKind::MacFirmware => general.max(INDEX_MIN),
        _ => general,
    }
}

/// Ask every source, all at the same time, and wait for all of them.
pub async fn scan_sources(
    backends: &[&dyn Backend],
    limit: Duration,
    cancel: &ScanCancel,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> Vec<SourceScan> {
    scan_live(backends, limit, cancel, None, &ProgressOnly(progress)).await
}

/// Ask every source, all at the same time, and pass each answer on as it
/// arrives.
///
/// A source that fails, takes longer than its limit or is still busy when the
/// scan is cancelled contributes an error instead of holding up the others.
/// Dropping its future stops the program it was running.
///
/// With `reuse`, a source that was asked a moment ago or whose packages have
/// not changed since is not asked again.
pub async fn scan_live(
    backends: &[&dyn Backend],
    limit: Duration,
    cancel: &ScanCancel,
    reuse: Option<&Reuse>,
    watcher: &dyn ScanWatcher,
) -> Vec<SourceScan> {
    let total = backends.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let report = |b: &dyn Backend, state, found, done| {
        watcher.progress(ScanProgress {
            backend: b.kind().id().to_string(),
            name: b.display_name().to_string(),
            state,
            found,
            done,
            total,
        });
    };

    futures::future::join_all(backends.iter().map(|b| {
        let (done, report) = (&done, &report);
        async move {
            report(*b, SourceState::Started, 0, done.load(Relaxed));
            let started = Instant::now();
            let source = |checked_at, state, reused, result| SourceScan {
                kind: b.kind(),
                name: b.display_name().to_string(),
                elapsed: started.elapsed(),
                checked_at,
                state,
                reused,
                result,
            };

            let checked_at = scan_cache::now();
            let state = scan_cache::local_state(b.kind());
            let known = reuse.and_then(|r| {
                r.cache
                    .still_good(b.kind(), state, r.changed_at, checked_at)
            });
            let source = match known {
                Some(entry) => source(entry.checked_at, state, true, Ok(entry.candidates.clone())),
                None => {
                    let limit = time_limit(b.kind(), limit);
                    let ask = async {
                        if watcher.wants_early(b.kind())
                            && let Some(candidates) = b.scan_local().await
                        {
                            watcher.early(EarlyAnswer {
                                kind: b.kind(),
                                name: b.display_name(),
                                candidates,
                            });
                        }
                        b.scan().await
                    };
                    let result = tokio::select! {
                        result = tokio::time::timeout(limit, ask) => match result {
                            Ok(result) => result,
                            Err(_) => Err(Error::CommandTimeout {
                                command: b.display_name().to_string(),
                                seconds: limit.as_secs(),
                            }),
                        },
                        () = cancel.cancelled() => Err(Error::Cancelled),
                    };
                    source(checked_at, state, false, result)
                }
            };

            let finished = done.fetch_add(1, Relaxed) + 1;
            let ms = source.elapsed.as_millis() as u64;
            match &source.result {
                Ok(found) => {
                    tracing::info!(
                        backend = %b.kind(),
                        count = found.len(),
                        ms,
                        reused = source.reused,
                        "scan complete"
                    );
                    report(*b, SourceState::Done, found.len(), finished);
                }
                Err(e) => {
                    tracing::warn!(backend = %b.kind(), error = %e, ms, "scan failed");
                    report(*b, SourceState::Failed, 0, finished);
                }
            }
            watcher.answered(&source);
            source
        }
    }))
    .await
}

use std::sync::atomic::Ordering::Relaxed;

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::Mutex;

    struct Slow(BackendKind, Duration);

    #[async_trait]
    impl Backend for Slow {
        fn kind(&self) -> BackendKind {
            self.0
        }
        fn display_name(&self) -> &str {
            self.0.id()
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
            tokio::time::sleep(self.1).await;
            Ok(Vec::new())
        }
        async fn apply(&self, _: &UpdateCandidate) -> Result<()> {
            unreachable!("a scan never applies")
        }
        async fn installed_version(&self, _: &UpdateCandidate) -> Result<Option<String>> {
            Ok(None)
        }
    }

    fn refs(all: &[Slow]) -> Vec<&dyn Backend> {
        all.iter().map(|b| b as &dyn Backend).collect()
    }

    const MS: Duration = Duration::from_millis(1);

    #[tokio::test]
    async fn one_hanging_source_does_not_hold_up_the_rest() {
        let all = [
            Slow(BackendKind::Scoop, 10 * MS),
            Slow(BackendKind::Npm, 60_000 * MS),
        ];
        let started = Instant::now();
        let out = scan_sources(&refs(&all), 200 * MS, &ScanCancel::new(), &|_| {}).await;
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(out[0].result.is_ok());
        assert!(matches!(out[1].result, Err(Error::CommandTimeout { .. })));
    }

    #[tokio::test]
    async fn cancelling_keeps_what_was_already_answered() {
        let all = [
            Slow(BackendKind::Scoop, 10 * MS),
            Slow(BackendKind::Npm, 60_000 * MS),
        ];
        let cancel = ScanCancel::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(200 * MS).await;
            stop.cancel();
        });
        let started = Instant::now();
        let out = scan_sources(&refs(&all), Duration::from_secs(60), &cancel, &|_| {}).await;
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(out[0].result.is_ok());
        assert!(matches!(out[1].result, Err(Error::Cancelled)));
    }

    #[tokio::test]
    async fn cancelling_before_the_start_is_not_lost() {
        let cancel = ScanCancel::new();
        cancel.cancel();
        let all = [Slow(BackendKind::Npm, 60_000 * MS)];
        let out = scan_sources(&refs(&all), Duration::from_secs(60), &cancel, &|_| {}).await;
        assert!(out[0].result.is_err());
    }

    #[tokio::test]
    async fn progress_names_every_source_and_counts_up_to_the_total() {
        let all = [
            Slow(BackendKind::Scoop, 5 * MS),
            Slow(BackendKind::Npm, 30 * MS),
            Slow(BackendKind::Cargo, 60_000 * MS),
        ];
        let seen = Mutex::new(Vec::new());
        scan_sources(&refs(&all), 300 * MS, &ScanCancel::new(), &|p| {
            seen.lock().unwrap().push(p)
        })
        .await;
        let seen = seen.into_inner().unwrap();
        let count = |s| seen.iter().filter(|p| p.state == s).count();
        assert_eq!(count(SourceState::Started), 3);
        assert_eq!(count(SourceState::Done), 2);
        assert_eq!(count(SourceState::Failed), 1);
        assert_eq!(seen.last().unwrap().done, 3);
        assert!(seen.iter().all(|p| p.total == 3));
    }

    #[derive(Default)]
    struct Heard {
        early: Mutex<Vec<BackendKind>>,
        answers: Mutex<Vec<(BackendKind, bool, bool)>>,
    }

    impl ScanWatcher for Heard {
        fn wants_early(&self, _kind: BackendKind) -> bool {
            true
        }
        fn early(&self, answer: EarlyAnswer<'_>) {
            self.early.lock().unwrap().push(answer.kind);
        }
        fn answered(&self, s: &SourceScan) {
            let heard = (s.kind, s.result.is_ok(), s.reused);
            self.answers.lock().unwrap().push(heard);
        }
    }

    #[tokio::test]
    async fn each_answer_is_passed_on_before_the_slowest_source_is_done() {
        let all = [
            Slow(BackendKind::Npm, 60_000 * MS),
            Slow(BackendKind::Scoop, 5 * MS),
        ];
        let heard = Heard::default();
        let cancel = ScanCancel::new();
        let refs = refs(&all);
        let scan = scan_live(&refs, Duration::from_secs(60), &cancel, None, &heard);
        let still_running = tokio::time::timeout(2_000 * MS, scan).await.is_err();
        assert!(still_running);
        assert_eq!(
            *heard.answers.lock().unwrap(),
            [(BackendKind::Scoop, true, false)]
        );
    }

    #[tokio::test]
    async fn a_source_that_just_answered_is_not_asked_again() {
        let all = [Slow(BackendKind::Scoop, 5 * MS)];
        let first = scan_sources(&refs(&all), 200 * MS, &ScanCancel::new(), &|_| {}).await;
        let mut reuse = Reuse::default();
        reuse.cache.adopt(&first);

        // Asking again would run into the time limit.
        let all = [Slow(BackendKind::Scoop, 60_000 * MS)];
        let heard = Heard::default();
        let cancel = ScanCancel::new();
        let out = scan_live(&refs(&all), 200 * MS, &cancel, Some(&reuse), &heard).await;
        assert!(out[0].reused);
        assert_eq!(out[0].checked_at, first[0].checked_at);
        assert_eq!(
            *heard.answers.lock().unwrap(),
            [(BackendKind::Scoop, true, true)]
        );
    }

    /// Knows something at once, and then cannot reach its server.
    struct Offline;

    #[async_trait]
    impl Backend for Offline {
        fn kind(&self) -> BackendKind {
            BackendKind::WindowsUpdate
        }
        fn display_name(&self) -> &str {
            "offline"
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan_local(&self) -> Option<Vec<UpdateCandidate>> {
            Some(Vec::new())
        }
        async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
            Err(Error::unavailable("Windows Update", "no network"))
        }
        async fn apply(&self, _: &UpdateCandidate) -> Result<()> {
            unreachable!("a scan never applies")
        }
        async fn installed_version(&self, _: &UpdateCandidate) -> Result<Option<String>> {
            Ok(None)
        }
    }

    /// The early answer is shown, but "could not look" stays the result.
    #[tokio::test]
    async fn an_early_answer_does_not_hide_a_failure() {
        let heard = Heard::default();
        let cancel = ScanCancel::new();
        let out = scan_live(&[&Offline], Duration::from_secs(5), &cancel, None, &heard).await;
        assert_eq!(*heard.early.lock().unwrap(), [BackendKind::WindowsUpdate]);
        assert!(out[0].result.is_err());
    }

    #[test]
    fn windows_update_gets_the_time_it_needs() {
        let general = Duration::from_secs(120);
        assert_eq!(time_limit(BackendKind::Npm, general), general);
        assert_eq!(time_limit(BackendKind::Pip, general), INDEX_MIN);
        assert_eq!(
            time_limit(BackendKind::WindowsUpdate, general),
            WINDOWS_UPDATE_MIN
        );
        let long = Duration::from_secs(3600);
        assert_eq!(time_limit(BackendKind::WindowsUpdate, long), long);
    }
}
