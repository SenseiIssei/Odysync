use std::time::Duration;

use super::*;

/// A multiple of every usual cluster, so that a file takes what it is long.
const UNIT: usize = 64 * 1024;

fn write(path: PathBuf, units: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Not zeros, which some file systems do not store.
    std::fs::write(path, vec![7u8; units * UNIT]).unwrap();
}

fn count(root: &Path) -> FolderReport {
    let stop = AtomicBool::new(false);
    sizes(root, Until::stopped(&stop), &|_, _| {})
}

fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    write(at("top.bin"), 1);
    write(at("games/big/a.bin"), 20);
    write(at("games/big/data/b.bin"), 30);
    write(at("games/small/c.bin"), 2);
    write(at("photos/d.bin"), 10);
    std::fs::create_dir(at("empty")).unwrap();
    dir
}

fn units(folder: &Folder) -> u64 {
    folder.bytes / UNIT as u64
}

#[test]
fn every_folder_has_what_is_in_it() {
    let dir = tree();
    let report = count(dir.path());
    let root = report.root.unwrap();
    assert_eq!((units(&root), root.files), (63, 5));
    assert_eq!(root.own_bytes, UNIT as u64);
    assert_eq!(root.path, dir.path());
    let names: Vec<_> = root.folders.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["games", "photos"],
        "largest first, none that is empty"
    );
    let games = &root.folders[0];
    assert_eq!((units(games), games.files, games.own_bytes), (52, 3, 0));
    let big = &games.folders[0];
    assert_eq!(big.path, dir.path().join("games").join("big"));
    assert_eq!((units(big), units(&big.folders[0])), (50, 30));
    assert!(!report.truncated);
    assert_eq!((report.unreadable, report.used_bytes), (0, None));
}

/// The same with one thread and with many, and the same as a plain count.
#[test]
fn many_threads_count_like_one() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..300usize {
        write(
            dir.path().join(format!("{}/{}/{i}.bin", i % 7, i % 31)),
            i % 3,
        );
    }
    let stop = AtomicBool::new(false);
    let with = |threads| sizes_with(threads, dir.path(), Until::stopped(&stop), &|_, _| {});
    let one = with(1).root.unwrap();
    assert_eq!(one.files, 300);
    assert_eq!(units(&one), (0..300).map(|i| i % 3).sum::<u64>());
    for _ in 0..20 {
        assert_eq!(with(8).root.as_ref(), Some(&one));
    }
}

#[test]
fn a_file_with_two_names_counts_once() {
    let dir = tree();
    std::fs::hard_link(
        dir.path().join("photos/d.bin"),
        dir.path().join("games/again.bin"),
    )
    .unwrap();
    let root = count(dir.path()).root.unwrap();
    assert_eq!((units(&root), root.files), (63, 5));
}

#[test]
fn a_link_to_a_folder_is_not_followed() {
    let dir = tree();
    let elsewhere = tree();
    let link = dir.path().join("link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(elsewhere.path(), &link).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // A junction, which needs no rights.
        let made = std::process::Command::new("cmd.exe")
            .raw_arg(format!(
                r#"/d /c mklink /J "{}" "{}""#,
                link.display(),
                elsewhere.path().display()
            ))
            .creation_flags(0x0800_0000)
            .output()
            .unwrap();
        assert!(made.status.success());
    }
    assert_eq!(units(&count(dir.path()).root.unwrap()), 63);
    // Nor when it is the root itself.
    assert!(count(&link).problem.is_some());
}

#[test]
fn small_folders_are_left_out_but_counted() {
    let mut folders = vec![
        Folder {
            bytes: 9,
            ..Default::default()
        },
        Folder {
            bytes: 100,
            folders: vec![Folder {
                bytes: 5,
                ..Default::default()
            }],
            ..Default::default()
        },
    ];
    tidy(&mut folders, 10);
    assert_eq!(folders.len(), 1);
    assert!(folders[0].folders.is_empty());
    assert_eq!(folders[0].bytes, 100);
}

#[test]
fn it_ends_when_it_is_told_to() {
    let dir = tree();
    let stop = AtomicBool::new(true);
    let report = sizes(dir.path(), Until::stopped(&stop), &|_, _| {});
    assert!(report.truncated);
    assert_eq!(report.root.unwrap().bytes, 0);
    let go = AtomicBool::new(false);
    let late = Until::stopped(&go).or_after(Duration::ZERO);
    assert!(sizes(dir.path(), late, &|_, _| {}).truncated);
}

#[test]
fn a_folder_that_is_not_there_is_a_problem() {
    let dir = tree();
    for path in ["missing", "top.bin", "games/../photos"] {
        let report = count(&dir.path().join(path));
        assert_eq!(report.problem.unwrap().id, "folders.notThere", "{path}");
        assert_eq!(report.root, None);
    }
}

/// The window reads these names.
#[test]
fn the_window_gets_the_fields_it_expects() {
    let folder = Folder {
        name: "a".into(),
        path: "/a".into(),
        ..Default::default()
    };
    let report = FolderReport {
        root: Some(folder),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        serde_json::json!({
            "root": {
                "name": "a", "path": "/a", "bytes": 0, "files": 0, "own_bytes": 0, "folders": [],
            },
            "used_bytes": null,
            "unreadable": 0,
            "truncated": false,
            "problem": null,
        })
    );
    let home = FolderPlace {
        path: "/home".into(),
        kind: PlaceKind::Home,
        total_bytes: None,
        free_bytes: None,
    };
    assert_eq!(
        serde_json::to_value(home).unwrap(),
        serde_json::json!({
            "path": "/home", "kind": "home", "total_bytes": null, "free_bytes": null,
        })
    );
    assert_eq!(serde_json::to_value(PlaceKind::Drive).unwrap(), "drive");
    assert!(places().iter().any(|p| p.kind == PlaceKind::Home));
}
