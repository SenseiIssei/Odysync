//! `odysync-background`: unattended care for the task scheduler.
//!
//! A program of its own because of the first line: Windows opens a console
//! window for every console program it starts, and this one must not have any.

#![windows_subsystem = "windows"]

use std::process::ExitCode;

#[cfg(windows)]
use odysync_auto::helper::windows as helper;
use odysync_auto::moment::End;
use odysync_auto::notify;
use odysync_auto::run::{Options, run};

const USAGE: &str = "usage: odysync-background [--now] [--silent] [--dry-run] [--dir <directory>] \
                     | --after-restart | --remove-tasks | helper <name>";

fn main() -> ExitCode {
    // The uninstaller, before it deletes this program.
    #[cfg(windows)]
    if std::env::args_os().skip(1).eq(["--remove-tasks"]) {
        notify::forget_restart();
        return match odysync_auto::task::remove_own_tasks() {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(1)
            }
        };
    }
    // The app, through Windows' question for administrator rights.
    #[cfg(windows)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == helper::COMMAND)
    {
        return helper::main(std::env::args_os().skip(1));
    }
    // Windows, at the first sign-in after a run that needed a restart.
    if std::env::args_os().skip(1).eq(["--after-restart"]) {
        return match notify::after_restart() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e:#}");
                ExitCode::from(2)
            }
        };
    }
    let options = match parse(std::env::args_os().skip(1)) {
        Some(options) => options,
        None => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let ended = run(&options);
    if let Ok((_, Some(report))) = &ended
        && let Err(e) = notify::after_run(&options, report)
    {
        // The report is written and the work is done all the same.
        eprintln!("warning: {e:#}");
    }
    match ended {
        Ok((End::SettingsUnreadable, _)) => ExitCode::from(2),
        Ok((_, Some(report))) if !report.failed.is_empty() => ExitCode::from(1),
        // Not the right moment is an answer, not a failure.
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// `None` for anything unknown: a run that ignores what it was told could
/// install where a dry run was meant.
fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<Options> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--now" => options.now = true,
            "--silent" => options.silent = true,
            "--dry-run" => options.dry_run = true,
            "--dir" => options.dir = Some(args.next()?.into()),
            _ => return None,
        }
    }
    Some(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Option<Options> {
        parse(args.iter().map(Into::into))
    }

    #[test]
    fn what_is_not_understood_does_not_run() {
        for wrong in [
            &["--dryrun"][..],
            &["--dir"],
            &["--now", "x"],
            &["--now", "--remove-tasks"],
            &["--after-restart", "--now"],
        ] {
            assert!(parsed(wrong).is_none(), "{wrong:?}");
        }
    }

    #[test]
    fn options_are_read() {
        let options = parsed(&["--dry-run", "--now", "--dir", "x"]).unwrap();
        assert!(options.dry_run && options.now);
        assert_eq!(options.dir.as_deref(), Some("x".as_ref()));
        assert!(parsed(&["--now", "--silent"]).unwrap().silent);
        let none = parsed(&[]).unwrap();
        assert!(!none.silent && !none.dry_run && !none.now && none.dir.is_none());
    }
}
