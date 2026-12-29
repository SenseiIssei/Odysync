//! An update that is taken back, with a real program.
#![cfg(windows)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use odysync_auto::open_programs::processes;
use odysync_auto::undo::Undo;
use odysync_backends::direct::DirectBackend;
use odysync_backends::direct::catalog::{Catalog, InstalledApp, Scope};
use odysync_backends::direct::inventory;
use odysync_core::model::{ApplyOutcome, BackendKind, PackageId, SkipReason, UpdateCandidate};
use odysync_core::{Backend, Policy, RunReport, Runner, Version};
use sha2::{Digest, Sha256};

fn installed(entry: &str) -> InstalledApp {
    let entry = Catalog::embedded().find(entry).unwrap().clone();
    let mut found = inventory::installed_apps()
        .into_iter()
        .filter(|a| a.scope == Scope::User && entry.matches(a));
    let app = found.next().expect("installed for this user");
    assert!(found.next().is_none(), "installed once");
    app
}

/// Every file below `folder` with the checksum of what is in it.
fn contents(folder: &Path) -> BTreeMap<PathBuf, String> {
    let mut all = BTreeMap::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(next) = open.pop() {
        for found in std::fs::read_dir(next).unwrap() {
            let path = found.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                let sum = Sha256::digest(std::fs::read(&path).unwrap());
                let below = path.strip_prefix(folder).unwrap().to_path_buf();
                all.insert(below, format!("{sum:x?}"));
            }
        }
    }
    all
}

/// End what runs out of `folder`, as its user would: asked first, so that it
/// writes down what it has to.
fn close(folder: &Path) {
    let script = "$in = $env:ODYSYNC_CLOSE.TrimEnd('\\') + '\\'; \
                  function Own { Get-Process | Where-Object { \
                  $_.Path -and $_.Path.StartsWith($in, 'OrdinalIgnoreCase') } }; \
                  Own | Where-Object MainWindowTitle | ForEach-Object { \
                  Write-Host \"window: $($_.MainWindowTitle)\"; $null = $_.CloseMainWindow() }; \
                  Start-Sleep 10; Own | Stop-Process -Force; Start-Sleep 5";
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ODYSYNC_CLOSE", folder)
        .status()
        .unwrap();
}

fn is_below(path: &Path, folder: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(folder))
}

/// Start it, let it read and write its data, and close it. One that cannot read
/// them says so and ends, or shows a window whose title is in the log.
fn use_once(exe: &Path, folder: &Path) {
    let version = installed_version(exe);
    let mut started = std::process::Command::new(exe)
        .current_dir(folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(40));
    // Some hand over to another process, so the first one does not count.
    let running = processes(|p| is_below(p, folder)).unwrap();
    println!("{version}: {} processes after 40 seconds", running.len());
    assert!(!running.is_empty(), "{version} does not stay open");
    drop(running);
    close(folder);
    started.wait().unwrap();
}

fn installed_version(exe: &Path) -> String {
    let id = std::env::var("ODYSYNC_UNDO_TEST").unwrap();
    let (entry, _) = id.split_once('=').unwrap();
    let version = installed(entry).display_version.unwrap_or_default();
    format!("{} {version}", exe.display())
}

/// `ODYSYNC_UNDO_EXE` is the program to start, `ODYSYNC_UNDO_TEST` is
/// `<catalog id>=<newest version>`; the release before it is installed.
#[tokio::test]
#[ignore = "installs a program; only for the machines of the CI"]
async fn a_real_update_is_taken_back() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    let what = std::env::var("ODYSYNC_UNDO_TEST").unwrap();
    let (entry, newest) = what.split_once('=').unwrap();
    let before = installed(entry);
    let folder = before.install_dir.clone().unwrap();
    let exe = PathBuf::from(std::env::var_os("ODYSYNC_UNDO_EXE").unwrap());
    assert!(
        is_below(&exe, &folder) && exe.is_file(),
        "{}",
        exe.display()
    );
    if entry == "vscode" {
        // Otherwise it updates itself while this is going on.
        let settings = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(r"Code\User");
        std::fs::create_dir_all(&settings).unwrap();
        std::fs::write(settings.join("settings.json"), r#"{"update.mode": "none"}"#).unwrap();
    }
    // There have to be data that the newer version can change.
    use_once(&exe, &folder);
    let files = contents(&folder);
    let old = before.display_version.clone().unwrap();
    println!(
        "{entry} {old} in {}: {} files",
        folder.display(),
        files.len()
    );

    let candidate = UpdateCandidate {
        id: PackageId::new(BackendKind::Direct, format!("user:{entry}")),
        name: entry.into(),
        installed: Version::parse(&old),
        available: Version::parse(newest),
        size_bytes: None,
        expected_sha256: None,
    };
    let undo = Undo::here().unwrap().with_candidates();
    let outlook = undo.outlook(vec![candidate.clone()]).await;
    assert_eq!(outlook, [(candidate.id.clone(), None)], "said before");

    let backend = DirectBackend::new();
    let mut policy = Policy {
        elevated: odysync_core::platform::is_elevated(),
        ..Policy::default()
    };
    let mut report = RunReport::new();
    Runner::new([&backend as &dyn Backend], false)
        .with_keeper(Some(&undo))
        .run_with_progress(
            &policy.plan(vec![candidate.clone()]),
            &mut report,
            false,
            None,
        )
        .await;
    let done = &report.entries[0];
    assert!(
        matches!(done.outcome, ApplyOutcome::Updated { .. }),
        "{:?}",
        done.outcome
    );
    let receipt = done.receipt.as_ref().expect("a receipt");
    println!("{receipt:?}");
    assert!(receipt.url.starts_with("https://") && receipt.sha256.len() == 64);
    assert_ne!(contents(&folder), files, "the update changed something");
    use_once(&exe, &folder);

    let id = candidate.id.to_string();
    let [(kept, why)] = &undo.list()[..] else {
        panic!("one version is kept");
    };
    assert_eq!(why, &None);
    println!("kept: {} bytes", kept.bytes);
    policy.take_back(&id, &kept.to);
    // Some start themselves after an update. It is refused then, and works
    // once the program is closed.
    let mut done = undo.take_back(&id);
    for _ in 0..6 {
        let Err(why) = &done else { break };
        assert_eq!(why.said().id, "undo.inUse", "{why}");
        println!("{why}");
        close(&folder);
        done = undo.take_back(&id);
    }
    done.unwrap();

    let after = installed(entry);
    assert_eq!(after.display_version.as_deref(), Some(old.as_str()));
    assert_eq!(after.uninstall, before.uninstall);
    let now = contents(&folder);
    let other: Vec<_> = files
        .keys()
        .chain(now.keys())
        .filter(|path| files.get(*path) != now.get(*path))
        .collect();
    assert!(other.is_empty(), "not as they were: {other:?}");
    assert!(undo.list().is_empty());
    // With the data the newer version has left behind.
    use_once(&exe, &folder);
    assert!(matches!(
        policy.evaluate(&candidate),
        Some(SkipReason::TakenBack { .. })
    ));
}
