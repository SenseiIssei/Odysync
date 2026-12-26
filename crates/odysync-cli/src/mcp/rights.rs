//! Programs that are installed for every user, updated without this process
//! having administrator rights.
//!
//! It is the helper of the app, see [`odysync_auto::helper`]: Windows asks
//! the user once per plan, and the helper takes nothing but names and versions
//! from the built-in catalog. An agent can plan such an update; it cannot
//! answer Windows for the user.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use odysync_auto::helper::call::NotStarted;
use odysync_core::RunReport;
use tokio::io::{AsyncRead, AsyncWrite};

/// After a no to Windows. Without it an agent could ask until somebody gives in.
const QUIET_FOR: Duration = Duration::from_secs(10 * 60);

/// The program that can become the helper: the one next to this one, where
/// only administrators could have replaced it.
pub fn helper_program() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let own = std::env::current_exe().ok()?;
        let program = own.with_file_name(odysync_auto::task::PROGRAM);
        (!odysync_auto::helper::windows::replaceable(&program)).then_some(program)
    }
    #[cfg(not(windows))]
    None
}

/// Start the helper. Windows asks the user first.
pub async fn start() -> Result<impl AsyncRead + AsyncWrite, NotStarted> {
    let Some(_program) = helper_program() else {
        return Err(NotStarted::Failed("its program is missing".into()));
    };
    #[cfg(windows)]
    return odysync_auto::helper::windows::start(&_program).await;
    #[cfg(not(windows))]
    Err::<tokio::io::DuplexStream, _>(NotStarted::Failed("only Windows has it".into()))
}

/// When the user last said no to Windows.
#[derive(Default)]
pub struct Declined(Option<Instant>);

impl Declined {
    pub fn note(&mut self, report: &RunReport, now: Instant) {
        let no = |e: &odysync_core::report::ReportEntry| {
            e.why.as_ref().is_some_and(|w| w.id == "apply.declined")
        };
        if report.entries.iter().any(no) {
            self.0 = Some(now);
        }
    }

    /// Whether Windows may be made to ask again.
    pub fn check(&self, now: Instant) -> Result<(), String> {
        match self.0 {
            Some(at) if now.saturating_duration_since(at) < QUIET_FOR => Err(format!(
                "The user said no when Windows asked for administrator rights. Programs \
                 installed for every user can be planned again {} minutes after that.",
                QUIET_FOR.as_secs() / 60
            )),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use odysync_core::model::{ApplyOutcome, BackendKind, PackageId, SkipReason};
    use odysync_core::{Said, SkipReason::RequiresElevation};

    use super::*;

    #[test]
    fn a_no_to_windows_is_respected_for_a_while() {
        let report = |why: Option<Said>| {
            let mut report = RunReport::new();
            let id = PackageId::new(BackendKind::Direct, "machine:git");
            let reason: SkipReason = RequiresElevation;
            report.push_with(id, "Git".into(), ApplyOutcome::Skipped { reason }, why);
            report
        };
        let (mut declined, now) = (Declined::default(), Instant::now());
        declined.note(&report(None), now);
        assert!(declined.check(now).is_ok(), "nobody was asked");
        declined.note(&report(Some(Said::new("apply.declined", "no"))), now);
        assert!(declined.check(now).is_err());
        assert!(declined.check(now + QUIET_FOR).is_ok());
    }

    /// This one lies in a build folder, where everybody could replace it.
    #[test]
    fn a_program_from_anywhere_gets_no_helper() {
        assert_eq!(helper_program(), None);
    }
}
