//! The safety policy: decides which offered updates are allowed to run.
//!
//! This module is the reason the rewrite exists. Every rule here maps to a way
//! the previous Python version could damage an installation:
//!
//!   * it upgraded packages whose installed version was `Unknown`, which
//!     regularly sidegraded or downgraded them
//!   * it compared versions as strings, so 1.10 looked older than 1.9
//!   * on a failed upgrade it fell back to `winget install`, reinstalling the
//!     package from scratch over a working copy and wiping its state
//!
//! The engine is pure: it takes candidates and configuration, and returns
//! decisions. No I/O, no process spawning — which is what makes it testable.

use serde::{Deserialize, Serialize};

use crate::model::{BackendKind, PackageId, PlannedUpdate, SkipReason, UpdateCandidate};
use crate::version::Version;

/// User-tunable safety settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Policy {
    /// Only install final releases; never beta/rc/nightly builds.
    pub stable_only: bool,
    /// Refuse to act when either version is unparseable.
    ///
    /// Turning this off is what `winget --include-unknown` effectively does,
    /// so it stays on unless the user knowingly opts out per package.
    pub require_known_versions: bool,
    /// How many days a new version has to be out before automatic care
    /// installs it, see [`crate::release_age`]. Never holds back an update that
    /// somebody starts by hand. 0 switches it off.
    pub minimum_age: u32,
    /// Packages never to touch, by `backend:id` or bare id.
    pub exclude: Vec<String>,
    /// Packages pinned to a specific version, or held at their current one.
    pub holds: Vec<Hold>,
    /// Versions the user took back. Only something newer is offered again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub taken_back: Vec<TakenBack>,
    /// Whether the running process currently has admin/root rights.
    #[serde(skip)]
    pub elevated: bool,
    /// Whether programs installed for every user can be updated all the same,
    /// because somebody is there to answer Windows' question for them. Only
    /// for [`BackendKind::Direct`](crate::model::BackendKind::Direct).
    #[serde(skip)]
    pub asks_for_rights: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            stable_only: true,
            require_known_versions: true,
            minimum_age: 3,
            exclude: Vec::new(),
            holds: Vec::new(),
            taken_back: Vec::new(),
            elevated: false,
            asks_for_rights: false,
        }
    }
}

/// A package the user has pinned or frozen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Hold {
    /// `backend:id` or a bare native id.
    pub package: String,
    /// When set, only this exact version may be installed. When `None`, the
    /// package is frozen at whatever is installed.
    pub pin: Option<String>,
    /// Free-text reason, shown back to the user when the hold blocks an update.
    pub note: Option<String>,
}

/// An update that was undone, see [`crate::kept_versions`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakenBack {
    /// `backend:id`.
    pub package: String,
    pub version: String,
}

impl Policy {
    /// Do not offer `version` of `package` again. Replaces an earlier one.
    pub fn take_back(&mut self, package: &str, version: &str) {
        self.taken_back
            .retain(|t| !t.package.eq_ignore_ascii_case(package));
        self.taken_back.push(TakenBack {
            package: package.into(),
            version: version.into(),
        });
    }

    /// Drop every hold that applies to `id`, whichever way it was written
    /// down. Returns how many there were.
    ///
    /// A hold can name a package as `backend:id`, by its bare id or by an
    /// alias, in any case; releasing only the exact spelling left the others
    /// in force with no way to lift them from the app.
    pub fn release(&mut self, id: &PackageId) -> usize {
        let candidate = UpdateCandidate {
            id: id.clone(),
            name: String::new(),
            installed: Version::parse(""),
            available: Version::parse(""),
            size_bytes: None,
            expected_sha256: None,
        };
        let before = self.holds.len() + self.taken_back.len();
        self.holds
            .retain(|h| !Self::matches(&h.package, &candidate));
        self.taken_back
            .retain(|t| !Self::matches(&t.package, &candidate));
        before - self.holds.len() - self.taken_back.len()
    }

    /// Does `pattern` refer to this candidate? Matches either the fully
    /// qualified `backend:id` or the bare native id, case-insensitively.
    fn matches(pattern: &str, candidate: &UpdateCandidate) -> bool {
        let pattern = pattern.trim();
        if pattern.is_empty() {
            // A blank line in `exclude` would otherwise match a package whose
            // native id is empty, and silently skipping an update is exactly
            // the failure mode this engine exists to prevent.
            return false;
        }

        if pattern.eq_ignore_ascii_case(&candidate.id.to_string())
            || pattern.eq_ignore_ascii_case(&candidate.id.native)
        {
            return true;
        }

        // The alias, and `backend:alias`. Windows updates are the case that
        // needs this: their native id must be `<guid>.<revision>` for the
        // Update Agent, but a user holds `KB5101650`.
        match &candidate.id.alias {
            Some(alias) => {
                pattern.eq_ignore_ascii_case(alias)
                    || pattern
                        .eq_ignore_ascii_case(&format!("{}:{alias}", candidate.id.backend.id()))
            }
            None => false,
        }
    }

    /// Run one candidate through every rule, returning the first that blocks
    /// it. `None` means the update may proceed.
    pub fn evaluate(&self, candidate: &UpdateCandidate) -> Option<SkipReason> {
        // 1. Explicit exclusions win over everything.
        if self.exclude.iter().any(|p| Self::matches(p, candidate)) {
            return Some(SkipReason::Excluded);
        }

        // 2. Holds and pins.
        if let Some(hold) = self
            .holds
            .iter()
            .find(|h| Self::matches(&h.package, candidate))
        {
            match &hold.pin {
                // Pinned to exactly this version: allow only that one through.
                Some(pin) if pin.trim() == candidate.available.raw().trim() => {}
                _ => {
                    return Some(SkipReason::Held {
                        note: hold.note.clone(),
                    });
                }
            }
        }

        // Taken back: neither that version nor one that cannot be shown to be
        // newer than it.
        let taken_back = self.taken_back.iter().find(|t| {
            Self::matches(&t.package, candidate)
                && !Version::parse(&t.version).is_upgrade_to(&candidate.available)
        });
        if let Some(taken_back) = taken_back {
            return Some(SkipReason::TakenBack {
                version: taken_back.version.clone(),
            });
        }

        // 3. What is known to be no upgrade is no update at all, so the rules
        //    below have nothing to say about it: without this, a driver that is
        //    installed already waited for administrator rights.
        let known = candidate.installed.is_known() && candidate.available.is_known();
        if known && !candidate.installed.is_upgrade_to(&candidate.available) {
            return Some(SkipReason::NotAnUpgrade);
        }

        // 4. Elevation constraints. Store apps silently corrupt their install
        //    state when driven from an elevated process, so this is a hard no.
        if candidate.id.backend.forbids_elevation() && self.elevated {
            return Some(SkipReason::RequiresUnelevated);
        }
        let by_helper = self.asks_for_rights && candidate.id.backend == BackendKind::Direct;
        if candidate.requires_elevation() && !self.elevated && !by_helper {
            return Some(SkipReason::RequiresElevation);
        }

        // 5. Version sanity. This is the core guard.
        if self.require_known_versions {
            if !candidate.installed.is_known() {
                return Some(SkipReason::UnknownInstalledVersion);
            }
            if !candidate.available.is_known() {
                return Some(SkipReason::UnknownAvailableVersion);
            }
        }

        // 6. Never move sideways or backwards. Known versions were compared
        //    above; `is_upgrade_to` returns false for unknown ones, so this
        //    catches the case where the user disabled `require_known_versions`.
        if !candidate.installed.is_upgrade_to(&candidate.available) {
            return Some(SkipReason::NotAnUpgrade);
        }

        // 7. Stable channel enforcement.
        if self.stable_only && candidate.available.is_prerelease() {
            return Some(SkipReason::PrereleaseBlocked {
                version: candidate.available.raw().to_string(),
            });
        }

        None
    }

    /// Like [`plan`](Self::plan), for programs that are not there yet and that
    /// somebody asked for by name. Holds and exclusions are about updates and
    /// have nothing to say here.
    pub fn plan_installs(&self, candidates: Vec<UpdateCandidate>) -> Vec<PlannedUpdate> {
        candidates
            .into_iter()
            .map(|candidate| {
                let by_helper = self.asks_for_rights && candidate.id.backend == BackendKind::Direct;
                let rights = self.elevated || by_helper || !candidate.requires_elevation();
                let blocked_by = if !candidate.available.is_known() {
                    Some(SkipReason::UnknownAvailableVersion)
                } else if !rights {
                    Some(SkipReason::RequiresElevation)
                } else {
                    None
                };
                PlannedUpdate {
                    candidate,
                    blocked_by,
                }
            })
            .collect()
    }

    /// Evaluate a whole batch, preserving input order.
    pub fn plan(&self, candidates: Vec<UpdateCandidate>) -> Vec<PlannedUpdate> {
        candidates
            .into_iter()
            .map(|candidate| {
                let blocked_by = self.evaluate(&candidate);
                PlannedUpdate {
                    candidate,
                    blocked_by,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(installed: &str, available: &str) -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(BackendKind::Winget, "Mozilla.Firefox"),
            name: "Firefox".into(),
            installed: Version::parse(installed),
            available: Version::parse(available),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    fn policy() -> Policy {
        Policy::default()
    }

    #[test]
    fn a_hold_is_released_however_it_was_written() {
        let id = PackageId::new(BackendKind::Winget, "Mozilla.Firefox");
        for written in [
            "winget:Mozilla.Firefox",
            "Mozilla.Firefox",
            "mozilla.firefox",
            " WINGET:mozilla.firefox ",
        ] {
            let hold = |package: &str| Hold {
                package: package.into(),
                pin: None,
                note: None,
            };
            let mut p = Policy {
                holds: vec![hold(written), hold("Other.Package")],
                ..Policy::default()
            };
            assert_eq!(p.release(&id), 1, "{written:?}");
            assert_eq!(p.holds.len(), 1);
            assert_eq!(p.release(&id), 0);
        }
    }

    #[test]
    fn a_version_that_was_taken_back_waits_for_a_newer_one() {
        let mut p = policy();
        p.take_back("winget:Mozilla.Firefox", "1.1.0");
        p.take_back("winget:mozilla.firefox", "1.2.0");
        for (offered, blocked) in [("1.1.0", true), ("1.2.0", true), ("1.2.1", false)] {
            let reason = p.evaluate(&candidate("1.0.0", offered));
            let version = "1.2.0".to_string();
            assert_eq!(
                reason,
                blocked.then_some(SkipReason::TakenBack { version }),
                "{offered}"
            );
        }
        let json = serde_json::to_string(&p).unwrap();
        let mut read: Policy = serde_json::from_str(&json).unwrap();
        assert_eq!(read.taken_back, p.taken_back);
        assert_eq!(read.release(&candidate("1", "2").id), 1);
        assert_eq!(read.evaluate(&candidate("1.0.0", "1.2.0")), None);
    }

    /// A Windows update: native id is `<guid>.<revision>`, but the name a user
    /// knows it by — and will type into a hold — is the KB number.
    fn windows_update_candidate() -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(
                BackendKind::WindowsUpdate,
                "11111111-2222-3333-4444-555555555555.3",
            )
            .with_alias("KB5101650"),
            name: "2026-07 Sicherheitsupdate (KB5101650)".into(),
            installed: Version::parse("0"),
            available: Version::parse("3"),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    #[test]
    fn a_windows_update_can_be_held_by_its_kb_number() {
        let c = windows_update_candidate();

        for pattern in [
            "KB5101650",
            "kb5101650",
            "  KB5101650  ",
            "windows-update:KB5101650",
        ] {
            let p = Policy {
                holds: vec![Hold {
                    package: pattern.into(),
                    pin: None,
                    note: None,
                }],
                ..Policy::default()
            };
            assert!(
                matches!(p.evaluate(&c), Some(SkipReason::Held { .. })),
                "hold pattern {pattern:?} did not match"
            );
        }
    }

    #[test]
    fn the_guid_handle_still_works_alongside_the_kb_alias() {
        let c = windows_update_candidate();
        let p = Policy {
            exclude: vec!["11111111-2222-3333-4444-555555555555.3".into()],
            ..Policy::default()
        };
        assert_eq!(p.evaluate(&c), Some(SkipReason::Excluded));
    }

    #[test]
    fn a_different_kb_number_does_not_match() {
        let c = windows_update_candidate();
        let p = Policy {
            exclude: vec!["KB5101651".into()],
            ..Policy::default()
        };
        // Blocked for needing elevation, not for being excluded.
        assert_ne!(p.evaluate(&c), Some(SkipReason::Excluded));
    }

    /// A stray blank line in `exclude` must not silently skip every update.
    #[test]
    fn an_empty_pattern_matches_nothing() {
        let p = Policy {
            exclude: vec!["".into(), "   ".into()],
            ..Policy::default()
        };
        assert_eq!(p.evaluate(&candidate("1.0.0", "1.1.0")), None);
    }

    #[test]
    fn a_genuine_upgrade_is_allowed() {
        assert_eq!(policy().evaluate(&candidate("1.0.0", "1.1.0")), None);
    }

    #[test]
    fn unknown_installed_version_is_refused() {
        // The exact case that corrupted installs before: winget reports
        // "Unknown" and the old code upgraded anyway.
        assert_eq!(
            policy().evaluate(&candidate("Unknown", "1.1.0")),
            Some(SkipReason::UnknownInstalledVersion)
        );
    }

    #[test]
    fn unknown_available_version_is_refused() {
        assert_eq!(
            policy().evaluate(&candidate("1.0.0", "")),
            Some(SkipReason::UnknownAvailableVersion)
        );
    }

    #[test]
    fn downgrades_are_refused() {
        assert_eq!(
            policy().evaluate(&candidate("2.0.0", "1.9.0")),
            Some(SkipReason::NotAnUpgrade)
        );
    }

    #[test]
    fn same_version_is_refused() {
        assert_eq!(
            policy().evaluate(&candidate("1.2.3", "1.2.3")),
            Some(SkipReason::NotAnUpgrade)
        );
        // ...including when written with different padding.
        assert_eq!(
            policy().evaluate(&candidate("1.2", "1.2.0")),
            Some(SkipReason::NotAnUpgrade)
        );
    }

    #[test]
    fn lexical_downgrade_trap_is_refused() {
        // 1.10.0 -> 1.9.0 looks like an upgrade to a string comparison.
        assert_eq!(
            policy().evaluate(&candidate("1.10.0", "1.9.0")),
            Some(SkipReason::NotAnUpgrade)
        );
    }

    #[test]
    fn prereleases_are_blocked_by_default_and_allowed_when_opted_in() {
        let c = candidate("1.0.0", "2.0.0-beta.1");
        assert_eq!(
            policy().evaluate(&c),
            Some(SkipReason::PrereleaseBlocked {
                version: "2.0.0-beta.1".into()
            })
        );

        let opted_in = Policy {
            stable_only: false,
            ..Policy::default()
        };
        assert_eq!(opted_in.evaluate(&c), None);
    }

    #[test]
    fn disabling_known_version_checks_still_refuses_unorderable_pairs() {
        // Even with the guard off, an unknown version can never be *proven*
        // newer, so it must not install.
        let loose = Policy {
            require_known_versions: false,
            ..Policy::default()
        };
        assert_eq!(
            loose.evaluate(&candidate("Unknown", "1.1.0")),
            Some(SkipReason::NotAnUpgrade)
        );
    }

    #[test]
    fn exclusions_match_qualified_and_bare_ids() {
        let by_bare = Policy {
            exclude: vec!["Mozilla.Firefox".into()],
            ..Policy::default()
        };
        assert_eq!(
            by_bare.evaluate(&candidate("1.0.0", "1.1.0")),
            Some(SkipReason::Excluded)
        );

        let by_qualified = Policy {
            exclude: vec!["winget:Mozilla.Firefox".into()],
            ..Policy::default()
        };
        assert_eq!(
            by_qualified.evaluate(&candidate("1.0.0", "1.1.0")),
            Some(SkipReason::Excluded)
        );
    }

    #[test]
    fn exclusion_matching_is_case_insensitive() {
        let p = Policy {
            exclude: vec!["mozilla.firefox".into()],
            ..Policy::default()
        };
        assert_eq!(
            p.evaluate(&candidate("1.0.0", "1.1.0")),
            Some(SkipReason::Excluded)
        );
    }

    #[test]
    fn a_hold_without_a_pin_freezes_the_package() {
        let p = Policy {
            holds: vec![Hold {
                package: "Mozilla.Firefox".into(),
                pin: None,
                note: Some("breaks my extension".into()),
            }],
            ..Policy::default()
        };
        assert_eq!(
            p.evaluate(&candidate("1.0.0", "1.1.0")),
            Some(SkipReason::Held {
                note: Some("breaks my extension".into())
            })
        );
    }

    #[test]
    fn a_pin_admits_only_the_pinned_version() {
        let p = Policy {
            holds: vec![Hold {
                package: "Mozilla.Firefox".into(),
                pin: Some("1.1.0".into()),
                note: None,
            }],
            ..Policy::default()
        };
        assert_eq!(p.evaluate(&candidate("1.0.0", "1.1.0")), None);
        assert_eq!(
            p.evaluate(&candidate("1.0.0", "1.2.0")),
            Some(SkipReason::Held { note: None })
        );
    }

    #[test]
    fn store_apps_are_refused_while_elevated() {
        let mut c = candidate("1.0.0", "1.1.0");
        c.id = PackageId::new(BackendKind::MsStore, "9NBLGGH4NNS1");
        let p = Policy {
            elevated: true,
            ..Policy::default()
        };
        assert_eq!(p.evaluate(&c), Some(SkipReason::RequiresUnelevated));

        let unelevated = Policy::default();
        assert_eq!(unelevated.evaluate(&c), None);
    }

    #[test]
    fn driver_updates_are_refused_without_elevation() {
        let mut c = candidate("1.0.0", "1.1.0");
        c.id = PackageId::new(BackendKind::WindowsDrivers, "KB5001234");
        assert_eq!(policy().evaluate(&c), Some(SkipReason::RequiresElevation));

        let elevated = Policy {
            elevated: true,
            ..Policy::default()
        };
        assert_eq!(elevated.evaluate(&c), None);
    }

    #[test]
    fn what_is_installed_already_does_not_wait_for_rights() {
        let mut c = candidate("552.22", "552.22");
        c.id = PackageId::new(BackendKind::NvidiaGpu, "geforce-driver");
        assert!(c.requires_elevation());
        assert_eq!(policy().evaluate(&c), Some(SkipReason::NotAnUpgrade));
        c.available = Version::parse("551.86");
        assert_eq!(policy().evaluate(&c), Some(SkipReason::NotAnUpgrade));
        c.available = Version::parse("560.10");
        assert_eq!(policy().evaluate(&c), Some(SkipReason::RequiresElevation));
        // Nobody can tell, so it is still said that rights are missing.
        c.installed = Version::parse("Unknown");
        assert_eq!(policy().evaluate(&c), Some(SkipReason::RequiresElevation));
    }

    #[test]
    fn exclusion_takes_precedence_over_every_other_rule() {
        let p = Policy {
            exclude: vec!["Mozilla.Firefox".into()],
            holds: vec![Hold {
                package: "Mozilla.Firefox".into(),
                pin: None,
                note: None,
            }],
            ..Policy::default()
        };
        assert_eq!(
            p.evaluate(&candidate("Unknown", "bad")),
            Some(SkipReason::Excluded)
        );
    }

    #[test]
    fn only_direct_updates_can_be_left_to_the_helper() {
        let asks = Policy {
            asks_for_rights: true,
            ..policy()
        };
        let mut c = candidate("1.0", "1.1");
        c.id = PackageId::new(BackendKind::Direct, "machine:git");
        assert_eq!(policy().evaluate(&c), Some(SkipReason::RequiresElevation));
        assert_eq!(asks.evaluate(&c), None);
        c.id = PackageId::new(BackendKind::WindowsUpdate, "x");
        assert_eq!(asks.evaluate(&c), Some(SkipReason::RequiresElevation));
    }

    #[test]
    fn plan_preserves_order_and_marks_each_entry() {
        let plan = policy().plan(vec![
            candidate("1.0.0", "1.1.0"),
            candidate("Unknown", "1.1.0"),
            candidate("2.0.0", "1.0.0"),
        ]);
        assert_eq!(plan.len(), 3);
        assert!(plan[0].is_actionable());
        assert!(!plan[1].is_actionable());
        assert!(!plan[2].is_actionable());
    }
}
