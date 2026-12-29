//! Drives that are almost full.
//!
//! Looked at when somebody opens the overview and at the end of each care run,
//! never in between. Only Windows: elsewhere what is free is not all that can
//! be used, macOS for one keeps back what it can delete at any time.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::files::folders::{self, PlaceKind};

const GB: u64 = 1 << 30;

/// Makers put their recovery on small drives that are full by design.
const SMALLEST: u64 = 32 * GB;

/// The worse one is the greater one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FullLevel {
    Low,
    /// The next large update may not fit.
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullDrive {
    pub path: PathBuf,
    /// Windows is on it.
    pub system: bool,
    pub level: FullLevel,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

/// The built-in drives that are almost full, the one with Windows first. Only
/// asks for two numbers per drive.
pub fn check() -> Vec<FullDrive> {
    let system = std::env::var("SystemDrive").unwrap_or_default();
    let is_system = |path: &PathBuf| {
        let path = path.to_string_lossy();
        !system.is_empty() && path.trim_end_matches('\\').eq_ignore_ascii_case(&system)
    };
    let mut full: Vec<FullDrive> = folders::places()
        .into_iter()
        .filter(|place| place.kind == PlaceKind::Drive)
        .filter_map(|place| {
            let (total_bytes, free_bytes) = place.total_bytes.zip(place.free_bytes)?;
            let system = is_system(&place.path);
            Some(FullDrive {
                level: level(total_bytes, free_bytes, system)?,
                path: place.path,
                system,
                free_bytes,
                total_bytes,
            })
        })
        .collect();
    full.sort_by_key(|drive| !drive.system);
    full
}

/// A share of the drive, but no more than a fixed size: a tenth of a large
/// drive is plenty of room.
fn level(total: u64, free: u64, system: bool) -> Option<FullLevel> {
    if total < SMALLEST && !system {
        None
    } else if free < (total / 20).min(5 * GB) {
        Some(FullLevel::Critical)
    } else if free < (total / 10).min(20 * GB) {
        Some(FullLevel::Low)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_counts_as_full_depends_on_the_size_up_to_a_point() {
        use FullLevel::{Critical, Low};
        for (total, free, expected) in [
            // A tenth of a small drive.
            (128, 13, None),
            (128, 12, Some(Low)),
            (128, 4, Some(Critical)),
            // 20 GB of a large one, however large.
            (1000, 20, None),
            (1000, 19, Some(Low)),
            (20_000, 400, None),
            (20_000, 19, Some(Low)),
            (20_000, 4, Some(Critical)),
            (64, 3, Some(Critical)),
        ] {
            assert_eq!(
                level(total * GB, free * GB, false),
                expected,
                "{total} {free}"
            );
            assert_eq!(
                level(total * GB, free * GB, true),
                expected,
                "{total} {free}"
            );
        }
    }

    #[test]
    fn a_small_drive_counts_only_with_windows_on_it() {
        assert_eq!(level(16 * GB, 0, false), None);
        assert_eq!(level(16 * GB, 0, true), Some(FullLevel::Critical));
        assert_eq!(level(0, 0, false), None);
    }

    /// Reads this computer.
    #[test]
    fn this_computer_can_be_asked() {
        for drive in check() {
            assert!(drive.free_bytes < 20 * GB, "{drive:?}");
        }
    }

    /// The window and the stored report read these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        let drive = FullDrive {
            path: r"C:\".into(),
            system: true,
            level: FullLevel::Critical,
            free_bytes: 1,
            total_bytes: 2,
        };
        assert_eq!(
            serde_json::to_value(drive).unwrap(),
            serde_json::json!({
                "path": r"C:\", "system": true, "level": "critical",
                "free_bytes": 1, "total_bytes": 2,
            })
        );
    }
}
