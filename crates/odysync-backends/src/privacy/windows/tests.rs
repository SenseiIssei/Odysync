use std::cell::RefCell;
use std::collections::HashMap;

use PrivacyPolicy::{AdvertisingId, DiagnosticData, TailoredExperiences};

use super::*;

#[derive(Default)]
struct Fake(RefCell<HashMap<PrivacyPolicy, u32>>);

impl Values for Fake {
    fn get(&self, policy: PrivacyPolicy) -> Result<Option<u32>> {
        let value = self.0.borrow().get(&policy).copied();
        if value.is_some_and(|v| v > rule(policy).most) {
            return Err(Error::Said(unreadable()));
        }
        Ok(value)
    }

    fn put(&self, policy: PrivacyPolicy, value: Option<u32>) -> Result<()> {
        match value {
            Some(value) => self.0.borrow_mut().insert(policy, value),
            None => self.0.borrow_mut().remove(&policy),
        };
        Ok(())
    }
}

fn fake(values: &[(PrivacyPolicy, u32)]) -> (Switches<Fake>, tempfile::TempDir, ChangeLog) {
    let dir = tempfile::tempdir().unwrap();
    let log = ChangeLog::at(dir.path().join("changes.json"));
    let switches = Switches {
        values: Fake(RefCell::new(values.iter().copied().collect())),
        elevated: true,
        home: false,
        managed: false,
        own_session: true,
    };
    (switches, dir, log)
}

fn why(switches: &Switches<Fake>, log: &ChangeLog, id: PrivacyPolicy) -> String {
    let (switch, _) = switches.look(log, id).unwrap();
    assert_eq!(switch.can_switch, switch.why.is_none());
    switch.why.map(|why| why.id.to_string()).unwrap_or_default()
}

#[test]
fn switching_off_puts_back_what_was_there() {
    for id in PrivacyPolicy::ALL {
        for before in [None, Some(0), Some(3)] {
            if protects(id, before) || before.is_some_and(|v| v > rule(id).most) {
                continue;
            }
            let start: Vec<_> = before.map(|v| (id, v)).into_iter().collect();
            let (switches, _dir, log) = fake(&start);
            switches.set(&log, id, true).unwrap();
            assert_eq!(switches.values.get(id).unwrap(), Some(ON));
            assert!(switches.look(&log, id).unwrap().0.on);
            // Twice changes nothing and is not written down twice.
            switches.set(&log, id, true).unwrap();
            assert_eq!(log.entries().unwrap().len(), 1);

            switches.set(&log, id, false).unwrap();
            assert_eq!(switches.values.get(id).unwrap(), before, "{id:?}");
            assert!(log.entries().unwrap()[0].undone);
            // And once more.
            switches.set(&log, id, true).unwrap();
            assert!(switches.look(&log, id).unwrap().0.can_switch);
        }
    }
}

/// "Off" is stricter than "required", and is never loosened to it.
#[test]
fn what_somebody_else_has_set_stays() {
    for (id, value) in [
        (AdvertisingId, 1),
        (TailoredExperiences, 1),
        (DiagnosticData, 0),
        (DiagnosticData, 1),
    ] {
        let (switches, _dir, log) = fake(&[(id, value)]);
        let (switch, _) = switches.look(&log, id).unwrap();
        assert!(switch.on && !switch.can_switch);
        assert_eq!(switch.why.unwrap().id, "privacy.setElsewhere");
        for on in [true, false] {
            assert!(switches.set(&log, id, on).is_err());
        }
        assert_eq!(switches.values.get(id).unwrap(), Some(value));
        assert!(log.entries().unwrap().is_empty());
    }
    // Made stricter after Odysync had set it.
    let (switches, _dir, log) = fake(&[]);
    switches.set(&log, DiagnosticData, true).unwrap();
    switches.values.put(DiagnosticData, Some(0)).unwrap();
    assert_eq!(why(&switches, &log, DiagnosticData), "privacy.setElsewhere");
}

#[test]
fn where_it_would_not_work_nothing_is_offered() {
    let (mut switches, _dir, log) = fake(&[(DiagnosticData, 7)]);
    assert_eq!(why(&switches, &log, DiagnosticData), "privacy.unreadable");
    switches.own_session = false;
    assert_eq!(why(&switches, &log, AdvertisingId), "");
    assert_eq!(
        why(&switches, &log, TailoredExperiences),
        "session.otherUser"
    );
    switches.elevated = false;
    let (switch, _) = switches.look(&log, AdvertisingId).unwrap();
    assert!(switch.needs_admin);
    assert_eq!(switch.why.unwrap().id, "privacy.needsAdmin");
    switches.home = true;
    assert_eq!(why(&switches, &log, AdvertisingId), "privacy.home");
    // Administrator rights would not help there.
    assert!(!switches.look(&log, AdvertisingId).unwrap().0.needs_admin);
    switches.managed = true;
    assert_eq!(why(&switches, &log, AdvertisingId), "privacy.managed");
    for id in PrivacyPolicy::ALL {
        assert!(switches.set(&log, id, true).is_err());
    }
    assert!(log.entries().unwrap().is_empty());
}

#[test]
fn a_changed_list_of_changes_cannot_write_just_anything() {
    let (switches, _dir, log) = fake(&[(DiagnosticData, 1)]);
    let step = Step::Privacy {
        policy: DiagnosticData,
        before: Some(99),
    };
    let id = log.record(Said::new("x", "x"), vec![step]).unwrap();
    assert!(put_back(&log, &switches, &id, true).is_err());
    assert_eq!(switches.values.get(DiagnosticData).unwrap(), Some(1));
}

#[test]
fn home_is_told_by_its_edition() {
    for edition in ["Core", "CoreN", "CoreSingleLanguage", "CoreCountrySpecific"] {
        assert!(is_home(edition));
    }
    for edition in [
        "Professional",
        "Enterprise",
        "Education",
        "ServerDatacenter",
    ] {
        assert!(!is_home(edition));
    }
}

/// Reads this computer, changes nothing.
#[test]
fn a_real_computer_can_be_asked() {
    let dir = tempfile::tempdir().unwrap();
    let log = ChangeLog::at(dir.path().join("changes.json"));
    let report = place().report(&log).unwrap();
    assert!(report.supported);
    assert_eq!(report.switches.len(), 3);
}

/// Writes to the registry, below a key of its own.
#[test]
#[ignore = "writes to the registry; CI only"]
fn real_values_go_and_come_back() {
    assert!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "this test changes the machine and only runs in CI"
    );
    const KEY: &str = r"Software\OdysyncTest-privacy";
    struct Clean;
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(KEY);
        }
    }
    let _clean = Clean;
    let part = |name: &str| {
        RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(format!(r"{KEY}\{name}"))
            .unwrap()
            .0
    };
    let (fake, _dir, log) = fake(&[]);
    let switches = Switches {
        values: Registry {
            machine: part("machine"),
            user: part("user"),
        },
        elevated: fake.elevated,
        home: fake.home,
        managed: fake.managed,
        own_session: fake.own_session,
    };
    let values = &switches.values;
    values.put(DiagnosticData, Some(3)).unwrap();
    // A neighbour in the same key is not touched.
    let (hive, path) = values.place(DiagnosticData);
    let key = hive.create_subkey(&path).unwrap().0;
    key.set_value("Neighbour", &"stays").unwrap();
    for id in PrivacyPolicy::ALL {
        let before = values.get(id).unwrap();
        switches.set(&log, id, true).unwrap();
        assert_eq!(values.get(id).unwrap(), Some(ON));
        switches.set(&log, id, false).unwrap();
        assert_eq!(values.get(id).unwrap(), before);
    }
    assert_eq!(key.get_value::<String, _>("Neighbour").unwrap(), "stays");
    key.set_value("AllowTelemetry", &"text").unwrap();
    assert!(values.get(DiagnosticData).is_err());
}

/// The three switches of this computer, from every state they can be found in.
#[test]
#[ignore = "writes to the registry; CI only"]
fn the_real_switches_go_and_come_back() {
    assert!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "this test changes the machine and only runs in CI"
    );
    struct Restore(Vec<(PrivacyPolicy, Option<u32>)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            for (id, value) in &self.0 {
                let _ = place().values.put(*id, *value);
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let log = ChangeLog::at(dir.path().join("changes.json"));
    let mut switches = place();
    println!("the user is signed in: {}", switches.own_session);
    // A service has nobody signed in, but the user is the same.
    switches.own_session = true;
    let all = PrivacyPolicy::ALL;
    let now = || all.map(|id| place().values.get(id).unwrap());
    let restore = Restore(all.into_iter().zip(now()).collect());
    println!("before: {:?}", restore.0);

    for id in all {
        let set = match id {
            DiagnosticData => 3,
            AdvertisingId | TailoredExperiences => 0,
        };
        for start in [None, Some(set)] {
            switches.values.put(id, start).unwrap();
            let before = now();
            switches.set(&log, id, true).unwrap();
            let report = switches.report(&log).unwrap();
            let switch = report.switches.iter().find(|s| s.id == id).unwrap();
            assert!(switch.on && switch.can_switch, "{switch:?}");
            // This one and no other.
            for ((other, value), was) in all.into_iter().zip(now()).zip(before) {
                assert_eq!(value, if other == id { Some(ON) } else { was });
            }
            switches.set(&log, id, false).unwrap();
            assert_eq!(now(), before, "{id:?} from {start:?}");
            assert!(!switches.look(&log, id).unwrap().0.on);
        }
    }
    let was: Vec<_> = restore.0.iter().map(|(_, value)| *value).collect();
    drop(restore);
    assert_eq!(now().to_vec(), was);
}

/// Every newer Windows lists "Cloud Authority" and others as if it were
/// enrolled. The test computers have them, and nobody manages those.
#[test]
fn what_windows_enrolls_itself_in_does_not_count() {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        assert!(!is_managed(&RegKey::predef(HKEY_LOCAL_MACHINE)));
    }
}
