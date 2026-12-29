//! Who uses a file: only in folders made for it, and only programs made for it
//! are asked to close.
#![cfg(windows)]

use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use odysync_auto::blocking::{Blocker, EXAMPLES, Kind, Limits, Search, find};
use odysync_auto::helper::call::Cancel;

/// Ended with the test, whatever comes of it.
struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Program {
    fn runs(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

fn test_window() -> PathBuf {
    let own = std::env::current_exe().unwrap();
    own.ancestors()
        .map(|dir| dir.join("examples").join("test_window.exe"))
        .find(|exe| exe.is_file())
        .unwrap_or_else(|| panic!("no test_window above {}; build it first", own.display()))
}

fn start(exe: &Path, mode: &str, again: &Path, used: &Path) -> Program {
    let mut child = Command::new(exe)
        .args([mode.as_ref(), again.as_os_str(), used.as_os_str()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let said = child.stdout.take().unwrap();
    let program = Program(child);
    BufReader::new(said).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "ready");
    program
}

fn search(path: &Path) -> Search {
    find(path, Limits::default(), &AtomicBool::new(false)).unwrap()
}

/// The one program of `exe`. Others may look at a new file as well, a virus
/// scanner for instance.
fn of<'a>(search: &'a Search, exe: &Path) -> Option<&'a Blocker> {
    let name = exe.file_name();
    let mut all = search.found.programs.iter();
    all.find(|p| p.exe.as_deref().and_then(Path::file_name) == name)
}

#[tokio::test]
async fn a_program_that_agrees_lets_go_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("used.txt");
    std::fs::write(&file, "x").unwrap();
    let exe = test_window();
    assert!(of(&search(&file), &exe).is_none());

    let again = dir.path().join("again");
    let mut program = start(&exe, "agree", &again, &file);
    let found = search(&file);
    assert!(!found.found.folder && found.found.complete);
    assert!(std::fs::remove_file(&file).is_err(), "it is locked");
    let blocker = of(&found, &exe).unwrap();
    assert_eq!((blocker.kind, blocker.processes), (Kind::Program, 1));
    assert_eq!(blocker.files, std::slice::from_ref(&file));
    assert!(blocker.can_close, "{:?}", blocker.why);

    let number = blocker.number;
    let done = found.close(&[number], &Cancel::default()).await;
    assert_eq!(done.len(), 1);
    assert!(done[0].closed, "{:?}", done[0].why);
    assert!(!program.runs());
    assert!(of(&search(&file), &exe).is_none());
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!again.exists(), "it must not come back");
    std::fs::remove_file(&file).unwrap();
}

#[tokio::test]
async fn a_program_that_refuses_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("used.txt");
    std::fs::write(&file, "x").unwrap();
    let exe = test_window();
    let mut program = start(&exe, "refuse", &dir.path().join("again"), &file);
    let found = search(dir.path());
    let number = of(&found, &exe).unwrap().number;
    let done = found.close(&[number], &Cancel::default()).await;
    assert!(!done[0].closed);
    assert_eq!(done[0].why.as_ref().unwrap().id, "blocked.staysOpen");
    assert!(program.runs());
    let still = search(&file);
    assert!(of(&still, &exe).is_some(), "and still has the file");
    assert!(std::fs::remove_file(&file).is_err());
}

/// The one that uses the file has no window, the one that started it does.
#[tokio::test]
async fn a_program_of_several_processes_closes_as_one() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("used.txt");
    std::fs::write(&file, "x").unwrap();
    let exe = test_window();
    let mut program = start(&exe, "family", &dir.path().join("again"), &file);
    let found = search(&file);
    let blocker = of(&found, &exe).unwrap();
    assert_eq!(blocker.processes, 1);
    assert!(blocker.can_close, "{:?}", blocker.why);
    let number = blocker.number;
    let done = found.close(&[number], &Cancel::default()).await;
    assert!(done[0].closed, "{:?}", done[0].why);
    assert!(!program.runs());
    assert!(of(&search(&file), &exe).is_none());
}

/// Nobody opened these: one is run, the other is where a program works.
#[test]
fn a_program_that_runs_from_a_folder_or_works_in_it_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("a").join("b");
    std::fs::create_dir_all(&inner).unwrap();
    let exe = inner.join("odysync_test_copy.exe");
    std::fs::copy(test_window(), &exe).unwrap();
    let other = tempfile::NamedTempFile::new().unwrap();
    let _runs = start(&exe, "refuse", &dir.path().join("again"), other.path());

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let works = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .current_dir(dir.path())
        .stdout(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    let _works = Program(works);
    std::thread::sleep(Duration::from_millis(500));

    let found = search(dir.path());
    let runs = of(&found, &exe).unwrap();
    assert_eq!(runs.files, std::slice::from_ref(&exe));
    let works = of(&found, Path::new("PING.EXE"))
        .or_else(|| of(&found, Path::new("ping.exe")))
        .unwrap();
    assert_eq!(works.files, [dir.path()]);
    assert!(!works.can_close && works.why.is_some(), "{works:?}");
}

#[test]
fn a_search_keeps_to_its_limits_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut open = Vec::new();
    for n in 0..30 {
        let file = dir.path().join(format!("{n}.txt"));
        std::fs::write(&file, "x").unwrap();
        open.push(file);
    }
    let stop = AtomicBool::new(false);
    let all = find(dir.path(), Limits::default(), &stop).unwrap().found;
    assert!(all.complete && all.folder);
    assert_eq!((all.checked, all.unchecked), (31, 0));

    let few = Limits {
        entries: 10,
        ..Limits::default()
    };
    let some = find(dir.path(), few, &stop).unwrap().found;
    assert!(!some.complete);
    assert_eq!(some.checked, 10);

    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let stopped = find(dir.path(), Limits::default(), &stop).unwrap().found;
    assert!(!stopped.complete);
    assert_eq!(stopped.checked, 1);
}

/// In a large folder not every file is asked about. Those that are in use are
/// found all the same, however they are, and nobody is kept from the others.
#[test]
fn in_a_large_folder_nothing_in_use_is_missed() {
    let dir = tempfile::tempdir().unwrap();
    let below = dir.path().join("Straße");
    std::fs::create_dir(&below).unwrap();
    for n in 0..600 {
        std::fs::write(below.join(format!("{n}.txt")), "x").unwrap();
    }
    let other = tempfile::tempdir().unwrap();
    let (opened, mapped) = (below.join("Z open.txt"), below.join("Z Mapped.data"));
    let program = below.join("Z runs.exe");
    std::fs::write(&opened, "x").unwrap();
    std::fs::write(&mapped, "x").unwrap();
    std::fs::copy(test_window(), &program).unwrap();
    // One program, so that each of them has a name of its own.
    let own = |name: &str| {
        let exe = other.path().join(name);
        std::fs::copy(test_window(), &exe).unwrap();
        exe
    };
    let (opens, maps) = (own("odysync_opens.exe"), own("odysync_maps.exe"));
    let again = other.path().join("again");
    let _opens = start(&opens, "refuse", &again, &opened);
    let _maps = start(&maps, "map", &again, &mapped);
    let _runs = start(
        &program,
        "refuse",
        &again,
        &other.path().join("odysync_maps.exe"),
    );

    // Somebody who opens, writes and deletes files all the while.
    let done = AtomicBool::new(false);
    let found = std::thread::scope(|scope| {
        let busy = scope.spawn(|| {
            let mut rounds = 0;
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                for n in 500..600 {
                    std::fs::write(below.join(format!("{n}.txt")), "y").unwrap();
                }
                rounds += 1;
            }
            rounds
        });
        let found = search(dir.path());
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(busy.join().unwrap() > 0);
        found
    });
    assert!(found.found.complete);
    assert_eq!((found.found.checked, found.found.unchecked), (605, 0));
    for (exe, file) in [(&opens, &opened), (&maps, &mapped), (&program, &program)] {
        let files = of(&found, exe).map(|p| p.files.as_slice());
        assert_eq!(files, Some(std::slice::from_ref(file)));
    }
}

/// What the test itself has open is not a program somebody could close, and a
/// link does not lead a search out of its folder.
#[test]
fn it_stays_in_its_folder_and_leaves_itself_out() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("other.txt"), "x").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let own = std::fs::File::create(dir.path().join("own.txt")).unwrap();
    let link = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/j"])
        .arg(dir.path().join("link"))
        .arg(outside.path())
        .creation_flags(0x0800_0000)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(link.success());
    let found = search(dir.path());
    assert_eq!(found.found.checked, 3, "the folder, its file and the link");
    let me = std::env::current_exe().unwrap();
    assert!(of(&found, &me).is_none());
    drop(own);
}

#[test]
fn what_cannot_be_asked_about_is_refused() {
    let id = |path: &str| {
        let stop = AtomicBool::new(false);
        find(Path::new(path), Limits::default(), &stop)
            .unwrap_err()
            .said()
            .id
    };
    assert_eq!(id(r"\\nowhere.invalid\share\file.txt"), "blocked.network");
    assert_eq!(id(r"C:\no such folder 4711\file.txt"), "blocked.notFound");
    assert_eq!(id("relative.txt"), "blocked.notFound");
}

/// Only looks, at whatever folder is named: how long it takes.
/// `ODYSYNC_BLOCKING_LOOK=<folder>`.
#[test]
#[ignore = "reads a real folder"]
fn a_real_folder_is_looked_at() {
    let folder = PathBuf::from(std::env::var_os("ODYSYNC_BLOCKING_LOOK").unwrap());
    let started = Instant::now();
    let found = search(&folder).found;
    println!(
        "{} checked, {} unchecked, complete: {}, {:?}",
        found.checked,
        found.unchecked,
        found.complete,
        started.elapsed()
    );
    for p in &found.programs {
        assert!(p.files.len() <= EXAMPLES);
        let why = p.why.as_ref().map(|w| &w.id);
        println!("{} {:?} {} {why:?}", p.name, p.kind, p.file_count);
    }
}
