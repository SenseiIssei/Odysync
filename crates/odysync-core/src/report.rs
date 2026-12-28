//! Machine- and human-readable run reports.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::history::Receipt;
use crate::model::{ApplyOutcome, PackageId};
use crate::said::Said;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub started: Timestamp,
    pub finished: Option<Timestamp>,
    pub entries: Vec<ReportEntry>,
    /// Set when a backend signalled that a reboot is needed to finish.
    pub reboot_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportEntry {
    pub package: PackageId,
    pub name: String,
    pub outcome: ApplyOutcome,
    /// Why it did not work, when the outcome only has a sentence for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Said>,
    /// Where it came from, if its source says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<Receipt>,
}

impl ReportEntry {
    /// Why this update was not installed, as an id with values. `None` when it
    /// was.
    pub fn said(&self) -> Option<Said> {
        if let Some(why) = &self.why {
            return Some(why.clone());
        }
        Some(match &self.outcome {
            ApplyOutcome::Updated { .. } => return None,
            ApplyOutcome::Skipped { reason } => reason.said(),
            ApplyOutcome::DidNotConverge { expected, actual } => Said::new(
                "apply.notConfirmed",
                "Version {expected} was to be installed, but {actual} is",
            )
            .with("expected", expected.as_str())
            .with("actual", actual.as_str()),
            ApplyOutcome::VerificationFailed { detail } | ApplyOutcome::Failed { detail } => {
                Said::new("apply.failed", "{detail}").with("detail", detail.as_str())
            }
        })
    }
}

impl Default for RunReport {
    fn default() -> Self {
        Self::new()
    }
}

impl RunReport {
    pub fn new() -> Self {
        Self {
            started: Timestamp::now(),
            finished: None,
            entries: Vec::new(),
            reboot_required: false,
        }
    }

    pub fn push(&mut self, package: PackageId, name: String, outcome: ApplyOutcome) {
        self.push_with(package, name, outcome, None);
    }

    /// [`push`](Self::push) with the reason as an id.
    pub fn push_with(
        &mut self,
        package: PackageId,
        name: String,
        outcome: ApplyOutcome,
        why: Option<Said>,
    ) {
        self.entries.push(ReportEntry {
            package,
            name,
            outcome,
            why,
            receipt: None,
        });
    }

    pub fn finish(&mut self) {
        self.finished = Some(Timestamp::now());
    }

    pub fn updated(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.outcome.is_success())
            .count()
    }

    pub fn failed(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| {
                matches!(
                    e.outcome,
                    ApplyOutcome::Failed { .. }
                        | ApplyOutcome::VerificationFailed { .. }
                        | ApplyOutcome::DidNotConverge { .. }
                )
            })
            .count()
    }

    pub fn skipped(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e.outcome, ApplyOutcome::Skipped { .. }))
            .count()
    }

    /// Process exit code: non-zero when anything actually failed. Skips are
    /// deliberate decisions, not failures, so they do not affect this.
    pub fn exit_code(&self) -> i32 {
        if self.failed() > 0 { 1 } else { 0 }
    }

    /// Render the report as human-readable text, suitable for a `.txt` file.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str("Odysync — Run Report\n");
        out.push_str(&format!("Started:  {}\n", self.started));
        out.push_str(&format!(
            "Finished: {}\n",
            self.finished
                .map(|t| t.to_string())
                .unwrap_or_else(|| "-".into())
        ));
        out.push('\n');

        if self.reboot_required {
            out.push_str("Reboot required: yes\n\n");
        }

        for entry in &self.entries {
            let line = match &entry.outcome {
                ApplyOutcome::Updated { from, to } => {
                    format!("  ok   {} {} -> {}", entry.name, from, to)
                }
                ApplyOutcome::DidNotConverge { expected, actual } => {
                    format!(
                        "  !!   {} reported success but is at {actual}, expected {expected}",
                        entry.name
                    )
                }
                ApplyOutcome::VerificationFailed { detail } => {
                    format!("  !!   {} failed verification: {detail}", entry.name)
                }
                ApplyOutcome::Failed { detail } => {
                    format!("  !!   {} failed: {detail}", entry.name)
                }
                ApplyOutcome::Skipped { reason } => {
                    format!("  --   {} skipped: {reason}", entry.name)
                }
            };
            out.push_str(&line);
            out.push('\n');
        }

        out.push_str(&format!(
            "\nSummary: {} updated, {} failed, {} skipped\n",
            self.updated(),
            self.failed(),
            self.skipped()
        ));

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BackendKind, PackageId, SkipReason};

    #[test]
    fn text_report_includes_summary_counts() {
        let mut report = RunReport::new();
        report.push(
            PackageId::new(BackendKind::Winget, "Mozilla.Firefox"),
            "Firefox".into(),
            ApplyOutcome::Updated {
                from: "1.0".into(),
                to: "2.0".into(),
            },
        );
        report.push(
            PackageId::new(BackendKind::Winget, "Vendor.App"),
            "App".into(),
            ApplyOutcome::Skipped {
                reason: SkipReason::Excluded,
            },
        );
        report.finish();

        let text = report.to_text();
        assert!(text.contains("1 updated"));
        assert!(text.contains("1 skipped"));
        assert!(text.contains("Firefox 1.0 -> 2.0"));
        assert!(text.contains("App skipped"));
    }
}
