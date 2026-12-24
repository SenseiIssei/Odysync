//! Closing real programs: ones made for it, with a window that is never shown.
//! Nothing else on the machine is asked anything.
#![cfg(windows)]

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use odysync_auto::helper::call::Cancel;
use odysync_auto::open_programs::{Process, Program as Installed, close, processes, wait};
use odysync_backends::direct::DirectBackend;
use odysync_core::model::{BackendKind, PackageId, UpdateCandidate};
use odysync_core::{Policy, RunReport, Runner, Version};

/// Ended with the test, whatever comes of it.
struct Program {
    child: Child,
    again: PathBuf,
    _dir: tempfile::TempDir,
}

impl Program {
    fn start(mode: &str) -> Self {
        // In `target/debug/examples`. How deep below `target/debug` this test
        // itself lies depends on the version of cargo.
        let own = std::env::current_exe().unwrap();
        let exe = own
            .ancestors()
            .map(|dir| dir.join("examples").join("test_window.exe"))
            .find(|exe| exe.is_file())
            .unwrap_or_else(|| panic!("no test_window above {}; build it first", own.display()));
        let dir = tempfile::tempdir().unwrap();
        let again = dir.path().join("again");
        let mut child = Command::new(&exe)
            .args([mode.as_ref(), again.as_os_str()])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line.trim(), "ready");
        Self {
            child,
            again,
            _dir: dir,
        }
    }

    /// This one process, and no other of the same name.
    fn processes(&self) -> Vec<Process> {
        let mut all = processes(|exe| exe.ends_with("test_window.exe")).unwrap();
        all.retain(|p| p.id() == self.child.id());
        assert_eq!(all.len(), 1);
        all
    }

    fn runs(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[tokio::test]
async fn one_that_agrees_is_closed_and_started_again() {
    let mut program = Program::start("agree");
    let closed = close("Test", program.processes(), &Cancel::default())
        .await
        .unwrap();
    assert!(!program.runs());
    assert!(!program.again.exists(), "not before the update");
    if odysync_core::platform::has_rights_the_user_lacks() {
        assert!(!closed.restart().await);
        return;
    }
    assert!(closed.restart().await);
    let started = Instant::now();
    while !program.again.exists() && started.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(program.again.exists(), "it was not started again");
}

#[tokio::test]
async fn one_that_refuses_stays_open() {
    let mut program = Program::start("refuse");
    let e = close("Test", program.processes(), &Cancel::default())
        .await
        .unwrap_err();
    assert_eq!(e.said().id, "openProgram.staysOpen", "{e}");
    assert!(program.runs());
}

#[tokio::test]
async fn one_that_asks_something_stays_open_when_somebody_cancels() {
    let mut program = Program::start("question");
    let cancel = Cancel::default();
    let running = program.processes();
    let started = Instant::now();
    let (closed, ()) = tokio::join!(close("Test", running, &cancel), async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        cancel.press();
    });
    assert!(started.elapsed() < Duration::from_secs(5), "at once");
    let e = closed.unwrap_err();
    assert_eq!(e.said().id, "openProgram.staysOpen", "{e}");
    assert!(program.runs());
}

/// Takes as long as Windows gives a program to answer.
#[tokio::test]
#[ignore = "takes half a minute"]
async fn one_that_asks_something_stays_open() {
    let mut program = Program::start("question");
    let e = close("Test", program.processes(), &Cancel::default())
        .await
        .unwrap_err();
    assert_eq!(e.said().id, "openProgram.staysOpen", "{e}");
    assert!(program.runs());
}

#[tokio::test]
async fn the_end_of_a_program_is_heard_of() {
    let mut program = Program::start("refuse");
    let running = program.processes();
    let soon = tokio::time::timeout(Duration::from_millis(300), wait(&running[0]));
    assert!(soon.await.is_err(), "it still runs");
    program.child.kill().unwrap();
    tokio::time::timeout(Duration::from_secs(5), wait(&running[0]))
        .await
        .expect("heard of")
        .unwrap();
}

/// The whole way, with a real program: closed, updated, and once more closed
/// by somebody else while its update waits for that.
///
/// `ODYSYNC_OPEN_TEST` is `<file to start>=<catalog id>=<newest version>`.
#[tokio::test]
#[ignore = "installs a program; only for the machines of the CI"]
async fn a_real_program_is_closed_and_updated() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    let what = std::env::var("ODYSYNC_OPEN_TEST").unwrap();
    let [exe, entry, version] = what.split('=').collect::<Vec<_>>()[..] else {
        panic!("{what}");
    };
    let candidate = UpdateCandidate {
        id: PackageId::new(BackendKind::Direct, format!("machine:{entry}")),
        name: entry.into(),
        installed: Version::parse("0"),
        available: Version::parse(version),
        size_bytes: None,
        expected_sha256: None,
    };
    let program = Installed::of(&candidate).await.expect("installed");
    let start = || Command::new(exe).spawn().unwrap();
    let open = async |child: &mut Child| {
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert!(child.try_wait().unwrap().is_none(), "it did not stay open");
    };

    // Waiting hears of the end, and not before.
    let mut child = start();
    open(&mut child).await;
    let waiting = tokio::time::timeout(Duration::from_secs(1), program.closed_by_user());
    assert!(waiting.await.is_err());
    child.kill().unwrap();
    tokio::time::timeout(Duration::from_secs(30), program.closed_by_user())
        .await
        .expect("heard of")
        .unwrap();

    let mut child = start();
    open(&mut child).await;
    let options = program.options().unwrap();
    println!("{options:?}");
    assert!(options.running && options.can_close && options.can_wait);
    let closed = program
        .close(&Cancel::default())
        .await
        .unwrap()
        .expect("was open");
    assert!(child.try_wait().unwrap().is_some());

    let backend = DirectBackend::new();
    let policy = Policy {
        elevated: odysync_core::platform::is_elevated(),
        ..Policy::default()
    };
    let mut report = RunReport::new();
    Runner::new([&backend as &dyn odysync_core::backend::Backend], false)
        .run_with_progress(&policy.plan(vec![candidate]), &mut report, false, None)
        .await;
    let entry = &report.entries[0];
    assert!(entry.said().is_none(), "{:?}", entry.outcome);
    println!("started again: {}", closed.restart().await);
}
