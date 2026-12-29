use super::*;

fn facts(name: &str, publisher: &str, version: &str, folders: &[&str]) -> Facts {
    let some = |text: &str| (!text.is_empty()).then(|| text.to_string());
    Facts {
        list: UninstallList::Machine,
        entry: format!("{name} {version}"),
        name: name.into(),
        version: some(version),
        publisher: some(publisher),
        folders: folders.iter().map(PathBuf::from).collect(),
        by_installer: false,
    }
}

fn places() -> Places {
    let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect();
    Places {
        data: paths(&[r"C:\Users\me\AppData\Roaming", r"C:\ProgramData"]),
        programs: paths(&[r"C:\Program Files"]),
        personal: paths(&[
            r"C:\Users\me\Downloads",
            r"C:\Users\me\Desktop",
            r"C:\Users\me\Documents",
        ]),
        fixed: paths(&[r"C:\Users\me"]),
        windows: Some(r"C:\Windows".into()),
    }
}

fn shown(program: &Facts, others: &[Facts]) -> Vec<String> {
    candidates(program, others, &[], &places())
        .into_iter()
        .map(|(path, _)| path.to_string_lossy().to_lowercase())
        .collect()
}

#[test]
fn folders_are_found_by_the_exact_name() {
    let program = facts(
        "Paint It 2.1 (x64)",
        "Acme, Inc.",
        "2.1.7",
        &[r"D:\Paint It"],
    );
    let found = shown(&program, &[]);
    for path in [
        r"d:\paint it",
        r"c:\program files\paint it",
        r"c:\program files\acme\paint it",
        r"c:\users\me\appdata\roaming\paint it",
        r"c:\users\me\appdata\roaming\acme\paint it",
        r"c:\programdata\acme, inc.\paint it 2.1 (x64)",
    ] {
        assert!(found.contains(&path.to_string()), "{path}: {found:#?}");
    }
    // Never the folder of the maker.
    assert!(
        !found
            .iter()
            .any(|p| p.ends_with("acme") || p.ends_with("inc."))
    );
}

#[test]
fn a_name_loses_its_version_and_nothing_else() {
    for (name, version, bare) in [
        ("Blender 4.4", "4.4.0", "Blender"),
        ("App version 1.2.3", "1.2.3", "App"),
        ("App v1.2", "1.2", "App"),
        ("App 1.2 (64-bit)", "1.2", "App"),
        ("App (x64 en-US)", "9", "App"),
        // The number is part of the name.
        ("3DMark 11", "11.0.1", "3DMark 11"),
        ("App 4.4", "4.40", "App 4.4"),
        ("App (Beta)", "1", "App (Beta)"),
        ("1.2", "1.2", "1.2"),
    ] {
        assert_eq!(bare_name(name, Some(version)), bare, "{name}");
    }
    assert_eq!(without_legal_form("Valve Corp."), "Valve");
    assert_eq!(without_legal_form("Acme Co., Ltd."), "Acme");
    assert_eq!(
        without_legal_form("Node.js Foundation"),
        "Node.js Foundation"
    );
}

/// Wrong or shared folders in an entry. Others have deleted all downloads that
/// way.
#[test]
fn the_folder_an_entry_names_is_not_believed() {
    for folder in [
        r"C:\Users\me\Downloads",
        r"C:\Users\me\Desktop",
        r"C:\Users\me\Documents",
        r"C:\Users\me\Downloads\Tool",
        r"C:\",
        r"C:\Program Files",
        r"C:\Users\me",
        r"C:\Users",
        r"C:\Windows\Tool",
        r"D:\PortableApps",
        r"\\server\share\Tool",
        r"D:\x\..\Tool",
    ] {
        // Even when the program is called like its folder.
        let last = Path::new(folder).file_name().unwrap_or_default();
        for name in ["Tool", &last.to_string_lossy()] {
            if name == "PortableApps" {
                continue;
            }
            let found = shown(&facts(name, "", "1", &[folder]), &[]);
            assert!(!found.contains(&folder.to_lowercase()), "{name} {folder}");
        }
    }
}

#[test]
fn names_that_could_mean_anybody_find_nothing() {
    for name in [
        "Update",
        "Setup",
        "Launcher",
        "Data",
        "Microsoft",
        "x",
        "2024",
    ] {
        assert_eq!(
            shown(&facts(name, "Acme", "1", &[]), &[]),
            [""; 0],
            "{name}"
        );
    }
}

#[test]
fn what_other_programs_could_use_is_not_shown() {
    let blender = |version: &str| facts("blender", "Blender Foundation", version, &[]);
    let user = |mut program: Facts| {
        program.list = UninstallList::User;
        program
    };
    for (removed, other) in [
        // Two versions share their folder.
        (blender("4.4"), blender("4.2")),
        (blender("4.4"), user(blender("4.4"))),
        (
            facts("App 1.1", "Acme", "1.1", &[]),
            facts("App 1.2", "Acme", "1.2", &[]),
        ),
        // The program is called like its maker, who has another one.
        (
            facts("Acme", "Acme", "1", &[]),
            facts("Other", "Acme Inc.", "1", &[]),
        ),
        // An add-on may keep its things there.
        (
            facts("Zoom", "Zoom", "1", &[]),
            facts("Zoom Plugin", "X", "1", &[]),
        ),
        (
            facts("3DMark", "UL", "1", &[]),
            facts("3DMark 11", "UL", "1", &[]),
        ),
    ] {
        assert_eq!(shown(&removed, &[other]), [""; 0], "{}", removed.name);
    }
    // One maker, two products: only the maker's folder stays.
    let found = shown(
        &facts("Paint", "Acme", "1", &[]),
        &[
            facts("Write", "Acme", "1", &[]),
            facts("Painter", "B", "1", &[]),
        ],
    );
    assert!(found.contains(&r"c:\programdata\acme\paint".to_string()));
}

#[test]
fn a_folder_with_another_program_in_it_is_not_shown() {
    let program = facts("Mytool", "", "1", &[r"C:\Mytool"]);
    let is_shown = |theirs: &str| {
        shown(&program, &[facts("Other", "", "1", &[theirs])]).contains(&r"c:\mytool".to_string())
    };
    assert!(!is_shown(r"C:\mytool\plugins\Other"));
    assert!(!is_shown(r"C:\Mytool"));
    // Not in it, only called alike.
    assert!(is_shown(r"C:\Mytool2"));
    // Nonsense that would hide everything.
    assert!(is_shown(r"C:\"));

    let installer = [PathBuf::from(r"C:\Mytool\bin\")];
    let found = candidates(&program, &[], &installer, &places());
    assert!(
        !found
            .iter()
            .any(|(path, _)| path == Path::new(r"C:\Mytool"))
    );
}

#[test]
fn values_name_a_folder() {
    let folder = |value: &str| folder_of(value).map(|f| f.to_string_lossy().into_owned());
    assert_eq!(folder(r#""C:\A b\u.exe" /x"#).as_deref(), Some(r"C:\A b"));
    assert_eq!(folder(r"C:\A\i.ico,0").as_deref(), Some(r"C:\A"));
    assert_eq!(folder(r"C:\A\i.exe,-3").as_deref(), Some(r"C:\A"));
    assert_eq!(folder("MsiExec.exe /X{1}"), None);
}

// ── With real folders of our own ────────────────────────────────────────────

struct Own {
    dir: tempfile::TempDir,
    computer: Computer,
}

/// A computer whose places all lie in a folder that is thrown away.
fn own() -> Own {
    let dir = tempfile::tempdir().unwrap();
    // Without short names, which `%TEMP%` has on some computers.
    let at = std::fs::canonicalize(dir.path()).unwrap();
    let at = PathBuf::from(at.to_string_lossy().trim_start_matches(r"\\?\"));
    std::fs::create_dir_all(at.join("data")).unwrap();
    let computer = Computer {
        places: Places {
            data: vec![at.join("data")],
            ..Default::default()
        },
        others: Vec::new(),
        from_installer: Vec::new(),
        running: Vec::new(),
        elevated: false,
        more_rights: false,
    };
    Own { dir, computer }
}

impl Own {
    fn data(&self) -> &Path {
        &self.computer.places.data[0]
    }

    fn write(&self, file: &str) {
        let file = self.data().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"12345").unwrap();
    }
}

fn app() -> Facts {
    facts("Test App", "Acme", "1", &[])
}

#[test]
fn a_folder_is_shown_with_what_is_in_it() {
    let own = own();
    own.write(r"TEST app\a.ini");
    own.write(r"TEST app\sub\b.log");
    own.write(r"acme\other\c.ini");
    let found = own.computer.search(&app());
    assert_eq!(found.len(), 1, "{found:?}");
    let shown = &found[0].shown;
    assert_eq!((shown.bytes, shown.files), (10, 2));
    // As it is written on the disk.
    assert!(shown.path.ends_with("TEST app"), "{shown:?}");
    assert_eq!(shown.kind, LeftoverKind::Data);
    let ids: Vec<_> = shown.cautions.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["leftover.caution.recent"]);

    own.write(r"test app\Saves\slot1.sav");
    let found = own.computer.search(&app());
    assert_eq!(found[0].shown.cautions[0].id, "leftover.caution.own");

    own.write(r"test app\app.wallet\seed.seco");
    let found = own.computer.search(&app());
    assert_eq!(found[0].shown.cautions[0].id, "leftover.caution.wallet");
}

#[test]
fn a_program_that_does_not_say_where_it_is_hides_folders_with_programs() {
    let mut own = own();
    own.write(r"test app\tool.exe");
    assert_eq!(own.computer.search(&app()).len(), 1);
    own.computer.others = vec![facts("Unknown", "Else", "1", &[])];
    assert_eq!(own.computer.search(&app()).len(), 0);
    // The Windows Installer would have it in its own list.
    own.computer.others[0].by_installer = true;
    assert_eq!(own.computer.search(&app()).len(), 1);
}

#[test]
fn a_link_is_neither_shown_nor_followed() {
    let own = own();
    let precious = own.dir.path().join("precious");
    std::fs::create_dir(&precious).unwrap();
    std::fs::write(precious.join("photo.jpg"), b"x").unwrap();
    let link = |at: PathBuf| {
        use std::os::windows::process::CommandExt;
        let made = std::process::Command::new("cmd.exe")
            .raw_arg(format!(
                r#"/d /c mklink /J "{}" "{}""#,
                at.display(),
                precious.display()
            ))
            .creation_flags(0x0800_0000)
            .output()
            .unwrap();
        assert!(made.status.success());
    };
    link(own.data().join("Test App"));
    assert_eq!(own.computer.search(&app()).len(), 0);

    std::fs::remove_dir(own.data().join("Test App")).unwrap();
    own.write(r"test app\a.ini");
    link(own.data().join(r"test app\link"));
    assert_eq!(own.computer.search(&app())[0].shown.files, 1);
}

#[test]
fn only_what_was_shown_goes() {
    let own = own();
    own.write(r"test app\a.ini");
    let search = || Ok(own.computer.search(&app()));
    let gone = std::cell::RefCell::new(Vec::new());
    let put = |path: &Path| {
        gone.borrow_mut().push(path.to_path_buf());
        Ok(())
    };
    let why = |result: (u64, Result<(), Said>)| result.1.unwrap_err().id;

    let mut seen = search().unwrap();
    let id = seen[0].shown.id;
    // Another number, installed again, something new in it.
    assert_eq!(
        why(recycle_with(search(), &mut seen, id + 1000, &put)),
        "leftover.stays.changed"
    );
    assert_eq!(
        why(recycle_with(Err(unclear()), &mut seen, id, &put)),
        "leftover.unclear"
    );
    own.write(r"test app\new.ini");
    assert_eq!(
        why(recycle_with(search(), &mut seen, id, &put)),
        "leftover.stays.changed"
    );
    assert!(gone.borrow().is_empty());

    let mut seen = search().unwrap();
    let id = seen[0].shown.id;
    assert_eq!(recycle_with(search(), &mut seen, id, &put), (10, Ok(())));
    assert_eq!(gone.borrow().len(), 1);
    assert!(seen.is_empty(), "not a second time");
}

#[test]
fn a_folder_a_program_runs_from_stays() {
    let mut own = own();
    own.write(r"test app\a.ini");
    let program = own.data().join(r"Test App\x.exe");
    own.computer.running = vec![program.to_string_lossy().to_lowercase().into()];
    let found = own.computer.search(&app());
    assert_eq!(
        found[0].shown.stays.as_ref().unwrap().id,
        "leftover.stays.running"
    );
}

/// Reads only. Nothing on this computer was removed, so all are still there.
#[test]
fn a_program_that_is_still_there_is_not_searched_for() {
    let machine = here();
    let all = entries(&machine).unwrap();
    let Some(program) = all.iter().find(|p| !p.name.is_empty()) else {
        return;
    };
    let why = Computer::here(program).err().expect("still there");
    assert_eq!(why.id, "leftover.stillThere");
    assert_eq!(
        remember(&program.key()).map(|p| p.name),
        Some(program.name.clone())
    );
}

/// The real Recycle Bin, on a machine that is thrown away afterwards.
#[test]
#[ignore = "puts a folder into the Recycle Bin; CI only"]
fn the_real_bin_takes_a_leftover_folder() {
    assert!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "this test changes the machine and only runs in CI"
    );
    let own = own();
    own.write(r"test app\sub\a.ini");
    let mut seen = own.computer.search(&app());
    let id = seen[0].shown.id;
    let again = Ok(own.computer.search(&app()));
    let (_, result) = recycle_with(again, &mut seen, id, &files::put_in_trash);
    assert_eq!(result, Ok(()));
    assert!(!own.data().join("test app").exists());
    assert!(own.data().exists());
}
