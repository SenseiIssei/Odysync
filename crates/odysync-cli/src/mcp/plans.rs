//! Changing something takes two calls. The first makes a plan and says exactly
//! what it covers, the second carries out that plan and nothing else.
//!
//! A plan is good for one attempt and for a few minutes, and right before it
//! is carried out everything is looked at again. If it is no longer as the
//! plan said, nothing happens at all. The rules are those of the core, asked
//! both times; nothing here can switch one off.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;
use std::time::{Duration, Instant};

use odysync_auto::helper::call::{self, Cancel, NotStarted, Part};
use odysync_backends::startup_items;
use odysync_core::changes::{ChangeLog, Step};
use odysync_core::cleanup::{CleanupCategory, CleanupFinding, unattended};
use odysync_core::config::Config;
use odysync_core::model::BackendKind;
use odysync_core::policy::{Hold, Policy};
use odysync_core::{
    ApplyLock, Backend, PackageId, PlannedUpdate, ProgressEmitter, RunReport, Runner, UpdateHistory,
};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

/// Long enough to read a list and answer, short enough that it still holds.
pub const GOOD_FOR: Duration = Duration::from_secs(5 * 60);
/// Plans kept at once. The oldest makes room.
const AT_ONCE: usize = 8;
/// Packages in one plan.
pub const MOST_PACKAGES: usize = 50;
/// How much more a category may hold than planned: a quarter, or this. Caches
/// keep growing while somebody reads the plan.
const MAY_GROW: u64 = 100 * 1024 * 1024;

const CHANGED: &str = "Nothing was changed, because this is no longer as the plan said. \
                       Make a new plan.";

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Install(Vec<Update>),
    Clean(Cleanup),
    Hold {
        package: String,
        note: Option<String>,
    },
    Release {
        package: String,
        holds: Vec<Value>,
    },
    Undo {
        id: String,
        title: String,
    },
}

/// One update as it was planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub id: PackageId,
    installed: String,
    available: String,
    sha256: Option<String>,
}

impl Update {
    fn of(planned: &PlannedUpdate) -> Self {
        let c = &planned.candidate;
        Self {
            id: c.id.clone(),
            installed: c.installed.raw().to_string(),
            available: c.available.raw().to_string(),
            sha256: c.expected_sha256.clone(),
        }
    }
}

/// Plans that were made and not yet used.
#[derive(Default)]
pub struct Plans(Vec<(String, Instant, Action)>);

impl Plans {
    /// Keep `action` and give out the id that carries it out once.
    pub fn add(&mut self, action: Action, now: Instant) -> String {
        self.drop_old(now);
        if self.0.len() == AT_ONCE {
            self.0.remove(0);
        }
        let id = new_id();
        self.0.push((id.clone(), now, action));
        id
    }

    /// Take the plan out, whatever comes of it.
    pub fn take(&mut self, id: &str, now: Instant) -> Result<Action, String> {
        self.drop_old(now);
        match self.0.iter().position(|(known, ..)| known == id) {
            Some(at) => Ok(self.0.remove(at).2),
            None => Err(format!(
                "There is no such plan. A plan works once and for {} minutes; make a new one.",
                GOOD_FOR.as_secs() / 60
            )),
        }
    }

    fn drop_old(&mut self, now: Instant) {
        self.0
            .retain(|(_, made, _)| now.saturating_duration_since(*made) < GOOD_FOR);
    }
}

/// Not to be guessed: a keyed hash whose key the system picked at random.
fn new_id() -> String {
    let half = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", half(), half())
}

// ── Updates ─────────────────────────────────────────────────────────────────

/// `source:id`, as `check_updates` lists it.
pub fn package_id(text: &str) -> Option<PackageId> {
    let (source, native) = text.trim().split_once(':')?;
    let kind = BackendKind::from_id(source)?;
    (!native.is_empty()).then(|| PackageId::new(kind, native))
}

/// The updates of `fresh` that were asked for, or why one of them cannot be
/// installed.
pub fn pick_updates(
    wanted: &[PackageId],
    fresh: &[PlannedUpdate],
) -> Result<Vec<PlannedUpdate>, String> {
    let mut picked: Vec<PlannedUpdate> = Vec::with_capacity(wanted.len());
    let mut problems = Vec::new();
    for id in wanted {
        if picked.iter().any(|p| p.candidate.id == *id) {
            continue;
        }
        match fresh.iter().find(|p| p.candidate.id == *id) {
            None => problems.push(format!("{id}: there is no update for it")),
            Some(p) => match &p.blocked_by {
                Some(reason) => problems.push(format!("{id}: {reason}")),
                None => picked.push(p.clone()),
            },
        }
    }
    if problems.is_empty() {
        Ok(picked)
    } else {
        Err(format!("No plan was made. {}", problems.join("; ")))
    }
}

pub fn install_action(picked: &[PlannedUpdate]) -> Action {
    Action::Install(picked.iter().map(Update::of).collect())
}

/// What `updates` became in `fresh`, if every one is still offered, allowed
/// and the very same.
fn still_as_planned(
    updates: &[Update],
    fresh: &[PlannedUpdate],
) -> Result<Vec<PlannedUpdate>, String> {
    let wanted: Vec<PackageId> = updates.iter().map(|u| u.id.clone()).collect();
    match pick_updates(&wanted, fresh) {
        Ok(picked) if picked.iter().map(Update::of).eq(updates.iter().cloned()) => Ok(picked),
        _ => Err(CHANGED.into()),
    }
}

/// How installing gets at what it shares with every other Odysync.
pub struct Shared<'a> {
    pub lock: &'a (dyn Fn() -> odysync_core::Result<ApplyLock> + Sync),
    pub history: &'a (dyn Fn() -> UpdateHistory + Sync),
    pub undo: Option<&'a odysync_auto::undo::Undo>,
}

/// Install `updates` if they are still what `backends` offer.
///
/// `start` starts the helper with administrator rights, which makes Windows
/// ask the user. It is only called for a plan that still holds and needs it.
pub async fn install<S, F>(
    updates: &[Update],
    config: &Config,
    backends: &[Box<dyn Backend>],
    shared: &Shared<'_>,
    cancel: &Cancel,
    progress: &dyn ProgressEmitter,
    start: impl FnOnce() -> F,
) -> Result<RunReport, String>
where
    S: AsyncRead + AsyncWrite,
    F: Future<Output = Result<S, NotStarted>>,
{
    // Before looking, so that nobody else installs in between.
    let _lock = (shared.lock)().map_err(|e| e.to_string())?;
    let scan = crate::scan_all(config, backends).await;
    let plan = still_as_planned(updates, &config.policy.plan(scan.candidates))?;
    if cancel.is_pressed() {
        return Err("Cancelled before anything was installed.".into());
    }

    let refs: Vec<&dyn Backend> = backends.iter().map(|b| b.as_ref()).collect();
    let mut report = RunReport::new();
    let mut history = (shared.history)();
    let all = plan.len();

    // These first, as in the app: Windows asks once for all of them, while the
    // user still remembers having agreed.
    let (theirs, rest): (Vec<_>, Vec<_>) = plan
        .into_iter()
        .partition(|p| !config.policy.elevated && call::is_for_helper(&p.candidate));
    let theirs: Vec<_> = theirs.into_iter().map(|p| p.candidate).collect();
    let part = |before, part| Part {
        to: progress,
        before,
        part,
        all,
    };
    if !theirs.is_empty() {
        let part = part(0, theirs.len());
        call::update(
            &theirs,
            config.restore_point,
            cancel,
            Some(&part),
            start,
            &mut report,
            Some(&mut history),
        )
        .await;
    }
    if !rest.is_empty() {
        let restart = report.reboot_required;
        let part = part(theirs.len(), rest.len());
        Runner::new(refs, false)
            .with_max_retries(config.max_retries)
            .with_cancel(cancel.flag())
            .with_history(history)
            .with_keeper(shared.undo.map(|u| u as _))
            .run_with_progress(&rest, &mut report, config.restore_point, Some(&part))
            .await;
        report.reboot_required |= restart;
    }
    Ok(report)
}

// ── Cleanup ─────────────────────────────────────────────────────────────────

/// What of the cleanup was picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleanup {
    /// With the bytes each held.
    pub categories: Vec<(CleanupCategory, u64)>,
    /// Ids of the programs whose caches go.
    pub programs: Vec<String>,
}

/// Pick from `findings`: these categories and the caches of these programs.
/// When neither is named, what automatic care would clear.
pub fn pick_cleanup(
    findings: &[CleanupFinding],
    categories: Option<&[String]>,
    programs: &[String],
) -> Result<Cleanup, String> {
    let safe = unattended(findings);
    let mut chosen: Vec<CleanupCategory> = Vec::new();
    match categories {
        None if programs.is_empty() => chosen = safe.categories.clone(),
        None => {}
        Some(ids) => {
            for id in ids {
                let category = CleanupCategory::from_id(id)
                    .filter(CleanupCategory::applies_to_this_platform)
                    .ok_or_else(|| {
                        format!("There is no cleanup category {id:?}; preview_cleanup lists them.")
                    })?;
                if !removable(category) {
                    return Err(format!(
                        "{} cannot be removed from here, because that cannot be undone. \
                         It takes a person at the Odysync app or its command line.",
                        category.label()
                    ));
                }
                if !chosen.contains(&category) {
                    chosen.push(category);
                }
            }
        }
    }

    let mut named: Vec<(CleanupCategory, &str)> = Vec::new();
    for id in programs {
        let (category, part) = findings
            .iter()
            .flat_map(|f| f.parts.iter().map(|p| (f.category, p)))
            .find(|(_, p)| p.id == *id)
            .ok_or_else(|| format!("No caches of {id:?} were found."))?;
        if part.report_only {
            return Err(format!("The caches of {} are only reported.", part.name));
        }
        if part.running {
            return Err(format!("{} is running. Close it first.", part.name));
        }
        named.push((category, &part.id));
        if !chosen.contains(&category) {
            chosen.push(category);
        }
    }

    let mut out = Cleanup::default();
    for category in chosen {
        let nothing = || format!("There is nothing to remove in {}.", category.id());
        let finding = findings
            .iter()
            .find(|f| f.category == category)
            .ok_or_else(nothing)?;
        if let Some(e) = &finding.error {
            return Err(format!("{} could not be measured: {e}", category.id()));
        }
        let mut bytes = finding.bytes;
        if !finding.parts.is_empty() {
            let by_name = named.iter().any(|(c, _)| *c == category);
            let picked = finding.parts.iter().filter(|p| match by_name {
                true => named.contains(&(category, p.id.as_str())),
                false => safe.parts.contains(&p.id),
            });
            bytes = 0;
            for part in picked {
                bytes += part.bytes;
                out.programs.push(part.id.clone());
            }
        }
        if bytes == 0 {
            return Err(nothing());
        }
        out.categories.push((category, bytes));
    }
    if out.categories.is_empty() {
        return Err("There is nothing to clean up.".into());
    }
    Ok(out)
}

/// Whether a plan may contain it. What cannot be got back is left to people.
pub fn removable(category: CleanupCategory) -> bool {
    !category.is_report_only() && !category.reversibility().needs_explicit_confirmation()
}

/// Is `plan` still about what `findings` show?
fn cleanup_holds(plan: &Cleanup, findings: &[CleanupFinding]) -> Result<(), String> {
    let ids: Vec<String> = plan
        .categories
        .iter()
        .map(|(c, _)| c.id().to_string())
        .collect();
    let now = pick_cleanup(findings, Some(&ids), &plan.programs).map_err(|_| CHANGED)?;
    let same = now.programs == plan.programs
        && now.categories.len() == plan.categories.len()
        && now
            .categories
            .iter()
            .zip(&plan.categories)
            .all(|(now, then)| {
                now.0 == then.0 && now.1 <= then.1.saturating_add(MAY_GROW.max(then.1 / 4))
            });
    if same { Ok(()) } else { Err(CHANGED.into()) }
}

pub async fn clean(plan: Cleanup) -> Result<Value, String> {
    let _lock = ApplyLock::acquire().map_err(|e| e.to_string())?;
    cleanup_holds(&plan, &odysync_backends::cleanup::scan().await)?;
    let categories = plan.categories.into_iter().map(|(c, _)| c).collect();
    let results =
        odysync_backends::cleanup::clean_parts(categories, Some(plan.programs.clone())).await;
    let items: Vec<Value> = results
        .iter()
        .map(|(category, outcome)| {
            json!({
                "category": category.id(),
                "removed_bytes": outcome.removed_bytes,
                "removed_files": outcome.removed_files,
                "left_alone": outcome.skipped.len(),
                // Files in use are normal, so a few examples will do.
                "for_example": outcome.skipped.iter().take(3).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({
        "done": "cleanup",
        "removed_bytes": results.iter().map(|(_, o)| o.removed_bytes).sum::<u64>(),
        "items": items,
    }))
}

// ── Holds ───────────────────────────────────────────────────────────────────

/// The holds that apply to `package`, however they were written down.
pub fn holds_on(policy: &Policy, package: &str) -> Vec<Hold> {
    let package = package.trim();
    let id = package_id(package);
    let applies = |hold: &&Hold| {
        hold.package.trim().eq_ignore_ascii_case(package)
            || id.as_ref().is_some_and(|id| {
                let mut only = Policy {
                    holds: vec![(*hold).clone()],
                    ..Policy::default()
                };
                only.release(id) > 0
            })
    };
    policy.holds.iter().filter(applies).cloned().collect()
}

fn as_values(holds: &[Hold]) -> Vec<Value> {
    holds
        .iter()
        .map(|h| json!({ "package": h.package, "pin": h.pin, "note": h.note }))
        .collect()
}

pub fn plan_hold(config: &Config, package: &str, note: Option<String>) -> Result<Action, String> {
    let package = package.trim();
    if package_id(package).is_none() || super::text::plain(package) != package {
        return Err("Name the package as check_updates lists it, `source:id`.".into());
    }
    if !holds_on(&config.policy, package).is_empty() {
        return Err(format!("{package} is held already."));
    }
    Ok(Action::Hold {
        package: package.to_string(),
        note: note
            .map(|n| super::text::plain(n.trim()))
            .filter(|n| !n.is_empty()),
    })
}

pub fn plan_release(config: &Config, package: &str) -> Result<Action, String> {
    let holds = as_values(&holds_on(&config.policy, package));
    if holds.is_empty() {
        return Err(format!("{package} is not held; list_holds shows what is."));
    }
    Ok(Action::Release {
        package: package.trim().to_string(),
        holds,
    })
}

/// Write one hold into the settings, or take the planned ones out. Nothing
/// else in them is touched.
pub fn change_holds(path: &Path, action: &Action) -> Result<Value, String> {
    let mut config = Config::load(path).map_err(|e| e.to_string())?;
    let done = match action {
        Action::Hold { package, note } => {
            plan_hold(&config, package, note.clone()).map_err(|_| CHANGED)?;
            config.policy.holds.push(Hold {
                package: package.clone(),
                pin: None,
                note: note.clone(),
            });
            json!({ "done": "hold", "package": package })
        }
        Action::Release { package, .. } => {
            if plan_release(&config, package).as_ref() != Ok(action) {
                return Err(CHANGED.into());
            }
            let gone = as_values(&holds_on(&config.policy, package));
            config
                .policy
                .holds
                .retain(|h| !gone.contains(&as_values(std::slice::from_ref(h))[0]));
            json!({ "done": "release", "package": package, "released": gone })
        }
        _ => return Err(CHANGED.into()),
    };
    config.save(path).map_err(|e| e.to_string())?;
    Ok(done)
}

// ── Undo ────────────────────────────────────────────────────────────────────

/// Undoing it would make Windows pass on more about the user.
fn is_for_people(steps: &[Step]) -> bool {
    steps.iter().any(|s| matches!(s, Step::Privacy { .. }))
}

pub async fn plan_undo(id: &str) -> Result<Action, String> {
    let changes = startup_items::changes().await.map_err(|e| e.to_string())?;
    let change = changes
        .into_iter()
        .find(|c| c.id == id)
        .ok_or("There is no such change; list_changes shows them.")?;
    let log = ChangeLog::open().entries().map_err(|e| e.to_string())?;
    if log.iter().any(|c| c.id == id && is_for_people(&c.steps)) {
        return Err("Privacy settings are switched by a person in the Odysync app.".into());
    }
    if change.undoable {
        return Ok(Action::Undo {
            id: change.id,
            title: change.title,
        });
    }
    Err(super::tools::change_state(&change).into())
}

pub async fn undo(action: &Action) -> Result<Value, String> {
    let _lock = ApplyLock::acquire().map_err(|e| e.to_string())?;
    let Action::Undo { id, title } = action else {
        return Err(CHANGED.into());
    };
    if plan_undo(id).await.as_ref() != Ok(action) {
        return Err(CHANGED.into());
    }
    // Never over what somebody else has changed since.
    startup_items::undo_change(id, false)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json!({ "done": "undo", "change": title }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use odysync_core::cleanup::CleanupPart;
    use odysync_core::model::UpdateCandidate;
    use odysync_core::version::Version;

    use super::*;

    fn some_action() -> Action {
        Action::Hold {
            package: "winget:Git.Git".into(),
            note: None,
        }
    }

    #[test]
    fn a_plan_works_once() {
        let (mut plans, now) = (Plans::default(), Instant::now());
        let id = plans.add(some_action(), now);
        assert_eq!(id.len(), 32);
        assert!(plans.take("something else", now).is_err());
        assert_eq!(plans.take(&id, now), Ok(some_action()));
        assert!(plans.take(&id, now).is_err());
    }

    #[test]
    fn a_plan_runs_out() {
        let (mut plans, now) = (Plans::default(), Instant::now());
        let id = plans.add(some_action(), now);
        let other = plans.add(some_action(), now);
        assert_ne!(id, other);
        let nearly = now + GOOD_FOR - Duration::from_secs(1);
        assert!(plans.take(&id, nearly).is_ok());
        assert!(plans.take(&other, now + GOOD_FOR).is_err());
    }

    #[test]
    fn only_a_few_plans_are_kept() {
        let (mut plans, now) = (Plans::default(), Instant::now());
        let first = plans.add(some_action(), now);
        let rest: Vec<_> = (0..AT_ONCE)
            .map(|_| plans.add(some_action(), now))
            .collect();
        assert!(plans.take(&first, now).is_err());
        assert!(rest.iter().all(|id| plans.take(id, now).is_ok()));
    }

    /// Offers one update and counts how often it was installed.
    struct Fake {
        offers: &'static str,
        applied: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl Backend for Fake {
        fn kind(&self) -> BackendKind {
            BackendKind::Scoop
        }
        fn display_name(&self) -> &str {
            "Fake"
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan(&self) -> odysync_core::Result<Vec<UpdateCandidate>> {
            Ok(vec![offer(self.offers)])
        }
        async fn apply(&self, _: &UpdateCandidate) -> odysync_core::Result<()> {
            self.applied.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        async fn installed_version(
            &self,
            _: &UpdateCandidate,
        ) -> odysync_core::Result<Option<String>> {
            Ok(Some(self.offers.into()))
        }
    }

    fn offer(version: &str) -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(BackendKind::Scoop, "git"),
            name: "Git".into(),
            installed: Version::parse("1.0.0"),
            available: Version::parse(version),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    struct Quiet;
    impl ProgressEmitter for Quiet {
        fn emit_progress(&self, _: odysync_core::ProgressEvent) {}
    }

    type NoHelper = Result<tokio::io::DuplexStream, NotStarted>;

    /// Plan 2.0.0, then carry it out in a world that looks like this.
    async fn install_later(
        offers: &'static str,
        config: &Config,
        locked: bool,
        stop: bool,
    ) -> (Result<RunReport, String>, usize) {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("apply.lock");
        let _other = locked.then(|| ApplyLock::acquire_at(&lock).unwrap());
        let planned = Config::default().policy.plan(vec![offer("2.0.0")]);
        let Action::Install(updates) = install_action(&planned) else {
            unreachable!()
        };
        let applied = Arc::new(AtomicUsize::new(0));
        let backends: Vec<Box<dyn Backend>> = vec![Box::new(Fake {
            offers,
            applied: Arc::clone(&applied),
        })];
        let shared = Shared {
            lock: &|| ApplyLock::acquire_at(&lock),
            history: &|| UpdateHistory::load_from(dir.path().join("history.json")),
            undo: None,
        };
        let cancel = Cancel::default();
        if stop {
            cancel.press();
        }
        let start = || async { panic!("this one needs no rights") as NoHelper };
        let done = install(&updates, config, &backends, &shared, &cancel, &Quiet, start).await;
        (done, applied.load(Ordering::Relaxed))
    }

    #[tokio::test]
    async fn a_plan_that_still_holds_is_installed() {
        let (done, applied) = install_later("2.0.0", &Config::default(), false, false).await;
        assert_eq!(done.unwrap().updated(), 1);
        assert_eq!(applied, 1);
    }

    #[tokio::test]
    async fn another_version_than_planned_is_not_installed() {
        let (done, applied) = install_later("2.0.1", &Config::default(), false, false).await;
        assert_eq!(done.unwrap_err(), CHANGED);
        assert_eq!(applied, 0);
    }

    #[tokio::test]
    async fn a_hold_set_after_the_plan_wins() {
        let mut config = Config::default();
        config.policy.holds.push(Hold {
            package: "git".into(),
            pin: None,
            note: None,
        });
        let (done, applied) = install_later("2.0.0", &config, false, false).await;
        assert_eq!(done.unwrap_err(), CHANGED);
        assert_eq!(applied, 0);
    }

    #[tokio::test]
    async fn nothing_is_installed_while_another_run_does() {
        let (done, applied) = install_later("2.0.0", &Config::default(), true, false).await;
        assert!(done.unwrap_err().contains("another Odysync"));
        assert_eq!(applied, 0);
    }

    #[tokio::test]
    async fn a_cancelled_plan_installs_nothing() {
        let (done, applied) = install_later("2.0.0", &Config::default(), false, true).await;
        assert!(done.is_err());
        assert_eq!(applied, 0);
    }

    /// One program of every user, and one of this user only.
    #[derive(Clone)]
    struct Direct(Arc<std::sync::Mutex<Vec<String>>>);

    impl Direct {
        fn offers(version: &str) -> Vec<UpdateCandidate> {
            ["machine:git", "user:zed"]
                .map(|native| UpdateCandidate {
                    id: PackageId::new(BackendKind::Direct, native),
                    ..offer(version)
                })
                .into()
        }
    }

    #[async_trait::async_trait]
    impl Backend for Direct {
        fn kind(&self) -> BackendKind {
            BackendKind::Direct
        }
        fn display_name(&self) -> &str {
            "Direct"
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan(&self) -> odysync_core::Result<Vec<UpdateCandidate>> {
            Ok(Self::offers("2.0.0"))
        }
        async fn apply(&self, c: &UpdateCandidate) -> odysync_core::Result<()> {
            self.0.lock().unwrap().push(c.id.native.clone());
            Ok(())
        }
        async fn installed_version(
            &self,
            c: &UpdateCandidate,
        ) -> odysync_core::Result<Option<String>> {
            Ok(Some(c.available.raw().into()))
        }
    }

    /// What installs programs that are not there yet. Nothing here may get to it.
    struct Never;

    #[async_trait::async_trait]
    impl Backend for Never {
        fn kind(&self) -> BackendKind {
            BackendKind::Direct
        }
        fn display_name(&self) -> &str {
            "Never"
        }
        async fn is_available(&self) -> bool {
            true
        }
        async fn scan(&self) -> odysync_core::Result<Vec<UpdateCandidate>> {
            Ok(Vec::new())
        }
        async fn apply(&self, c: &UpdateCandidate) -> odysync_core::Result<()> {
            panic!("{} was installed anew", c.id)
        }
        async fn installed_version(
            &self,
            _: &UpdateCandidate,
        ) -> odysync_core::Result<Option<String>> {
            Ok(None)
        }
    }

    /// Install both, planned as `version`. Returns what this process and what
    /// the helper installed, and how often Windows asked.
    async fn install_both(
        version: &str,
        says_yes: bool,
    ) -> (Result<RunReport, String>, Vec<String>, Vec<String>, usize) {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.policy.asks_for_rights = true;
        let Action::Install(updates) = install_action(&config.policy.plan(Direct::offers(version)))
        else {
            unreachable!()
        };
        let (here, there) = (Direct(Arc::default()), Direct(Arc::default()));
        let backends: Vec<Box<dyn Backend>> = vec![Box::new(here.clone())];
        let lock = dir.path().join("apply.lock");
        let history = dir.path().join("history.json");
        let shared = Shared {
            lock: &|| ApplyLock::acquire_at(&lock),
            history: &|| UpdateHistory::load_from(history.clone()),
            undo: None,
        };
        let asked = AtomicUsize::new(0);
        let start = || async {
            asked.fetch_add(1, Ordering::Relaxed);
            if !says_yes {
                return Err(NotStarted::Declined);
            }
            let (app, theirs) = tokio::io::duplex(64 * 1024);
            let helper = there.clone();
            tokio::spawn(async move {
                let look_up = |_, asked: Vec<(String, String)>| async move {
                    let offers = Direct::offers(&asked[0].1);
                    offers.into_iter().take(1).map(Ok).collect()
                };
                let sources = odysync_auto::helper::serve::Sources {
                    update: &helper,
                    fresh: &Never,
                };
                odysync_auto::helper::serve::serve(theirs, |_| true, look_up, sources, true).await
            });
            Ok(app)
        };
        let cancel = Cancel::default();
        let done = install(
            &updates, &config, &backends, &shared, &cancel, &Quiet, start,
        )
        .await;
        if done.is_ok() && says_yes {
            assert_eq!(UpdateHistory::load_from(history).entries().len(), 2);
        }
        let installed = |by: &Direct| by.0.lock().unwrap().clone();
        let result = (installed(&here), installed(&there));
        (done, result.0, result.1, asked.load(Ordering::Relaxed))
    }

    #[tokio::test]
    async fn the_helper_installs_what_is_there_for_every_user() {
        let (done, here, there, asked) = install_both("2.0.0", true).await;
        assert_eq!(done.unwrap().updated(), 2);
        assert_eq!(here, ["user:zed"]);
        assert_eq!(there, ["machine:git"]);
        assert_eq!(asked, 1);
    }

    #[tokio::test]
    async fn a_no_to_windows_installs_only_the_rest() {
        let (done, here, there, _) = install_both("2.0.0", false).await;
        let report = done.unwrap();
        assert_eq!((report.updated(), report.skipped()), (1, 1));
        assert_eq!(here, ["user:zed"]);
        assert!(there.is_empty());
    }

    #[tokio::test]
    async fn windows_does_not_ask_for_a_plan_that_no_longer_fits() {
        let (done, here, there, asked) = install_both("1.9.0", true).await;
        assert_eq!(done.unwrap_err(), CHANGED);
        assert!(here.is_empty() && there.is_empty());
        assert_eq!(asked, 0);
    }

    /// Odysync can install programs that are not there yet, but only for a
    /// person at the app or the command line. Not even with every right does
    /// one get into a plan, and one that got there would not be carried out.
    #[tokio::test]
    async fn a_program_that_is_not_there_is_never_installed_from_here() {
        struct Offers(Vec<UpdateCandidate>);
        #[async_trait::async_trait]
        impl Backend for Offers {
            fn kind(&self) -> BackendKind {
                BackendKind::Direct
            }
            fn display_name(&self) -> &str {
                "Offers"
            }
            async fn is_available(&self) -> bool {
                true
            }
            async fn scan(&self) -> odysync_core::Result<Vec<UpdateCandidate>> {
                Ok(self.0.clone())
            }
            async fn apply(&self, c: &UpdateCandidate) -> odysync_core::Result<()> {
                panic!("{} was installed anew", c.id)
            }
            async fn installed_version(
                &self,
                _: &UpdateCandidate,
            ) -> odysync_core::Result<Option<String>> {
                Ok(None)
            }
        }

        let new = Direct::offers("2.0.0")
            .into_iter()
            .map(|c| UpdateCandidate {
                installed: Version::parse(""),
                ..c
            });
        let new: Vec<UpdateCandidate> = new.collect();
        for (elevated, asks_for_rights) in [(false, false), (false, true), (true, false)] {
            let mut config = Config::default();
            config.policy.elevated = elevated;
            config.policy.asks_for_rights = asks_for_rights;
            // Nothing else is in its way.
            let as_new = config.policy.plan_installs(new.clone());
            assert!(as_new.iter().any(PlannedUpdate::is_actionable));

            let ids: Vec<PackageId> = new.iter().map(|c| c.id.clone()).collect();
            let fresh = config.policy.plan(new.clone());
            for id in &ids {
                assert!(pick_updates(std::slice::from_ref(id), &fresh).is_err());
                assert!(pick_updates(std::slice::from_ref(id), &[]).is_err());
            }

            let Action::Install(forced) = install_action(&as_new) else {
                unreachable!()
            };
            let dir = tempfile::tempdir().unwrap();
            let shared = Shared {
                lock: &|| ApplyLock::acquire_at(&dir.path().join("apply.lock")),
                history: &|| UpdateHistory::load_from(dir.path().join("history.json")),
                undo: None,
            };
            let backends: Vec<Box<dyn Backend>> = vec![Box::new(Offers(new.clone()))];
            let start = || async { panic!("Windows was made to ask") as NoHelper };
            let cancel = Cancel::default();
            let done = install(&forced, &config, &backends, &shared, &cancel, &Quiet, start).await;
            assert_eq!(done.unwrap_err(), CHANGED);
        }
    }

    #[test]
    fn a_privacy_setting_is_not_switched_back_from_here() {
        let privacy = Step::Privacy {
            policy: odysync_core::changes::PrivacyPolicy::DiagnosticData,
            before: None,
        };
        let agent = Step::LaunchAgent {
            label: "a".into(),
            enabled: true,
        };
        assert!(!is_for_people(std::slice::from_ref(&agent)));
        assert!(is_for_people(&[agent, privacy]));
    }

    #[test]
    fn a_blocked_or_unknown_package_makes_no_plan() {
        let mut policy = Policy::default();
        let id = PackageId::new(BackendKind::Scoop, "git");
        let other = PackageId::new(BackendKind::Scoop, "other");
        let fresh = policy.plan(vec![offer("2.0.0")]);
        let twice = [id.clone(), id.clone()];
        assert_eq!(pick_updates(&twice, &fresh).unwrap().len(), 1);
        assert!(pick_updates(&[id.clone(), other], &fresh).is_err());
        policy.exclude.push("git".into());
        let blocked = policy.plan(vec![offer("2.0.0")]);
        assert!(pick_updates(&[id], &blocked).is_err());
    }

    fn found(category: CleanupCategory, bytes: u64) -> CleanupFinding {
        CleanupFinding {
            bytes,
            file_count: 1,
            ..CleanupFinding::empty(category)
        }
    }

    fn cache(id: &str, bytes: u64, running: bool) -> CleanupPart {
        CleanupPart {
            id: id.into(),
            name: id.into(),
            bytes,
            file_count: 1,
            running,
            automatic: false,
            report_only: false,
            consequence: String::new(),
            said: odysync_core::Said::default(),
        }
    }

    fn findings() -> Vec<CleanupFinding> {
        vec![
            found(CleanupCategory::RecycleBin, 10),
            CleanupFinding {
                parts: vec![cache("chrome", 30, false), cache("firefox", 40, true)],
                ..found(CleanupCategory::BrowserCache, 70)
            },
        ]
    }

    #[test]
    fn what_cannot_be_got_back_is_never_planned() {
        let error = pick_cleanup(&findings(), Some(&["recycle-bin".into()]), &[]).unwrap_err();
        assert!(error.contains("cannot be undone"), "{error}");
        assert!(pick_cleanup(&findings(), None, &[]).is_err());
        for category in CleanupCategory::ALL {
            if category.reversibility().needs_explicit_confirmation() {
                assert!(!removable(*category));
            }
        }
        assert!(pick_cleanup(&findings(), Some(&["registry".into()]), &[]).is_err());
    }

    #[test]
    fn a_running_program_keeps_its_cache_and_others_are_picked_by_name() {
        assert!(pick_cleanup(&findings(), None, &["firefox".into()]).is_err());
        assert!(pick_cleanup(&findings(), None, &["opera".into()]).is_err());
        let plan = pick_cleanup(&findings(), None, &["chrome".into()]).unwrap();
        assert_eq!(plan.categories, [(CleanupCategory::BrowserCache, 30)]);
        assert_eq!(plan.programs, ["chrome"]);
    }

    #[test]
    fn a_cleanup_plan_ends_when_there_is_much_more_or_a_program_was_started() {
        let plan = pick_cleanup(&findings(), None, &["chrome".into()]).unwrap();
        assert_eq!(cleanup_holds(&plan, &findings()), Ok(()));

        let mut now = findings();
        now[1].parts[0].bytes += MAY_GROW;
        assert_eq!(cleanup_holds(&plan, &now), Ok(()));
        now[1].parts[0].bytes += 1;
        assert!(cleanup_holds(&plan, &now).is_err());

        let mut now = findings();
        now[1].parts[0].running = true;
        assert!(cleanup_holds(&plan, &now).is_err());
        assert!(cleanup_holds(&plan, &[]).is_err());
    }

    #[test]
    fn holds_are_found_however_they_were_written() {
        let hold = |package: &str| Hold {
            package: package.into(),
            pin: None,
            note: None,
        };
        let policy = Policy {
            holds: vec![hold("GIT.git"), hold("winget:Git.Git"), hold("7zip.7zip")],
            ..Policy::default()
        };
        assert_eq!(holds_on(&policy, "winget:git.git").len(), 2);
        assert_eq!(holds_on(&policy, "7zip.7zip").len(), 1);
        assert!(holds_on(&policy, "scoop:7zip").is_empty());
        assert!(holds_on(&policy, "").is_empty());
    }
}
