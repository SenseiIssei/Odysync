//! The program itself, in the ways that touch nothing on this computer.

use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_odysync-background");

fn background(args: &[&str], dir: &std::path::Path) -> Option<i32> {
    Command::new(EXE)
        .args(args)
        .arg("--dir")
        .arg(dir)
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .code()
}

/// A console program gets a window from Windows whether it wants one or not.
#[cfg(windows)]
#[test]
fn windows_opens_no_console_for_it() {
    let exe = std::fs::read(EXE).unwrap();
    let u32_at = |at: usize| u32::from_le_bytes(exe[at..at + 4].try_into().unwrap()) as usize;
    let header = u32_at(0x3C);
    assert_eq!(&exe[header..header + 4], b"PE\0\0");
    // The subsystem, 68 bytes into the optional header: 2 is GUI, 3 console.
    let at = header + 24 + 68;
    assert_eq!(u16::from_le_bytes([exe[at], exe[at + 1]]), 2);
}

#[test]
fn it_ends_at_once_and_writes_nothing_when_no_run_is_due() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("auto-report.json");
    let done = format!(
        r#"{{"last_complete":"{}","runs":[]}}"#,
        jiff::Timestamp::now()
    );
    std::fs::write(&log, &done).unwrap();
    assert_eq!(background(&["--dry-run"], dir.path()), Some(0));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), done);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn it_refuses_unknown_words_and_damaged_settings() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(background(&["--dry"], dir.path()), Some(2));
    std::fs::write(dir.path().join("config.json"), "{").unwrap();
    assert_eq!(background(&["--dry-run"], dir.path()), Some(2));
}
