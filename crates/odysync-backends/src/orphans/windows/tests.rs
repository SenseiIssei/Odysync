use std::collections::{HashMap, HashSet};

use super::*;
use crate::startup_items::put_back;

/// Drives and files that exist only in a list.
#[derive(Default)]
struct Paper {
    drives: HashMap<&'static str, u32>,
    there: HashSet<PathBuf>,
    links: HashSet<PathBuf>,
}

impl Disk for Paper {
    fn serial(&self, root: &str) -> Option<u32> {
        self.drives.get(root).copied()
    }

    fn look(&self, path: &Path) -> Seen {
        if self.links.contains(path) {
            Seen::Unclear
        } else if self.there.contains(path) {
            Seen::There
        } else {
            Seen::Missing
        }
    }
}

fn paper(files: &[&str]) -> Paper {
    Paper {
        drives: HashMap::from([(r"C:\", 7), (r"D:\", 8)]),
        there: files
            .iter()
            .flat_map(|f| Path::new(f).ancestors())
            .map(Path::to_path_buf)
            .collect(),
        links: HashSet::new(),
    }
}

fn known() -> Known {
    Known {
        synced: vec![r"C:\Users\me\OneDrive".into()],
        twins: vec![(r"C:\Program Files".into(), r"C:\Program Files (x86)".into())],
    }
}

fn gone(path: &str, disk: &Paper) -> bool {
    is_gone(Path::new(path), None, disk, &known())
}

#[test]
fn only_what_is_surely_gone_is_gone() {
    let mut disk = paper(&[r"C:\Games\here.exe", r"C:\Program Files (x86)\Old\old.exe"]);
    assert!(gone(r"C:\Games\away.exe", &disk));
    assert!(gone(r"D:\Away\deep\x.exe", &disk));
    assert!(!gone(r"C:\Games\here.exe", &disk));
    // The other "Program Files".
    assert!(!gone(r"C:\Program Files\Old\old.exe", &disk));
    assert!(!gone(
        r"c:\program files\old\OLD.exe",
        &paper(&[r"c:\program files", r"C:\Program Files (x86)\old\OLD.exe"])
    ));
    assert!(gone(r"C:\Program Files\Away\x.exe", &disk));
    for unsure in [
        // Not connected, or no fixed drive.
        r"E:\Games\x.exe",
        r"\\server\share\x.exe",
        r"\\?\C:\x.exe",
        r"C:\Users\me\OneDrive\x.exe",
        r"C:\Users\ME\onedrive\x.exe",
        r"C:\%NOT_SET%\x.exe",
        r"C:\Games\..\x.exe",
        r"C:\",
        "C:x.exe",
        "x.exe",
        "",
    ] {
        assert!(!gone(unsure, &disk), "{unsure}");
    }
    // Behind a link, which may lead to a drive that is not connected.
    disk.links.insert(r"C:\Games".into());
    assert!(!gone(r"C:\Games\away.exe", &disk));
}

#[test]
fn a_shortcut_is_only_broken_without_any_doubt() {
    let disk = paper(&[r"C:\Games\here.exe"]);
    let plain = Header {
        msi: false,
        network: false,
        drive: Some((3, 7)),
    };
    let is_broken = |header, target| broken(header, target, &disk, &known()).is_some();
    let away = r"C:\Games\away.exe";
    assert!(is_broken(plain, away));
    assert!(is_broken(
        Header {
            drive: None,
            ..plain
        },
        away
    ));
    assert!(!is_broken(plain, r"C:\Games\here.exe"));
    // A Store app or a place such as "This PC".
    assert!(!is_broken(plain, ""));
    assert!(!is_broken(Header { msi: true, ..plain }, away));
    assert!(!is_broken(
        Header {
            network: true,
            ..plain
        },
        away
    ));
    // Another drive has the letter now, or it was a USB stick.
    assert!(!is_broken(
        Header {
            drive: Some((3, 9)),
            ..plain
        },
        away
    ));
    assert!(!is_broken(
        Header {
            drive: Some((2, 7)),
            ..plain
        },
        away
    ));
}

#[test]
fn a_header_that_makes_no_sense_is_none() {
    assert_eq!(header(b""), None);
    assert_eq!(header(&[0; 200]), None);
    let mut file = vec![0u8; 0x4c];
    file[0] = 0x4c;
    assert!(header(&file).is_some());
    file[21] = 0x10;
    assert!(header(&file).unwrap().msi);
    // Says there is more, but there is not.
    file[20] = 3;
    assert_eq!(header(&file), None);
    file.extend([0xff; 40]);
    assert_eq!(header(&file), None);
}

fn text(name: &str, text: &str) -> RegistryValue {
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    RegistryValue {
        name: name.into(),
        kind: REG_SZ,
        data: hex::encode(bytes),
    }
}

fn number(name: &str) -> RegistryValue {
    RegistryValue {
        name: name.into(),
        kind: REG_DWORD,
        data: "01000000".into(),
    }
}

/// An entry with these values instead of, or besides, the usual ones.
fn entry(other: &[RegistryValue]) -> Entry {
    let mut values = vec![
        text("DisplayName", "Old Game"),
        text("InstallLocation", r"C:\Old Game\"),
        text("UninstallString", r#""C:\Old Game\unins000.exe" /x"#),
    ];
    for value in other {
        values.retain(|v| v.name != value.name);
        values.push(value.clone());
    }
    Entry {
        values,
        has_keys: false,
    }
}

#[test]
fn an_entry_is_only_left_over_when_everything_is_gone() {
    let disk = paper(&[r"C:\Tools\setup.exe", r"C:\Windows\rundll32.exe"]);
    let left = |name: &str, e: &Entry| leftover(name, e, &disk, &known()).is_some();
    assert!(left("Old Game_is1", &entry(&[])));
    assert!(left(
        "x",
        &entry(&[text("DisplayIcon", r"C:\Old Game\game.exe,0")])
    ));

    for still in [
        text("InstallLocation", r"C:\Tools"),
        text("InstallLocation", ""),
        text("InstallLocation", r"E:\Old Game"),
        text("UninstallString", r"C:\Tools\setup.exe /remove"),
        text("UninstallString", "MsiExec.exe /X{1234}"),
        text("UninstallString", r"rundll32.exe C:\Old Game\x.dll,Remove"),
        text("UninstallString", ""),
        text("QuietUninstallString", r"C:\Tools\setup.exe /q"),
        text("ModifyPath", r"C:\Tools\setup.exe"),
        text("DisplayIcon", r"C:\Tools\setup.exe,1"),
        text("DisplayName", ""),
        text("ParentKeyName", "Office"),
        text("ReleaseType", "Update"),
        number("WindowsInstaller"),
        number("SystemComponent"),
    ] {
        assert!(
            !left("x", &entry(std::slice::from_ref(&still))),
            "{still:?}"
        );
    }
    assert!(!left("{90160000-008C-0000-1000-0000000FF1CE}", &entry(&[])));
    let below = Entry {
        has_keys: true,
        ..entry(&[])
    };
    assert!(!left("x", &below));
}

/// Folders of a test, and the list of changes.
struct Fake {
    dir: tempfile::TempDir,
    log: ChangeLog,
    machine: Machine,
}

impl Fake {
    /// The registry is only read, and only a key that is not there.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let folder = dir.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            folder
        };
        let folders = vec![
            (ShortcutPlace::Desktop, folder("desktop")),
            (ShortcutPlace::StartMenu, folder("start")),
            (ShortcutPlace::CommonStartMenu, folder("common")),
        ];
        Self {
            log: ChangeLog::at(dir.path().join("changes.json")),
            machine: Machine {
                folders,
                user: RegKey::predef(HKEY_CURRENT_USER),
                machine: RegKey::predef(HKEY_LOCAL_MACHINE),
                elevated: false,
            },
            dir,
        }
    }

    /// A shortcut to a file that is there until it is deleted.
    fn link(&self, link: &str, target: &str) -> (PathBuf, PathBuf) {
        let (link, target) = (self.dir.path().join(link), self.dir.path().join(target));
        for file in [&link, &target] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        }
        std::fs::write(&target, b"x").unwrap();
        let _com = Apartment::enter().unwrap();
        // SAFETY: COM is open, and everything lives until the end of the block.
        unsafe {
            let shell: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shell.SetPath(&HSTRING::from(target.as_path())).unwrap();
            let file: IPersistFile = shell.cast().unwrap();
            file.Save(&HSTRING::from(link.as_path()), true).unwrap();
        }
        (link, target)
    }

    fn find(&self) -> (Orphans, Found) {
        let (mut orphans, mut found) = self.machine.find_with(&RealDisk, &Known::default());
        // What the computer running the test has is not part of it.
        orphans.programs.clear();
        found
            .items
            .retain(|i| matches!(i.step, Step::Shortcut { .. }));
        (orphans, found)
    }

    fn remove(&self, found: &mut Found, ids: &[u32]) -> Vec<Option<String>> {
        self.machine
            .remove_with(found, &self.log, ids, &RealDisk, &Known::default())
            .into_iter()
            .map(|r| r.stays.map(|s| s.id))
            .collect()
    }
}

#[test]
fn a_broken_shortcut_goes_and_comes_back_as_it_was() {
    let fake = Fake::new();
    let (link, target) = fake.link(r"start\Programs\Game\Game.lnk", r"game\game.exe");
    fake.link(r"desktop\Fine.lnk", r"fine.exe");
    // Below the desktop are the user's own folders.
    let (_, other) = fake.link(r"desktop\Mine\Deep.lnk", r"deep.exe");
    std::fs::remove_file(other).unwrap();
    assert!(fake.find().0.shortcuts.is_empty());

    std::fs::remove_dir_all(target.parent().unwrap()).unwrap();
    let (orphans, mut found) = fake.find();
    let [broken] = &orphans.shortcuts[..] else {
        panic!("{orphans:?}");
    };
    assert_eq!((broken.name.as_str(), broken.needs_admin), ("Game", false));
    assert_eq!(orphans.shortcuts_seen, 2);
    let before = std::fs::read(&link).unwrap();

    assert_eq!(fake.remove(&mut found, &[broken.id, broken.id]), [None]);
    assert!(!link.exists());
    assert_eq!(
        fake.remove(&mut found, &[broken.id]),
        [Some("orphan.stays".to_string())]
    );

    // Its folder went as well meanwhile.
    std::fs::remove_dir_all(link.parent().unwrap()).unwrap();
    let id = fake.log.entries().unwrap()[0].id.clone();
    put_back(&fake.log, &fake.machine, &id, false).unwrap();
    assert_eq!(std::fs::read(&link).unwrap(), before);
}

#[test]
fn a_shortcut_that_works_again_stays() {
    let fake = Fake::new();
    let (link, target) = fake.link(r"desktop\Game.lnk", r"game.exe");
    std::fs::remove_file(&target).unwrap();
    let (orphans, mut found) = fake.find();
    std::fs::write(&target, b"again").unwrap();
    assert_eq!(
        fake.remove(&mut found, &[orphans.shortcuts[0].id]),
        [Some("orphan.stays".to_string())]
    );
    assert!(link.exists());
    assert!(fake.log.entries().unwrap().is_empty());
}

#[test]
fn those_of_all_users_need_administrator_rights() {
    let fake = Fake::new();
    let (link, target) = fake.link(r"common\Game.lnk", r"game.exe");
    std::fs::remove_file(&target).unwrap();
    let (orphans, mut found) = fake.find();
    assert!(orphans.shortcuts[0].needs_admin);
    assert_eq!(
        fake.remove(&mut found, &[orphans.shortcuts[0].id]),
        [Some("startup.needsAdmin".to_string())]
    );
    assert!(link.exists());
}

#[test]
fn what_is_there_again_is_not_replaced() {
    let fake = Fake::new();
    let (link, target) = fake.link(r"desktop\Game.lnk", r"game.exe");
    std::fs::remove_file(&target).unwrap();
    let (orphans, mut found) = fake.find();
    fake.remove(&mut found, &[orphans.shortcuts[0].id]);
    std::fs::write(&link, b"new").unwrap();
    let id = fake.log.entries().unwrap()[0].id.clone();
    for anyway in [false, true] {
        assert!(put_back(&fake.log, &fake.machine, &id, anyway).is_err());
    }
    assert_eq!(std::fs::read(&link).unwrap(), b"new");
}

#[test]
fn a_forged_change_leads_nowhere_else() {
    let mut fake = Fake::new();
    let step = |path: &str| Step::Shortcut {
        place: ShortcutPlace::Desktop,
        path: path.into(),
        content: "00".into(),
    };
    for path in [
        r"..\evil.lnk",
        r"C:\evil.lnk",
        r"\evil.lnk",
        "a/evil.lnk",
        "evil.exe",
        "evil.lnk:x.lnk",
        "",
    ] {
        assert!(fake.machine.unmake(&step(path)).is_err(), "{path}");
        assert!(fake.machine.make(&step(path)).is_err(), "{path}");
    }
    for name in ["", r"a\b", r"..\Run"] {
        assert!(fake.machine.key_path(UninstallList::User, name).is_err());
    }
    // With administrator rights only what was removed with them.
    fake.machine.elevated = true;
    assert_eq!(
        fake.machine.unmake(&step("x.lnk")).unwrap_err().said().id,
        "change.notConfirmed"
    );
}

/// Reads only.
#[test]
fn this_computer_can_be_looked_through() {
    let (orphans, found) = here().find();
    assert_eq!(
        found.items.len(),
        orphans.shortcuts.len() + orphans.programs.len()
    );
}

/// Writes to the registry, below a key of its own.
#[test]
#[ignore = "writes to the registry; CI only"]
fn a_real_entry_goes_and_comes_back_as_it_was() {
    assert!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "this test changes the machine and only runs in CI"
    );
    const KEY: &str = r"Software\OdysyncTest-orphans";
    struct Clean;
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(KEY);
        }
    }
    let _clean = Clean;
    let root = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(KEY)
        .unwrap()
        .0;
    let mut fake = Fake::new();
    fake.machine.user = root.create_subkey("user").unwrap().0;
    fake.machine.machine = root.create_subkey("machine").unwrap().0;
    fake.machine.elevated = true;

    let folder = fake.dir.path().join("away").display().to_string();
    for list in LISTS {
        let (hive, path) = fake.machine.list(list);
        let key = hive.create_subkey(format!(r"{path}\Old Game")).unwrap().0;
        key.set_value("DisplayName", &"Old Game").unwrap();
        key.set_value("InstallLocation", &folder).unwrap();
        key.set_value("UninstallString", &format!(r#""{folder}\unins.exe""#))
            .unwrap();
        key.set_value("EstimatedSize", &1234u32).unwrap();
        // The default value, an empty one, and one of a type of its own.
        key.set_value("", &"default").unwrap();
        for (name, vtype) in [("Empty", RegType::REG_NONE), ("Raw", RegType::REG_BINARY)] {
            let bytes = if name == "Raw" {
                vec![1, 0, 255]
            } else {
                vec![]
            };
            key.set_raw_value(
                name,
                &RegValue {
                    bytes: bytes.into(),
                    vtype,
                },
            )
            .unwrap();
        }
    }
    let all = |fake: &Fake| LISTS.map(|list| fake.machine.entry(list, "Old Game").unwrap());
    let before = all(&fake);
    assert!(before.iter().all(|e| e.as_ref().unwrap().values.len() == 7));

    let (orphans, mut found) = fake.machine.find_with(&RealDisk, &Known::default());
    let ids: Vec<u32> = orphans.programs.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(fake.remove(&mut found, &ids), [None, None, None]);
    assert_eq!(all(&fake), [None, None, None]);

    for change in fake.log.entries().unwrap() {
        // Changed by somebody else: the seal no longer fits.
        let mut forged = change.steps[0].clone();
        if let Step::UninstallEntry { list, values, .. } = &mut forged
            && *list != UninstallList::User
        {
            values.pop();
            assert!(fake.machine.unmake(&forged).is_err());
        }
        put_back(&fake.log, &fake.machine, &change.id, false).unwrap();
    }
    assert_eq!(all(&fake), before);
}
