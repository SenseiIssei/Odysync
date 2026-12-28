//! App and helper talking to each other, with a source that installs nothing.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncWriteExt, DuplexStream, duplex};
use tokio::sync::Notify;

use odysync_core::backend::{Backend, OnBytes, Prepared};
use odysync_core::model::{ApplyOutcome, BackendKind, PackageId, SkipReason, UpdateCandidate};
use odysync_core::{
    Error, ProgressEmitter, ProgressEvent, Result, RunReport, UpdateHistory, Version,
};

use super::call::{Cancel, NotStarted, Part, install, update};
use super::serve::{Served, Sources, serve};

type Log = Arc<Mutex<Vec<String>>>;

/// Writes down what it is asked to do.
#[derive(Default, Clone)]
struct Source {
    log: Log,
    /// The one for programs that are not there yet.
    fresh: bool,
    /// A download that never ends.
    stuck: bool,
    /// Waited for by every installation, after it was written down.
    go_on: Option<Arc<Notify>>,
    began: Arc<Notify>,
}

struct Ready(Source, String);

#[async_trait::async_trait]
impl Prepared for Ready {
    async fn install(self: Box<Self>) -> Result<()> {
        self.0.note("install", &self.1);
        if let Some(go_on) = &self.0.go_on {
            go_on.notified().await;
        }
        self.0.note("installed", &self.1);
        Ok(())
    }
}

impl Source {
    fn note(&self, what: &str, name: &str) {
        let new = if self.fresh { "new " } else { "" };
        self.log.lock().unwrap().push(format!("{what} {new}{name}"));
        self.began.notify_one();
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl Backend for Source {
    fn kind(&self) -> BackendKind {
        BackendKind::Direct
    }
    fn display_name(&self) -> &str {
        "test"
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
        on_bytes: OnBytes<'_>,
    ) -> Result<Box<dyn Prepared>> {
        self.note("load", &c.name);
        on_bytes(1, Some(2));
        if self.stuck {
            std::future::pending::<()>().await;
        }
        tokio::task::yield_now().await;
        on_bytes(2, Some(2));
        Ok(Box::new(Ready(self.clone(), c.name.clone())))
    }
    async fn apply(&self, _: &UpdateCandidate) -> Result<()> {
        unreachable!("everything is prepared")
    }
    async fn installed_version(&self, c: &UpdateCandidate) -> Result<Option<String>> {
        Ok(Some(c.available.raw().into()))
    }
}

fn candidate(entry: &str, installed: &str, available: &str) -> UpdateCandidate {
    UpdateCandidate {
        id: PackageId::new(BackendKind::Direct, format!("machine:{entry}")),
        name: entry.into(),
        installed: Version::parse(installed),
        available: Version::parse(available),
        size_bytes: None,
        expected_sha256: None,
    }
}

fn three() -> Vec<UpdateCandidate> {
    ["a", "b", "c"].map(|e| candidate(e, "1.0", "1.1")).into()
}

/// The helper at the other end of `stream`. It finds version 1.0 of
/// everything but `gone`.
async fn helper(stream: DuplexStream, source: Source, elevated: bool) -> Served {
    let look_up = |fresh: bool, asked: Vec<(String, String)>| async move {
        asked
            .iter()
            .map(|(entry, version)| match entry.as_str() {
                "gone" => Err(Error::Config("not installed".into())),
                _ if fresh => Ok(candidate(entry, "", version)),
                _ => Ok(candidate(entry, "1.0", version)),
            })
            .collect()
    };
    let fresh = Source {
        fresh: true,
        ..source.clone()
    };
    let sources = Sources {
        update: &source,
        fresh: &fresh,
    };
    serve(stream, |_| true, look_up, sources, elevated).await
}

fn start(source: &Source, elevated: bool) -> (DuplexStream, tokio::task::JoinHandle<Served>) {
    let (app, theirs) = duplex(64 * 1024);
    (app, tokio::spawn(helper(theirs, source.clone(), elevated)))
}

fn request(entries: &[&str]) -> String {
    let items: Vec<_> = entries
        .iter()
        .map(|e| format!(r#"{{"entry":"{e}","scope":"machine","version":"1.1"}}"#))
        .collect();
    format!(r#"{{"v":1,"op":"update","items":[{}]}}"#, items.join(",")) + "\n"
}

fn outcomes(report: &RunReport) -> Vec<(&str, &ApplyOutcome)> {
    report
        .entries
        .iter()
        .map(|e| (e.name.as_str(), &e.outcome))
        .collect()
}

const CANCELLED: ApplyOutcome = ApplyOutcome::Skipped {
    reason: SkipReason::Cancelled,
};

async fn soon<T>(what: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), what)
        .await
        .expect("it hangs")
}

#[derive(Default)]
struct Seen(Mutex<Vec<ProgressEvent>>);

impl ProgressEmitter for Seen {
    fn emit_progress(&self, event: ProgressEvent) {
        self.0.lock().unwrap().push(event);
    }
}

#[tokio::test]
async fn three_programs_need_one_question_and_are_loaded_first() {
    let source = Source::default();
    let (stream, served) = start(&source, true);
    let dir = tempfile::tempdir().unwrap();
    let mut history = UpdateHistory::load_from(dir.path().join("history.json"));
    let mut report = RunReport::new();
    let asked = std::cell::Cell::new(0);
    let seen = Seen::default();
    let part = Part {
        to: &seen,
        before: 0,
        part: 3,
        all: 5,
    };
    soon(update(
        &three(),
        false,
        &Cancel::default(),
        Some(&part),
        || async {
            asked.set(asked.get() + 1);
            Ok(stream)
        },
        &mut report,
        Some(&mut history),
    ))
    .await;
    assert_eq!(asked.get(), 1);
    assert_eq!(soon(served).await.unwrap(), Served::Done);
    assert_eq!(
        source.log(),
        [
            "load a",
            "load b",
            "load c",
            "install a",
            "installed a",
            "install b",
            "installed b",
            "install c",
            "installed c"
        ]
    );
    assert_eq!(report.updated(), 3);
    assert_eq!(
        report.entries.iter().map(|e| &e.name).collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    assert_eq!(history.entries().len(), 3, "the app keeps the history");

    // Two more updates follow, so the bar stops at three fifths.
    let seen = seen.0.into_inner().unwrap();
    let percent: Vec<_> = seen.iter().filter_map(|e| e.percent).collect();
    assert!(percent.is_sorted(), "{percent:?}");
    assert_eq!(percent.last(), Some(&60));
    assert!(seen.iter().all(|e| e.total == 5 && e.phase != "done"));
}

#[tokio::test]
async fn one_that_cannot_be_updated_does_not_stop_the_others() {
    let source = Source::default();
    let (stream, _served) = start(&source, true);
    let mut report = RunReport::new();
    let candidates = [
        candidate("gone", "1.0", "1.1"),
        // What the app believed to be installed does not count.
        candidate("old", "0.1", "0.9"),
        candidate("a", "1.0", "1.1"),
        // Cannot be asked for, and so not even mentioned to the helper.
        candidate("odd", "1.0", "1.1 /D=x"),
    ];
    let never = Cancel::default();
    soon(update(
        &candidates,
        false,
        &never,
        None,
        || async { Ok(stream) },
        &mut report,
        None,
    ))
    .await;
    let outcomes = outcomes(&report);
    assert!(matches!(outcomes[0].1, ApplyOutcome::Failed { .. }));
    assert!(
        matches!(outcomes[1].1, ApplyOutcome::Skipped { .. }),
        "an older version is never installed: {outcomes:?}"
    );
    assert!(outcomes[2].1.is_success());
    assert!(matches!(outcomes[3].1, ApplyOutcome::Skipped { .. }));
    assert_eq!(source.log(), ["load a", "install a", "installed a"]);
}

/// A first install goes to the source for first installs, although the version
/// that is there is unknown. As an update the same thing is refused.
#[tokio::test]
async fn a_first_install_and_an_update_never_take_each_others_way() {
    let new = [candidate("a", "", "1.1"), candidate("b", "", "1.1")];
    let source = Source::default();
    let (app, served) = start(&source, true);
    let mut report = RunReport::new();
    let dir = tempfile::tempdir().unwrap();
    let mut history = UpdateHistory::load_from(dir.path().join("history.json"));
    let never = Cancel::default();
    let connect = || async { Ok(app) };
    let kept = Some(&mut history);
    soon(install(
        &new,
        false,
        &never,
        None,
        connect,
        &mut report,
        kept,
    ))
    .await;
    assert_eq!(soon(served).await.unwrap(), Served::Done);
    assert_eq!(report.updated(), 2);
    assert_eq!(
        source.log(),
        [
            "load new a",
            "load new b",
            "install new a",
            "installed new a",
            "install new b",
            "installed new b"
        ]
    );
    assert_eq!(history.entries().len(), 2);
    assert!(history.entries().iter().all(|e| e.from_version.is_empty()));

    let source = Source::default();
    let (app, _served) = start(&source, true);
    let mut report = RunReport::new();
    let connect = || async { Ok(app) };
    soon(update(
        &new[..1],
        false,
        &never,
        None,
        connect,
        &mut report,
        None,
    ))
    .await;
    assert!(source.log().iter().all(|l| !l.contains("new")));
}

#[tokio::test]
async fn without_administrator_rights_it_does_nothing() {
    let source = Source::default();
    let (stream, _served) = start(&source, false);
    let mut report = RunReport::new();
    let never = Cancel::default();
    soon(update(
        &three(),
        false,
        &never,
        None,
        || async { Ok(stream) },
        &mut report,
        None,
    ))
    .await;
    assert_eq!(report.skipped(), 3);
    assert!(source.log().is_empty());
}

#[tokio::test]
async fn a_no_to_windows_changes_nothing() {
    let mut report = RunReport::new();
    let never = Cancel::default();
    let no = || async { Err::<DuplexStream, _>(NotStarted::Declined) };
    update(&three(), false, &never, None, no, &mut report, None).await;
    assert_eq!(report.skipped(), 3);
    assert_eq!(report.entries[0].said().unwrap().id, "apply.declined");
}

#[tokio::test]
async fn nobody_is_asked_after_a_cancel() {
    let mut report = RunReport::new();
    let cancelled = Cancel::default();
    cancelled.press();
    let asked = || async { panic!("Windows was asked") };
    update::<DuplexStream, _>(&three(), false, &cancelled, None, asked, &mut report, None).await;
    assert!(report.entries.iter().all(|e| e.outcome == CANCELLED));
}

#[tokio::test]
async fn a_helper_that_dies_is_not_a_success() {
    let mut report = RunReport::new();
    let never = Cancel::default();
    let dies = || async { Ok(duplex(1024).0) };
    soon(update(
        &three(),
        false,
        &never,
        None,
        dies,
        &mut report,
        None,
    ))
    .await;
    assert_eq!(report.failed(), 3);
    assert_eq!(report.entries[0].said().unwrap().id, "apply.helperEnded");
}

/// Sets the flag at the first installation, like somebody pressing cancel.
struct Cancels<'a>(&'a Cancel);

impl ProgressEmitter for Cancels<'_> {
    fn emit_progress(&self, event: ProgressEvent) {
        if event.phase == "installing" {
            self.0.press();
        }
    }
}

#[tokio::test]
async fn a_cancel_lets_the_running_installer_finish() {
    let go_on = Arc::new(Notify::new());
    let source = Source {
        go_on: Some(Arc::clone(&go_on)),
        ..Source::default()
    };
    let (stream, served) = start(&source, true);
    let cancel = Cancel::default();
    let emitter = Cancels(&cancel);
    let mut report = RunReport::new();
    let candidates = three();
    let run = update(
        &candidates,
        false,
        &cancel,
        Some(&emitter),
        || async { Ok(stream) },
        &mut report,
        None,
    );
    // The installer ends some time after the cancel. No news comes from the
    // helper in between, and the second one must not be begun all the same.
    let finish = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        go_on.notify_one();
    };
    soon(async { tokio::join!(run, finish) }).await;
    assert_eq!(soon(served).await.unwrap(), Served::Done);
    assert!(report.entries[0].outcome.is_success());
    assert_eq!(report.entries[1].outcome, CANCELLED);
    assert_eq!(report.entries[2].outcome, CANCELLED);
}

#[tokio::test]
async fn when_the_app_goes_away_a_download_is_given_up_at_once() {
    let source = Source {
        stuck: true,
        ..Source::default()
    };
    let (mut app, served) = start(&source, true);
    app.write_all(request(&["a", "b"]).as_bytes())
        .await
        .unwrap();
    soon(source.began.notified()).await;
    drop(app);
    assert_eq!(soon(served).await.unwrap(), Served::Abandoned);
    assert_eq!(source.log(), ["load a"]);
}

#[tokio::test]
async fn when_the_app_goes_away_the_running_installer_is_finished_and_no_other_begun() {
    let go_on = Arc::new(Notify::new());
    let source = Source {
        go_on: Some(Arc::clone(&go_on)),
        ..Source::default()
    };
    let (mut app, served) = start(&source, true);
    app.write_all(request(&["a", "b"]).as_bytes())
        .await
        .unwrap();
    while !source.log().contains(&"install a".to_string()) {
        soon(source.began.notified()).await;
    }
    drop(app);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!served.is_finished(), "an installer is running");
    go_on.notify_one();
    assert_eq!(soon(served).await.unwrap(), Served::Abandoned);
    assert_eq!(
        source.log(),
        ["load a", "load b", "install a", "installed a"]
    );
}

#[tokio::test]
async fn a_request_that_is_not_right_ends_it_and_a_second_one_is_not_taken() {
    for wrong in [
        "{}\n".to_string(),
        "{\"v\":1,\"op\":\"cancel\"}\n".into(),
        request(&[]),
        request(&["a", "a"]),
        request(&["a"]).replace("machine", "user"),
        // Good, but the line does not end.
        request(&["a"]).trim_end().into(),
    ] {
        let source = Source::default();
        let (mut app, served) = start(&source, true);
        app.write_all(wrong.as_bytes()).await.unwrap();
        app.shutdown().await.unwrap();
        assert_eq!(soon(served).await.unwrap(), Served::Refused, "{wrong}");
        assert!(source.log().is_empty());
    }

    let source = Source {
        stuck: true,
        ..Source::default()
    };
    let (mut app, served) = start(&source, true);
    let twice = request(&["a"]) + &request(&["b"]);
    app.write_all(twice.as_bytes()).await.unwrap();
    assert_eq!(soon(served).await.unwrap(), Served::Abandoned);
    assert!(!source.log().iter().any(|l| l.ends_with('b')));
}
