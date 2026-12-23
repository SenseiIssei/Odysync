//! Why an update of this source was not started, by id.
//!
//! None of these means that the source is missing on this system, so none is
//! an [`Error::unavailable`], which would say exactly that in front of the
//! reason.

use std::path::Path;

use odysync_core::Said;
use odysync_core::error::Error;

/// `exe` is what was found running, when that is known: an updater next to
/// the program counts as well, and it is not what the user would look for.
pub fn running(name: &str, exe: Option<&Path>) -> Error {
    let said = match exe {
        Some(exe) => Said::new(
            "apply.running",
            "{name} is running ({path}); close it and try again",
        )
        .with("path", exe.display().to_string()),
        None => Said::new("apply.running", "{name} is running; close it and try again"),
    };
    Error::Said(said.with("name", name))
}

/// The program's own updater is at work. Two of them would replace the same
/// files at the same time.
#[cfg(any(windows, test))]
pub fn updating_itself(name: &str) -> Error {
    let en = "{name} is updating itself right now; try again when it is done";
    Error::Said(Said::new("apply.updatingItself", en).with("name", name))
}

pub fn not_installed(name: &str) -> Error {
    let en = "{name} is no longer installed where the scan found it";
    Error::Said(Said::new("apply.notInstalled", en).with("name", name))
}

pub fn no_installer(name: &str) -> Error {
    let en = "the publisher of {name} no longer offers an update for this computer";
    Error::Said(Said::new("apply.noInstaller", en).with("name", name))
}

#[cfg(any(windows, test))]
pub fn running_unknown(detail: String) -> Error {
    let en = "could not tell which programs are running: {detail}";
    Error::Said(Said::new("apply.runningUnknown", en).with("detail", detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(error: Error, id: &str, text: &str) {
        assert_eq!(error.said().id, id);
        assert_eq!(error.to_string(), text, "the reason and nothing before it");
        assert!(!error.is_retryable());
    }

    #[test]
    fn an_open_program_is_the_whole_reason() {
        let error = running("Notepad++", Some(Path::new("gup.exe")));
        assert_eq!(error.said().args["name"], "Notepad++");
        assert_eq!(error.said().args["path"], "gup.exe");
        check(
            error,
            "apply.running",
            "Notepad++ is running (gup.exe); close it and try again",
        );
    }

    #[test]
    fn an_open_program_without_a_path_is_named() {
        check(
            running("Rectangle", None),
            "apply.running",
            "Rectangle is running; close it and try again",
        );
    }

    #[test]
    fn a_program_that_updates_itself_is_left_to_it() {
        check(
            updating_itself("Google Chrome"),
            "apply.updatingItself",
            "Google Chrome is updating itself right now; try again when it is done",
        );
    }

    #[test]
    fn a_removed_program_is_said_to_be_gone() {
        check(
            not_installed("Git"),
            "apply.notInstalled",
            "Git is no longer installed where the scan found it",
        );
    }

    #[test]
    fn a_missing_installer_is_the_publishers_doing() {
        check(
            no_installer("Git"),
            "apply.noInstaller",
            "the publisher of Git no longer offers an update for this computer",
        );
    }

    #[test]
    fn not_knowing_what_runs_is_said_as_such() {
        check(
            running_unknown("access denied".into()),
            "apply.runningUnknown",
            "could not tell which programs are running: access denied",
        );
    }
}
