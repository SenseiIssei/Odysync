//! Looking for updates, with or without a window.
//!
//! Each source's answer goes to the page as a `scan-source` event the moment
//! it is there. The first ones come from the last scan and say so. The whole
//! scan belongs to the app, not to the window that asked for it: closing the
//! window does not stop it, and a new window joins it.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use odysync_backends::scan::{EarlyAnswer, Reuse, ScanProgress, ScanWatcher, SourceScan};
use odysync_backends::scan_cache::{self, ScanCache};
use odysync_core::config::Config;
use odysync_core::model::{BackendKind, UpdateCandidate};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::commands::{BackendErrorDto, ScanResult, SkippedDto, UpdateDto};
use crate::state::AppState;

/// Where an answer in a [`SourceAnswerDto`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// From the last scan or the source's own store. The real one follows.
    Preliminary,
    /// The source was asked, or need not be asked again yet.
    Checked,
    /// It could not be asked. What it said before may still be shown, as old.
    Failed,
}

/// What one source has to offer, from the `scan-source` event.
#[derive(Debug, Clone, Serialize)]
pub struct SourceAnswerDto {
    pub backend: String,
    pub name: String,
    pub origin: Origin,
    /// Milliseconds since 1970; absent when the source does not say.
    pub checked_at: Option<u64>,
    pub actionable: Vec<UpdateDto>,
    pub skipped: Vec<SkippedDto>,
    pub error: Option<String>,
}

/// Sort candidates into what can be installed and what is held back, and why.
fn sorted(
    config: &Config,
    kind: BackendKind,
    candidates: Vec<UpdateCandidate>,
) -> (Vec<UpdateDto>, Vec<SkippedDto>) {
    let mut actionable = Vec::new();
    let mut skipped = Vec::new();
    for entry in config.policy.plan(candidates) {
        let c = &entry.candidate;
        match &entry.blocked_by {
            Some(reason) => skipped.push(SkippedDto {
                backend: kind.id().to_string(),
                id: c.id.to_string(),
                name: c.name.clone(),
                reason: reason.to_string(),
                installed: c.installed.raw().to_string(),
                available: c.available.raw().to_string(),
                said: reason.said(),
            }),
            None => actionable.push(UpdateDto {
                backend: kind.id().to_string(),
                id: c.id.to_string(),
                name: c.name.clone(),
                installed: c.installed.raw().to_string(),
                available: c.available.raw().to_string(),
                size_bytes: c.size_bytes,
            }),
        }
    }
    (actionable, skipped)
}

/// Passes on to the page what the sources say.
struct ToWindow<'a> {
    app: &'a AppHandle,
    config: &'a Config,
    /// Sources whose last answer the page has got already.
    shown: Vec<BackendKind>,
}

impl ToWindow<'_> {
    fn send(
        &self,
        kind: BackendKind,
        name: &str,
        origin: Origin,
        checked_at: Option<u64>,
        candidates: Vec<UpdateCandidate>,
    ) {
        let (actionable, skipped) = sorted(self.config, kind, candidates);
        self.emit(SourceAnswerDto {
            backend: kind.id().to_string(),
            name: name.to_string(),
            origin,
            checked_at: checked_at.map(|s| s * 1000),
            actionable,
            skipped,
            error: None,
        });
    }

    fn emit(&self, answer: SourceAnswerDto) {
        let _ = self.app.emit("scan-source", &answer);
    }
}

impl ScanWatcher for ToWindow<'_> {
    fn progress(&self, step: ScanProgress) {
        let _ = self.app.emit("scan-progress", &step);
    }

    fn wants_early(&self, kind: BackendKind) -> bool {
        !self.shown.contains(&kind) && crate::window::main(self.app).is_some()
    }

    fn early(&self, answer: EarlyAnswer<'_>) {
        self.send(
            answer.kind,
            answer.name,
            Origin::Preliminary,
            None,
            answer.candidates,
        );
    }

    fn answered(&self, source: &SourceScan) {
        match &source.result {
            Ok(found) => self.send(
                source.kind,
                &source.name,
                Origin::Checked,
                Some(source.checked_at),
                found.clone(),
            ),
            Err(e) => self.emit(SourceAnswerDto {
                backend: source.kind.id().to_string(),
                name: source.name.clone(),
                origin: Origin::Failed,
                checked_at: None,
                actionable: Vec::new(),
                skipped: Vec::new(),
                error: Some(e.sanitize()),
            }),
        }
    }
}

fn cache_path(state: &AppState) -> PathBuf {
    state.config_path.with_file_name("scan-cache.json")
}

/// Scan every usable source.
///
/// With `fresh`, every source is asked even if it just answered: somebody
/// pressed the button. A call that arrives while a scan is running waits for
/// that one and gets its result.
pub async fn run(app: &AppHandle, state: &AppState, fresh: bool) -> Result<ScanResult, String> {
    let asked = Instant::now();
    let _turn = state.scan_turn().await;
    if let Some(result) = state.scan_finished_since(asked) {
        tracing::info!("joined the scan that was already running");
        return Ok(result);
    }

    let config = crate::commands::config_with_rights(app, state);
    let (cancel, generation) = state.begin_scan();
    let mut window = ToWindow {
        app,
        config: &config,
        shown: Vec::new(),
    };

    // What is known from last time goes out before anything is started.
    let path = cache_path(state);
    let cache = ScanCache::load(&path);
    let mut known = crate::state::ScanCache::new();
    for &kind in BackendKind::ALL {
        if let Some(entry) = cache.get(kind)
            && config.backend_enabled(kind)
        {
            window.send(
                kind,
                kind.id(),
                Origin::Preliminary,
                Some(entry.checked_at),
                entry.candidates.clone(),
            );
            window.shown.push(kind);
            known.insert(kind.id().to_string(), entry.candidates.clone());
        }
    }
    // It can be installed right away too: every install asks again what is
    // there and what is offered.
    state.adopt_if_empty(known, generation);

    let probed = state.probed_backends().await;
    let usable: Vec<&dyn odysync_core::backend::Backend> = probed
        .iter()
        .filter(|p| p.usable())
        .map(|p| p.backend.as_ref())
        .collect();
    tracing::info!(backends = usable.len(), fresh, "starting scan");

    let limit = Duration::from_secs(u64::from(config.backend_timeout_secs.max(10)));
    let reuse = (!fresh).then(|| Reuse {
        cache,
        changed_at: scan_cache::last_install(&odysync_core::history::history_path()),
    });
    let results =
        odysync_backends::scan::scan_live(&usable, limit, &cancel, reuse.as_ref(), &window).await;

    // Something installed meanwhile makes the answers worthless.
    if state.generation() == generation {
        let mut cache = reuse.map_or_else(|| ScanCache::load(&path), |r| r.cache);
        cache.adopt(&results);
        if let Err(e) = cache.save(&path) {
            tracing::warn!(error = %e, "could not keep the scan results");
        }
    }

    let mut actionable = Vec::new();
    let mut skipped = Vec::new();
    let mut failed_backends = Vec::new();
    let mut found = crate::state::ScanCache::new();
    for source in results {
        let kind = source.kind;
        match source.result {
            Ok(candidates) => {
                // Kept so that `apply` can act without scanning again.
                found.insert(kind.id().to_string(), candidates.clone());
                let (a, s) = sorted(&config, kind, candidates);
                actionable.extend(a);
                skipped.extend(s);
            }
            Err(e) => failed_backends.push(BackendErrorDto {
                backend: kind.id().to_string(),
                error: e.sanitize(),
                said: e.said(),
            }),
        }
    }
    state.adopt_scan(found, generation);

    let total = actionable.len() + skipped.len();
    tracing::info!(
        total,
        actionable = actionable.len(),
        skipped = skipped.len(),
        failed = failed_backends.len(),
        ms = asked.elapsed().as_millis() as u64,
        "scan complete"
    );
    if state.take_background_scan() && config.notifications && !actionable.is_empty() {
        crate::commands::announce_updates(app, actionable.len());
    }
    let result = ScanResult {
        actionable,
        skipped,
        total,
        failed_backends,
    };
    state.finish_scan(&result, generation);
    if crate::window::main(app).is_none() {
        crate::window::rest(app);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::model::PackageId;
    use odysync_core::version::Version;

    #[test]
    fn a_held_update_is_listed_with_its_reason() {
        let candidate = |name: &str| UpdateCandidate {
            id: PackageId::new(BackendKind::Npm, name),
            name: name.into(),
            installed: Version::parse("1.0"),
            available: Version::parse("1.1"),
            size_bytes: None,
            expected_sha256: None,
        };
        let mut config = Config::default();
        config.policy.exclude = vec![candidate("held").id.to_string()];
        let (actionable, skipped) = sorted(
            &config,
            BackendKind::Npm,
            vec![candidate("held"), candidate("free")],
        );
        assert_eq!(actionable.len(), 1);
        assert_eq!(actionable[0].name, "free");
        assert_eq!(skipped.len(), 1);
        assert!(!skipped[0].reason.is_empty());
    }

    /// The page tells them apart by these words.
    #[test]
    fn the_origin_is_spelled_as_the_page_expects() {
        let spelled = |o| serde_json::to_string(&o).unwrap();
        assert_eq!(spelled(Origin::Preliminary), r#""preliminary""#);
        assert_eq!(spelled(Origin::Checked), r#""checked""#);
        assert_eq!(spelled(Origin::Failed), r#""failed""#);
    }
}
