//! How long a new version has been out, and which one automatic care leaves
//! alone for now.
//!
//! A release that is withdrawn or was tampered with is usually noticed within
//! days. Waiting only holds back what runs by itself: whoever installs by hand
//! is never made to wait.

use std::collections::BTreeMap;
use std::path::Path;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::model::{BackendKind, PlannedUpdate, SkipReason, UpdateCandidate};
use crate::policy::Policy;

/// The file next to the configuration.
pub const FILE: &str = "release-ages.json";

/// A program that gets a new version every few days would never be old enough.
/// After this long the newest one is taken anyway.
const PATIENCE_DAYS: u32 = 14;

/// What a source knows about the version it offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReleaseFacts {
    /// When the publisher released it, where it says so.
    pub published: Option<Timestamp>,
    /// It is known to fix a security hole, so it does not wait.
    pub security: bool,
}

/// What is remembered of an update that is offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub installed: String,
    pub version: String,
    /// The day it was released, or the first time Odysync saw it.
    pub since: Timestamp,
    /// Which of the two `since` is.
    pub published: bool,
    /// Since when there has been any update for what is installed.
    pub pending_since: Timestamp,
    #[serde(default)]
    pub security: bool,
}

/// One entry for each update on offer, gone as soon as the update is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReleaseAges(BTreeMap<String, Seen>);

fn days(n: u32) -> SignedDuration {
    SignedDuration::from_hours(i64::from(n) * 24)
}

impl ReleaseAges {
    /// What was remembered in `dir`. A file that cannot be read only means
    /// that waiting starts afresh.
    pub fn load(dir: &Path) -> Self {
        let read = std::fs::read(dir.join(FILE)).ok();
        read.and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> crate::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::from)?;
        crate::files::replace(&dir.join(FILE), &bytes)
    }

    pub fn get(&self, candidate: &UpdateCandidate) -> Option<&Seen> {
        self.0
            .get(&candidate.id.to_string())
            .filter(|seen| seen.version == candidate.available.raw())
    }

    /// Take in what a scan found. `answered` says whether a source could be
    /// asked: the updates of one that could not are not forgotten.
    ///
    /// Returns whether there is anything new to save.
    pub fn learn(
        &mut self,
        candidates: &[UpdateCandidate],
        answered: impl Fn(BackendKind) -> bool,
        facts: impl Fn(&UpdateCandidate) -> ReleaseFacts,
        now: Timestamp,
    ) -> bool {
        let before = std::mem::take(&mut self.0);
        for candidate in candidates {
            let id = candidate.id.to_string();
            let known = before.get(&id);
            let seen = if candidate.available.is_known() {
                Some(seen(candidate, known, facts(candidate), now))
            } else {
                // Its publisher could not be asked this time.
                known.cloned()
            };
            if let Some(seen) = seen {
                self.0.insert(id, seen);
            }
        }
        for (id, seen) in &before {
            let backend = id.split(':').next().and_then(BackendKind::from_id);
            if backend.is_some_and(|b| !answered(b)) && !self.0.contains_key(id) {
                self.0.insert(id.clone(), seen.clone());
            }
        }
        self.0 != before
    }

    /// Until when automatic care leaves `candidate` alone, if it does.
    pub fn waits_until(
        &self,
        candidate: &UpdateCandidate,
        minimum_age: u32,
        now: Timestamp,
    ) -> Option<Timestamp> {
        // Windows' monthly updates are security updates, and its other ones
        // come through the same source without saying so.
        if matches!(
            candidate.id.backend,
            BackendKind::WindowsUpdate | BackendKind::WindowsDefenderUpdate
        ) {
            return None;
        }
        let seen = self.get(candidate).filter(|seen| !seen.security)?;
        let old_enough = seen.since.checked_add(days(minimum_age)).ok()?;
        let patience = seen
            .pending_since
            .checked_add(days(minimum_age.max(PATIENCE_DAYS)))
            .ok()?;
        Some(old_enough.min(patience)).filter(|until| now < *until)
    }

    /// Hold back what is too new in a plan that nobody looks at.
    pub fn hold_back(&self, policy: &Policy, plan: &mut [PlannedUpdate], now: Timestamp) {
        for update in plan.iter_mut().filter(|u| u.is_actionable()) {
            if let Some(until) = self.waits_until(&update.candidate, policy.minimum_age, now) {
                // A day that has begun counts as one.
                let left = until.duration_since(now).as_secs();
                update.blocked_by = Some(SkipReason::TooNew {
                    version: update.candidate.available.raw().to_string(),
                    days: u32::try_from((left + 86_399) / 86_400).unwrap_or(u32::MAX),
                });
            }
        }
    }
}

fn seen(
    candidate: &UpdateCandidate,
    known: Option<&Seen>,
    facts: ReleaseFacts,
    now: Timestamp,
) -> Seen {
    let installed = candidate.installed.raw();
    let version = candidate.available.raw();
    // What was noted while the clock was wrong must not wait until then.
    let known = known.filter(|k| k.installed == installed);
    let same = known.filter(|k| k.version == version);
    let (since, published) = match (facts.published, same) {
        (Some(published), _) => (published, true),
        (None, Some(same)) => (same.since, same.published),
        (None, None) => (now, false),
    };
    let since = since.min(now);
    Seen {
        installed: installed.to_string(),
        version: version.to_string(),
        since,
        published,
        pending_since: known.map_or(since, |k| k.pending_since.min(since)),
        security: facts.security || same.is_some_and(|s| s.security),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PackageId;
    use crate::version::Version;

    fn at(text: &str) -> Timestamp {
        format!("2026-12-{text}Z").parse().unwrap()
    }

    fn offer(backend: BackendKind, installed: &str, available: &str) -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(backend, "user:app"),
            name: "App".into(),
            installed: Version::parse(installed),
            available: Version::parse(available),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    fn app(installed: &str, available: &str) -> UpdateCandidate {
        offer(BackendKind::Direct, installed, available)
    }

    fn published(at: Timestamp) -> ReleaseFacts {
        ReleaseFacts {
            published: Some(at),
            security: false,
        }
    }

    fn learn(ages: &mut ReleaseAges, c: &UpdateCandidate, facts: ReleaseFacts, now: Timestamp) {
        ages.learn(std::slice::from_ref(c), |_| true, |_| facts, now);
    }

    fn reason(ages: &ReleaseAges, c: &UpdateCandidate, now: Timestamp) -> Option<SkipReason> {
        let policy = Policy::default();
        let mut plan = policy.plan(vec![c.clone()]);
        ages.hold_back(&policy, &mut plan, now);
        plan.remove(0).blocked_by
    }

    #[test]
    fn an_hour_old_release_waits_and_a_four_day_old_one_does_not() {
        let now = at("20T12:00:00");
        let c = app("1.0", "1.1");
        let mut ages = ReleaseAges::default();
        learn(&mut ages, &c, published(at("20T11:00:00")), now);
        assert_eq!(
            reason(&ages, &c, now),
            Some(SkipReason::TooNew {
                version: "1.1".into(),
                days: 3
            })
        );
        // Seen in the very second it came out: three days, not four.
        learn(&mut ages, &c, published(now), now);
        assert!(matches!(
            reason(&ages, &c, now),
            Some(SkipReason::TooNew { days: 3, .. })
        ));
        learn(&mut ages, &c, published(at("16T11:00:00")), now);
        assert_eq!(reason(&ages, &c, now), None);
    }

    #[test]
    fn without_a_date_the_first_sight_counts() {
        let c = app("1.0", "1.1");
        let mut ages = ReleaseAges::default();
        learn(&mut ages, &c, ReleaseFacts::default(), at("10T12:00:00"));
        learn(&mut ages, &c, ReleaseFacts::default(), at("12T12:00:00"));
        assert!(!ages.get(&c).unwrap().published);
        assert!(reason(&ages, &c, at("13T11:59:00")).is_some());
        assert_eq!(reason(&ages, &c, at("13T12:00:00")), None);
        // A release date that is known once is not lost again.
        learn(
            &mut ages,
            &c,
            published(at("05T00:00:00")),
            at("12T13:00:00"),
        );
        learn(&mut ages, &c, ReleaseFacts::default(), at("12T14:00:00"));
        assert!(ages.get(&c).unwrap().published);
    }

    #[test]
    fn a_program_with_a_new_version_every_other_day_is_updated_all_the_same() {
        let mut ages = ReleaseAges::default();
        let mut last = app("1.0", "1.0");
        for day in (1..=15).step_by(2) {
            let now = at(&format!("{day:02}T12:00:00"));
            last = app("1.0", &format!("1.{day}"));
            learn(&mut ages, &last, published(now), now);
            assert_eq!(reason(&ages, &last, now).is_some(), day < 15, "day {day}");
        }
        // Once it was updated, the next version waits like any other.
        let now = at("16T12:00:00");
        let next = app(last.available.raw(), "2.0");
        learn(&mut ages, &next, published(now), now);
        assert!(reason(&ages, &next, now).is_some());
    }

    #[test]
    fn security_updates_do_not_wait() {
        let now = at("20T12:00:00");
        for backend in [
            BackendKind::WindowsUpdate,
            BackendKind::WindowsDefenderUpdate,
        ] {
            let c = offer(backend, "1.0", "1.1");
            let mut ages = ReleaseAges::default();
            learn(&mut ages, &c, published(now), now);
            assert_eq!(ages.waits_until(&c, 3, now), None);
        }
        let c = app("1.0", "1.1");
        let mut ages = ReleaseAges::default();
        let urgent = ReleaseFacts {
            security: true,
            ..published(now)
        };
        learn(&mut ages, &c, urgent, now);
        assert_eq!(reason(&ages, &c, now), None);
        // The next version is judged for itself.
        let next = app("1.0", "1.2");
        learn(&mut ages, &next, published(now), now);
        assert!(reason(&ages, &next, now).is_some());
    }

    #[test]
    fn zero_days_switch_it_off_and_the_clock_cannot_block_for_ever() {
        let now = at("20T12:00:00");
        let c = app("1.0", "1.1");
        let mut ages = ReleaseAges::default();
        learn(&mut ages, &c, published(at("30T12:00:00")), now);
        assert_eq!(ages.get(&c).unwrap().since, now);
        assert!(ages.waits_until(&c, 3, now).is_some());
        assert_eq!(ages.waits_until(&c, 0, now), None);
        assert!(ages.waits_until(&c, u32::MAX, now).is_none_or(|t| t > now));
    }

    #[test]
    fn only_what_is_still_offered_is_remembered() {
        let now = at("20T12:00:00");
        let c = app("1.0", "1.1");
        let mut ages = ReleaseAges::default();
        learn(&mut ages, &c, published(now), now);
        let kept = ages.clone();
        let none = |_: &UpdateCandidate| ReleaseFacts::default();
        assert!(!ages.learn(&[], |_| false, none, now), "not asked");
        assert!(!ages.learn(&[app("1.0", "")], |_| true, none, now));
        assert_eq!(ages, kept);
        assert!(ages.learn(&[], |_| true, none, now));
        assert_eq!(ages, ReleaseAges::default());
    }

    #[test]
    fn it_is_kept_in_a_file_and_a_damaged_one_does_no_harm() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ReleaseAges::load(dir.path()), ReleaseAges::default());
        let now = at("20T12:00:00");
        let mut ages = ReleaseAges::default();
        learn(&mut ages, &app("1.0", "1.1"), published(now), now);
        ages.save(dir.path()).unwrap();
        assert_eq!(ReleaseAges::load(dir.path()), ages);
        std::fs::write(dir.path().join(FILE), "{ half").unwrap();
        assert_eq!(ReleaseAges::load(dir.path()), ReleaseAges::default());
    }
}
