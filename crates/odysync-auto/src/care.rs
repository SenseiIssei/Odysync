//! What care does: the updates that pass every rule, then the safe cleanup.
//!
//! Deliberately narrower than `apply` followed by `clean --apply`: no drivers,
//! firmware, OS upgrades or developer packages (pip, npm, cargo …), and of the
//! cleanup only what [`cleanup::unattended`] allows. The command line and the
//! background run both plan here, so they cannot drift apart.

use std::path::Path;

use jiff::Timestamp;
use odysync_core::cleanup::{self, CleanupCategory, CleanupFinding};
use odysync_core::config::Config;
use odysync_core::model::{BackendKind, PlannedUpdate, UpdateCandidate};
use odysync_core::{Backend, ReleaseAges};

/// Remember in `dir` since when each update has been on offer. With `keep`
/// off, nothing is written.
pub fn learn_ages(
    dir: &Path,
    sources: &[&dyn Backend],
    failed: &[BackendKind],
    candidates: &[UpdateCandidate],
    keep: bool,
) -> ReleaseAges {
    let mut ages = ReleaseAges::load(dir);
    let changed = ages.learn(
        candidates,
        |kind| sources.iter().any(|s| s.kind() == kind) && !failed.contains(&kind),
        |c| {
            let source = sources.iter().find(|s| s.kind() == c.id.backend);
            source.map(|s| s.release_facts(c)).unwrap_or_default()
        },
        Timestamp::now(),
    );
    if changed
        && keep
        && let Err(e) = ages.save(dir)
    {
        tracing::warn!(error = %e, "could not remember since when updates are on offer");
    }
    ages
}

/// Everything one run would do, decided before anything is changed.
pub struct CarePlan {
    /// Updates care may install, and those a rule holds back.
    pub updates: Vec<PlannedUpdate>,
    /// Updates that wait for a person, see `BackendKind::in_unattended_care`.
    pub attended: Vec<PlannedUpdate>,
    pub to_clean: Vec<CleanupCategory>,
    /// The programs whose caches may go, for `cleanup::clean_parts`.
    pub programs: Vec<String>,
    pub reclaimable_bytes: u64,
}

impl CarePlan {
    pub fn new(
        config: &Config,
        candidates: Vec<UpdateCandidate>,
        findings: &[CleanupFinding],
    ) -> Self {
        let (attended, updates) = config
            .policy
            .plan(candidates)
            .into_iter()
            .partition(|p| p.is_actionable() && !p.candidate.id.backend.in_unattended_care());
        let clean = cleanup::unattended(findings);
        Self {
            updates,
            attended,
            to_clean: clean.categories,
            programs: clean.parts,
            reclaimable_bytes: clean.bytes,
        }
    }

    /// Leave out what came out only a few days ago. For a run that nobody
    /// watches; who starts it by hand gets everything.
    pub fn wait_for_new(&mut self, config: &Config, ages: &ReleaseAges, now: Timestamp) {
        ages.hold_back(&config.policy, &mut self.updates, now);
    }

    /// How many updates would be installed.
    pub fn actionable(&self) -> usize {
        self.updates.iter().filter(|p| p.is_actionable()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::cleanup::CleanupPart;
    use odysync_core::model::PackageId;
    use odysync_core::{Said, Version};

    fn update(backend: BackendKind) -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(backend, "user:app"),
            name: "App".into(),
            installed: Version::parse("1.0"),
            available: Version::parse("1.1"),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    fn found(category: CleanupCategory, bytes: u64) -> CleanupFinding {
        CleanupFinding {
            bytes,
            file_count: usize::from(bytes > 0),
            ..CleanupFinding::empty(category)
        }
    }

    #[test]
    fn drivers_and_developer_packages_wait_for_a_person() {
        let kinds = [
            BackendKind::Direct,
            BackendKind::NvidiaGpu,
            BackendKind::Pip,
        ];
        // With administrator rights, or the rules hold the driver back already.
        let mut config = Config::default();
        config.policy.elevated = true;
        let plan = CarePlan::new(&config, kinds.map(update).into(), &[]);
        let of = |p: &[PlannedUpdate]| -> Vec<BackendKind> {
            p.iter().map(|p| p.candidate.id.backend).collect()
        };
        assert_eq!(of(&plan.updates), [BackendKind::Direct]);
        assert_eq!(of(&plan.attended), kinds[1..]);
        assert_eq!(plan.actionable(), 1);
    }

    #[test]
    fn a_new_version_waits_only_in_a_run_nobody_watches() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::default();
        let offers = vec![update(BackendKind::Direct)];
        // A dry run remembers nothing.
        learn_ages(dir.path(), &[], &[], &offers, false);
        assert_eq!(ReleaseAges::load(dir.path()), ReleaseAges::default());

        let ages = learn_ages(dir.path(), &[], &[], &offers, true);
        assert_eq!(ReleaseAges::load(dir.path()), ages);
        let mut plan = CarePlan::new(&config, offers, &[]);
        assert_eq!(plan.actionable(), 1, "by hand");
        plan.wait_for_new(&config, &ages, Timestamp::now());
        assert_eq!(plan.actionable(), 0);
        let said = plan.updates[0].blocked_by.as_ref().unwrap().said();
        assert_eq!(said.id, "reason.tooNew");
        assert_eq!(said.args["n"], 3);
        assert_eq!(said.args["version"], "1.1");
    }

    /// Whatever categories there will be: care takes the ones that are
    /// selected by default and nothing else.
    #[test]
    fn only_safe_categories_are_cleaned_and_counted() {
        let findings: Vec<_> = CleanupCategory::ALL.iter().map(|c| found(*c, 10)).collect();
        let plan = CarePlan::new(&Config::default(), Vec::new(), &findings);
        assert!(!plan.to_clean.is_empty());
        assert!(plan.to_clean.iter().all(|c| c.selected_by_default()));
        assert!(!plan.to_clean.contains(&CleanupCategory::BrowserCache));
        assert_eq!(plan.reclaimable_bytes, 10 * plan.to_clean.len() as u64);

        let nothing: Vec<_> = CleanupCategory::ALL.iter().map(|c| found(*c, 0)).collect();
        let plan = CarePlan::new(&Config::default(), Vec::new(), &nothing);
        assert!(plan.to_clean.is_empty());
    }

    /// The browser cache goes program by program: a browser that is open, or
    /// that nobody allowed, keeps its cache.
    #[test]
    fn of_the_browsers_only_those_allowed_are_cleared() {
        let part = |id: &str, automatic: bool| CleanupPart {
            id: id.into(),
            name: id.into(),
            bytes: 600,
            file_count: 1,
            running: !automatic,
            automatic,
            report_only: false,
            consequence: String::new(),
            said: Said::new("test", ""),
        };
        let mut browsers = found(CleanupCategory::BrowserCache, 1200);
        browsers.parts = vec![part("closed", true), part("open", false)];

        let plan = CarePlan::new(&Config::default(), Vec::new(), &[browsers.clone()]);
        assert_eq!(plan.to_clean, [CleanupCategory::BrowserCache]);
        assert_eq!(plan.programs, ["closed"]);
        assert_eq!(plan.reclaimable_bytes, 600);

        browsers.parts.remove(0);
        let plan = CarePlan::new(&Config::default(), Vec::new(), &[browsers]);
        assert!(plan.to_clean.is_empty() && plan.programs.is_empty());
    }
}
