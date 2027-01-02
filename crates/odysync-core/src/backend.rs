//! The contract every package-manager integration implements.
//!
//! Keeping this trait narrow is what makes the tool modular: a backend only
//! knows how to enumerate updates and apply one package. Deciding *whether* an
//! update should happen lives entirely in [`crate::policy`], and verification
//! lives in `odysync-verify`, so no backend can accidentally opt out of a safety
//! rule.

use async_trait::async_trait;

use crate::error::{Error, Result};
use crate::history::Receipt;
use crate::model::{BackendKind, InstalledPackage, UpdateCandidate};
use crate::release_age::ReleaseFacts;

/// Progress phase reported during `apply_with_progress`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApplyPhase {
    Downloading,
    Installing,
    Verifying,
    Rebooting,
}

/// A single progress update emitted during `apply_with_progress`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ApplyProgress {
    /// 0–100 percent.  `None` when the backend can't estimate (indeterminate).
    pub percent: Option<u8>,
    /// Human-readable status message.
    pub message: String,
    /// Current phase of the update process.
    pub phase: ApplyPhase,
}

/// What a download calls as it grows: bytes so far, and all of them if known.
pub type OnBytes<'a> = &'a (dyn Fn(u64, Option<u64>) + Send + Sync);

/// An update that is downloaded and checked, and changes nothing yet.
///
/// Dropping it removes the download.
#[async_trait]
pub trait Prepared: Send {
    /// Install it. Same contract as [`Backend::apply`].
    ///
    /// Time has passed since the download, so whatever may have changed is
    /// checked again right before anything is started.
    async fn install(self: Box<Self>) -> Result<()>;

    /// Where it came from and what was checked, for the history.
    fn receipt(&self) -> Option<Receipt> {
        None
    }
}

/// A source of software updates.
#[async_trait]
pub trait Backend: Send + Sync {
    /// Which backend this is.
    fn kind(&self) -> BackendKind;

    /// Human-readable name for the UI.
    fn display_name(&self) -> &str;

    /// Whether the underlying tool is present and usable on this machine.
    ///
    /// Called before every scan so a missing package manager degrades to "no
    /// updates from this source" instead of an error.
    async fn is_available(&self) -> bool;

    /// Whether Odysync knows this source by name only and never uses it.
    ///
    /// It is not available then either, but that does not mean that its tool
    /// is not installed: nobody looked.
    fn is_unused(&self) -> bool {
        false
    }

    /// Enumerate packages with a newer version available.
    ///
    /// Implementations must report versions verbatim and must not filter on
    /// their own idea of what is safe — that is the policy engine's job.
    async fn scan(&self) -> Result<Vec<UpdateCandidate>>;

    /// What this source can say at once from its own local store, without
    /// asking a server.
    ///
    /// Shown while [`scan`](Backend::scan) is still running and replaced by
    /// its answer. `None` when there is no such store, or it cannot be read:
    /// `scan` is what reports a failure.
    async fn scan_local(&self) -> Option<Vec<UpdateCandidate>> {
        None
    }

    /// Enumerate every package this backend currently has installed.
    ///
    /// Distinct from [`scan`](Backend::scan), which reports only packages with
    /// a newer version available. The default returns an empty list for
    /// backends that cannot enumerate their inventory (driver and firmware
    /// backends, for example).
    async fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        Ok(Vec::new())
    }

    /// What the last [`scan`](Backend::scan) learned about the version it
    /// offers for `candidate`, beyond its number. Asks nobody.
    fn release_facts(&self, _candidate: &UpdateCandidate) -> ReleaseFacts {
        ReleaseFacts::default()
    }

    /// Whether [`prepare`](Backend::prepare) can download without installing.
    ///
    /// Such sources load everything before the first installer of a run
    /// starts. The others do both in [`apply`](Backend::apply).
    fn prepares(&self) -> bool {
        false
    }

    /// Download and check `candidate` without changing anything installed.
    async fn prepare(
        &self,
        candidate: &UpdateCandidate,
        _on_bytes: OnBytes<'_>,
    ) -> Result<Box<dyn Prepared>> {
        Err(Error::unavailable(
            self.kind().id(),
            format!("{} cannot be downloaded in advance", candidate.name),
        ))
    }

    /// Install exactly `candidate.available` for `candidate`.
    ///
    /// Contract that every implementation must uphold:
    ///
    ///   * pin the exact target version; never let the backend pick "latest"
    ///   * never fall back to an install/reinstall of a package that is
    ///     already present — a failed upgrade must stay failed
    ///   * never spawn a visible console window
    ///   * verify the installed version afterwards via [`Backend::installed_version`]
    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()>;

    /// Like [`apply`](Backend::apply) but emits progress updates through `tx`.
    ///
    /// The default implementation simply calls `apply` and ignores the channel.
    /// Backends that can parse progress from their CLI tool should override this.
    async fn apply_with_progress(
        &self,
        candidate: &UpdateCandidate,
        _tx: Option<tokio::sync::mpsc::Sender<ApplyProgress>>,
    ) -> Result<()> {
        self.apply(candidate).await
    }

    /// Read back the version currently installed, for post-apply confirmation.
    ///
    /// Returning `Ok(None)` means "cannot tell", which the runner reports as a
    /// non-converged update rather than a success.
    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>>;
}
