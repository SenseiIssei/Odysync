//! Who updates a program that no source of Odysync knows.
//!
//! Most of them do it themselves, and calling those forgotten would be wrong.
//! Only what lies there counts: a launcher in the uninstall command, or the
//! files of a known updater next to the program. That it is switched on is not
//! said, as nobody can see that from outside.

// Only Windows has the entries this reads; the rules are tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Updater {
    Steam,
    Ubisoft,
    BattleNet,
    /// Click-to-Run, which Microsoft 365 and Office bring along.
    Office,
    /// An updater of its own.
    Itself,
}

/// What lies in the folder of a program with an updater of its own. All files
/// of a line have to be there.
const TRACES: &[&[&str]] = &[
    // electron-updater
    &["resources/app-update.yml"],
    &["WinSparkle.dll"],
    // Mozilla
    &["updater.exe", "update-settings.ini"],
];

/// `command` is the uninstall command, `folder` where the program lies.
pub(super) fn updater(
    command: Option<&str>,
    folder: Option<&Path>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<Updater> {
    let command = command.unwrap_or_default().to_ascii_lowercase();
    let known = [
        ("steam://uninstall/", Updater::Steam),
        ("uplay://uninstall/", Updater::Ubisoft),
        (r"\blizzard uninstaller.exe", Updater::BattleNet),
        (r"\officeclicktorun.exe", Updater::Office),
        // Squirrel
        (r"\update.exe --uninstall", Updater::Itself),
        (r#"\update.exe" --uninstall"#, Updater::Itself),
    ];
    if let Some((_, by)) = known.iter().find(|(part, _)| command.contains(part)) {
        return Some(*by);
    }
    // Not on a server, which may take its time to say no.
    let folder = folder.filter(|f| f.is_absolute() && !f.starts_with(r"\\"))?;
    TRACES
        .iter()
        .any(|files| files.iter().all(|f| is_file(&folder.join(f))))
        .then_some(Updater::Itself)
}

/// A page on the web and nothing else. It comes from an entry that any program
/// can write, and ends up in a command line.
pub(super) fn page(address: &str) -> Option<String> {
    let address = address.trim();
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let plain_host = host.contains('.')
        && !host.starts_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    let plain = address
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._~:/?#=&%+".contains(c));
    (plain_host && plain && address.len() <= 500).then(|| address.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by(command: &str) -> Option<Updater> {
        updater(Some(command), None, &|_| false)
    }

    #[test]
    fn launchers_are_known_by_their_uninstall_command() {
        let steam = r#""C:\Program Files (x86)\Steam\steam.exe" steam://uninstall/431960"#;
        assert_eq!(by(steam), Some(Updater::Steam));
        let office = r#""C:\Program Files\Common Files\Microsoft Shared\ClickToRun\OfficeClickToRun.exe" scenario=install"#;
        assert_eq!(by(office), Some(Updater::Office));
        let squirrel = r"C:\Users\me\AppData\Local\Chat\Update.exe --uninstall";
        assert_eq!(by(squirrel), Some(Updater::Itself));
        // Somebody's Update.exe that does something else.
        assert_eq!(by(r"C:\Tool\Update.exe /remove"), None);
        assert_eq!(by(r"C:\Tool\unins000.exe"), None);
    }

    #[test]
    fn an_updater_next_to_the_program_counts_only_when_it_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let look = || updater(None, Some(dir.path()), &|p| p.is_file());
        assert_eq!(look(), None);
        std::fs::write(dir.path().join("updater.exe"), "").unwrap();
        assert_eq!(look(), None);
        std::fs::write(dir.path().join("update-settings.ini"), "").unwrap();
        assert_eq!(look(), Some(Updater::Itself));
        // A folder that is not a full path would be looked for anywhere.
        assert_eq!(updater(None, Some(Path::new("app")), &|_| true), None);
    }

    #[test]
    fn only_a_page_on_the_web_is_opened() {
        for good in [
            "https://www.example.org",
            "http://example.org/app?id=1&x=2#new",
            " https://example.org/a%20b ",
        ] {
            assert_eq!(page(good).as_deref(), Some(good.trim()));
        }
        for bad in [
            "",
            "example.org",
            "file:///C:/Windows/System32/calc.exe",
            r"https://example.org\..\calc.exe",
            r"\\server\share",
            "https://user@example.org/",
            "https://localhost/",
            "https://example.org/ --run",
            "https://example.org/\"x",
            "ms-settings:privacy",
            "shell:startup",
        ] {
            assert_eq!(page(bad), None, "{bad}");
        }
    }
}
