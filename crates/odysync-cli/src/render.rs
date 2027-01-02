//! Terminal rendering.
//!
//! Colour is opt-out via `NO_COLOR` and is suppressed automatically when stdout
//! is not a terminal, so piping to a file or a log collector stays clean.

use std::io::IsTerminal;

use odysync_core::model::{ApplyOutcome, PlannedUpdate};
use odysync_core::report::RunReport;

/// A byte count the way people read them: `1.4 GB`, `820 KB`, `12 B`.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// `odysync components`.
pub fn components(list: &[odysync_backends::components::ComponentStatus], style: &Style) -> String {
    use odysync_backends::components::ComponentState;
    let mut out = String::new();
    if list.is_empty() {
        out.push_str("No runtime components are tracked on this platform.\n");
        return out;
    }
    out.push_str(&style.bold("Runtime components\n\n"));
    for c in list {
        let state = match c.state {
            ComponentState::Missing => style.dim("missing"),
            ComponentState::Installed => "installed".to_string(),
            ComponentState::Outdated => style.bold("update available"),
            ComponentState::OutOfSupport => style.bold("out of support"),
        };
        let versions = match (&c.installed, &c.latest, c.state) {
            (Some(i), Some(l), ComponentState::Outdated) => format!("{i} -> {l}"),
            (Some(i), _, _) => i.clone(),
            (None, _, _) => String::new(),
        };
        out.push_str(&format!(
            "  {:<28} {:<52} {:<22} {}\n",
            c.id, c.name, versions, state
        ));
    }
    out.push_str(&format!(
        "\n{}\n",
        style.dim(
            "Install or repair one with `odysync components install <id>` in an elevated terminal."
        )
    ));
    out
}

/// `odysync large-files`.
pub fn large_files(report: &odysync_backends::cleanup::LargeFileReport, style: &Style) -> String {
    let mut out = String::new();
    out.push_str(&style.bold("Largest files in your home folder\n\n"));
    if report.files.is_empty() {
        out.push_str("  Nothing above the size threshold.\n");
    }
    for f in &report.files {
        out.push_str(&format!(
            "  {:>10}  {}\n",
            human_bytes(f.bytes),
            f.path.display()
        ));
    }
    out.push_str(&format!(
        "\n{}\n",
        style.dim(&format!(
            "{} files looked at{}. Nothing was deleted — decide for yourself what to remove.",
            report.scanned,
            if report.truncated {
                "; stopped early at the time limit, so larger files may exist"
            } else {
                ""
            }
        ))
    ));
    out
}

/// `odysync large-files --installers`.
pub fn installers(
    report: &odysync_backends::files::installers::InstallerReport,
    style: &Style,
) -> String {
    use std::fmt::Write;

    let mut out = style.bold("Old installers\n\n");
    let Some(folder) = &report.folder else {
        out.push_str("  There is no download folder.\n");
        return out;
    };
    for f in &report.files {
        let size = human_bytes(f.bytes);
        let _ = writeln!(out, "  {size:>10}  {}", f.path.display());
    }
    if report.files.is_empty() {
        out.push_str("  None found.\n");
    }
    let summary = format!(
        "{} in {}, older than {} days{}. Nothing was deleted.",
        human_bytes(report.total_bytes),
        folder.display(),
        report.older_than_days,
        if report.truncated {
            "; stopped early at the time limit"
        } else {
            ""
        }
    );
    let _ = writeln!(out, "\n{}", style.dim(&summary));
    out
}

/// `odysync full-drives`.
#[cfg(windows)]
pub fn full_drives(drives: &[odysync_backends::full_drives::FullDrive], style: &Style) -> String {
    use std::fmt::Write;

    let mut out = style.bold("Drives that are almost full\n\n");
    if drives.is_empty() {
        out.push_str("  None.\n");
    }
    for drive in drives {
        let _ = writeln!(
            out,
            "  {}  {} of {} free",
            drive.path.display(),
            human_bytes(drive.free_bytes),
            human_bytes(drive.total_bytes)
        );
    }
    out
}

/// `odysync leftovers`.
#[cfg(windows)]
pub fn leftovers(found: &odysync_backends::orphans::Orphans, style: &Style) -> String {
    use std::fmt::Write;

    let mut out = style.bold("Shortcuts that lead nowhere\n\n");
    for s in &found.shortcuts {
        let _ = writeln!(
            out,
            "  {}\n    leads to {}",
            s.path.display(),
            s.target.display()
        );
    }
    if found.shortcuts.is_empty() {
        out.push_str("  None found.\n");
    }
    out.push_str(&style.bold("\nEntries of programs that are gone\n\n"));
    for p in &found.programs {
        let _ = writeln!(out, "  {}\n    was in {}", p.name, p.folder.display());
    }
    if found.programs.is_empty() {
        out.push_str("  None found.\n");
    }
    let _ = writeln!(
        out,
        "\n{}",
        style.dim(&format!(
            "{} shortcuts and {} entries looked at. Nothing was removed.",
            found.shortcuts_seen, found.programs_seen
        ))
    );
    out
}

/// `odysync folders`.
pub fn folders(
    report: &odysync_backends::files::folders::FolderReport,
    depth: usize,
    limit: usize,
    style: &Style,
) -> String {
    use odysync_backends::files::folders::Folder;
    use std::fmt::Write;

    fn below(out: &mut String, folder: &Folder, level: usize, depth: usize, limit: usize) {
        if level > depth {
            return;
        }
        for folder in folder.folders.iter().take(limit) {
            let size = human_bytes(folder.bytes);
            let _ = writeln!(out, "{size:>12}  {}{}", "  ".repeat(level - 1), folder.name);
            below(out, folder, level + 1, depth, limit);
        }
    }

    let mut out = style.bold("Largest folders\n\n");
    let Some(root) = &report.root else {
        return out;
    };
    let _ = writeln!(
        out,
        "{:>12}  {}",
        human_bytes(root.bytes),
        root.path.display()
    );
    below(&mut out, root, 1, depth, limit);
    let _ = writeln!(
        out,
        "\n{}",
        style.dim(&format!(
            "{} files counted, {} folders could not be read.{}",
            root.files,
            report.unreadable,
            if report.truncated {
                " There is more."
            } else {
                ""
            }
        ))
    );
    out
}

/// `odysync background`.
#[cfg(windows)]
pub fn background(
    report: &odysync_backends::startup_items::background::BackgroundReport,
    style: &Style,
) -> String {
    use odysync_backends::startup_items::background::{BackgroundKind, When};
    use std::fmt::Write;

    let mut out = style.bold("Tasks and services that start with Windows\n\n");
    if report.items.is_empty() {
        out.push_str("  None found.\n");
    }
    for item in &report.items {
        let kind = match item.kind {
            BackgroundKind::Task => "task",
            BackgroundKind::Service => "service",
        };
        let when = match item.when {
            When::Boot => "with Windows",
            When::SignIn => "at sign-in",
            When::Delayed => "shortly after the start",
        };
        let memory = match item.memory_bytes {
            Some(bytes) => human_bytes(bytes),
            None if item.running => "running".into(),
            None => "-".into(),
        };
        let publisher = item.publisher.as_deref().unwrap_or("unknown publisher");
        let _ = writeln!(
            out,
            "{memory:>12}  {} ({kind}, {when}, {publisher})",
            item.name
        );
    }
    if let Some(problem) = &report.problem {
        let _ = writeln!(out, "\n  {}", problem.en);
    }
    let _ = writeln!(
        out,
        "\n{}",
        style.dim(&format!("{} from Microsoft are not listed.", report.hidden))
    );
    out
}

/// `odysync duplicates`.
pub fn duplicates(report: &odysync_backends::files::DuplicateReport, style: &Style) -> String {
    use std::fmt::Write;

    let mut out = style.bold("Files with the same content\n\n");
    if report.groups.is_empty() {
        out.push_str("  None found.\n");
    }
    for group in &report.groups {
        let _ = writeln!(
            out,
            "  {} copies of {}",
            group.files.len(),
            human_bytes(group.bytes)
        );
        for file in &group.files {
            let _ = writeln!(out, "    {}", file.path.display());
        }
    }
    let _ = writeln!(
        out,
        "\n{}",
        style.dim(&format!(
            "{} files looked at, {} could be freed.{} Nothing was deleted.",
            report.scanned,
            human_bytes(report.spare_bytes),
            if report.truncated {
                " There may be more."
            } else {
                ""
            }
        ))
    );
    out
}

pub struct Style {
    colour: bool,
}

impl Style {
    pub fn detect() -> Self {
        // https://no-color.org — any non-empty value disables colour.
        let disabled = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            colour: !disabled && std::io::stdout().is_terminal(),
        }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.colour {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn bold(&self, t: &str) -> String {
        self.paint("1", t)
    }
    pub fn dim(&self, t: &str) -> String {
        self.paint("2", t)
    }
    pub fn green(&self, t: &str) -> String {
        self.paint("32", t)
    }
    pub fn yellow(&self, t: &str) -> String {
        self.paint("33", t)
    }
    pub fn red(&self, t: &str) -> String {
        self.paint("31", t)
    }
}

/// Render the plan as a table, actionable updates first.
pub fn plan_table(plan: &[PlannedUpdate], style: &Style, show_skipped: bool) -> String {
    let mut out = String::new();

    let (actionable, blocked): (Vec<_>, Vec<_>) = plan.iter().partition(|p| p.is_actionable());

    if actionable.is_empty() {
        out.push_str(&style.dim("No updates are ready to install.\n"));
    } else {
        out.push_str(&style.bold(&format!(
            "{} update{} ready\n\n",
            actionable.len(),
            if actionable.len() == 1 { "" } else { "s" }
        )));

        let name_w = actionable
            .iter()
            .map(|p| p.candidate.name.chars().count())
            .max()
            .unwrap_or(4)
            .clamp(4, 40);

        for p in &actionable {
            let c = &p.candidate;
            out.push_str(&format!(
                "  {:<name_w$}  {} {} {}  {}\n",
                truncate(&c.name, name_w),
                style.dim(c.installed.raw()),
                style.dim("->"),
                style.green(c.available.raw()),
                style.dim(&format!("[{}]", c.id.backend)),
                name_w = name_w
            ));
        }
    }

    if show_skipped && !blocked.is_empty() {
        out.push('\n');
        out.push_str(&style.bold(&format!("{} skipped\n\n", blocked.len())));
        for p in &blocked {
            let reason = p
                .blocked_by
                .as_ref()
                .expect("blocked entries carry a reason");
            out.push_str(&format!(
                "  {:<40}  {}\n",
                truncate(&p.candidate.name, 40),
                style.yellow(&reason.to_string())
            ));
        }
    } else if !blocked.is_empty() {
        out.push_str(&style.dim(&format!(
            "\n{} package(s) skipped by policy. Run with --show-skipped to see why.\n",
            blocked.len()
        )));
    }

    out
}

/// Render the post-run summary.
pub fn summary(report: &RunReport, style: &Style) -> String {
    let mut out = String::new();
    out.push('\n');

    for entry in &report.entries {
        let (mark, text) = match &entry.outcome {
            ApplyOutcome::Updated { from, to } => (
                style.green("ok"),
                if from.is_empty() {
                    format!("{} {to} installed", entry.name)
                } else {
                    format!("{} {from} -> {to}", entry.name)
                },
            ),
            ApplyOutcome::DidNotConverge { expected, actual } => (
                style.red("!!"),
                format!(
                    "{} reported success but is at {actual}, expected {expected}",
                    entry.name
                ),
            ),
            ApplyOutcome::VerificationFailed { detail } => (
                style.red("!!"),
                format!("{} failed verification: {detail}", entry.name),
            ),
            ApplyOutcome::Failed { detail } => {
                (style.red("!!"), format!("{} failed: {detail}", entry.name))
            }
            // Skips are already shown in the plan; keep the summary focused.
            ApplyOutcome::Skipped { .. } => continue,
        };
        out.push_str(&format!("  {mark}  {text}\n"));
    }

    out.push_str(&format!(
        "\n{}  {} updated, {} failed, {} skipped\n",
        style.bold("Summary:"),
        style.green(&report.updated().to_string()),
        if report.failed() > 0 {
            style.red(&report.failed().to_string())
        } else {
            report.failed().to_string()
        },
        style.dim(&report.skipped().to_string()),
    ));

    if report.reboot_required {
        out.push_str(&style.yellow("\nA reboot is required to finish applying updates.\n"));
    }

    out
}

/// Truncate to `max` display characters, with an ellipsis when cut.
fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let keep: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{keep}…")
    }
}

/// What Windows Update has but does not install on its own.
#[cfg(windows)]
pub fn optional_drivers(
    found: &odysync_backends::optional_drivers::OptionalDrivers,
    style: &Style,
) -> String {
    use std::fmt::Write;

    let mut out = String::new();
    if found.items.is_empty() {
        out.push_str("Windows Update offers no optional drivers for this computer.\n");
    }
    for item in &found.items {
        let date = item.date.as_deref().unwrap_or("date unknown");
        let _ = writeln!(out, "  {}  {}", style.bold(&item.name), style.dim(date));
        for device in &item.devices {
            let version = device.version.as_deref().unwrap_or("no driver");
            let date = device.date.as_deref().map(|d| format!(" · {d}"));
            let away = match device.connected {
                true => "",
                false => " · not plugged in",
            };
            let facts = format!("now {version}{}{away}", date.unwrap_or_default());
            let _ = writeln!(out, "    {}  {}", device.name, style.dim(&facts));
        }
        if item.older == Some(true) {
            let _ = writeln!(
                out,
                "    Its date is earlier than that of the driver in use."
            );
        }
        let _ = writeln!(out, "    {}", item.said);
        if item.installable {
            let command = format!("odysync drivers install {}", item.id);
            let _ = writeln!(out, "    {}", style.dim(&command));
        }
    }
    for note in &found.notes {
        let _ = writeln!(out, "\n{}", style.dim(&note.to_string()));
    }
    out
}

/// `odysync health`.
pub fn hardware(report: &odysync_backends::hardware::HardwareReport, style: &Style) -> String {
    use odysync_backends::hardware::{HardwareKind, VersionOf};
    use std::fmt::Write;

    let heading = |kind: HardwareKind| match kind {
        HardwareKind::Firmware => "BIOS/UEFI",
        HardwareKind::Mainboard => "Mainboard",
        HardwareKind::Graphics => "Graphics",
        HardwareKind::Chipset => "Chipset",
        HardwareKind::Network => "Network",
        HardwareKind::Sound => "Sound",
        HardwareKind::Drive => "Drives",
        HardwareKind::Printer => "Printers",
        HardwareKind::Usb => "USB devices",
    };

    let mut out = String::new();
    let mut last = None;
    for item in &report.items {
        if last != Some(item.kind) {
            let gap = if last.is_some() { "\n" } else { "" };
            let _ = writeln!(out, "{gap}{}\n", style.bold(heading(item.kind)));
            last = Some(item.kind);
        }
        let mut facts = Vec::new();
        // Most names begin with their maker already.
        if let Some(maker) = &item.manufacturer
            && !item.name.to_lowercase().starts_with(&maker.to_lowercase())
        {
            facts.push(maker.clone());
        }
        if let Some(of) = item.version_of {
            let of = match of {
                VersionOf::Driver => "driver",
                VersionOf::Firmware => "firmware",
            };
            let version = item.version.as_deref().unwrap_or("version unknown");
            facts.push(format!("{of} {version}"));
        }
        facts.extend(item.date.clone());
        let count = match item.count {
            0 | 1 => String::new(),
            n => format!("{n} x "),
        };
        let _ = writeln!(
            out,
            "  {count}{}  {}",
            style.bold(&item.name),
            style.dim(&facts.join(" · "))
        );
        let _ = writeln!(out, "    {}", item.update.said);
        if let Some(url) = item.update.url {
            let _ = writeln!(out, "    {}", style.dim(url));
        }
        for p in item.update.programs {
            let line = format!("{}: winget install {}", p.name, p.package);
            let _ = writeln!(out, "    {}", style.dim(&line));
        }
    }
    for note in &report.notes {
        let _ = writeln!(out, "\n{}", style.dim(&note.to_string()));
    }
    out
}

pub fn health(report: &odysync_backends::device_health::HealthReport, style: &Style) -> String {
    use odysync_backends::device_health::HealthState;
    use std::fmt::Write;

    let mark = |state: HealthState| match state {
        HealthState::Good => style.green("ok  "),
        HealthState::Warning => style.yellow("warn"),
        HealthState::Bad => style.red("BAD "),
        HealthState::Unknown => style.dim("?   "),
    };

    let mut out = String::new();
    let _ = writeln!(out, "{}", style.bold("Disks\n"));
    if report.disks.is_empty() {
        let _ = writeln!(out, "  {}", style.dim("No disks could be read."));
    }
    for d in &report.disks {
        let mut facts = vec![d.kind.clone(), human_bytes(d.size_bytes)];
        if let Some(t) = d.temperature_c {
            facts.push(format!("{t} °C"));
        }
        if let Some(w) = d.wear_percent {
            facts.push(format!("{w}% worn"));
        }
        if let Some(h) = d.power_on_hours {
            facts.push(format!("{h} h powered on"));
        }
        let _ = writeln!(
            out,
            "  {}  {}  {}",
            mark(d.state),
            style.bold(&d.name),
            style.dim(&facts.join(" · "))
        );
        let _ = writeln!(out, "        {}", d.summary);
        if let Some(worse) = &d.worse {
            let since = worse.since.to_string();
            let day = since.get(..10).unwrap_or(&since);
            let _ = writeln!(out, "        Since {day}: {}", worse.said);
        }
    }

    if let Some(b) = &report.battery {
        let _ = writeln!(out, "\n{}\n", style.bold("Battery"));
        let mut facts = Vec::new();
        if let (Some(full), Some(design)) = (b.full_capacity, b.design_capacity) {
            facts.push(format!("{full} of {design} {}", b.capacity_unit));
        }
        if let Some(c) = b.cycle_count {
            facts.push(format!("{c} cycles"));
        }
        let _ = writeln!(
            out,
            "  {}  {}  {}",
            mark(b.state),
            b.summary,
            style.dim(&facts.join(" · "))
        );
    }

    for note in &report.notes {
        let _ = writeln!(out, "\n{}", style.dim(note));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_counts_are_humanised() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
        assert_eq!(human_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn short_strings_are_untouched() {
        assert_eq!(truncate("Firefox", 20), "Firefox");
        assert_eq!(truncate("exact", 5), "exact");
    }

    #[test]
    fn long_strings_are_cut_with_an_ellipsis() {
        assert_eq!(truncate("abcdefghij", 5), "abcd…");
        assert_eq!(truncate("abcdefghij", 5).chars().count(), 5);
    }

    #[test]
    fn multibyte_names_are_cut_by_character_not_byte() {
        // Slicing by byte here would panic on a char boundary.
        let cut = truncate("メモ帳アプリケーション", 5);
        assert_eq!(cut.chars().count(), 5);
    }

    #[test]
    fn style_emits_no_escapes_when_colour_is_off() {
        let plain = Style { colour: false };
        assert_eq!(plain.green("ok"), "ok");
        assert!(!plain.bold("x").contains('\x1b'));
    }

    #[test]
    fn style_emits_escapes_when_colour_is_on() {
        let coloured = Style { colour: true };
        assert!(coloured.green("ok").contains("\x1b[32m"));
    }
}
