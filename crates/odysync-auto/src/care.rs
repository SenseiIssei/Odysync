//! What care does: the updates that pass every rule, then the safe cleanup.
//!
//! Deliberately narrower than `apply` followed by `clean --apply`: no drivers,
//! firmware, OS upgrades or developer packages (pip, npm, cargo …) and no
//! opt-in or destructive cleanup categories. The command line and the
//! background run both plan here, so they cannot drift apart.

use odysync_core::cleanup::{CleanupCategory, CleanupFinding};
use odysync_core::config::Config;
use odysync_core::model::{PlannedUpdate, UpdateCandidate};

/// Everything one run would do, decided before anything is changed.
pub struct CarePlan {
    /// Updates care may install, and those a rule holds back.
    pub updates: Vec<PlannedUpdate>,
    /// Updates that wait for a person, see `BackendKind::in_unattended_care`.
    pub attended: Vec<PlannedUpdate>,
    pub to_clean: Vec<CleanupCategory>,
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
        let safe = |f: &&CleanupFinding| {
            f.is_actionable()
                && f.category.selected_by_default()
                && !f.category.reversibility().needs_explicit_confirmation()
        };
        Self {
            updates,
            attended,
            to_clean: findings.iter().filter(safe).map(|f| f.category).collect(),
            reclaimable_bytes: findings.iter().filter(safe).map(|f| f.bytes).sum(),
        }
    }

    /// How many updates would be installed.
    pub fn actionable(&self) -> usize {
        self.updates.iter().filter(|p| p.is_actionable()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::Version;
    use odysync_core::model::{BackendKind, PackageId};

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
}
