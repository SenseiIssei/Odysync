use std::os::windows::process::CommandExt;
use std::process::Command;

use super::*;

fn there(files: &'static [&'static str]) -> impl Fn(&Path) -> bool {
    move |path| files.iter().any(|f| Path::new(f) == path)
}

fn program(exe: &str, args: &str) -> Option<Call> {
    Some(Call::Program {
        exe: exe.into(),
        args: args.into(),
    })
}

#[test]
fn a_command_means_one_program_or_none() {
    let is_file = there(&[
        r"C:\Program Files\My App\unins000.exe",
        r"C:\PROGRA~1\DIFX\dpinst.exe",
        r"C:\Tools\a.exe",
        r"C:\Tools\a.exe b.exe",
        r"C:\Tools\remove.cmd",
    ]);
    let call = |command: &str| call(command, &is_file);
    let app = r"C:\Program Files\My App\unins000.exe";
    assert_eq!(
        call(&format!(r#""{app}" /x "a b""#)),
        program(app, r#"/x "a b""#)
    );
    assert_eq!(call(app), program(app, ""));
    assert_eq!(
        call(&format!("  {app} --remove  ")),
        program(app, "--remove")
    );
    assert_eq!(
        call(r"C:\PROGRA~1\DIFX\dpinst.exe /u C:\x\a.inf"),
        program(r"C:\PROGRA~1\DIFX\dpinst.exe", r"/u C:\x\a.inf")
    );
    for unclear in [
        // Both exist.
        r"C:\Tools\a.exe b.exe",
        r"C:\Tools\remove.cmd",
        r#""C:\Tools\remove.cmd""#,
        r"C:\Tools\missing.exe",
        r"C:\Tools\..\Tools\a.exe",
        r"\\server\share\a.exe",
        "a.exe",
        "rundll32.exe x.dll,Remove",
        r#""C:\Tools\a.exe"#,
        r"C:\Tools\a.exec",
        r"%NOT_SET%\a.exe",
        "",
    ] {
        assert_eq!(call(unclear), None, "{unclear}");
    }
}

/// `C:\Program.exe` must not be started in the place of what is in
/// `C:\Program Files`.
#[test]
fn a_program_planted_on_the_way_is_not_started() {
    let planted = there(&[r"C:\Program.exe", r"C:\Program Files\App\u.exe"]);
    assert_eq!(
        call(r"C:\Program Files\App\u.exe", &planted),
        program(r"C:\Program Files\App\u.exe", "")
    );
    let both = there(&[r"C:\My.exe", r"C:\My.exe App\u.exe"]);
    assert_eq!(call(r"C:\My.exe App\u.exe", &both), None);
}

#[test]
fn the_windows_installer_always_removes() {
    let none = |_: &Path| false;
    let code = "{B268D2DF-B30F-4883-8866-22B3CFCC2387}";
    for command in [
        format!("MsiExec.exe /I{code}"),
        format!("MsiExec.exe /X{code}"),
        format!(r#""C:\Windows\System32\msiexec.exe" /x {code} /qn"#),
        format!("msiexec /x{code}"),
    ] {
        assert_eq!(
            call(&command, &none),
            Some(Call::Msi(code.into())),
            "{command}"
        );
    }
    for unclear in [
        "MsiExec.exe /X{1234}",
        r"MsiExec.exe /i C:\evil.msi",
        &format!("MsiExec.exe /X{code} /X{code}"),
        &format!(r"C:\Tools\setup.exe msiexec {code}"),
    ] {
        assert_eq!(call(unclear, &none), None, "{unclear}");
    }
}

#[test]
fn dates_that_are_none_are_left_out() {
    assert_eq!(date("20261224").as_deref(), Some("2026-12-24"));
    assert_eq!(date("2026-12-24").as_deref(), Some("2026-12-24"));
    assert_eq!(date("2026-12-24 10:11:12").as_deref(), Some("2026-12-24"));
    for none in [
        "",
        "20261340",
        "1766571234",
        "Sun Aug 24 10:11:12 2025",
        "00000000",
        "äääö",
    ] {
        assert_eq!(date(none), None, "{none}");
    }
}

#[test]
fn a_key_names_one_entry_and_nothing_else() {
    assert_eq!(parse_key(r"user\App"), Some((UninstallList::User, "App")));
    assert_eq!(
        parse_key(r"machine32\{1}_is1"),
        Some((UninstallList::Machine32, "{1}_is1"))
    );
    for none in [
        "",
        "App",
        r"user\",
        r"user\a\b",
        r"other\App",
        r"USER\App",
        r"C:\x.exe",
    ] {
        assert_eq!(parse_key(none), None, "{none}");
        assert_eq!(here().uninstall(none).outcome, Outcome::Failed);
    }
}

#[test]
fn what_is_not_there_is_gone() {
    let gone = here().uninstall(r"user\OdysyncTest-there-is-no-such-entry");
    assert_eq!(gone, Outcome::Gone.into());
}

fn machine(more_rights: bool) -> Machine {
    Machine {
        more_rights,
        ..here()
    }
}

#[test]
fn rights_are_not_passed_on_to_what_the_user_can_change() {
    let dir = tempfile::tempdir().unwrap();
    let own = dir.path().join("u.exe");
    std::fs::write(&own, b"").unwrap();
    let system = known_folder(&FOLDERID_System).unwrap().join("msiexec.exe");
    let entry = |command: String| Entry {
        name: "App".into(),
        command: Some(command),
        ..Default::default()
    };
    let users = entry(own.display().to_string());
    let msi = entry("msiexec /X{B268D2DF-B30F-4883-8866-22B3CFCC2387}".into());
    let refused = |list, entry: &Entry| {
        let why = machine(true).how(list, "App", entry).unwrap_err();
        assert_eq!(why.id, "uninstall.notWithAdmin");
        machine(false).how(list, "App", entry).expect("without");
    };
    refused(UninstallList::User, &users);
    refused(UninstallList::User, &msi);
    refused(UninstallList::Machine, &users);
    machine(true)
        .how(UninstallList::Machine, "App", &msi)
        .unwrap();
    assert!(!replaceable(&system), "only Windows can change {system:?}");
}

#[test]
fn some_are_never_offered() {
    let msi = Entry {
        name: "App".into(),
        command: Some("msiexec /X{B268D2DF-B30F-4883-8866-22B3CFCC2387}".into()),
        ..Default::default()
    };
    let how = |key: &str, entry: &Entry| machine(false).how(UninstallList::Machine, key, entry);
    how("App", &msi).unwrap();
    let odysync = Entry {
        name: "Odysync".into(),
        ..msi.clone()
    };
    let fixed = Entry {
        no_remove: true,
        ..msi.clone()
    };
    let silent = Entry {
        command: None,
        ..msi.clone()
    };
    for (key, entry) in [
        ("App", &odysync),
        ("App", &fixed),
        ("App", &silent),
        ("Microsoft EdgeWebView", &msi),
    ] {
        assert_eq!(how(key, entry).unwrap_err().id, "uninstall.noUninstaller");
    }
}

#[test]
fn a_package_belongs_to_the_entry_it_was_read_from() {
    let entry = Entry {
        name: "Git".into(),
        version: Some("2.52".into()),
        command: Some("u.exe".into()),
        ..Default::default()
    };
    let app = InstalledApp {
        display_name: "Git".into(),
        display_version: Some("2.52".into()),
        publisher: None,
        scope: Scope::Machine,
        arch: "x64",
        technology: crate::direct::catalog::Technology::Inno,
        install_dir: None,
        uninstall: Some("u.exe".into()),
    };
    let packages = [(app, "direct:machine:git".to_string())];
    let package = |list, entry: &Entry| package_of(&packages, list, entry);
    let git = Some("direct:machine:git".to_string());
    assert_eq!(package(UninstallList::Machine, &entry), git);
    assert_eq!(package(UninstallList::User, &entry), None);
    let older = Entry {
        version: Some("2.51".into()),
        ..entry
    };
    assert_eq!(package(UninstallList::Machine, &older), None);
}

/// Reads only.
#[test]
fn this_computer_can_be_listed() {
    let start = Instant::now();
    let programs = here().list();
    println!(
        "{} programs, {} can be removed, {} with a size, {} with a date, {:?}",
        programs.len(),
        programs.iter().filter(|p| p.can_uninstall).count(),
        programs.iter().filter(|p| p.size_bytes.is_some()).count(),
        programs.iter().filter(|p| p.installed_on.is_some()).count(),
        start.elapsed()
    );
    let known = crate::direct::installed_packages();
    let packages: Vec<_> = programs.iter().filter_map(|p| p.package.clone()).collect();
    println!("packages: {packages:?}");
    assert!(known.iter().all(|(_, id)| packages.contains(id)));
    for p in programs.iter().filter(|p| !p.can_uninstall) {
        println!("not from here: {} ({})", p.name, p.key);
    }
    assert!(programs.iter().all(|p| parse_key(&p.key).is_some()));
}

/// An event nobody ever signals.
struct Silence(Owned<HANDLE>);

impl Silence {
    fn new() -> Self {
        // SAFETY: an event without a name, closed by its owner.
        Self(unsafe { Owned::new(CreateEventW(None, false, false, None).unwrap()) })
    }
}

impl News for Silence {
    fn event(&self) -> HANDLE {
        *self.0
    }
    fn again(&self) {}
}

/// A command line without a window.
fn run(command: &str) -> Option<Process> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let child = Command::new("cmd.exe")
        .raw_arg(format!("/d /c {command}"))
        .creation_flags(NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // `child` keeps the number from being given away until it is opened.
    let process = Process::open(child.id());
    drop(child);
    process
}

const SHORT: Limits = Limits {
    idle: Duration::from_millis(200),
    gone: Duration::from_millis(200),
    rest: Duration::from_secs(20),
};

#[test]
fn what_the_uninstaller_leaves_running_is_waited_for() {
    // Ends at once and leaves something that takes two seconds.
    let first = run("start /b ping -n 3 127.0.0.1");
    let began = Instant::now();
    let end = wait(first, &Silence::new(), &|| false, &SHORT);
    let took = began.elapsed();
    assert!(!end.gone);
    assert!(took > Duration::from_millis(1500), "{took:?}");
    assert!(took < Duration::from_secs(15), "{took:?}");
}

#[test]
fn nobody_waits_for_a_page_that_stays_open() {
    let first = run("start /b ping -n 16 127.0.0.1");
    let began = Instant::now();
    let end = wait(first, &Silence::new(), &|| true, &SHORT);
    assert!(end.gone);
    assert!(began.elapsed() < Duration::from_secs(12));
}

#[test]
fn the_first_process_says_how_it_ended() {
    let end = wait(run("exit 1602"), &Silence::new(), &|| false, &SHORT);
    assert_eq!((end.gone, end.code), (false, Some(1602)));
    // Windows did not say which process it became.
    assert!(!wait(None, &Silence::new(), &|| false, &SHORT).gone);
}

// ── The whole way, in CI ────────────────────────────────────────────────────

const FOLDER: &str = "Odysync Test Program";
const COPY: &str = "odysync-test-uninstaller-copy.exe";
const MAKER: &str = "Odysync Test Maker";
/// In every folder of these programs. Nothing else has a file of this name.
const KEPT: &str = "kept by the odysync test.ini";

fn only_in_ci() {
    assert!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "this test changes the machine and only runs in CI"
    );
}

/// Not a test: what the test below installs is this very file, and Windows
/// starts it as the uninstaller. Like real ones it leaves the work to a copy.
#[test]
#[ignore = "started as an uninstaller; CI only"]
// Ending before the copy does is the point.
#[allow(clippy::zombie_processes)]
fn pretend_to_be_an_uninstaller() {
    only_in_ci();
    let own = std::env::current_exe().unwrap();
    let copy = std::env::temp_dir().join(COPY);
    if own.file_name().unwrap() == "Remove it.exe" {
        std::fs::copy(&own, &copy).unwrap();
        Command::new(copy)
            .args(std::env::args_os().skip(1))
            .spawn()
            .unwrap();
    } else if own.file_name().unwrap() == COPY {
        std::thread::sleep(Duration::from_secs(3));
        let folder = PathBuf::from(std::env::var_os("ProgramFiles").unwrap()).join(FOLDER);
        // Everything else stays, as it does with many real ones.
        std::fs::remove_file(folder.join("Leave it.exe")).unwrap();
        std::fs::remove_file(folder.join("Remove it.exe")).unwrap();
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .delete_subkey_all(format!(r"{UNINSTALL}\{FOLDER}"))
            .unwrap();
    }
}

/// A program in the list, with a folder for itself and two for its settings.
/// All of it goes with the test.
struct Installed {
    name: &'static str,
    entry: RegKey,
    /// The first is where the program is.
    folders: [PathBuf; 3],
}

impl Installed {
    fn new(name: &'static str) -> Self {
        let root = |variable: &str| PathBuf::from(std::env::var_os(variable).unwrap());
        let folders = [
            root("ProgramFiles").join(name),
            root("APPDATA").join(name),
            root("ProgramData").join(MAKER).join(name),
        ];
        let (entry, _) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .create_subkey(format!(r"{UNINSTALL}\{name}"))
            .unwrap();
        let new = Self {
            name,
            entry,
            folders,
        };
        for folder in &new.folders {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(KEPT), name).unwrap();
        }
        let place = new.folders[0].display().to_string();
        new.entry.set_value("DisplayName", &name).unwrap();
        new.entry.set_value("Publisher", &MAKER).unwrap();
        new.entry.set_value("InstallLocation", &place).unwrap();
        new
    }

    fn leave_the_list(&self) {
        let list = RegKey::predef(HKEY_LOCAL_MACHINE);
        let _ = list.delete_subkey_all(format!(r"{UNINSTALL}\{}", self.name));
    }

    fn is_untouched(&self) -> bool {
        let is_whole =
            |f: &PathBuf| std::fs::read_to_string(f.join(KEPT)).is_ok_and(|text| text == self.name);
        self.folders.iter().all(is_whole)
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        self.leave_the_list();
        for folder in &self.folders {
            let _ = std::fs::remove_dir_all(folder);
        }
        // Only once it is empty.
        let _ = std::fs::remove_dir(self.folders[2].parent().unwrap());
        let _ = std::fs::remove_file(std::env::temp_dir().join(COPY));
    }
}

/// How many folders of the program with this name are in the Recycle Bin of
/// the drive of `folder`.
fn in_the_bin(folder: &Path, name: &str) -> usize {
    let bin = folder.ancestors().last().unwrap().join("$Recycle.Bin");
    std::fs::read_dir(bin)
        .unwrap()
        // The bins of others cannot be read.
        .filter_map(|user| std::fs::read_dir(user.ok()?.path()).ok())
        .flatten()
        .filter_map(|thrown| std::fs::read_to_string(thrown.ok()?.path().join(KEPT)).ok())
        .filter(|text| text == name)
        .count()
}

#[test]
#[ignore = "installs and removes a program; CI only"]
fn a_real_program_is_uninstalled() {
    use crate::programs::leftovers::{Leftovers, remember};

    only_in_ci();
    let program = Installed::new(FOLDER);
    // Its name goes on where the other one ends, once in the same word.
    let similar = Installed::new("Odysync Test Programmer");
    let longer = Installed::new("Odysync Test Program Plus");
    let (folder, entry) = (&program.folders[0], &program.entry);
    entry.set_value("EstimatedSize", &2u32).unwrap();
    entry.set_value("InstallDate", &"20261224").unwrap();
    let key = format!(r"machine\{FOLDER}");
    let listed = || here().list().into_iter().find(|p| p.key == key);
    let mut leftovers = Leftovers::default();

    // Without quotes, as many write it. The first one changes nothing.
    for (name, outcome) in [
        ("Leave it.exe", Outcome::StillThere),
        ("Remove it.exe", Outcome::Gone),
    ] {
        let exe = folder.join(name);
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let command = format!(
            "{} --ignored --exact programs::windows::tests::pretend_to_be_an_uninstaller",
            exe.display()
        );
        entry.set_value("UninstallString", &command).unwrap();
        let program = listed().expect("in the list");
        assert!(program.can_uninstall);
        assert_eq!(program.size_bytes, Some(2048));
        assert_eq!(program.installed_on.as_deref(), Some("2026-12-24"));
        let before = remember(&key).expect("in the list");
        assert_eq!(here().uninstall(&key), outcome.into(), "{name}");
        leftovers.was_removed(before);
        if outcome == Outcome::StillThere {
            let why = leftovers.find(&key).problem.unwrap();
            assert_eq!(why.id, "leftover.stillThere");
        }
    }
    assert_eq!(listed(), None);
    assert!(!folder.join("Remove it.exe").exists());
    assert!(program.is_untouched(), "it leaves its folders behind");

    // As long as "... Plus" is installed, they could be meant for that one.
    let report = leftovers.find(&key);
    assert_eq!((report.problem, report.folders), (None, Vec::new()));
    longer.leave_the_list();

    let report = leftovers.find(&key);
    assert_eq!(report.problem, None);
    assert_eq!(report.name, FOLDER);
    let mut found: Vec<_> = report.folders.iter().map(|f| f.path.clone()).collect();
    let mut left = program.folders.to_vec();
    found.sort();
    left.sort();
    assert_eq!(found, left);

    // With rights the user lacks, what the user could swap stays.
    let may_stay = odysync_core::platform::has_rights_the_user_lacks();
    let picked: Vec<u32> = report.folders.iter().map(|f| f.id).collect();
    let moved = leftovers.move_to_trash(&picked);
    assert_eq!(moved.len(), 3);
    let mut thrown = 0;
    for moved in &moved {
        let shown = report.folders.iter().find(|f| f.id == moved.id).unwrap();
        println!("{}: {:?}", shown.path.display(), moved.stays);
        assert_eq!(moved.stays, shown.stays);
        assert_eq!(shown.path.exists(), moved.stays.is_some());
        assert!(may_stay || moved.stays.is_none());
        thrown += usize::from(moved.stays.is_none());
    }
    assert!(!folder.exists(), "nobody but administrators could swap it");
    assert_eq!(in_the_bin(folder, FOLDER), thrown);
    assert!(similar.is_untouched() && longer.is_untouched());
}
