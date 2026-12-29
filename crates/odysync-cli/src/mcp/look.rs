//! What only Windows has: folders a program left behind, who uses a file, the
//! privacy policies and the apps from the store.
//!
//! All of it only looks. Moving to the Recycle Bin, closing, switching and
//! removing take a person at the app, with or without `--allow-changes`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use odysync_auto::blocking::{self, Blocker, Limits};
use odysync_backends::privacy::{self, PrivacySwitch};
use odysync_backends::programs::leftovers::{self, Leftover, LeftoverReport, Leftovers};
use odysync_backends::{programs, windows_apps};
use serde_json::{Value, json};

use super::tools::{Answer, Found, PER_PAGE, from_last, is_local, keep};
use super::{Job, Server, locked};

/// Programs whose uninstalling is waited for. The oldest makes room.
const MOST: usize = 16;
/// Names suggested when there is no such program.
const SUGGESTED: usize = 5;

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}

// ── Folders left behind ─────────────────────────────────────────────────────

/// Programs that were asked about while they were still installed. What their
/// entries said is needed to tell afterwards which folders were theirs.
#[derive(Default)]
pub struct Watched {
    leftovers: Leftovers,
    /// By the key of the entry, with the name in lower case.
    names: Vec<(String, String)>,
}

#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// These entries have that name.
    Installed(Vec<String>),
    /// No longer in the list, but seen there before.
    Gone(Vec<String>),
    Unknown,
}

impl Watched {
    /// `installed` are the keys and names of what Windows lists.
    fn what_is(&self, name: &str, installed: &[(String, String)]) -> Asked {
        let name = name.to_lowercase();
        let keys = |list: &[(String, String)]| -> Vec<String> {
            let same = |(_, n): &&(String, String)| n.trim().to_lowercase() == name;
            list.iter().filter(same).map(|(k, _)| k.clone()).collect()
        };
        let there = keys(installed);
        if !there.is_empty() {
            return Asked::Installed(there);
        }
        let seen = keys(&self.names);
        if seen.is_empty() {
            Asked::Unknown
        } else {
            Asked::Gone(seen)
        }
    }

    fn note(&mut self, key: &str, name: &str) {
        self.names.retain(|(k, _)| k != key);
        if self.names.len() == MOST {
            self.names.remove(0);
        }
        self.names.push((key.into(), name.to_lowercase()));
    }

    fn look(&mut self, name: &str) -> Answer {
        let installed: Vec<(String, String)> = programs::installed_details()
            .into_iter()
            .map(|p| (p.key, p.name))
            .collect();
        match self.what_is(name, &installed) {
            Asked::Installed(keys) => {
                for key in keys {
                    let program = leftovers::remember(&key)
                        .ok_or("The entry of this program could not be read.")?;
                    // The search looks itself whether the entry is gone.
                    self.leftovers.was_removed(program);
                    self.note(&key, name);
                }
                Ok(json!({
                    "program": name,
                    "installed": true,
                    "next": "Nothing was searched. Ask again with the same name once the user has \
                             uninstalled it, while this server is still running.",
                }))
            }
            Asked::Gone(keys) => {
                let reports = keys.iter().map(|key| self.leftovers.find(key)).collect();
                show_folders(name, reports)
            }
            Asked::Unknown => Err(unknown(name, &installed)),
        }
    }
}

fn unknown(name: &str, installed: &[(String, String)]) -> String {
    let wanted = name.to_lowercase();
    let similar: Vec<&str> = installed
        .iter()
        .map(|(_, n)| n.as_str())
        .filter(|n| n.to_lowercase().contains(&wanted))
        .take(SUGGESTED)
        .collect();
    let similar = if similar.is_empty() {
        String::new()
    } else {
        format!(" Similar names: {}.", similar.join("; "))
    };
    format!(
        "{name:?} is not in the list of installed programs, and this server has not seen it there \
         before. Folders can only be told apart for a program that was asked about while it was \
         still installed.{similar}"
    )
}

fn show_folders(name: &str, reports: Vec<LeftoverReport>) -> Answer {
    let mut folders: Vec<Leftover> = Vec::new();
    for report in reports {
        if let Some(why) = report.problem {
            return Err(why.en);
        }
        for folder in report.folders {
            if !folders.iter().any(|f| f.path == folder.path) {
                folders.push(folder);
            }
        }
    }
    let items = folders.iter().take(PER_PAGE).map(|f| {
        json!({
            "path": f.path,
            "kind": f.kind,
            "bytes": f.bytes,
            "files": f.files,
            "newest_change": f.changed,
            "cautions": f.cautions.iter().map(|c| &c.en).collect::<Vec<_>>(),
            "cannot_be_removed_because": f.stays.as_ref().map(|s| &s.en),
        })
    });
    Ok(json!({
        "program": name,
        "installed": false,
        "total": folders.len(),
        "items": items.collect::<Vec<_>>(),
        "note": "Only folders with exactly the name of the program are found, so there may be more.",
    }))
}

pub async fn folders_of(server: &Server, program: &str) -> Answer {
    let name = program.trim().to_string();
    if name.is_empty() {
        return Err("Name the program as Windows lists it.".into());
    }
    let watched = Arc::clone(&server.watched);
    blocking(move || locked(&watched).look(&name)).await?
}

// ── Who uses a file ─────────────────────────────────────────────────────────

pub async fn who_uses(server: &Server, path: PathBuf, page: usize, job: &Job) -> Answer {
    if !is_local(&path) {
        return Err("The path must be the full path of a file or folder on this machine.".into());
    }
    let what = format!("who uses {path:?}");
    if let Some(answer) = from_last(server, &what, page) {
        return answer;
    }
    let stop = job.cancel.flag();
    // The search holds on to the processes it found. That ends here: nobody
    // is going to be closed.
    let found = blocking(move || {
        blocking::find(&path, Limits::default(), &stop).map(|search| search.found)
    })
    .await?
    .map_err(|e| e.said().en)?;
    let below = found.folder.then_some(found.path.as_path());
    let items = found.programs.iter().map(|p| show_user(p, below)).collect();
    let about = json!({
        "is_folder": found.folder,
        "looked_at": found.checked,
        "not_readable": found.unchecked,
        "complete": found.complete,
    });
    keep(server, Found::new(what, about, items, PER_PAGE), page)
}

/// `below` is the folder that was asked about. Whoever asked knows where it
/// is, so files are named from there on.
fn show_user(program: &Blocker, below: Option<&Path>) -> Value {
    let mut item = json!({
        "name": program.name,
        "kind": program.kind,
        "processes": program.processes,
        "app_can_ask_it_to_close": program.can_close,
    });
    if let Some(why) = &program.why {
        item["why_not"] = why.en.clone().into();
    }
    if let Some(folder) = below {
        let files = program.files.iter().map(|f| match f.strip_prefix(folder) {
            Ok(rest) if rest.as_os_str().is_empty() => Path::new("."),
            Ok(rest) => rest,
            Err(_) => f,
        });
        item["files"] = json!(files.collect::<Vec<_>>());
        item["file_count"] = program.file_count.into();
    }
    item
}

// ── Privacy ─────────────────────────────────────────────────────────────────

pub async fn privacy_settings() -> Answer {
    let report = privacy::switches().await.map_err(|e| e.said().en)?;
    Ok(json!({
        "items": report.switches.iter().map(show_switch).collect::<Vec<_>>(),
        "note": "Only the policies are read. Where one is not set, the user may still have \
                 switched the same thing off in the settings of Windows.",
    }))
}

fn show_switch(switch: &PrivacySwitch) -> Value {
    let unreadable = switch
        .why
        .as_ref()
        .is_some_and(|w| w.id == "privacy.unreadable");
    json!({
        "setting": switch.id,
        "restricted_by_policy": (!unreadable).then_some(switch.on),
        "app_can_switch_it": switch.can_switch,
        "why_not": switch.why.as_ref().map(|w| &w.en),
    })
}

// ── Apps ────────────────────────────────────────────────────────────────────

pub async fn windows_apps(server: &Server, page: usize) -> Answer {
    const WHAT: &str = "windows apps";
    if let Some(answer) = from_last(server, WHAT, page) {
        return answer;
    }
    let apps = blocking(windows_apps::list).await?.map_err(|why| why.en)?;
    let items = apps.iter().map(|app| {
        json!({
            "name": app.name,
            "publisher": app.publisher,
            "version": app.version,
            "installed_on": app.installed_on,
            "from_store": app.from_store,
        })
    });
    let found = Found::new(WHAT.into(), json!({}), items.collect(), PER_PAGE);
    keep(server, found, page)
}

#[cfg(test)]
mod tests {
    use odysync_auto::blocking::Kind;
    use odysync_backends::programs::leftovers::LeftoverKind;
    use odysync_core::Said;
    use odysync_core::changes::PrivacyPolicy;

    use super::*;

    fn entries(list: &[(&str, &str)]) -> Vec<(String, String)> {
        let owned = |(k, n): &(&str, &str)| (k.to_string(), n.to_string());
        list.iter().map(owned).collect()
    }

    #[test]
    fn folders_are_only_searched_for_a_program_seen_before_it_went() {
        let mut watched = Watched::default();
        let there = entries(&[(r"user\Zed", "Zed"), (r"machine\Vlc", "VLC media player")]);
        let zed = vec![r"user\Zed".to_string()];
        assert_eq!(watched.what_is("Zed", &[]), Asked::Unknown);
        assert_eq!(watched.what_is("vlc", &there), Asked::Unknown);
        assert_eq!(
            watched.what_is("zed", &there),
            Asked::Installed(zed.clone())
        );
        watched.note(r"user\Zed", "Zed");
        assert_eq!(
            watched.what_is("ZED", &there[1..]),
            Asked::Gone(zed.clone())
        );
        // It came back.
        assert_eq!(watched.what_is("Zed", &there), Asked::Installed(zed));

        let why = unknown("vlc", &there);
        assert!(
            why.contains("VLC media player") && !why.contains("Zed"),
            "{why}"
        );
    }

    #[test]
    fn only_a_few_programs_are_waited_for() {
        let mut watched = Watched::default();
        for i in 0..=MOST {
            watched.note(&format!("user\\{i}"), &format!("App {i}"));
            watched.note(&format!("user\\{i}"), &format!("App {i}"));
        }
        assert_eq!(watched.names.len(), MOST);
        assert_eq!(watched.what_is("App 0", &[]), Asked::Unknown);
        assert_ne!(watched.what_is("App 1", &[]), Asked::Unknown);
    }

    #[test]
    fn a_folder_comes_with_what_speaks_against_removing_it() {
        let folder = Leftover {
            id: 7,
            path: r"C:\Apps\Zed".into(),
            kind: LeftoverKind::Data,
            bytes: 2,
            files: 1,
            changed: None,
            cautions: vec![Said::new("leftover.caution.own", "your own files")],
            stays: Some(Said::new("leftover.stays.running", "it runs")),
        };
        let report = LeftoverReport {
            name: "Zed".into(),
            folders: vec![folder],
            problem: None,
        };
        let shown = show_folders("Zed", vec![report.clone(), report.clone()]).unwrap();
        assert_eq!(shown["total"], 1, "the same folder is listed once");
        let item = &shown["items"][0];
        assert_eq!(item["cautions"], json!(["your own files"]));
        assert_eq!(item["cannot_be_removed_because"], "it runs");
        assert!(item.get("id").is_none());

        let problem = LeftoverReport {
            problem: Some(Said::new("leftover.stillThere", "still there")),
            ..LeftoverReport::default()
        };
        let mixed = show_folders("Zed", vec![report, problem]);
        assert_eq!(mixed.unwrap_err(), "still there");
    }

    #[test]
    fn files_are_named_from_the_folder_on_and_programs_without_their_path() {
        let program = Blocker {
            number: 3,
            name: "Zed".into(),
            exe: Some(r"C:\Users\somebody\zed.exe".into()),
            kind: Kind::Program,
            processes: 2,
            files: vec![r"C:\Work".into(), r"C:\Work\a\b.txt".into()],
            file_count: 9,
            can_close: false,
            why: Some(Said::new("openProgram.noWindow", "no window")),
        };
        let shown = show_user(&program, Some(Path::new(r"C:\Work")));
        assert_eq!(shown["files"], json!([".", r"a\b.txt"]));
        assert_eq!(
            (&shown["file_count"], &shown["why_not"]),
            (&json!(9), &json!("no window"))
        );
        assert!(!shown.to_string().contains("somebody"));
        assert!(shown.get("number").is_none());
        // The one file is what was asked about.
        assert!(show_user(&program, None).get("files").is_none());
    }

    #[test]
    fn a_policy_that_cannot_be_read_is_not_called_off() {
        let switch = |why: &str| PrivacySwitch {
            id: PrivacyPolicy::AdvertisingId,
            on: false,
            can_switch: false,
            needs_admin: false,
            why: Some(Said::new(why, "why")),
        };
        let shown = show_switch(&switch("privacy.home"));
        assert_eq!(shown["setting"], "advertising_id");
        assert_eq!(shown["restricted_by_policy"], false);
        let shown = show_switch(&switch("privacy.unreadable"));
        assert!(shown["restricted_by_policy"].is_null());
    }
}
