//! The helper as the program it is, over a real pipe.
//!
//! Without administrator rights it ends at once, and that is all these tests
//! can see then. With them, on the machines of the CI, they see the rest. Only
//! the last one installs anything, and it runs nowhere else.
#![cfg(windows)]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use odysync_auto::helper::call::{Cancel, install, update};
use odysync_auto::helper::windows::{Listener, NO_RIGHTS, Name};
use odysync_core::model::{BackendKind, PackageId, UpdateCandidate};
use odysync_core::{RunReport, Version};
use tokio::io::AsyncWriteExt;

const EXE: &str = env!("CARGO_BIN_EXE_odysync-background");

fn helper(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> Child {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// Whether the helper can do its work here. Without rights it has to end
/// before it says a word to anybody, and that is checked instead.
fn has_rights(name: &Name) -> bool {
    let elevated = odysync_core::platform::is_elevated();
    if !elevated {
        let code = ended(helper(EXE, &["helper", name.as_str()]));
        assert_eq!(code, Some(NO_RIGHTS.into()));
    }
    elevated
}

/// The exit code. A helper that stays would be the worst of all errors here.
fn ended(mut child: Child) -> Option<i32> {
    for _ in 0..300 {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.kill().unwrap();
    panic!("the helper did not end");
}

fn candidate(entry: &str, version: &str) -> UpdateCandidate {
    UpdateCandidate {
        id: PackageId::new(BackendKind::Direct, format!("machine:{entry}")),
        name: entry.into(),
        installed: Version::parse("0"),
        available: Version::parse(version),
        size_bytes: None,
        expected_sha256: None,
    }
}

#[test]
fn it_ends_at_once_when_it_is_not_called_properly() {
    let proper = Name::random().unwrap();
    let name = proper.as_str();
    for wrong in [
        &["helper"][..],
        &["helper", name, name],
        &["helper", &name[1..]],
        &["helper", name, "--config"],
        &[name, "helper"],
    ] {
        assert_eq!(ended(helper(EXE, wrong)), Some(2), "{wrong:?}");
    }
    if has_rights(&proper) {
        assert_eq!(ended(helper(EXE, &["helper", name])), Some(3), "no pipe");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_answers_its_app_and_never_installs_an_old_version() {
    let name = Name::random().unwrap();
    let listener = Listener::new(&name).unwrap();
    if !has_rights(&name) {
        return;
    }
    let child = helper(EXE, &["helper", name.as_str()]);
    let id = child.id();
    // Installed or not: a version this old is not
    // even looked for.
    let candidates = ["git", "notepad-plus-plus", "winmerge"].map(|e| candidate(e, "0.0.1"));
    let mut report = RunReport::new();
    let never = Cancel::default();
    let connect = || listener.accept(id);
    update(&candidates, false, &never, None, connect, &mut report, None).await;
    assert_eq!(ended(child), Some(0));
    assert_eq!(report.entries.len(), 3);
    assert_eq!(report.updated(), 0);
    for entry in &report.entries {
        let id = entry.said().unwrap().id;
        assert!(
            id == "apply.notInstalled" || id.starts_with("reason."),
            "{}: {id}",
            entry.name
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_ends_when_the_app_is_gone_or_talks_nonsense() {
    for said in [&b""[..], b"{\"v\":1,\"op\":\"run\",\"command\":\"cmd\"}\n"] {
        let name = Name::random().unwrap();
        let listener = Listener::new(&name).unwrap();
        if !has_rights(&name) {
            return;
        }
        let child = helper(EXE, &["helper", name.as_str()]);
        let mut pipe = listener.accept(child.id()).await.unwrap();
        pipe.write_all(said).await.unwrap();
        if said.is_empty() {
            drop(pipe);
        }
        assert_eq!(ended(child), Some(2));
    }
}

/// A program that does not lie where Odysync lies: here it is the helper that
/// lies somewhere else, which is the same thing.
#[tokio::test(flavor = "multi_thread")]
async fn it_does_not_talk_to_a_program_from_somewhere_else() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("odysync-background.exe");
    std::fs::copy(EXE, &copy).unwrap();
    let name = Name::random().unwrap();
    let listener = Listener::new(&name).unwrap();
    if !has_rights(&name) {
        return;
    }
    let child = helper(&copy, &["helper", name.as_str()]);
    let _ = listener.accept(child.id()).await;
    assert_eq!(ended(child), Some(4));
}

/// Real updates, with administrator rights, on a machine of the CI. The
/// script `helper-test.ps1` installs the versions before and names the new
/// ones: `ODYSYNC_HELPER_TEST=winmerge=2.16.50,keepassxc=2.7.10`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "installs programs; only for machines that are thrown away"]
async fn it_updates_several_programs_in_one_go() {
    let hosted = std::env::var("RUNNER_ENVIRONMENT").is_ok_and(|v| v == "github-hosted");
    assert!(hosted, "this installs programs");
    let wanted = std::env::var("ODYSYNC_HELPER_TEST").unwrap();
    let candidates: Vec<_> = wanted
        .split(',')
        .map(|pair| pair.split_once('=').unwrap())
        .map(|(entry, version)| candidate(entry, version))
        .collect();
    let name = Name::random().unwrap();
    let listener = Listener::new(&name).unwrap();
    let child = helper(EXE, &["helper", name.as_str()]);
    let id = child.id();
    let mut report = RunReport::new();
    let never = Cancel::default();
    let connect = || listener.accept(id);
    update(&candidates, false, &never, None, connect, &mut report, None).await;
    assert_eq!(report.updated(), candidates.len(), "{:?}", report.entries);
    // The connection is closed, so the helper has nothing left to do. Windows
    // needs a moment for the directories.
    let code = tokio::task::spawn_blocking(|| ended(child)).await.unwrap();
    assert_eq!(code, Some(0));
    let left = std::fs::read_dir(std::env::var_os("ProgramData").unwrap())
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("Odysync-download-")
        })
        .count();
    assert_eq!(left, 0, "downloads were left behind");
}

/// A first install, with administrator rights, on a machine of the CI. As an
/// update the helper refuses the same program.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "installs programs; only for machines that are thrown away"]
async fn it_installs_a_program_that_is_not_there() {
    let hosted = std::env::var("RUNNER_ENVIRONMENT").is_ok_and(|v| v == "github-hosted");
    assert!(hosted, "this installs programs");
    let plans = odysync_backends::direct::fresh::plan(&["putty".into()]).await;
    let plan = plans.unwrap().remove(0);
    let new = [plan.candidate.unwrap()];
    let never = Cancel::default();
    for fresh in [false, true] {
        let name = Name::random().unwrap();
        let listener = Listener::new(&name).unwrap();
        let child = helper(EXE, &["helper", name.as_str()]);
        let id = child.id();
        let connect = || listener.accept(id);
        let mut report = RunReport::new();
        if fresh {
            install(&new, false, &never, None, connect, &mut report, None).await;
        } else {
            update(&new, false, &never, None, connect, &mut report, None).await;
        }
        assert_eq!(report.updated(), usize::from(fresh), "{:?}", report.entries);
        let code = tokio::task::spawn_blocking(|| ended(child)).await.unwrap();
        assert_eq!(code, Some(0));
    }
    let done = format!("putty={}\n", new[0].available.raw());
    std::fs::write(std::env::var_os("ODYSYNC_HELPER_FRESH").unwrap(), done).unwrap();
}
