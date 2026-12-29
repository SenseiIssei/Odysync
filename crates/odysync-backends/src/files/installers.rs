//! Installers that were downloaded, used and forgotten.
//!
//! Only files directly in the download folder: what lies in a folder there was
//! unpacked and belongs together. And only those that say themselves what they
//! are. A file that might be the program itself is not shown.

use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use super::{Found, Group, HAS_TRASH, LargeFile, Until, is_only_in_the_cloud, list_large};

/// By then a newer version is out, and what it installed is long set up.
const OLD_DAYS: u64 = 30;

/// Less is not worth a line.
const SMALLEST: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize)]
pub struct InstallerReport {
    /// Where was looked. `None` when there is no such folder.
    pub folder: Option<PathBuf>,
    pub older_than_days: u64,
    /// Largest first.
    pub files: Vec<LargeFile>,
    pub total_bytes: u64,
    /// Stopped, or the time was up, before everything was looked at.
    pub truncated: bool,
    pub can_trash: bool,
}

/// The user's download folder, wherever it was moved to.
pub fn downloads() -> Option<PathBuf> {
    directories::UserDirs::new()?
        .download_dir()
        .map(Path::to_path_buf)
}

/// Old installers in `folder`, and the numbers to pick them by. Only reads.
pub fn find_installers(folder: Option<PathBuf>, until: Until<'_>) -> (InstallerReport, Found) {
    find_at(folder, until, SystemTime::now())
}

fn find_at(folder: Option<PathBuf>, until: Until<'_>, now: SystemTime) -> (InstallerReport, Found) {
    let mut found = Found::default();
    let mut report = InstallerReport {
        older_than_days: OLD_DAYS,
        can_trash: HAS_TRASH,
        ..Default::default()
    };
    let Some(folder) = folder else {
        return (report, found);
    };
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return (report, found);
    };
    let mut parts = HashSet::new();
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".bin") || name.ends_with(".cab") {
            parts.insert(name);
        } else if let Some(kind) = Kind::of(&name)
            && let Ok(meta) = entry.metadata()
            && meta.is_file()
            && meta.len() >= SMALLEST
            && is_old(&meta, now)
            && !is_only_in_the_cloud(&meta)
        {
            candidates.push((name, kind, entry.path()));
        }
    }
    for (name, kind, path) in candidates {
        if until.is_over() {
            report.truncated = true;
            break;
        }
        if needs_parts(&name, kind, &parts) || !kind.is_installer(&name, &path) {
            continue;
        }
        let Ok(listed) = list_large(&folder, &path) else {
            continue;
        };
        report.total_bytes += listed.was.bytes;
        report.files.push(LargeFile {
            id: Some(listed.id),
            path,
            bytes: listed.was.bytes,
            modified: listed.modified(),
            stays: None,
        });
        found.0.push(Group {
            content: None,
            files: vec![listed],
        });
    }
    report
        .files
        .sort_by_key(|file| std::cmp::Reverse(file.bytes));
    report.folder = Some(folder);
    (report, found)
}

/// By the latest of these times: a download can keep the date of the server, and
/// a copy keeps the date of the original.
fn is_old(meta: &Metadata, now: SystemTime) -> bool {
    [arrived(meta), meta.created().ok(), meta.modified().ok()]
        .into_iter()
        .flatten()
        .max()
        .and_then(|newest| now.duration_since(newest).ok())
        .is_some_and(|age| age >= Duration::from_secs(OLD_DAYS * 24 * 60 * 60))
}

/// When the file last got a new date, name or place. macOS moves the date of
/// creation back together with the date of the last change, but not this one.
#[cfg(unix)]
fn arrived(meta: &Metadata) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let seconds = u64::try_from(meta.ctime()).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// On Windows the date of creation says it.
#[cfg(not(unix))]
fn arrived(_: &Metadata) -> Option<SystemTime> {
    None
}

/// Whether the rest of it lies beside it. Taking one part away would only
/// spoil the others.
fn needs_parts(name: &str, kind: Kind, parts: &HashSet<String>) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let has_cabinets = || parts.iter().any(|part| part.ends_with(".cab"));
    parts.iter().any(|part| part.starts_with(stem))
        || (kind == Kind::Msi || stem == "setup") && has_cabinets()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Exe,
    Msi,
    /// A package format that is nothing but an installer, by its first bytes.
    Package(&'static [u8]),
}

impl Kind {
    fn of(name: &str) -> Option<Self> {
        Some(match name.rsplit_once('.')?.1 {
            "exe" => Self::Exe,
            "msi" => Self::Msi,
            "msix" | "msixbundle" | "appx" | "appxbundle" => Self::Package(b"PK\x03\x04"),
            "deb" => Self::Package(b"!<arch>\n"),
            "rpm" => Self::Package(b"\xed\xab\xee\xdb"),
            "pkg" => Self::Package(b"xar!"),
            _ => return None,
        })
    }

    fn is_installer(self, name: &str, path: &Path) -> bool {
        match self {
            Self::Msi => begins_with(path, b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"),
            Self::Package(start) => begins_with(path, start),
            Self::Exe => {
                // The name with its capital letters, which separate words.
                let name = path
                    .file_stem()
                    .map_or(name.into(), |n| n.to_string_lossy());
                Shape::read(path)
                    .is_some_and(|shape| is_installer_program(&name, &claims(path), shape))
            }
        }
    }
}

fn begins_with(path: &Path, start: &[u8]) -> bool {
    let mut bytes = [0u8; 8];
    let bytes = &mut bytes[..start.len()];
    File::open(path).is_ok_and(|mut file| file.read_exact(bytes).is_ok()) && bytes == start
}

/// What the file says about itself.
#[cfg(windows)]
fn claims(path: &Path) -> Vec<String> {
    crate::startup_items::version_details(
        path,
        &[
            "FileDescription",
            "ProductName",
            "InternalName",
            "OriginalFilename",
        ],
    )
}

#[cfg(not(windows))]
fn claims(_: &Path) -> Vec<String> {
    Vec::new()
}

/// The name alone proves nothing: "Audio Setup" can be a program that sets up
/// the sound. So it only counts together with a known kit.
fn is_installer_program(name: &str, claims: &[String], shape: Shape) -> bool {
    let says = |text: &str, wanted: &[&str]| words(text).any(|w| wanted.contains(&w.as_str()));
    let never = ["portable", "uninstall", "uninstaller", "unins", "utility"];
    if says(name, &never) || claims.iter().any(|claim| says(claim, &never)) {
        return false;
    }
    let installs = ["setup", "installer"];
    shape == Shape::Bundle
        || claims.iter().any(|claim| says(claim, &installs))
        || shape == Shape::Kit && says(name, &installs)
}

/// Lower case, also those that are only told apart by a capital letter:
/// `ChromeSetup`.
fn words(text: &str) -> impl Iterator<Item = String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut after_small = false;
    for c in text.chars() {
        if !c.is_alphabetic() || (after_small && c.is_uppercase()) {
            words.push(std::mem::take(&mut word));
        }
        if c.is_alphabetic() {
            word.extend(c.to_lowercase());
        }
        after_small = c.is_lowercase();
    }
    words.push(word);
    words.into_iter().filter(|word| !word.is_empty())
}

/// How a program file is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// A WiX bundle, which can only install.
    Bundle,
    /// Something is packed behind the program, by NSIS or 7-Zip. That can be
    /// an installer or a program in a single file.
    Kit,
    Other,
}

impl Shape {
    /// `None` when it is no program for Windows.
    fn read(path: &Path) -> Option<Self> {
        const SECTION: usize = 40;
        let mut file = File::open(path).ok()?;
        let mut dos = [0u8; 0x40];
        file.read_exact(&mut dos).ok()?;
        if &dos[..2] != b"MZ" {
            return None;
        }
        let number = |bytes: &[u8]| Some(u32::from_le_bytes(bytes.try_into().ok()?));
        let header = u64::from(number(&dos[0x3c..])?);
        file.seek(SeekFrom::Start(header)).ok()?;
        let mut pe = [0u8; 24];
        file.read_exact(&mut pe).ok()?;
        if &pe[..4] != b"PE\0\0" {
            return None;
        }
        let count = u16::from_le_bytes([pe[6], pe[7]]);
        let optional = u16::from_le_bytes([pe[20], pe[21]]);
        // Windows loads no more than that.
        if count > 96 {
            return None;
        }
        file.seek(SeekFrom::Start(header + 24 + u64::from(optional)))
            .ok()?;
        let mut sections = vec![0u8; usize::from(count) * SECTION];
        file.read_exact(&mut sections).ok()?;
        let mut end = 0;
        for section in sections.as_chunks::<SECTION>().0 {
            if &section[..8] == b".wixburn" {
                return Some(Self::Bundle);
            }
            let (size, at) = (number(&section[16..20])?, number(&section[20..24])?);
            end = end.max(u64::from(at) + u64::from(size));
        }
        file.seek(SeekFrom::Start(end)).ok()?;
        let mut behind = Vec::new();
        file.take(512).read_to_end(&mut behind).ok()?;
        let has = |mark: &[u8]| behind.windows(mark.len()).any(|part| part == mark);
        let is_kit = has(b"NullsoftInst") || has(b";!@Install@!") || has(b"7z\xbc\xaf\x27\x1c");
        Some(if is_kit { Self::Kit } else { Self::Other })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    static GO: AtomicBool = AtomicBool::new(false);

    fn in_days(days: u64) -> SystemTime {
        SystemTime::now() + Duration::from_secs(days * 24 * 60 * 60)
    }

    fn names(folder: &Path, now: SystemTime) -> Vec<String> {
        let (report, found) = find_at(Some(folder.into()), Until::stopped(&GO), now);
        assert_eq!(report.files.len(), found.0.len());
        assert_eq!(
            report.total_bytes,
            report.files.iter().map(|f| f.bytes).sum::<u64>()
        );
        let name = |f: &LargeFile| f.path.file_name().unwrap().to_string_lossy().into_owned();
        let mut names: Vec<_> = report.files.iter().map(name).collect();
        names.sort();
        names
    }

    fn write(path: &Path, start: &[u8]) {
        let mut content = start.to_vec();
        content.resize(SMALLEST as usize + 10, 0);
        std::fs::write(path, content).unwrap();
    }

    /// The smallest file that has the parts that are looked at.
    fn program(section: &[u8; 8], behind: &[u8]) -> Vec<u8> {
        let mut file = vec![0u8; 0x200];
        file[..2].copy_from_slice(b"MZ");
        file[0x3c] = 0x40;
        file[0x40..0x44].copy_from_slice(b"PE\0\0");
        file[0x46] = 1;
        let at = 0x40 + 24;
        file[at..at + 8].copy_from_slice(section);
        file[at + 16..at + 20].copy_from_slice(&0x100u32.to_le_bytes());
        file[at + 20..at + 24].copy_from_slice(&0x100u32.to_le_bytes());
        file.extend_from_slice(behind);
        file
    }

    const NSIS: &[u8] = b"\0\0\0\0\xef\xbe\xad\xdeNullsoftInst";
    const MSI: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

    #[test]
    fn installers_are_found_by_what_is_in_them() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, content: &[u8]| write(&dir.path().join(name), content);
        put("a.msi", MSI);
        put("b.MSIX", b"PK\x03\x04");
        put("c-setup.exe", &program(b".text\0\0\0", NSIS));
        put("vc_redist.x64.exe", &program(b".wixburn", b""));
        // Only called so, or something else altogether.
        put("wrong.msi", b"text");
        put("setup.exe", &program(b".text\0\0\0", b""));
        put("d-setup.exe", b"text");
        // May be the program itself.
        put("game.exe", &program(b".text\0\0\0", NSIS));
        put("tool-portable-setup.exe", &program(b".text\0\0\0", NSIS));
        put("disk.iso", b"PK\x03\x04");
        std::fs::write(dir.path().join("tiny.msi"), MSI).unwrap();
        // Unpacked things belong together.
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        put("sub/e.msi", MSI);

        assert_eq!(
            names(dir.path(), in_days(31)),
            ["a.msi", "b.MSIX", "c-setup.exe", "vc_redist.x64.exe"]
        );
        // The same files, not old enough. And a clock that is behind.
        assert_eq!(names(dir.path(), in_days(29)), [""; 0]);
        assert_eq!(names(dir.path(), SystemTime::UNIX_EPOCH), [""; 0]);
    }

    #[test]
    fn the_later_date_counts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.msi");
        write(&path, MSI);
        // As a download that keeps the date of the server.
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(long_ago).unwrap();
        drop(file);
        assert_eq!(names(dir.path(), in_days(1)), [""; 0]);
        assert_eq!(names(dir.path(), in_days(31)), ["a.msi"]);
    }

    #[test]
    fn one_part_of_several_is_not_offered() {
        let kit = program(b".text\0\0\0", NSIS);
        for (installer, part) in [
            ("setup_game_1.2.exe", "setup_game_1.2-1.bin"),
            ("Setup.exe", "data1.cab"),
            ("office.msi", "media.cab"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let start = if installer.ends_with("msi") {
                MSI
            } else {
                &kit
            };
            write(&dir.path().join(installer), start);
            assert_eq!(names(dir.path(), in_days(31)), [installer]);
            write(&dir.path().join(part), b"");
            assert_eq!(names(dir.path(), in_days(31)), [""; 0], "{installer}");
        }
    }

    #[test]
    fn a_program_has_to_say_that_it_installs() {
        let check = |name: &str, claim: &str, shape| {
            is_installer_program(name, &[claim.to_string()], shape)
        };
        use Shape::{Kit, Other};
        assert!(check("driver_booster", "Driver Booster 13 Setup", Other));
        assert!(check("Wand-12.74.0", "Setup.exe", Other));
        assert!(check("ChromeSetup", "", Kit));
        assert!(check("AppInstaller.1433", "", Kit));
        assert!(!check("ChromeSetup", "", Other));
        assert!(!check("Blitz-2.1.606", "Blitz App", Kit));
        assert!(!check("x", "BIOS Setup Utility", Other));
        assert!(!check("x-setup", "X Portable", Kit));
        assert!(!check("x", "Uninstaller Setup", Kit));
        // Only whole words.
        assert!(!check("Resetup", "Setups", Kit));
        assert_eq!(
            words("VSCodeUserSetup-x64-1.2").collect::<Vec<_>>(),
            ["vscode", "user", "setup", "x"]
        );
    }

    #[test]
    fn a_broken_program_file_is_no_installer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.exe");
        let whole = program(b".wixburn", b"");
        for length in [0, 1, 0x3f, 0x41, 0x50, 0x60] {
            std::fs::write(&path, &whole[..length]).unwrap();
            assert_eq!(Shape::read(&path), None, "{length}");
        }
        let mut far = whole.clone();
        far[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        std::fs::write(&path, far).unwrap();
        assert_eq!(Shape::read(&path), None);
        std::fs::write(&path, whole).unwrap();
        assert_eq!(Shape::read(&path), Some(Shape::Bundle));
    }

    #[test]
    fn no_folder_and_a_stopped_search_say_so() {
        let (report, _) = find_installers(None, Until::stopped(&GO));
        assert_eq!((report.folder, report.older_than_days), (None, 30));
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("a.msi"), MSI);
        let stop = AtomicBool::new(true);
        let (report, _) = find_at(Some(dir.path().into()), Until::stopped(&stop), in_days(31));
        assert!(report.truncated && report.files.is_empty());
    }

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        assert_eq!(
            serde_json::to_value(InstallerReport::default()).unwrap(),
            serde_json::json!({
                "folder": null, "older_than_days": 0, "files": [], "total_bytes": 0,
                "truncated": false, "can_trash": false,
            })
        );
    }
}
