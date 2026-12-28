//! An update that is taken back, with a real program.
#![cfg(windows)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

/// `ODYSYNC_UNDO_TEST` is `<catalog id>=<newest version>`; the release before
/// it is installed.
#[tokio::test]
#[ignore = "installs a program; only for the machines of the CI"]
async fn a_real_update_is_taken_back() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    let what = std::env::var("ODYSYNC_UNDO_TEST").unwrap();
    let (entry, newest) = what.split_once('=').unwrap();
    let before = installed(entry);
    let folder = before.install_dir.clone().unwrap();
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
    let undo = Undo::here().unwrap();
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

    let id = candidate.id.to_string();
    let [(kept, why)] = &undo.list()[..] else {
        panic!("one version is kept");
    };
    assert_eq!(why, &None);
    println!("kept: {} bytes", kept.bytes);
    policy.take_back(&id, &kept.to);
    undo.take_back(&id).unwrap();

    let after = installed(entry);
    assert_eq!(after.display_version.as_deref(), Some(old.as_str()));
    assert_eq!(after.uninstall, before.uninstall);
    assert!(contents(&folder) == files, "every file is as it was");
    assert!(undo.list().is_empty());
    assert!(matches!(
        policy.evaluate(&candidate),
        Some(SkipReason::TakenBack { .. })
    ));
}
