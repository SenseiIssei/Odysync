//! What a run says when it is over, and once more after a restart.
//!
//! A Windows notification stays in the notification centre, so no process waits
//! for somebody to come back. It carries the app's own id, the one its shortcut
//! in the start menu has. The sentences come from the files the tray uses, and
//! only the language in use is unpacked.

use std::collections::BTreeMap;

use anyhow::Result;
use jiff::Timestamp;
use odysync_backends::full_drives::FullDrive;
use odysync_core::config::Config;
use odysync_core::language;

use crate::moment::End;
use crate::run::Options;
use crate::store::{AutoReport, Store};

/// A new language needs its line here as well as in the app's `texts.rs`.
const FILES: &[(&str, &str)] = &[
    (
        "en",
        include_str!("../../../apps/gui/src-tauri/lang/en.json"),
    ),
    (
        "ar",
        include_str!("../../../apps/gui/src-tauri/lang/ar.json"),
    ),
    (
        "bg",
        include_str!("../../../apps/gui/src-tauri/lang/bg.json"),
    ),
    (
        "bn",
        include_str!("../../../apps/gui/src-tauri/lang/bn.json"),
    ),
    (
        "ca",
        include_str!("../../../apps/gui/src-tauri/lang/ca.json"),
    ),
    (
        "cs",
        include_str!("../../../apps/gui/src-tauri/lang/cs.json"),
    ),
    (
        "da",
        include_str!("../../../apps/gui/src-tauri/lang/da.json"),
    ),
    (
        "de",
        include_str!("../../../apps/gui/src-tauri/lang/de.json"),
    ),
    (
        "el",
        include_str!("../../../apps/gui/src-tauri/lang/el.json"),
    ),
    (
        "es",
        include_str!("../../../apps/gui/src-tauri/lang/es.json"),
    ),
    (
        "et",
        include_str!("../../../apps/gui/src-tauri/lang/et.json"),
    ),
    (
        "fa",
        include_str!("../../../apps/gui/src-tauri/lang/fa.json"),
    ),
    (
        "fi",
        include_str!("../../../apps/gui/src-tauri/lang/fi.json"),
    ),
    (
        "fil",
        include_str!("../../../apps/gui/src-tauri/lang/fil.json"),
    ),
    (
        "fr",
        include_str!("../../../apps/gui/src-tauri/lang/fr.json"),
    ),
    (
        "he",
        include_str!("../../../apps/gui/src-tauri/lang/he.json"),
    ),
    (
        "hi",
        include_str!("../../../apps/gui/src-tauri/lang/hi.json"),
    ),
    (
        "hr",
        include_str!("../../../apps/gui/src-tauri/lang/hr.json"),
    ),
    (
        "hu",
        include_str!("../../../apps/gui/src-tauri/lang/hu.json"),
    ),
    (
        "id",
        include_str!("../../../apps/gui/src-tauri/lang/id.json"),
    ),
    (
        "it",
        include_str!("../../../apps/gui/src-tauri/lang/it.json"),
    ),
    (
        "ja",
        include_str!("../../../apps/gui/src-tauri/lang/ja.json"),
    ),
    (
        "ko",
        include_str!("../../../apps/gui/src-tauri/lang/ko.json"),
    ),
    (
        "lt",
        include_str!("../../../apps/gui/src-tauri/lang/lt.json"),
    ),
    (
        "lv",
        include_str!("../../../apps/gui/src-tauri/lang/lv.json"),
    ),
    (
        "mr",
        include_str!("../../../apps/gui/src-tauri/lang/mr.json"),
    ),
    (
        "ms",
        include_str!("../../../apps/gui/src-tauri/lang/ms.json"),
    ),
    (
        "nb",
        include_str!("../../../apps/gui/src-tauri/lang/nb.json"),
    ),
    (
        "nl",
        include_str!("../../../apps/gui/src-tauri/lang/nl.json"),
    ),
    (
        "pl",
        include_str!("../../../apps/gui/src-tauri/lang/pl.json"),
    ),
    (
        "pt-BR",
        include_str!("../../../apps/gui/src-tauri/lang/pt-BR.json"),
    ),
    (
        "pt-PT",
        include_str!("../../../apps/gui/src-tauri/lang/pt-PT.json"),
    ),
    (
        "ro",
        include_str!("../../../apps/gui/src-tauri/lang/ro.json"),
    ),
    (
        "ru",
        include_str!("../../../apps/gui/src-tauri/lang/ru.json"),
    ),
    (
        "sk",
        include_str!("../../../apps/gui/src-tauri/lang/sk.json"),
    ),
    (
        "sl",
        include_str!("../../../apps/gui/src-tauri/lang/sl.json"),
    ),
    (
        "sr-Cyrl",
        include_str!("../../../apps/gui/src-tauri/lang/sr-Cyrl.json"),
    ),
    (
        "sr-Latn",
        include_str!("../../../apps/gui/src-tauri/lang/sr-Latn.json"),
    ),
    (
        "sv",
        include_str!("../../../apps/gui/src-tauri/lang/sv.json"),
    ),
    (
        "ta",
        include_str!("../../../apps/gui/src-tauri/lang/ta.json"),
    ),
    (
        "te",
        include_str!("../../../apps/gui/src-tauri/lang/te.json"),
    ),
    (
        "th",
        include_str!("../../../apps/gui/src-tauri/lang/th.json"),
    ),
    (
        "tr",
        include_str!("../../../apps/gui/src-tauri/lang/tr.json"),
    ),
    (
        "uk",
        include_str!("../../../apps/gui/src-tauri/lang/uk.json"),
    ),
    (
        "ur",
        include_str!("../../../apps/gui/src-tauri/lang/ur.json"),
    ),
    (
        "vi",
        include_str!("../../../apps/gui/src-tauri/lang/vi.json"),
    ),
    (
        "zh-Hans",
        include_str!("../../../apps/gui/src-tauri/lang/zh-Hans.json"),
    ),
    (
        "zh-Hant",
        include_str!("../../../apps/gui/src-tauri/lang/zh-Hant.json"),
    ),
];

/// Clearing less than this is no reason to disturb anybody by itself.
const WORTH_TELLING: u64 = 500 * 1024 * 1024;

struct Texts {
    language: &'static str,
    messages: BTreeMap<String, String>,
}

impl Texts {
    fn load(chosen: Option<&str>) -> Self {
        let system = if chosen.is_some_and(|c| FILES.iter().any(|(tag, _)| *tag == c)) {
            Vec::new()
        } else {
            language::system()
        };
        let offered: Vec<&'static str> = FILES.iter().map(|(tag, _)| *tag).collect();
        let language = language::resolve(chosen, &system, &offered);
        let file = FILES
            .iter()
            .find(|(t, _)| *t == language)
            .map_or("{}", |f| f.1);
        Self {
            language,
            messages: serde_json::from_str(file).unwrap_or_default(),
        }
    }

    fn get(&self, key: &str) -> String {
        self.messages
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    fn count(&self, key: &str, n: usize) -> String {
        let form = format!("{key}.{}", language::plural(self.language, n));
        self.get(&form).replace("{n}", &n.to_string())
    }
}

/// Whether a run that nobody asked for has something to say. What failed
/// yesterday and failed again is in the report, not on the screen every day.
fn is_news(report: &AutoReport, before: Option<&AutoReport>) -> bool {
    let known = |name: &str| before.is_some_and(|b| b.failed.iter().any(|f| f.name == name));
    !report.dry_run
        && (!report.updated.is_empty()
            || report.reclaimed_bytes >= WORTH_TELLING
            || report.failed.iter().any(|f| !known(&f.name)))
}

/// Drives that no earlier report has as full as they are now. One that stays
/// full, or keeps crossing the line, is told once and not after every run.
fn newly_full<'a>(report: &'a AutoReport, earlier: &[AutoReport]) -> Vec<&'a FullDrive> {
    let known = |drive: &FullDrive| {
        earlier
            .iter()
            .filter(|run| !run.dry_run)
            .flat_map(|run| &run.full_drives)
            .any(|then| then.path == drive.path && then.level >= drive.level)
    };
    let drives = report.full_drives.iter();
    drives.filter(|drive| !known(drive)).collect()
}

/// A restart matters to somebody whose programs were just updated. Windows may
/// also be waiting for one because of something else.
fn needs_restart(report: &AutoReport) -> bool {
    !report.dry_run && report.reboot_required && !report.updated.is_empty()
}

/// One whole sentence per line: languages join sentences differently.
fn sentences(
    texts: &Texts,
    report: &AutoReport,
    full: &[&FullDrive],
    size: &dyn Fn(u64) -> String,
) -> String {
    let mut lines = Vec::new();
    if report.end != End::Complete {
        // The names of `End` are its ids.
        let end = serde_json::to_value(report.end).unwrap_or_default();
        lines.push(texts.get(&format!("care.end.{}", end.as_str().unwrap_or_default())));
    }
    if !report.updated.is_empty() {
        lines.push(texts.count("installed", report.updated.len()));
    }
    if !report.failed.is_empty() {
        lines.push(texts.count("failed", report.failed.len()));
    }
    if lines.is_empty() {
        lines.push(texts.get("nothing"));
    }
    if needs_restart(report) {
        lines.push(texts.get("restart"));
    }
    if report.reclaimed_bytes > 0 {
        let freed = size(report.reclaimed_bytes);
        lines.push(texts.get("care.freed").replace("{size}", &freed));
    }
    let open: Vec<_> = report
        .waiting
        .iter()
        .filter(|w| w.reason.id == "apply.running")
        .collect();
    match open.as_slice() {
        [] => {}
        [one] => lines.push(texts.get("care.openOne").replace("{name}", &one.name)),
        more => lines.push(texts.count("care.open", more.len())),
    }
    for drive in full {
        let name = drive.path.to_string_lossy();
        let line = texts
            .get("care.fullDrive")
            .replace("{drive}", name.trim_end_matches('\\'))
            .replace("{size}", &size(drive.free_bytes));
        lines.push(line);
    }
    lines.join("\n")
}

/// Say what the run did, if it is worth it, and arrange for the word after the
/// restart. Nothing here can make the run fail.
pub fn after_run(options: &Options, report: &AutoReport) -> Result<()> {
    if options.dry_run {
        return Ok(());
    }
    let (config, store) = crate::run::config_and_store(options)?;
    let config = config.unwrap_or_default();
    if !config.notifications {
        return Ok(());
    }
    if needs_restart(report) {
        on_this_computer::remember_restart()?;
    }
    // The first one is this run.
    let runs = store.log().runs;
    let earlier = runs.get(1..).unwrap_or_default();
    let full = if options.now {
        report.full_drives.iter().collect()
    } else {
        newly_full(report, earlier)
    };
    let is_news = !full.is_empty() || is_news(report, earlier.first());
    if !options.silent && (options.now || is_news) {
        let texts = Texts::load(config.language.as_deref());
        let body = sentences(&texts, report, &full, &on_this_computer::size);
        on_this_computer::show(&body)?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum AtSignIn {
    Nothing,
    /// Signed out and in again. The restart is still to come.
    Later,
    Tell,
}

fn at_sign_in(runs: &[AutoReport], booted: Timestamp, still_pending: bool) -> AtSignIn {
    match runs.iter().find(|r| needs_restart(r)) {
        Some(run) if run.finished >= booted => AtSignIn::Later,
        Some(_) if !still_pending => AtSignIn::Tell,
        _ => AtSignIn::Nothing,
    }
}

/// The first sign-in after a run that needed a restart.
pub fn after_restart() -> Result<()> {
    let config = Config::load(&Config::default_path()?)?;
    if !config.notifications {
        return Ok(());
    }
    let file = Config::default_path()?;
    let store = Store::at(file.parent().unwrap_or(&file));
    let pending = odysync_core::platform::reboot_pending();
    match at_sign_in(&store.log().runs, on_this_computer::booted(), pending) {
        AtSignIn::Nothing => Ok(()),
        AtSignIn::Later => on_this_computer::remember_restart(),
        AtSignIn::Tell => {
            let texts = Texts::load(config.language.as_deref());
            on_this_computer::show(&texts.get("care.restarted"))
        }
    }
}

/// Before the program is uninstalled.
pub fn forget_restart() {
    on_this_computer::forget_restart();
}

#[cfg(any(windows, test))]
fn toast_xml(title: &str, body: &str) -> String {
    let escape = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .map(|c| match c {
                '&' => "&amp;".into(),
                '<' => "&lt;".into(),
                '>' => "&gt;".into(),
                c => c.to_string(),
            })
            .collect()
    };
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>\
         </binding></visual></toast>",
        escape(title),
        escape(body)
    )
}

#[cfg(windows)]
mod on_this_computer {
    use std::sync::Once;

    use anyhow::{Result, ensure};
    use jiff::{SignedDuration, Timestamp};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::Win32::System::Com::CoIncrementMTAUsage;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::UI::Shell::{
        SFBS_FLAGS_ROUND_TO_NEAREST_DISPLAYED_DIGIT, StrFormatByteSizeEx,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    /// The app's `identifier`. The setup gives it to the start menu shortcut,
    /// and Windows shows notifications only under an id it knows from there.
    pub const APP_ID: &str = "com.senseiissei.odysync";

    /// Windows removes the entry itself before it starts what it names.
    const RUN_ONCE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\RunOnce");
    const ENTRY: PCWSTR = w!("OdysyncAfterRestart");

    /// Windows ignores longer ones.
    const LONGEST_COMMAND: usize = 260;

    /// An empty document, and COM kept running for it.
    ///
    /// This thread does not enter COM itself. It would get along with what
    /// another one entered, for example to ask the task scheduler, and lose
    /// the ground under its objects the moment that one leaves.
    pub fn document() -> Result<XmlDocument> {
        static KEPT: Once = Once::new();
        KEPT.call_once(|| {
            // SAFETY: no arguments. Never given back: it lasts as long as the
            // program. If it fails, `new` below does as well.
            let _ = unsafe { CoIncrementMTAUsage() };
        });
        Ok(XmlDocument::new()?)
    }

    pub fn show(body: &str) -> Result<()> {
        let xml = document()?;
        xml.LoadXml(&HSTRING::from(super::toast_xml("Odysync", body)))?;
        let toast = ToastNotification::CreateToastNotification(&xml)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?
            .Show(&toast)?;
        Ok(())
    }

    /// "1,20 GB", written as this Windows writes it.
    pub fn size(bytes: u64) -> String {
        let mut buffer = [0u16; 32];
        // SAFETY: the buffer is passed with its length.
        let done = unsafe {
            StrFormatByteSizeEx(
                bytes,
                SFBS_FLAGS_ROUND_TO_NEAREST_DISPLAYED_DIGIT,
                &mut buffer,
            )
        };
        let end = buffer.iter().position(|c| *c == 0).unwrap_or(0);
        match done {
            Ok(()) => String::from_utf16_lossy(&buffer[..end]),
            Err(_) => format!("{} MB", bytes / (1024 * 1024)),
        }
    }

    pub fn booted() -> Timestamp {
        // SAFETY: no arguments, cannot fail.
        let up = unsafe { GetTickCount64() };
        let up = SignedDuration::from_millis(i64::try_from(up).unwrap_or(i64::MAX));
        Timestamp::now()
            .checked_sub(up)
            .unwrap_or(Timestamp::UNIX_EPOCH)
    }

    pub fn command(program: &std::path::Path) -> Result<String> {
        let command = format!("\"{}\" --after-restart", program.display());
        ensure!(
            command.encode_utf16().count() <= LONGEST_COMMAND,
            "the program's path is too long to be started after a restart"
        );
        Ok(command)
    }

    pub fn remember_restart() -> Result<()> {
        let command = HSTRING::from(command(&std::env::current_exe()?)?);
        let bytes = u32::try_from((command.len() + 1) * 2)?;
        // SAFETY: an `HSTRING` ends with a zero that `len` does not count.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_ONCE,
                ENTRY,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                bytes,
            )
        }
        .ok()?;
        Ok(())
    }

    pub fn forget_restart() {
        // SAFETY: constant names. Usually there is nothing to delete.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_ONCE, ENTRY) };
    }
}

/// Unattended care has a program of its own only on Windows so far.
#[cfg(not(windows))]
mod on_this_computer {
    use anyhow::Result;
    use jiff::Timestamp;

    pub fn show(_body: &str) -> Result<()> {
        Ok(())
    }

    pub fn size(bytes: u64) -> String {
        format!("{} MB", bytes / (1024 * 1024))
    }

    pub fn booted() -> Timestamp {
        Timestamp::UNIX_EPOCH
    }

    pub fn remember_restart() -> Result<()> {
        Ok(())
    }

    pub fn forget_restart() {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Left, Reason, Updated};
    use odysync_backends::full_drives::FullLevel;
    use std::collections::BTreeSet;

    fn left(name: &str, id: &str) -> Left {
        Left {
            name: name.into(),
            reason: Reason {
                id: id.into(),
                args: BTreeMap::new(),
            },
        }
    }

    fn report(updated: usize) -> AutoReport {
        let now = Timestamp::now();
        AutoReport {
            started: now,
            finished: now,
            end: End::Complete,
            dry_run: false,
            updated: (0..updated)
                .map(|n| Updated {
                    name: format!("App {n}"),
                    from: "1".into(),
                    to: "2".into(),
                })
                .collect(),
            waiting: Vec::new(),
            failed: Vec::new(),
            unreachable: Vec::new(),
            reclaimed_bytes: 0,
            reboot_required: false,
            full_drives: Vec::new(),
        }
    }

    fn said(language: &str, report: &AutoReport) -> String {
        let full: Vec<_> = report.full_drives.iter().collect();
        sentences(&Texts::load(Some(language)), report, &full, &|_| {
            "1,2 GB".into()
        })
    }

    #[test]
    fn a_run_is_summed_up_in_the_chosen_language() {
        let mut run = report(3);
        run.reclaimed_bytes = 1;
        run.reboot_required = true;
        run.waiting = vec![
            left("Firefox", "apply.running"),
            left("Git", "reason.admin"),
        ];
        assert_eq!(
            said("de", &run),
            "3 Updates installiert.\nZum Abschließen ist ein Neustart nötig.\n\
             1,2 GB frei gemacht.\nFirefox wartet, weil es geöffnet ist."
        );
        run.waiting.push(left("Gimp", "apply.running"));
        assert!(said("en", &run).ends_with("2 updates are waiting for open programs."));
    }

    #[test]
    fn somebody_who_asked_is_told_why_nothing_happened() {
        assert_eq!(said("en", &report(0)), "Nothing was installed.");
        let mut run = report(0);
        run.end = End::Battery;
        assert_eq!(
            said("en", &run),
            "Automatic care stopped: the computer runs on battery or saves energy."
        );
    }

    fn full(path: &str, level: FullLevel) -> FullDrive {
        FullDrive {
            path: path.into(),
            system: false,
            level,
            free_bytes: 1,
            total_bytes: 2,
        }
    }

    #[test]
    fn a_full_drive_is_told_once_and_again_when_it_gets_worse() {
        use FullLevel::{Critical, Low};
        let run = |drives: &[FullDrive]| AutoReport {
            full_drives: drives.to_vec(),
            ..report(0)
        };
        let now = run(&[full(r"C:\", Low), full(r"D:\", Low)]);
        assert_eq!(newly_full(&now, &[]).len(), 2);
        // Also when it had room for a run in between.
        let earlier = [run(&[]), run(&[full(r"D:\", Low)])];
        assert_eq!(newly_full(&now, &earlier), [&now.full_drives[0]]);
        assert!(newly_full(&now, std::slice::from_ref(&now)).is_empty());

        let worse = run(&[full(r"C:\", Critical)]);
        assert_eq!(newly_full(&worse, std::slice::from_ref(&now)).len(), 1);
        assert!(newly_full(&now, &[worse, now.clone()]).is_empty());
        // Nobody was told about that one.
        let mut dry = now.clone();
        dry.dry_run = true;
        assert_eq!(newly_full(&now, &[dry]).len(), 2);

        let text = said("de", &run(&[full(r"C:\", Low)]));
        assert!(
            text.ends_with("\nC: ist fast voll: noch 1,2 GB frei."),
            "{text}"
        );
    }

    #[test]
    fn only_what_is_new_disturbs() {
        assert!(!is_news(&report(0), None));
        assert!(is_news(&report(1), None));

        let mut cleaned = report(0);
        cleaned.reclaimed_bytes = WORTH_TELLING - 1;
        assert!(!is_news(&cleaned, None));
        cleaned.reclaimed_bytes += 1;
        assert!(is_news(&cleaned, None));

        let mut failed = report(0);
        failed.failed = vec![left("A", "signature.changed")];
        assert!(is_news(&failed, None));
        assert!(!is_news(&failed, Some(&failed)), "the same as yesterday");
        failed.dry_run = true;
        assert!(!is_news(&failed, None));
    }

    #[test]
    fn a_restart_is_told_once_it_has_happened() {
        let hour = jiff::SignedDuration::from_hours(1);
        let mut run = report(1);
        run.reboot_required = true;
        let (before, after) = (run.finished - hour, run.finished + hour);
        let runs = [report(0), run];
        assert_eq!(at_sign_in(&runs, after, false), AtSignIn::Tell);
        assert_eq!(at_sign_in(&runs, before, true), AtSignIn::Later);
        assert_eq!(at_sign_in(&runs, after, true), AtSignIn::Nothing);
        // Windows wanted a restart, but not because of this run.
        let mut idle = report(0);
        idle.reboot_required = true;
        assert_eq!(at_sign_in(&[idle], after, false), AtSignIn::Nothing);
    }

    /// Every language says how each run can end, and has the plural forms it
    /// needs. That the files have the same keys is tested where they live.
    #[test]
    fn every_language_can_say_everything() {
        for (tag, _) in FILES {
            let texts = Texts::load(Some(tag));
            assert_eq!(texts.language, *tag);
            let forms: BTreeSet<_> = (0..200).map(|n| language::plural(tag, n)).collect();
            for form in forms {
                for key in ["installed", "failed", "care.open"] {
                    let key = format!("{key}.{form}");
                    assert!(texts.messages.contains_key(&key), "{tag}: {key}");
                }
            }
            for end in [
                End::NotDue,
                End::Paused,
                End::Battery,
                End::Fullscreen,
                End::Metered,
                End::UserReturned,
                End::Busy,
                End::Offline,
                End::SettingsUnreadable,
            ] {
                let mut run = report(0);
                run.end = end;
                assert!(!said(tag, &run).contains("care."), "{tag}: {end:?}");
            }
            for key in [
                "care.restarted",
                "care.freed",
                "care.openOne",
                "care.fullDrive",
                "restart",
            ] {
                assert_ne!(texts.get(key), key, "{tag}");
            }
        }
        // As many as the tray knows.
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/gui/src-tauri/lang");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), FILES.len());
    }

    #[test]
    fn a_name_cannot_break_the_notification() {
        let xml = toast_xml("Odysync", "A <b> & C\u{7}\nD");
        assert!(xml.contains("<text>A &lt;b&gt; &amp; C\nD</text>"), "{xml}");
    }

    #[cfg(windows)]
    #[test]
    fn windows_understands_what_it_is_given() {
        let config = include_str!("../../../apps/gui/src-tauri/tauri.conf.json");
        let config: serde_json::Value = serde_json::from_str(config).unwrap();
        assert_eq!(config["identifier"], on_this_computer::APP_ID);

        let xml = on_this_computer::document().unwrap();
        let text = toast_xml("Odysync", "A & B");
        xml.LoadXml(&windows::core::HSTRING::from(text)).unwrap();

        let size = on_this_computer::size(1024 * 1024 * 1024);
        assert!(size.starts_with('1') && size.ends_with("GB"), "{size}");
        assert!(on_this_computer::booted() < Timestamp::now());

        let program = std::path::Path::new(r"C:\Program Files\Odysync\odysync-background.exe");
        assert_eq!(
            on_this_computer::command(program).unwrap(),
            r#""C:\Program Files\Odysync\odysync-background.exe" --after-restart"#
        );
        assert!(on_this_computer::command(&program.join("x".repeat(260))).is_err());
    }

    /// Without COM of its own the notification used that of whoever was there,
    /// and the program crashed when that one left.
    #[cfg(windows)]
    #[test]
    fn a_notification_outlives_the_com_of_another_thread() {
        use std::sync::mpsc::channel;
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

        let (entered, is_entered) = channel();
        let (leave, may_leave) = channel::<()>();
        let other = std::thread::spawn(move || {
            // SAFETY: left as often as entered, and nothing is used in between.
            unsafe {
                let ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                entered.send(ok).unwrap();
                may_leave.recv().unwrap();
                if ok {
                    CoUninitialize();
                }
            }
        });
        assert!(is_entered.recv().unwrap());
        let xml = on_this_computer::document().unwrap();
        leave.send(()).unwrap();
        other.join().unwrap();
        let text = windows::core::HSTRING::from(toast_xml("Odysync", "A"));
        xml.LoadXml(&text).unwrap();
        on_this_computer::document()
            .unwrap()
            .LoadXml(&text)
            .unwrap();
    }

    /// Shows a real notification and writes a real entry, so only where that
    /// disturbs nobody and Odysync is installed.
    #[cfg(windows)]
    #[test]
    #[ignore = "shows a notification and writes to the registry"]
    fn a_real_notification_and_a_real_entry() {
        on_this_computer::show("Test").unwrap();
        on_this_computer::remember_restart().unwrap();
        on_this_computer::forget_restart();
    }
}
