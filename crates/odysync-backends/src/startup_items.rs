//! Programs that start when the user signs in — listed, and switched on or off
//! reversibly.
//!
//! "Off" never means deleted. Each platform has an official way to say "do not
//! start this" that leaves the program's own registration intact, so turning
//! an entry back on is always possible from the same screen:
//!
//! * **Windows** — the `StartupApproved` flags Task Manager itself writes.
//! * **Linux** — the XDG autostart spec: a per-user copy of the `.desktop`
//!   file with `Hidden=true`, which overrides the system-wide one.
//! * **macOS** — `launchctl disable` for a LaunchAgent in the user's own
//!   `gui/<uid>` domain, which persists across reboots and needs no root.
//!
//! Every switch is written down in the [`ChangeLog`] before it is made, and
//! can be put back from there.

#[path = "startup_items/background.rs"]
pub mod background;
#[path = "startup_items/measure.rs"]
mod measure;

pub use measure::{Cost, MeasuredCost, measure_this_sign_in};

use odysync_core::changes::{Change, ChangeLog, Step};
use odysync_core::error::{Error, Result};
use odysync_core::said::Said;
use serde::{Deserialize, Serialize};

/// Where an entry comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartupSource {
    /// A `Run` key in the Windows registry.
    Run,
    /// The one for 32-bit programs.
    Run32,
    /// A Startup folder in the Start menu.
    Folder,
    Xdg,
    Launchd,
}

/// One startup entry, as the front-ends show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItem {
    /// Identifies the entry together with `location`; passed back to
    /// [`set_enabled`] unchanged.
    pub name: String,
    /// What to show the user, when it differs from `name`.
    pub label: Option<String>,
    pub command: String,
    /// Where the entry lives: a registry key, a folder, or a LaunchAgents dir.
    pub location: String,
    pub enabled: bool,
    pub source: StartupSource,
    /// It starts for every user, so only an administrator can switch it.
    pub needs_admin: bool,
    /// The company the program names as its maker. Its own claim.
    pub publisher: Option<String>,
    /// What it takes after signing in; `None` while that is not measured.
    pub measured: Option<MeasuredCost>,
}

/// Why someone may want to keep this one on. A hint, never a lock.
///
/// `None` says nothing about a program: the list only knows the usual ones.
pub fn caution(item: &StartupItem) -> Option<Said> {
    const PROTECTS: &[&str] = &[
        "securityhealth",
        "avast",
        "avg ",
        "avira",
        "bitdefender",
        "eset",
        "f-secure",
        "g data",
        "kaspersky",
        "malwarebytes",
        "mcafee",
        "norton",
        "sophos",
        "trend micro",
    ];
    const DEVICES: &[&str] = &[
        "advanced micro devices",
        "corsair",
        "elan micro",
        "intel corp",
        "logitech",
        "logi ",
        "nvidia",
        "razer",
        "realtek",
        "steelseries",
        "synaptics",
        "wacom",
    ];
    let text = format!(
        "{} {} ",
        item.name,
        item.publisher.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    // Only where a word starts: "Resetter" is not ESET.
    let is_one_of = |names: &[&str]| {
        names.iter().any(|name| {
            text.match_indices(name)
                .any(|(at, _)| !text[..at].ends_with(char::is_alphanumeric))
        })
    };
    if is_one_of(PROTECTS) {
        Some(Said::new(
            "startup.caution.protection",
            "Belongs to a virus scanner. Turned off, it may no longer warn you.",
        ))
    } else if is_one_of(DEVICES) {
        Some(Said::new(
            "startup.caution.device",
            "Belongs to a device. Turned off, its extra keys or settings may stop working.",
        ))
    } else {
        None
    }
}

// ── Linux: XDG autostart (pure) ─────────────────────────────────────────────

/// The fields Odysync reads from a `.desktop` file's `[Desktop Entry]` group.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesktopEntry {
    pub name: Option<String>,
    pub exec: Option<String>,
    pub hidden: bool,
    /// `X-GNOME-Autostart-enabled=false` — GNOME's own off switch.
    pub gnome_disabled: bool,
}

impl DesktopEntry {
    pub fn enabled(&self) -> bool {
        !self.hidden && !self.gnome_disabled
    }
}

pub fn parse_desktop_entry(content: &str) -> DesktopEntry {
    let mut entry = DesktopEntry::default();
    let mut in_group = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Name" => entry.name = Some(value.to_string()),
            "Exec" => entry.exec = Some(value.to_string()),
            "Hidden" => entry.hidden = value.eq_ignore_ascii_case("true"),
            "X-GNOME-Autostart-enabled" => {
                entry.gnome_disabled = value.eq_ignore_ascii_case("false")
            }
            _ => {}
        }
    }
    entry
}

/// Rewrite a `.desktop` file so it is (or is not) hidden from autostart.
///
/// Only the `[Desktop Entry]` group is touched, and only the two keys that
/// switch autostart; every other line — translations, comments, actions — is
/// kept verbatim.
pub fn with_autostart(content: &str, enabled: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_group = false;
    let mut wrote = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_group && !wrote {
                out.push(format!("Hidden={}", !enabled));
                wrote = true;
            }
            in_group = trimmed == "[Desktop Entry]";
            out.push(line.to_string());
            continue;
        }
        if in_group {
            let key = trimmed.split('=').next().unwrap_or("").trim();
            if key == "Hidden" {
                if !wrote {
                    out.push(format!("Hidden={}", !enabled));
                    wrote = true;
                }
                continue;
            }
            if key == "X-GNOME-Autostart-enabled" {
                out.push(format!("X-GNOME-Autostart-enabled={enabled}"));
                continue;
            }
        }
        out.push(line.to_string());
    }
    if in_group && !wrote {
        out.push(format!("Hidden={}", !enabled));
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

// ── macOS: launchctl (pure) ─────────────────────────────────────────────────

/// Labels `launchctl print-disabled gui/<uid>` reports as disabled.
///
/// Recent macOS prints `"label" => disabled`; older releases print
/// `"label" => true`. Both are read.
pub fn parse_print_disabled(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let (label, state) = line.split_once("=>")?;
            let state = state.trim();
            if state == "disabled" || state == "true" {
                Some(label.trim().trim_matches('"').to_string())
            } else {
                None
            }
        })
        .filter(|l| !l.is_empty())
        .collect()
}

#[derive(Debug, Deserialize)]
struct LaunchAgent {
    #[serde(rename = "Label")]
    label: Option<String>,
    #[serde(rename = "Program")]
    program: Option<String>,
    #[serde(rename = "ProgramArguments")]
    program_arguments: Option<Vec<String>>,
    #[serde(rename = "RunAtLoad")]
    run_at_load: Option<bool>,
    #[serde(rename = "Disabled")]
    disabled: Option<bool>,
}

/// `(label, command, disabled_in_plist)` for an agent that runs at login.
pub fn parse_launch_agent(bytes: &[u8]) -> Option<(String, String, bool)> {
    let agent: LaunchAgent = plist::from_bytes(bytes).ok()?;
    if agent.run_at_load != Some(true) {
        return None;
    }
    let label = agent.label?;
    let command = agent
        .program_arguments
        .map(|a| a.join(" "))
        .or(agent.program)
        .unwrap_or_default();
    Some((label, command, agent.disabled.unwrap_or(false)))
}

// ── Switching and putting back ──────────────────────────────────────────────

fn refused(id: &str, en: &str) -> Error {
    Error::Said(Said::new(id, en))
}

fn needs_admin() -> Error {
    refused(
        "startup.needsAdmin",
        "Entries for all users need administrator rights.",
    )
}

fn gone(name: &str) -> Error {
    let said = Said::new("startup.gone", "There is no startup entry named {name}.");
    Error::Said(said.with("name", name))
}

fn bad_name(name: &str) -> Error {
    let said = Said::new("startup.badName", "{name} cannot be a startup entry.");
    Error::Said(said.with("name", name))
}

/// The change log came from a computer with another system.
pub(crate) fn other_system() -> Error {
    refused(
        "change.otherSystem",
        "This change was made on another operating system.",
    )
}

/// A machine, or in a test a stand-in for one, on which steps can be made.
pub(crate) trait Place {
    /// Does it look the way `step` left it?
    fn is_as_left(&self, step: &Step) -> Result<bool>;
    fn make(&self, step: &Step) -> Result<()>;
    fn unmake(&self, step: &Step) -> Result<()>;
    /// May this process make and unmake it?
    fn allows(&self, step: &Step) -> bool;
}

/// Write down what is about to happen, then do it. All of it or nothing.
pub(crate) fn carry_out(
    log: &ChangeLog,
    place: &dyn Place,
    said: Said,
    steps: Vec<Step>,
) -> Result<()> {
    if steps.is_empty() {
        return Ok(());
    }
    if !steps.iter().all(|step| place.allows(step)) {
        return Err(needs_admin());
    }
    let id = log.record(said, steps.clone())?;
    for (made, step) in steps.iter().enumerate() {
        if let Err(e) = place.make(step) {
            let mut back = true;
            for step in steps[..made].iter().rev() {
                back &= place.unmake(step).is_ok();
            }
            // While something is left of it, the way back is still needed.
            if back {
                log.forget(&id)?;
            }
            return Err(e);
        }
    }
    Ok(())
}

/// Put one change back. `anyway` also when somebody else has changed the same
/// thing since.
pub(crate) fn put_back(log: &ChangeLog, place: &dyn Place, id: &str, anyway: bool) -> Result<()> {
    let change = log.find(id)?;
    if change.undone {
        return Err(refused("change.alreadyUndone", "This is already undone."));
    }
    if !change.steps.iter().all(|step| place.allows(step)) {
        return Err(needs_admin());
    }
    if !anyway {
        for step in &change.steps {
            if !place.is_as_left(step)? {
                return Err(refused(
                    "change.changedSince",
                    "This was changed again since, by another program or by hand.",
                ));
            }
        }
    }
    for step in change.steps.iter().rev() {
        place.unmake(step)?;
    }
    log.mark_undone(id)
}

/// One change, as the front-ends show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeView {
    pub id: String,
    pub at: jiff::Timestamp,
    /// What was changed.
    pub title: String,
    /// `title`, translatable.
    pub said: Said,
    /// Can be put back right now without overriding anybody.
    pub undoable: bool,
    pub undone: bool,
    /// Somebody else changed the same thing since; putting it back has to be
    /// asked for separately.
    pub changed_since: bool,
}

fn view(change: Change, place: &dyn Place) -> ChangeView {
    let allowed = change.steps.iter().all(|step| place.allows(step));
    // Could not look counts as changed.
    let as_left = change
        .steps
        .iter()
        .all(|step| place.is_as_left(step).unwrap_or(false));
    ChangeView {
        id: change.id,
        at: change.at,
        title: change.said.en.clone(),
        said: change.said,
        undoable: !change.undone && allowed && as_left,
        undone: change.undone,
        changed_since: !change.undone && allowed && !as_left,
    }
}

fn switched(label: &str, enable: bool) -> Said {
    if enable {
        Said::new("change.startupOn", "{name} starts when you sign in")
    } else {
        Said::new(
            "change.startupOff",
            "{name} no longer starts when you sign in",
        )
    }
    .with("name", label)
}

/// Registry and files block, so neither runs on the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)?
}

pub async fn list() -> Result<Vec<StartupItem>> {
    let mut items = blocking(|| {
        let mut items = imp::here()?.list()?;
        measure::fill_in(&mut items);
        Ok(items)
    })
    .await?;
    items.sort_by_key(|i| {
        i.label
            .clone()
            .unwrap_or_else(|| i.name.clone())
            .to_lowercase()
    });
    Ok(items)
}

pub async fn set_enabled(name: &str, location: &str, enable: bool) -> Result<()> {
    let (name, location) = (name.to_string(), location.to_string());
    blocking(move || {
        let place = imp::here()?;
        let (label, steps) = place.steps_for(&name, &location, enable)?;
        carry_out(&ChangeLog::open(), &place, switched(&label, enable), steps)
    })
    .await
}

/// Everything Odysync changed and wrote down, newest first.
pub async fn changes() -> Result<Vec<ChangeView>> {
    blocking(|| {
        let place = imp::here()?;
        let entries = ChangeLog::open().entries()?;
        Ok(entries.into_iter().rev().map(|c| view(c, &place)).collect())
    })
    .await
}

pub async fn undo_change(id: &str, anyway: bool) -> Result<()> {
    let id = id.to_string();
    blocking(move || put_back(&ChangeLog::open(), &imp::here()?, &id, anyway)).await
}

#[cfg(windows)]
#[path = "startup_items/windows.rs"]
mod imp;

#[cfg(windows)]
pub(crate) use measure::running_programs;

#[cfg(windows)]
pub(crate) use imp::{expand, is_plain_file_name, known_folder, missing_is_none, version_details};

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "startup_items/xdg.rs"]
mod imp;

#[cfg(target_os = "macos")]
#[path = "startup_items/launchd.rs"]
mod imp;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protection_and_devices_come_with_a_hint() {
        let hint = |name: &str, publisher: Option<&str>| {
            caution(&StartupItem {
                name: name.into(),
                label: None,
                command: String::new(),
                location: String::new(),
                enabled: true,
                source: StartupSource::Run,
                needs_admin: false,
                publisher: publisher.map(str::to_string),
                measured: None,
            })
            .map(|said| said.id)
        };
        let id = |id: &str| Some(id.to_string());
        assert_eq!(
            hint("SecurityHealth", None),
            id("startup.caution.protection")
        );
        assert_eq!(
            hint("x", Some("Logitech Inc.")),
            id("startup.caution.device")
        );
        assert_eq!(hint("AVG", None), id("startup.caution.protection"));
        // Not every name with these letters in it.
        assert_eq!(hint("Resetter", None), None);
        assert_eq!(hint("Discord", Some("Discord Inc.")), None);
    }

    const DESKTOP: &str = "[Desktop Entry]\n\
        Type=Application\n\
        Name=Nextcloud\n\
        Name[de]=Nextcloud\n\
        Exec=/usr/bin/nextcloud --background\n\
        X-GNOME-Autostart-enabled=true\n\
        \n\
        [Desktop Action Quit]\n\
        Name=Quit\n\
        Hidden=keep-me\n";

    #[test]
    fn a_desktop_entry_is_read_from_its_own_group_only() {
        let e = parse_desktop_entry(DESKTOP);
        assert_eq!(e.name.as_deref(), Some("Nextcloud"));
        assert_eq!(e.exec.as_deref(), Some("/usr/bin/nextcloud --background"));
        assert!(e.enabled());
    }

    #[test]
    fn both_off_switches_are_honoured() {
        assert!(!parse_desktop_entry("[Desktop Entry]\nHidden=true\n").enabled());
        assert!(
            !parse_desktop_entry("[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n").enabled()
        );
        assert!(parse_desktop_entry("[Desktop Entry]\nHidden=false\n").enabled());
    }

    #[test]
    fn disabling_hides_the_entry_and_keeps_everything_else() {
        let off = with_autostart(DESKTOP, false);
        assert!(!parse_desktop_entry(&off).enabled());
        // Other groups and keys survive untouched.
        assert!(off.contains("Name[de]=Nextcloud"));
        assert!(off.contains("[Desktop Action Quit]"));
        assert!(
            off.contains("Hidden=keep-me"),
            "a key in another group was changed"
        );

        let on = with_autostart(&off, true);
        assert!(parse_desktop_entry(&on).enabled());
        assert_eq!(
            on.matches("Hidden=").count(),
            2,
            "Hidden= was duplicated: {on}"
        );
    }

    #[test]
    fn a_file_with_no_hidden_key_gains_one() {
        let off = with_autostart("[Desktop Entry]\nName=X\nExec=x\n", false);
        assert!(off.contains("Hidden=true"));
        assert!(!parse_desktop_entry(&off).enabled());
    }

    #[test]
    fn launchctl_disabled_labels_are_read_in_both_formats() {
        let out = "disabled services = {\n\
                   \t\"com.spotify.webhelper\" => disabled\n\
                   \t\"com.apple.Siri.agent\" => enabled\n\
                   \t\"com.old.style\" => true\n\
                   \t\"com.old.enabled\" => false\n\
                   }\n";
        assert_eq!(
            parse_print_disabled(out),
            vec![
                "com.spotify.webhelper".to_string(),
                "com.old.style".to_string()
            ]
        );
    }

    #[test]
    fn only_agents_that_run_at_login_are_startup_items() {
        let agent = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>Label</key><string>com.example.helper</string>
  <key>ProgramArguments</key><array><string>/Applications/Example.app/Contents/MacOS/helper</string><string>--quiet</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>"#;
        let (label, command, disabled) = parse_launch_agent(agent.as_bytes()).unwrap();
        assert_eq!(label, "com.example.helper");
        assert_eq!(
            command,
            "/Applications/Example.app/Contents/MacOS/helper --quiet"
        );
        assert!(!disabled);

        let on_demand = agent.replace("<key>RunAtLoad</key><true/>", "");
        assert!(parse_launch_agent(on_demand.as_bytes()).is_none());
    }
}
