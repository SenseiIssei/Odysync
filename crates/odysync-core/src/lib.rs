//! Core domain for Odysync: model, safety policy, planning and the
//! apply runner. This crate performs no I/O against package managers — that
//! lives in `odysync-backends` — which keeps every safety rule unit-testable.

pub mod apply_lock;
pub mod backend;
pub mod changes;
#[cfg(windows)]
pub mod clean_env;
pub mod cleanup;
pub mod config;
pub mod error;
pub mod files;
pub mod health;
pub mod history;
pub mod kept_versions;
pub mod language;
pub mod maintenance;
pub mod model;
pub mod platform;
pub mod policy;
pub mod proc;
pub mod program_list;
#[cfg(windows)]
pub mod protected;
pub mod release_age;
pub mod report;
pub mod restore;
pub mod runner;
pub mod said;
pub mod verification;
pub mod version;
pub mod version_native;
pub mod windows_update;

pub use apply_lock::ApplyLock;
pub use backend::{ApplyPhase, ApplyProgress, Backend, OnBytes, Prepared};
pub use cleanup::{CleanupCategory, CleanupFinding, CleanupOutcome, Reversibility};
pub use config::Config;
pub use error::{Error, Result};
pub use history::{HistoryEntry, HistoryOutcome, Receipt, UpdateHistory};
pub use kept_versions::{KeepsVersions, KeptVersions};
pub use maintenance::{Maintenance, MaintenanceKind, MaintenanceResult};
pub use model::{
    ApplyOutcome, BackendKind, InstalledPackage, PackageId, PlannedUpdate, SkipReason,
    UpdateCandidate,
};
pub use policy::{Hold, Policy};
pub use release_age::{ReleaseAges, ReleaseFacts};
pub use report::RunReport;
pub use restore::RestorePointGuard;
pub use runner::{ProgressEmitter, ProgressEvent, Runner};
pub use said::Said;
pub use verification::{Verification, verification_of};
pub use version::Version;
pub use windows_update::UpdateClass;
