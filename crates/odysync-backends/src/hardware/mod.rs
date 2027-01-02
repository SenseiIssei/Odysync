//! What is built into this computer or plugged into it: maker, model, the
//! installed driver or firmware, and the official way to a newer one.
//!
//! This only reads. It asks nobody on the internet and starts no other
//! program, except `fwupdmgr` on Linux. Whether there is something newer is
//! not said here, only who would know.
//!
//! Serial numbers and the like are not left out at the end but never read:
//! see where [`Raw`] is filled.

// Nothing is read on other systems yet; the rules stay checked by the tests.
#![cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]

#[cfg(any(windows, test))]
mod devices;
pub mod maker_programs;
mod makers;

#[cfg(any(windows, test))]
mod apart;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(windows)]
mod windows;

use odysync_core::said::Said;
use serde::Serialize;

use maker_programs::MakerProgram;
use makers::Maker;

/// Usually all of it takes a fraction of a second.
#[cfg(any(windows, target_os = "linux", test))]
const LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// In the order they are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HardwareKind {
    Firmware,
    Mainboard,
    Graphics,
    /// Also controllers for drives and USB with a driver of their maker.
    Chipset,
    /// Cable, radio and Bluetooth.
    Network,
    Sound,
    Drive,
    Printer,
    /// Everything else that is plugged in.
    Usb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VersionOf {
    Driver,
    Firmware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// One of Odysync's sources looks for it.
    Odysync,
    /// Part of the operating system.
    System,
    /// Windows Update has it if the maker hands it in there.
    WindowsUpdate,
    /// Only the maker has it, and Odysync leaves it at that.
    Maker,
    /// None that Odysync knows.
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HardwareUpdate {
    pub way: Way,
    /// The id of the source, with [`Way::Odysync`].
    pub source: Option<&'static str>,
    /// The maker's page for drivers or support.
    pub url: Option<&'static str>,
    /// The maker's own programs that look for newer versions.
    pub programs: &'static [MakerProgram],
    pub said: Said,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HardwareItem {
    /// The same every time, unique in one report, and never a serial number.
    pub id: String,
    pub kind: HardwareKind,
    pub name: String,
    pub manufacturer: Option<String>,
    /// The same device with the same version is listed once.
    pub count: u32,
    pub version: Option<String>,
    pub version_of: Option<VersionOf>,
    pub driver_by: Option<String>,
    /// `2024-05-17`
    pub date: Option<String>,
    pub update: HardwareUpdate,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct HardwareReport {
    pub items: Vec<HardwareItem>,
    /// What could not be read.
    pub notes: Vec<Said>,
}

/// Everything that can be told about this computer's hardware.
#[cfg(any(windows, target_os = "linux"))]
pub async fn report() -> HardwareReport {
    #[cfg(windows)]
    let read = tokio::task::spawn_blocking(windows::read).await;
    #[cfg(target_os = "linux")]
    let read = {
        let firmware = tokio::time::timeout(LIMIT, crate::fwupd::updatable()).await;
        let slow = firmware.is_err();
        let firmware = firmware.unwrap_or_default();
        let root = std::path::Path::new("/");
        let read = tokio::task::spawn_blocking(move || linux::read(root, &firmware)).await;
        read.map(|mut report| {
            report.notes.extend(slow.then(too_slow));
            report
        })
    };
    let mut report = read.unwrap_or_else(|e| HardwareReport {
        items: Vec::new(),
        notes: vec![devices_unreadable(&e.to_string())],
    });
    report.items = tidy(report.items);
    report
}

#[cfg(not(any(windows, target_os = "linux")))]
pub async fn report() -> HardwareReport {
    HardwareReport {
        items: Vec::new(),
        notes: vec![Said::new(
            "hardware.note.unsupported",
            "Odysync cannot list the hardware of this system yet.",
        )],
    }
}

/// The maker's page for the item called `id`. Read anew: it takes a fraction
/// of a second, and nothing has to be kept for it.
pub async fn page_of(id: &str) -> Option<&'static str> {
    let report = report().await;
    report.items.iter().find(|i| i.id == id)?.update.url
}

#[cfg(any(windows, target_os = "linux"))]
fn too_slow() -> Said {
    Said::new(
        "hardware.note.slow",
        "Not everything answered in time, so something may be missing here. Read the list again.",
    )
}

fn devices_unreadable(detail: &str) -> Said {
    Said::new(
        "hardware.note.devices",
        "Could not read the devices: {detail}",
    )
    .with("detail", detail)
}

/// Sorted, the same things together, and every id once.
fn tidy(mut items: Vec<HardwareItem>) -> Vec<HardwareItem> {
    items.sort_by_cached_key(|i| {
        (
            i.kind,
            i.name.to_lowercase(),
            i.id.clone(),
            i.version.clone(),
        )
    });
    let mut out: Vec<HardwareItem> = Vec::with_capacity(items.len());
    for item in items {
        match out.last_mut() {
            Some(last)
                if (last.kind, &last.id, &last.name, &last.version)
                    == (item.kind, &item.id, &item.name, &item.version) =>
            {
                last.count += item.count;
            }
            _ => out.push(item),
        }
    }
    let mut seen = std::collections::HashMap::<String, u32>::new();
    for item in &mut out {
        let n = seen.entry(item.id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            item.id = format!("{}#{n}", item.id);
        }
    }
    out
}

// ── The way to a newer version ──────────────────────────────────────────────

impl HardwareUpdate {
    fn new(way: Way, maker: Option<&Maker>, id: &str, en: &str) -> Self {
        Self {
            way,
            source: None,
            url: maker.and_then(|m| m.page),
            programs: &[],
            said: Said::new(id, en),
        }
    }

    /// Where Odysync and the system leave something to the maker, its own
    /// program is the other official way.
    fn or_by_the_maker(mut self, maker: Option<&Maker>) -> Self {
        self.programs = maker.map_or(&[], |m| maker_programs::of(m.name));
        self
    }

    fn odysync(source: &'static str, maker: Option<&Maker>) -> Self {
        let en = "Odysync looks for newer versions itself.";
        Self {
            source: Some(source),
            ..Self::new(Way::Odysync, maker, "hardware.way.odysync", en)
        }
    }

    /// Without a driver of a maker, and nothing that Windows Update would have.
    #[cfg(any(windows, test))]
    fn none_on_windows(maker: Option<&Maker>) -> Self {
        let update = Self::none(maker).or_by_the_maker(maker);
        if update.programs.is_empty() {
            return update;
        }
        let en = "The manufacturer's own program looks for newer versions.";
        Self {
            way: Way::Maker,
            said: Said::new("hardware.way.makerProgram", en),
            ..update
        }
    }

    #[cfg(any(windows, test))]
    fn windows(maker: Option<&Maker>) -> Self {
        let en = "Part of Windows. Updates come with Windows Update.";
        Self::new(Way::System, maker, "hardware.way.windows", en)
    }

    #[cfg(any(target_os = "linux", test))]
    fn linux(maker: Option<&Maker>) -> Self {
        let en = "Part of Linux. Updates come with the updates of your distribution.";
        Self::new(Way::System, maker, "hardware.way.linux", en)
    }

    #[cfg(any(windows, test))]
    fn windows_update(maker: Option<&Maker>) -> Self {
        let en = "Windows Update offers a driver if the manufacturer submits it there. The \
                  manufacturer may have a newer one.";
        Self::new(Way::WindowsUpdate, maker, "hardware.way.windowsUpdate", en)
            .or_by_the_maker(maker)
    }

    /// Of a BIOS or a drive. A flash that goes wrong costs the device, so
    /// Odysync does not do it.
    fn firmware(maker: Option<&Maker>) -> Self {
        if maker.is_none_or(|m| m.page.is_none()) {
            return Self::none(maker);
        }
        let en = "Only the manufacturer has firmware for this. Odysync shows the version but \
                  does not install firmware.";
        Self::new(Way::Maker, maker, "hardware.way.firmware", en).or_by_the_maker(maker)
    }

    fn board(maker: Option<&Maker>) -> Self {
        let en = "A mainboard has no version of its own. Its firmware is listed separately.";
        Self::new(Way::Maker, maker, "hardware.way.board", en)
    }

    fn none(maker: Option<&Maker>) -> Self {
        let en = "Odysync knows no official way to update this.";
        Self::new(Way::None, maker, "hardware.way.none", en)
    }
}

// ── Firmware, mainboard and drives: the same on every system ────────────────

/// What the firmware says about the computer. Without its serial numbers.
#[derive(Debug, Default)]
struct Computer {
    system_maker: String,
    system_name: String,
    /// Lenovo writes the name people know here.
    system_version: String,
    board_maker: String,
    board_name: String,
    version: String,
    /// `05/17/2024`
    date: String,
}

/// They sell mainboards on their own, under a name of their own. For every
/// other maker the computer's name leads to the right page.
const SELLS_BOARDS: &[&str] = &["MSI", "ASUS", "GIGABYTE", "ASRock", "Biostar", "Supermicro"];

impl Computer {
    fn items(&self, fwupd: bool) -> Vec<HardwareItem> {
        let board_maker = makers::by_name(&self.board_maker);
        let system_maker = makers::by_name(&self.system_maker);
        let own_board = board_maker.is_some_and(|m| SELLS_BOARDS.contains(&m.name));
        let board_name = filled_in(&self.board_name);
        let system_name = filled_in(&self.system_version)
            .filter(|_| system_maker.is_some_and(|m| m.name == "Lenovo"))
            .or_else(|| filled_in(&self.system_name));

        let shown = |maker: Option<&Maker>, written: &str| {
            maker
                .map(|m| m.name.to_string())
                .or_else(|| filled_in(written))
        };
        let board_shown = shown(board_maker, &self.board_maker);
        let (maker, manufacturer, name) = match own_board {
            true => (
                board_maker,
                board_shown.clone(),
                board_name.clone().or(system_name),
            ),
            false => (
                system_maker.or(board_maker),
                shown(system_maker, &self.system_maker).or_else(|| board_shown.clone()),
                system_name.or_else(|| board_name.clone()),
            ),
        };

        let mut items = Vec::new();
        if let Some(version) = filled_in(&self.version) {
            items.push(HardwareItem {
                id: "firmware".into(),
                kind: HardwareKind::Firmware,
                name: name.unwrap_or_else(|| "BIOS/UEFI".into()),
                manufacturer,
                count: 1,
                version: Some(version),
                version_of: Some(VersionOf::Firmware),
                driver_by: None,
                date: american_date(&self.date),
                update: match fwupd {
                    true => HardwareUpdate::odysync("fwupd", maker),
                    false => HardwareUpdate::firmware(maker),
                },
            });
        }
        if let Some(name) = board_name {
            items.push(HardwareItem {
                id: "mainboard".into(),
                kind: HardwareKind::Mainboard,
                name,
                manufacturer: board_shown,
                count: 1,
                version: None,
                version_of: None,
                driver_by: None,
                date: None,
                update: HardwareUpdate::board(board_maker),
            });
        }
        items
    }
}

/// `None` for what a maker forgot to fill in.
fn filled_in(text: &str) -> Option<String> {
    const LEFT_OUT: &[&str] = &[
        "to be filled by o.e.m",
        "default string",
        "system manufacturer",
        "system product name",
        "system version",
        "base board",
        "not applicable",
        "not specified",
        "o.e.m",
        "none",
        "unknown",
        "n/a",
    ];
    let text = text.trim();
    let lower = text.to_lowercase();
    let left_out = LEFT_OUT.contains(&lower.trim_end_matches('.'));
    (!text.is_empty() && !left_out).then(|| text.to_string())
}

fn drive(vendor: &str, model: &str, firmware: &str, fwupd: bool) -> Option<HardwareItem> {
    let (vendor, model) = (vendor.trim(), model.trim());
    // Only what speaks SCSI has a vendor of its own; the rest says "ATA" or
    // "NVMe" there.
    let vendor = match vendor.to_ascii_lowercase().as_str() {
        "ata" | "nvme" | "usb" => "",
        _ => vendor,
    };
    if model.is_empty() && vendor.is_empty() {
        return None;
    }
    let name = match model.to_lowercase().starts_with(&vendor.to_lowercase()) {
        true => model.to_string(),
        false => format!("{vendor} {model}").trim().to_string(),
    };
    let maker = makers::by_drive(&name);
    Some(HardwareItem {
        id: format!("drive:{}", slug(&name)),
        kind: HardwareKind::Drive,
        manufacturer: maker
            .map(|m| m.name.to_string())
            .or_else(|| filled_in(vendor)),
        name,
        count: 1,
        version: filled_in(firmware),
        version_of: Some(VersionOf::Firmware),
        driver_by: None,
        date: None,
        update: match fwupd {
            true => HardwareUpdate::odysync("fwupd", maker),
            false => HardwareUpdate::firmware(maker),
        },
    })
}

fn slug(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<String> = words
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join("-")
}

/// `05/17/2024`, `5/17/2024` or `5-17-2024` as `2024-05-17`.
pub(crate) fn american_date(text: &str) -> Option<String> {
    let mut parts = text.trim().split(['/', '-']).map(|p| p.parse::<i16>().ok());
    let (month, day, year) = (parts.next()??, parts.next()??, parts.next()??);
    let (month, day) = (i8::try_from(month).ok()?, i8::try_from(day).ok()?);
    // The first BIOS dates had two digits for the year.
    let year = if year < 100 { year + 1900 } else { year };
    jiff::civil::Date::new(year, month, day)
        .ok()
        .map(|d| d.to_string())
}

/// Not the placeholder dates of Microsoft and Intel: both stamp drivers with a
/// day long past, so that every other driver counts as newer.
#[cfg(any(windows, test))]
pub(crate) fn honest_date(date: Option<String>) -> Option<String> {
    date.filter(|d| d != "2006-06-21" && d != "1968-07-18")
}

/// A name without what tells one device from the next of its kind: a network
/// printer likes to add its address, Windows adds `#2`.
fn plain_name(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let is_address = |word: &str| {
        let digits: String = word.chars().filter(char::is_ascii_alphanumeric).collect();
        let mark = |c: char| matches!(c, ':' | '-' | '(' | ')');
        digits.len() >= 12
            && digits.bytes().all(|b| b.is_ascii_hexdigit())
            && word.chars().all(|c| c.is_ascii_hexdigit() || mark(c))
    };
    let is_number = |word: &str| {
        word.strip_prefix('#')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|w| !is_address(w) && !is_number(w))
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests;
