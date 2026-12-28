//! A safe, narrow wrapper over the Windows Update Agent COM API.
//!
//! Both the driver backend and the Windows Update backends drive the same
//! `IUpdateSession`; before this module existed the driver backend carried its
//! own copy of the COM plumbing, and three defects lived in that copy:
//!
//!   * **No download step.** It went straight from `SetUpdates` to `Install`.
//!     `IUpdateInstaller::Install` requires `IsDownloaded == true` and fails
//!     with `WU_E_NOT_DOWNLOADED` otherwise, so an install only ever succeeded
//!     when Windows happened to have cached the update already.
//!   * **No EULA acceptance.** An update whose licence had not been accepted
//!     could never install.
//!   * **`RebootRequired` was read and discarded**, which is why
//!     `RunReport::reboot_required` was never once set to `true`.
//!
//! A fourth was worse. The result codes were written down from memory and off
//! by two: `orcFailed` was taken to be 2, which is `orcSucceeded`. A download
//! that succeeded was reported as failed and nothing was installed, an install
//! that succeeded was reported as failed, and a real failure (4) passed as
//! success. The codes now live in [`orc`], checked against the Windows
//! bindings by a test, and every decision about them in pure functions.
//!
//! Everything here is `cfg(windows)`. The interesting decision — what kind of
//! update this is — lives in `odysync_core::windows_update` so it stays
//! testable on every platform.

use std::future::Future;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use odysync_core::Said;
use odysync_core::error::{Error, Result};
use odysync_core::windows_update::{UpdateClass, classify};

use super::driver::{self, Offer};

/// One update as the Windows Update Agent describes it.
#[derive(Debug, Clone)]
pub struct WuaUpdate {
    /// `IUpdateIdentity::UpdateID`, a GUID.
    pub id: String,
    /// `IUpdateIdentity::RevisionNumber`. A given UpdateID is revised in place.
    pub revision: i32,
    pub title: String,
    /// `ICategory::CategoryID` for every category, used for classification.
    pub category_ids: Vec<String>,
    /// KB article numbers, e.g. `5101650`. Usually zero or one.
    pub kb_ids: Vec<String>,
    pub is_downloaded: bool,
    pub eula_accepted: bool,
    pub size_bytes: Option<u64>,
    /// Installed, and waiting for a restart to finish. Windows keeps listing
    /// such an update as not installed until then.
    pub reboot_pending: bool,
    /// Offered only to people who go looking: the optional previews under
    /// "Advanced options" that Windows never installs on its own.
    pub browse_only: bool,
    /// Whether Windows picks it by itself (`AutoSelectOnWebSites`).
    pub auto_select: bool,
    /// Offered as a driver (`Type='Driver'`), not as software.
    pub is_driver: bool,
    /// For a driver: the hardware ids of the devices it is for.
    pub hardware_ids: Vec<String>,
    /// What else Windows says about a driver. `None` for software.
    pub driver: Option<Offer>,
    pub class: UpdateClass,
}

/// What one search found.
#[derive(Debug, Clone, Default)]
pub struct SearchResult {
    pub updates: Vec<WuaUpdate>,
    /// Whether every source Windows asked answered. A list from an incomplete
    /// search is worth showing; that something is *missing* from it proves
    /// nothing.
    pub complete: bool,
}

/// `OperationResultCode`, named as Windows names it.
pub mod orc {
    pub const SUCCEEDED: i32 = 2;
    pub const SUCCEEDED_WITH_ERRORS: i32 = 3;
    pub const FAILED: i32 = 4;
    pub const ABORTED: i32 = 5;
}

/// How much a finished search can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchVerdict {
    Complete,
    /// Some source failed, others answered.
    Partial,
    Failed,
}

/// Judge a search by its result code and how much it returned.
///
/// An unsuccessful search that returned nothing is a failure, never "no
/// updates": telling someone a machine is up to date because Windows Update
/// could not be reached is the most harmful answer this module can give.
pub fn search_verdict(code: i32, count: i32) -> SearchVerdict {
    match code {
        orc::SUCCEEDED => SearchVerdict::Complete,
        _ if count > 0 => SearchVerdict::Partial,
        _ => SearchVerdict::Failed,
    }
}

/// Whether a download or install of a single update did all of it.
///
/// `orcSucceededWithErrors` means "some of the updates": with exactly one in
/// the collection that one is the error.
pub fn operation_succeeded(code: i32) -> bool {
    code == orc::SUCCEEDED
}

/// Whether the update `key` is in place, judged by a search made afterwards.
///
/// `Ok(true)` when Windows no longer offers it, or still lists it only because
/// a restart is outstanding. An incomplete search, and the same update under
/// another revision, are not evidence of anything.
pub fn landed(after: &SearchResult, key: &str) -> Result<bool> {
    if let Some(u) = after.updates.iter().find(|u| u.key() == key) {
        return Ok(u.reboot_pending);
    }
    let id = key.rsplit_once('.').map_or(key, |(id, _)| id);
    if after
        .updates
        .iter()
        .any(|u| u.id.eq_ignore_ascii_case(id) && !u.reboot_pending)
    {
        return Ok(false);
    }
    if !after.complete {
        return Err(Error::parse(
            "Windows Update Agent",
            "the search after the install did not complete, so the result could not be confirmed",
        ));
    }
    Ok(true)
}

impl WuaUpdate {
    /// The stable handle used as a `PackageId::native`.
    ///
    /// The UpdateID alone is not enough: Microsoft revises an update in place
    /// and bumps `RevisionNumber`, so two offerings can share a UpdateID.
    pub fn key(&self) -> String {
        format!("{}.{}", self.id, self.revision)
    }

    /// `KB5101650` when there is a KB number, else the title.
    pub fn short_name(&self) -> String {
        match self.kb_ids.first() {
            Some(kb) => format!("KB{kb}"),
            None => self.title.clone(),
        }
    }
}

/// What an install attempt did to the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct InstallOutcome {
    pub reboot_required: bool,
}

/// Search criteria for everything Windows Update offers as software.
///
/// `IsInstalled=0` alone would also return drivers; `Type='Software'` is what
/// separates the two halves. `IsHidden=0` respects updates the user hid in the
/// Windows Update UI — hiding an update there is an explicit "not this one",
/// and a third-party tool has no business overriding it.
pub const CRITERIA_SOFTWARE: &str = "IsInstalled=0 and Type='Software' and IsHidden=0";

/// Search criteria for driver updates.
pub const CRITERIA_DRIVER: &str = "IsInstalled=0 and Type='Driver' and IsHidden=0";

/// Both halves in one search, for scanning.
///
/// The Update Agent answers one search after another and does most of the work
/// anew each time. Asked separately on a busy machine the two halves took 19
/// and 76 s, together 26 s, with the same updates.
const CRITERIA_ALL: &str = "IsInstalled=0 and IsHidden=0";

/// How long a scan may reuse a search another backend has just run.
///
/// Security updates, Defender definitions and feature upgrades are three
/// backends over one search (`CRITERIA_SOFTWARE`), scanned in parallel. Each
/// used to run that search itself, and the Update Agent answers them one after
/// another: on a real machine the Defender backend alone took 81 s inside a
/// full scan for a search that had already been answered. Short enough that a
/// second "Scan again" a few minutes later asks Windows afresh.
pub const SHARED_SEARCH_TTL: Duration = Duration::from_secs(60);

/// One search result shared by every caller that asks within a time window.
///
/// Callers queue on the lock, so concurrent scans run the search once and the
/// rest receive its result. Failures are not kept: the next caller tries
/// again rather than inheriting someone else's error.
pub struct SharedSearch<T: Clone> {
    slot: tokio::sync::Mutex<Option<(Instant, T)>>,
}

impl<T: Clone> SharedSearch<T> {
    pub fn new() -> Self {
        Self {
            slot: tokio::sync::Mutex::new(None),
        }
    }

    /// The cached result if it is younger than `ttl`, else a fresh one from `run`.
    pub async fn get_or_run<F, Fut>(&self, ttl: Duration, run: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let mut slot = self.slot.lock().await;
        if let Some((at, value)) = slot.as_ref()
            && at.elapsed() < ttl
        {
            return Ok(value.clone());
        }
        let fresh = run().await?;
        *slot = Some((Instant::now(), fresh.clone()));
        Ok(fresh)
    }

    /// Drop the cached result, e.g. after an install changed what is pending.
    pub async fn forget(&self) {
        *self.slot.lock().await = None;
    }
}

impl<T: Clone> Default for SharedSearch<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// The search every Windows Update backend scans with.
static ONLINE_SEARCH: LazyLock<SharedSearch<SearchResult>> = LazyLock::new(SharedSearch::new);
/// The same from the Update Agent's own store.
static LOCAL_SEARCH: LazyLock<SharedSearch<SearchResult>> = LazyLock::new(SharedSearch::new);

impl SearchResult {
    /// What a search for `criteria` alone would have found.
    fn only(mut self, criteria: &str) -> Self {
        self.updates
            .retain(|u| u.is_driver == (criteria == CRITERIA_DRIVER));
        self
    }
}

/// What the Update Agent has in its own store from its last search.
///
/// Takes a fraction of a real search and needs no network. It can be hours
/// old, so it is only ever shown until the real answer arrives, and `None`
/// (no store yet, the service refuses) is not worth reporting: the real
/// search says what is wrong.
pub async fn search_local(criteria: &'static str) -> Option<SearchResult> {
    LOCAL_SEARCH
        .get_or_run(SHARED_SEARCH_TTL, || search_with(CRITERIA_ALL, false))
        .await
        .inspect_err(|e| tracing::debug!(error = %e, "no local answer"))
        .ok()
        .map(|all| all.only(criteria))
}

/// [`search`] for scanning: reuses a result another backend got moments ago.
///
/// Only for listing what is available. Installing, and checking afterwards
/// that an install took, always ask Windows afresh through [`search`].
pub async fn search_for_scan(criteria: &'static str) -> Result<SearchResult> {
    ONLINE_SEARCH
        .get_or_run(SHARED_SEARCH_TTL, || search(CRITERIA_ALL))
        .await
        .map(|all| all.only(criteria))
}

/// How long somebody who is looking at the screen is kept waiting. On a busy
/// computer a search was seen to take 80 s.
pub const ASKED_TIMEOUT: Duration = Duration::from_secs(3 * 60);

/// [`search_for_scan`] for somebody who waits for just this answer.
///
/// Whoever stops waiting does not stop Windows, which cannot be interrupted.
/// So the search goes on by itself, and who asks again gets its answer
/// instead of putting a second one in the queue.
pub async fn search_on_request(criteria: &'static str) -> Result<SearchResult> {
    static GOES_ON: AtomicBool = AtomicBool::new(false);
    patiently(ASKED_TIMEOUT, &GOES_ON, move || search_for_scan(criteria)).await
}

/// Wait for `search` for at most `limit`. Only one goes on by itself.
async fn patiently<T, F, Fut>(limit: Duration, goes_on: &'static AtomicBool, search: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T>> + Send + 'static,
{
    struct Ended(&'static AtomicBool);
    impl Drop for Ended {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let search = search();
    let answer = async {
        if goes_on.swap(true, Ordering::AcqRel) {
            // Waits for that one's answer, see `SharedSearch`.
            return search.await;
        }
        let ended = Ended(goes_on);
        let task = tokio::spawn(async move {
            let _ended = ended;
            search.await
        });
        task.await
            .unwrap_or_else(|e| Err(Error::parse("Windows Update Agent", e.to_string())))
    };
    match tokio::time::timeout(limit, answer).await {
        Ok(answer) => answer,
        Err(_) => Err(Error::Said(Said::new(
            "optionalDrivers.slow",
            "Windows Update did not answer in time. It is slow while Windows installs updates. \
             Try again later.",
        ))),
    }
}

/// Install, then forget the shared results: what is pending has changed.
pub async fn install_and_forget(criteria: &'static str, key: String) -> Result<InstallOutcome> {
    let outcome = install(criteria, key).await;
    ONLINE_SEARCH.forget().await;
    LOCAL_SEARCH.forget().await;
    outcome
}

/// How long an install may run before we stop waiting on it.
///
/// A cumulative update genuinely can take twenty minutes on a slow disk, so
/// this is generous. It exists to stop a wedged Windows Update service from
/// pinning a background daemon forever, not to police slow hardware.
pub const INSTALL_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// How long a search may take. A first search after a fresh start can need
/// several minutes; one that has not answered by now is not going to.
pub const SEARCH_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Turn a Windows Update `HRESULT` into something a user can act on.
///
/// A bare `0x8024402C` tells nobody anything. These are the codes that come up
/// in practice; anything else falls through to the raw value, which is still
/// better than nothing when it reaches a bug report.
pub fn explain_hresult(hr: i32) -> String {
    let code = hr as u32;
    let detail = match code {
        0x8024_0024 => "no updates were applicable — Windows may have applied them already",
        0x8024_0034 => "the update was not downloaded, so it could not be installed",
        0x8024_0016 => "another installation is already in progress; try again once it finishes",
        0x8024_002E => "Windows Update is managed by policy and refuses non-managed changes",
        0x8024_0438 | 0x8024_402C | 0x8024_401C => {
            "could not reach the Windows Update service — check the network or a proxy"
        }
        0x8024_000B => "the operation was cancelled",
        // Seen for real: UAC on a domain-joined machine can elevate into a
        // *different* account from the interactive one, and the Update Agent
        // refuses to start its server outside the interactive session. The
        // fix is to run elevated as the signed-in user, not to retry.
        0x8024_001E => {
            "the Windows Update service stopped or would not start for this session — \
             this happens when running elevated as a different account than the one \
             signed in, and when the service has been stopped"
        }
        0x8024_001F => "no network connection is available for Windows Update",
        0x8024_1001 => "the Windows Update installer is busy or in an unexpected state",
        0x8007_0005 => "access denied — this needs to run elevated",
        0x8024_0032 => "the search criteria were rejected by the Windows Update Agent",
        0x8024_002D => "the update needs installation media that is not available",
        0x8024_A000 | 0x8024_A005 => "Windows Update is paused or disabled by policy",
        _ => return format!("Windows Update error 0x{code:08X}"),
    };
    format!("{detail} (0x{code:08X})")
}

/// Set while an install is running, also after we stopped waiting for it.
static INSTALLING: AtomicBool = AtomicBool::new(false);

/// What to say when Windows needs longer than [`INSTALL_TIMEOUT`].
///
/// Not a timeout like any other: nothing was stopped, because nothing can stop
/// it. Windows finishes on its own.
fn still_working() -> Error {
    Error::Said(Said::new(
        "apply.windowsBusy",
        "Windows is still installing an update and continues in the background; \
         check again when it has finished",
    ))
}

#[cfg(windows)]
mod imp {
    use super::*;

    use crate::driver_backup;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::UpdateAgent::{
        IUpdate, IUpdate2, IUpdate3, IUpdateCollection, IUpdateSession, IWindowsDriverUpdate,
        IWindowsDriverUpdate4, UpdateCollection, UpdateSession, utDriver,
    };
    use windows::core::{BSTR, Interface};

    /// Wrap a WUA COM failure, routing the code through [`explain_hresult`].
    ///
    /// This used to take `impl Display` and format the raw `windows::core::Error`,
    /// which meant the translation table above was only ever reached by the
    /// download and install *result codes* — never by a failure of the search
    /// itself, which is the most common way this goes wrong. A real elevated
    /// run reported `the update search failed: 0x8024001E` and left the user
    /// with a hex number and nothing to do about it.
    fn wua_err(what: &str, e: windows::core::Error) -> Error {
        Error::parse(
            "Windows Update Agent",
            format!("{what}: {}", explain_hresult(e.code().0)),
        )
    }

    /// Run `f` on a thread of its own inside a COM apartment, for at most
    /// `limit`.
    ///
    /// Every WUA interface is apartment-threaded and none of them are `Send`,
    /// so the whole interaction has to happen on one thread. It is a plain
    /// thread rather than `spawn_blocking` because the calls cannot be
    /// interrupted: when the Windows Update service hangs, all we can do is
    /// stop waiting, and the runtime would still wait for a blocking task of
    /// its own before the program could exit.
    async fn with_com<T, F>(what: &'static str, limit: Duration, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T> + Send + 'static,
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("odysync-wua".into())
            .spawn(move || {
                let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                let result = f();
                if initialized {
                    unsafe { CoUninitialize() };
                }
                // The receiver is gone only when the caller gave up waiting.
                let _ = tx.send(result);
            })?;

        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(result)) => result,
            // A lost sender carries no HRESULT, so it does not go through
            // `wua_err`: there is nothing for the translation table to explain.
            Ok(Err(_)) => Err(Error::parse(
                "Windows Update Agent",
                "the COM worker thread panicked",
            )),
            Err(_) => Err(Error::CommandTimeout {
                command: format!("Windows Update ({what})"),
                seconds: limit.as_secs(),
            }),
        }
    }

    /// Create an `IUpdateSession`.
    ///
    /// `CLSCTX_ALL`, not `CLSCTX_LOCAL_SERVER`, and the difference is the whole
    /// reason Windows Update appeared to need elevation. `Microsoft.Update.Session`
    /// is registered both as an in-process server (`wuapi.dll`) and as a local
    /// server; asking specifically for the local server forces out-of-process
    /// activation against the Windows Update service, which an unelevated
    /// caller may not do — `E_ACCESSDENIED`, 0x80070005.
    ///
    /// The old driver backend hard-coded `CLSCTX_LOCAL_SERVER` and then
    /// concluded from the resulting access-denied that "the search needs
    /// elevation", which is why it hid itself from every non-admin user. The
    /// search does not: PowerShell's `New-Object -ComObject
    /// Microsoft.Update.Session` uses `CLSCTX_ALL`, activates in-process, and
    /// enumerates pending updates unelevated without complaint.
    fn create_session() -> Result<IUpdateSession> {
        unsafe { CoCreateInstance(&UpdateSession, None, CLSCTX_ALL) }
            .map_err(|e| wua_err("could not create IUpdateSession", e))
    }

    /// What a driver is for, and what it is. One update can serve several
    /// devices, and only newer interfaces list more than the first.
    fn about_driver(update: &IUpdate) -> (Vec<String>, Offer) {
        let mut ids = Vec::new();
        let mut offer = Offer::default();
        let text = |t: windows::core::Result<BSTR>| {
            t.map(|t| t.display().to_string())
                .ok()
                .filter(|t| !t.is_empty())
        };
        fn add(to: &mut Vec<String>, new: Option<String>) {
            to.extend(new.filter(|new| !to.contains(new)));
        }
        if let Ok(driver) = update.cast::<IWindowsDriverUpdate>() {
            // SAFETY: property reads on a live interface, here and below.
            unsafe {
                add(&mut ids, text(driver.DriverHardwareID()));
                add(&mut offer.classes, text(driver.DriverClass()));
                offer.provider = text(driver.DriverProvider());
                offer.model = text(driver.DriverModel());
                offer.date = driver.DriverVerDate().ok().and_then(day);
            }
        }
        if let Ok(entries) = update
            .cast::<IWindowsDriverUpdate4>()
            .and_then(|driver| unsafe { driver.WindowsDriverUpdateEntries() })
        {
            for i in 0..unsafe { entries.Count() }.unwrap_or(0) {
                let Ok(entry) = (unsafe { entries.get_Item(i) }) else {
                    continue;
                };
                add(&mut ids, text(unsafe { entry.DriverHardwareID() }));
                add(&mut offer.classes, text(unsafe { entry.DriverClass() }));
            }
        }
        (ids, offer)
    }

    /// The day of an OLE date: days since 30 December 1899.
    fn day(date: f64) -> Option<String> {
        let days = jiff::Span::new().try_days(date.floor() as i64).ok()?;
        let day = jiff::civil::date(1899, 12, 30).checked_add(days).ok()?;
        crate::hardware::honest_date(Some(day.to_string()))
    }

    #[cfg(test)]
    #[test]
    fn an_ole_date_is_a_day() {
        assert_eq!(day(44259.0).as_deref(), Some("2021-03-04"));
        assert_eq!(day(1.0e18), None);
    }

    /// Read every field we care about off one `IUpdate`.
    fn read_update(update: &IUpdate) -> Result<WuaUpdate> {
        let title = unsafe { update.Title() }
            .map(|t| t.display().to_string())
            .unwrap_or_default();

        let identity =
            unsafe { update.Identity() }.map_err(|e| wua_err("could not read Identity", e))?;
        let id = unsafe { identity.UpdateID() }
            .map(|t| t.display().to_string())
            .unwrap_or_default();
        let revision = unsafe { identity.RevisionNumber() }.unwrap_or(0);

        let mut category_ids = Vec::new();
        if let Ok(categories) = unsafe { update.Categories() } {
            let count = unsafe { categories.Count() }.unwrap_or(0);
            for i in 0..count {
                if let Ok(category) = unsafe { categories.get_Item(i) }
                    && let Ok(cid) = unsafe { category.CategoryID() }
                {
                    category_ids.push(cid.display().to_string());
                }
            }
        }

        let mut kb_ids = Vec::new();
        if let Ok(kbs) = unsafe { update.KBArticleIDs() } {
            let count = unsafe { kbs.Count() }.unwrap_or(0);
            for i in 0..count {
                if let Ok(kb) = unsafe { kbs.get_Item(i) } {
                    kb_ids.push(kb.display().to_string());
                }
            }
        }

        let is_downloaded = unsafe { update.IsDownloaded() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let eula_accepted = unsafe { update.EulaAccepted() }
            .map(|b| b.as_bool())
            .unwrap_or(false);

        // Both live on later versions of the interface, which every supported
        // Windows has; on one that did not, "no" is the older behaviour.
        let reboot_pending = update
            .cast::<IUpdate2>()
            .and_then(|u| unsafe { u.RebootRequired() })
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let browse_only = update
            .cast::<IUpdate3>()
            .and_then(|u| unsafe { u.BrowseOnly() })
            .map(|b| b.as_bool())
            .unwrap_or(false);
        // SAFETY: property reads on a live interface.
        let auto_select = unsafe { update.AutoSelectOnWebSites() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let is_driver =
            unsafe { update.Type() }.map_err(|e| wua_err("could not read Type", e))? == utDriver;

        let (hardware_ids, driver) = match is_driver {
            true => {
                let (ids, offer) = about_driver(update);
                (ids, Some(offer))
            }
            false => (Vec::new(), None),
        };

        Ok(WuaUpdate {
            class: classify(&title, &category_ids),
            id,
            revision,
            title,
            category_ids,
            kb_ids,
            is_downloaded,
            eula_accepted,
            // `MaxDownloadSize` is a DECIMAL. Reinterpreting its bytes as a
            // u64 would be undefined behaviour, and a correct conversion needs
            // an OLE automation dependency this crate does not carry. Left
            // unreported rather than reported wrongly.
            size_bytes: None,
            reboot_pending,
            browse_only,
            auto_select,
            hardware_ids,
            driver,
            is_driver,
        })
    }

    /// Search Windows Update, returning everything it offers for `criteria`.
    pub async fn search(criteria: &'static str) -> Result<SearchResult> {
        search_with(criteria, true).await
    }

    /// `online: false` asks the Update Agent's own store only.
    pub async fn search_with(criteria: &'static str, online: bool) -> Result<SearchResult> {
        with_com("search", SEARCH_TIMEOUT, move || {
            let session = create_session()?;
            let searcher = unsafe { session.CreateUpdateSearcher() }
                .map_err(|e| wua_err("could not create IUpdateSearcher", e))?;

            if !online {
                // SAFETY: a property set on a live interface.
                unsafe { searcher.SetOnline(windows::Win32::Foundation::VARIANT_FALSE) }
                    .map_err(|e| wua_err("could not search offline", e))?;
            }

            let result = unsafe { searcher.Search(&BSTR::from(criteria)) }
                .map_err(|e| wua_err("the update search failed", e))?;

            let updates = unsafe { result.Updates() }
                .map_err(|e| wua_err("could not read the Updates collection", e))?;
            let count = unsafe { updates.Count() }
                .map_err(|e| wua_err("could not count the search results", e))?;

            // An unsuccessful result code does not imply an empty collection:
            // one source in the aggregate can fail while the rest answer.
            // Showing the part Windows did find beats discarding it.
            let code = unsafe { result.ResultCode() }.map(|c| c.0).unwrap_or(0);
            let complete = match search_verdict(code, count) {
                SearchVerdict::Complete => true,
                SearchVerdict::Partial => {
                    tracing::warn!(
                        criteria,
                        code,
                        count,
                        "the Windows Update search was incomplete; using what it returned"
                    );
                    false
                }
                SearchVerdict::Failed => {
                    return Err(Error::parse(
                        "Windows Update Agent",
                        format!("the update search did not succeed (result code {code})"),
                    ));
                }
            };

            let mut out: Vec<WuaUpdate> = Vec::new();
            for i in 0..count {
                let update = unsafe { updates.get_Item(i) }
                    .map_err(|e| wua_err(&format!("could not read search result {i}"), e))?;
                let read = read_update(&update)?;

                // Windows offers the same Defender signature twice on some
                // machines (once per servicing channel). Deduplicating on the
                // identity keeps the same update from being listed, and
                // installed, twice.
                if out
                    .iter()
                    .any(|u| u.id == read.id && u.revision == read.revision)
                {
                    continue;
                }
                out.push(read);
            }

            Ok(SearchResult {
                updates: out,
                complete,
            })
        })
        .await
    }

    /// Accept the licence, download if needed, then install one update.
    ///
    /// `key` is [`WuaUpdate::key`]. The update is re-searched rather than held
    /// across the call: COM interfaces are not `Send`, and an offering can be
    /// superseded between scan and apply — in which case refusing is correct.
    ///
    /// A driver is installed only once the one it replaces is saved. Windows'
    /// own word for what the update is decides that, not the caller. Firmware is
    /// not installed at all, whoever asks.
    pub async fn install(criteria: &'static str, key: String) -> Result<InstallOutcome> {
        if INSTALLING.swap(true, Ordering::AcqRel) {
            return Err(still_working());
        }
        /// Cleared when the work ends, not when we stop waiting for it.
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                INSTALLING.store(false, Ordering::Release);
            }
        }
        let done = Done;
        let runtime = tokio::runtime::Handle::current();

        let result = with_com("install", INSTALL_TIMEOUT, move || {
            let _done = done;
            let session = create_session()?;
            let searcher = unsafe { session.CreateUpdateSearcher() }
                .map_err(|e| wua_err("could not create IUpdateSearcher", e))?;

            let result = unsafe { searcher.Search(&BSTR::from(criteria)) }
                .map_err(|e| wua_err("the update search failed before installing", e))?;
            let updates = unsafe { result.Updates() }
                .map_err(|e| wua_err("could not read the Updates collection", e))?;
            let count = unsafe { updates.Count() }
                .map_err(|e| wua_err("could not count the search results", e))?;

            let mut found: Option<(IUpdate, WuaUpdate)> = None;
            for i in 0..count {
                let update = unsafe { updates.get_Item(i) }
                    .map_err(|e| wua_err(&format!("could not read search result {i}"), e))?;
                let read = read_update(&update)?;
                if read.key() == key {
                    found = Some((update, read));
                    break;
                }
            }

            let Some((update, about)) = found else {
                return Err(Error::Verification {
                    package: key.clone(),
                    detail: "the update was offered during the scan but Windows no longer \
                             offers it; it was most likely superseded"
                        .into(),
                });
            };

            if about.is_driver {
                driver::may_install(&about)?;
            }

            // The licence has to be accepted before the download, not before
            // the install: an unaccepted EULA makes the download a no-op and
            // the install then fails as "not downloaded".
            let eula_accepted = unsafe { update.EulaAccepted() }
                .map(|b| b.as_bool())
                .unwrap_or(false);
            if !eula_accepted {
                unsafe { update.AcceptEula() }
                    .map_err(|e| wua_err("could not accept the update licence", e))?;
            }

            let single: IUpdateCollection =
                unsafe { CoCreateInstance(&UpdateCollection, None, CLSCTX_ALL) }
                    .map_err(|e| wua_err("could not create an UpdateCollection", e))?;
            unsafe { single.Add(&update) }
                .map_err(|e| wua_err("could not add the update to a collection", e))?;

            let is_downloaded = unsafe { update.IsDownloaded() }
                .map(|b| b.as_bool())
                .unwrap_or(false);
            if !is_downloaded {
                let downloader = unsafe { session.CreateUpdateDownloader() }
                    .map_err(|e| wua_err("could not create IUpdateDownloader", e))?;
                unsafe { downloader.SetUpdates(&single) }
                    .map_err(|e| wua_err("could not hand the update to the downloader", e))?;

                let download = unsafe { downloader.Download() }
                    .map_err(|e| wua_err("the download failed", e))?;
                let code = unsafe { download.ResultCode() }.map(|c| c.0).unwrap_or(0);
                if !operation_succeeded(code) {
                    let hr = unsafe { download.HResult() }.unwrap_or(0);
                    return Err(Error::parse(
                        "Windows Update Agent",
                        format!("download failed: {}", explain_hresult(hr)),
                    ));
                }
            }

            let installer = unsafe { session.CreateUpdateInstaller() }
                .map_err(|e| wua_err("could not create IUpdateInstaller", e))?;
            unsafe { installer.SetUpdates(&single) }
                .map_err(|e| wua_err("could not hand the update to the installer", e))?;

            // Deliberately not `SetIsForced(true)`: forcing bypasses the
            // agent's own applicability and compatibility checks, which is how
            // a driver ends up installed against hardware it does not match.

            // SAFETY: a call on a live interface, on the thread it belongs to.
            let start = || {
                unsafe { installer.Install() }
                    .map_err(|e| wua_err("the install could not be started", e))
            };
            let install = if about.is_driver {
                let save = driver_backup::save_for(&about.title, &about.hardware_ids);
                runtime.block_on(driver_backup::install_once_saved(save, |_| async {
                    start()
                }))?
            } else {
                start()?
            };

            let code = unsafe { install.ResultCode() }.map(|c| c.0).unwrap_or(0);
            if !operation_succeeded(code) {
                // The update's own code says more than the batch's.
                let hr = unsafe { install.GetUpdateResult(0) }
                    .and_then(|r| unsafe { r.HResult() })
                    .or_else(|_| unsafe { install.HResult() })
                    .unwrap_or(0);
                return Err(Error::parse(
                    "Windows Update Agent",
                    format!("install failed: {}", explain_hresult(hr)),
                ));
            }

            Ok(InstallOutcome {
                reboot_required: unsafe { install.RebootRequired() }
                    .map(|b| b.as_bool())
                    .unwrap_or(false),
            })
        })
        .await;
        match result {
            Err(Error::CommandTimeout { .. }) => Err(still_working()),
            other => other,
        }
    }
}

#[cfg(windows)]
use imp::search_with;
#[cfg(windows)]
pub use imp::{install, search};

// Non-Windows stubs. The backends that call these are already `cfg(windows)`;
// these exist so the module itself compiles everywhere and the tests below can
// run on Linux and macOS CI.
#[cfg(not(windows))]
async fn search_with(criteria: &'static str, _online: bool) -> Result<SearchResult> {
    search(criteria).await
}

#[cfg(not(windows))]
pub async fn search(_criteria: &'static str) -> Result<SearchResult> {
    Ok(SearchResult {
        updates: Vec::new(),
        complete: true,
    })
}

#[cfg(not(windows))]
pub async fn install(_criteria: &'static str, _key: String) -> Result<InstallOutcome> {
    Ok(InstallOutcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_that_goes_on_is_not_called_unavailable() {
        let error = still_working();
        assert_eq!(error.said().id, "apply.windowsBusy");
        assert!(error.to_string().starts_with("Windows is still"), "{error}");
        assert!(!error.is_retryable());
    }

    /// The constants are Windows', not ours; they were once off by two.
    #[cfg(windows)]
    #[test]
    fn result_codes_match_the_windows_bindings() {
        use windows::Win32::System::UpdateAgent as wua;
        assert_eq!(orc::SUCCEEDED, wua::orcSucceeded.0);
        assert_eq!(orc::SUCCEEDED_WITH_ERRORS, wua::orcSucceededWithErrors.0);
        assert_eq!(orc::FAILED, wua::orcFailed.0);
        assert_eq!(orc::ABORTED, wua::orcAborted.0);
    }

    #[test]
    fn only_a_full_success_counts_as_installed() {
        assert!(operation_succeeded(2));
        for code in [0, 1, 3, 4, 5, -1] {
            assert!(!operation_succeeded(code), "result code {code}");
        }
    }

    #[test]
    fn a_search_that_failed_empty_is_never_no_updates() {
        assert_eq!(search_verdict(orc::SUCCEEDED, 0), SearchVerdict::Complete);
        assert_eq!(search_verdict(orc::SUCCEEDED, 9), SearchVerdict::Complete);
        for code in [0, 1, 3, 4, 5] {
            assert_eq!(search_verdict(code, 0), SearchVerdict::Failed);
            assert_eq!(search_verdict(code, 14), SearchVerdict::Partial);
        }
    }

    fn pending(id: &str, revision: i32, reboot_pending: bool) -> WuaUpdate {
        WuaUpdate {
            id: id.into(),
            revision,
            title: "t".into(),
            category_ids: Vec::new(),
            kb_ids: Vec::new(),
            is_downloaded: true,
            eula_accepted: true,
            size_bytes: None,
            reboot_pending,
            browse_only: false,
            auto_select: true,
            is_driver: false,
            hardware_ids: Vec::new(),
            driver: None,
            class: UpdateClass::Security,
        }
    }

    #[test]
    fn an_update_has_landed_when_it_is_gone_or_waits_for_a_restart() {
        let list = |updates, complete| SearchResult { updates, complete };
        assert!(landed(&list(vec![], true), "aa.1").unwrap());
        assert!(landed(&list(vec![pending("aa", 1, true)], true), "aa.1").unwrap());
        assert!(!landed(&list(vec![pending("aa", 1, false)], true), "aa.1").unwrap());
        // Revised between the install and the check: proves nothing.
        assert!(!landed(&list(vec![pending("AA", 2, false)], true), "aa.1").unwrap());
        // Missing from a list that is not the whole list: cannot tell.
        assert!(landed(&list(vec![pending("bb", 1, false)], false), "aa.1").is_err());
    }

    /// The code a real elevated run produced. It reached the user as the bare
    /// string `0x8024001E`, which tells them nothing they can act on — and the
    /// cause is specific and fixable: UAC on a domain-joined machine can
    /// elevate into a different account from the interactive one.
    #[test]
    fn the_service_stop_code_is_explained_rather_than_printed_raw() {
        let text = explain_hresult(0x8024_001Eu32 as i32);
        assert!(text.contains("0x8024001E"), "the raw code is still useful");
        assert!(
            text.contains("different account") || text.contains("stopped"),
            "not actionable: {text}"
        );
    }

    #[test]
    fn an_unknown_code_still_reports_its_hex_value() {
        // Falling through must not swallow the code — a bug report needs it.
        let text = explain_hresult(0x8024_DEADu32 as i32);
        assert!(text.contains("0x8024DEAD"), "{text}");
    }

    #[test]
    fn every_explained_code_keeps_its_hex_value_in_the_message() {
        // The explanation is for the user; the hex is for the bug report.
        // Both have to survive, and it is easy to add a case that drops one.
        for code in [
            0x8024_0024u32,
            0x8024_0034,
            0x8024_0016,
            0x8024_002E,
            0x8024_001E,
            0x8024_001F,
            0x8007_0005,
        ] {
            let text = explain_hresult(code as i32);
            assert!(
                text.contains(&format!("0x{code:08X}")),
                "0x{code:08X} lost its code: {text}"
            );
            assert!(text.len() > 20, "0x{code:08X} has a stub explanation");
        }
    }

    #[test]
    fn the_software_criteria_excludes_drivers_and_hidden_updates() {
        assert!(CRITERIA_SOFTWARE.contains("Type='Software'"));
        assert!(CRITERIA_SOFTWARE.contains("IsInstalled=0"));
        assert!(CRITERIA_SOFTWARE.contains("IsHidden=0"));
        assert!(!CRITERIA_SOFTWARE.contains("Driver"));
    }

    #[test]
    fn the_driver_criteria_excludes_software_and_hidden_updates() {
        assert!(CRITERIA_DRIVER.contains("Type='Driver'"));
        assert!(CRITERIA_DRIVER.contains("IsHidden=0"));
        assert!(!CRITERIA_DRIVER.contains("Software"));
    }

    fn update(id: &str, revision: i32, kb: &[&str]) -> WuaUpdate {
        WuaUpdate {
            id: id.into(),
            revision,
            title: "A title".into(),
            category_ids: Vec::new(),
            kb_ids: kb.iter().map(|s| s.to_string()).collect(),
            is_downloaded: false,
            eula_accepted: false,
            size_bytes: None,
            reboot_pending: false,
            browse_only: false,
            auto_select: true,
            is_driver: false,
            hardware_ids: Vec::new(),
            driver: None,
            class: UpdateClass::Quality,
        }
    }

    #[tokio::test]
    async fn concurrent_callers_share_one_search() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let shared = Arc::new(SharedSearch::<u32>::new());
        let runs = Arc::new(AtomicUsize::new(0));
        let call = |shared: Arc<SharedSearch<u32>>, runs: Arc<AtomicUsize>| async move {
            shared
                .get_or_run(Duration::from_secs(60), || async {
                    runs.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    Ok(7)
                })
                .await
        };
        let (a, b, c) = tokio::join!(
            call(shared.clone(), runs.clone()),
            call(shared.clone(), runs.clone()),
            call(shared.clone(), runs.clone()),
        );
        assert_eq!((a.unwrap(), b.unwrap(), c.unwrap()), (7, 7, 7));
        assert_eq!(
            runs.load(Ordering::SeqCst),
            1,
            "the search ran more than once"
        );
    }

    #[tokio::test]
    async fn a_stale_or_forgotten_result_is_searched_again() {
        let shared = SharedSearch::<u32>::new();
        let mut n = 0;
        let mut next = || {
            n += 1;
            let v = n;
            async move { Ok(v) }
        };
        assert_eq!(
            shared
                .get_or_run(Duration::from_secs(60), &mut next)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            shared
                .get_or_run(Duration::from_secs(60), &mut next)
                .await
                .unwrap(),
            1
        );
        // A zero TTL means every result is already stale.
        assert_eq!(
            shared.get_or_run(Duration::ZERO, &mut next).await.unwrap(),
            2
        );
        shared.forget().await;
        assert_eq!(
            shared
                .get_or_run(Duration::from_secs(60), &mut next)
                .await
                .unwrap(),
            3
        );
    }

    #[tokio::test]
    async fn who_waited_too_long_is_told_so_and_gets_the_answer_later() {
        static GOES_ON: AtomicBool = AtomicBool::new(false);
        static SHARED: LazyLock<SharedSearch<u32>> = LazyLock::new(SharedSearch::new);
        static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let search = || {
            SHARED.get_or_run(Duration::from_secs(60), || async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Ok(RUNS.fetch_add(1, Ordering::SeqCst) + 1)
            })
        };
        let late = patiently(Duration::from_millis(20), &GOES_ON, search).await;
        assert_eq!(late.unwrap_err().said().id, "optionalDrivers.slow");
        assert!(GOES_ON.load(Ordering::Acquire));
        let again = patiently(Duration::from_secs(30), &GOES_ON, search).await;
        assert_eq!(again.unwrap(), 1, "the first search has answered both");
        assert_eq!(RUNS.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failed_search_is_not_remembered() {
        let shared = SharedSearch::<u32>::new();
        let failed = shared
            .get_or_run(Duration::from_secs(60), || async {
                Err(Error::parse("test", "the service was busy"))
            })
            .await;
        assert!(failed.is_err());
        let ok = shared
            .get_or_run(Duration::from_secs(60), || async { Ok(5) })
            .await;
        assert_eq!(ok.unwrap(), 5);
    }

    #[test]
    fn the_key_includes_the_revision() {
        // Microsoft revises an update in place, so the UpdateID alone would
        // let a stale revision satisfy a request for a newer one.
        let a = update("11111111-2222-3333-4444-555555555555", 1, &[]);
        let b = update("11111111-2222-3333-4444-555555555555", 2, &[]);
        assert_ne!(a.key(), b.key());
        assert!(a.key().ends_with(".1"));
    }

    #[test]
    fn the_short_name_prefers_the_kb_number() {
        assert_eq!(update("id", 1, &["5101650"]).short_name(), "KB5101650");
        assert_eq!(update("id", 1, &[]).short_name(), "A title");
    }

    #[test]
    fn known_hresults_are_explained_and_unknown_ones_are_still_reported() {
        let not_downloaded = explain_hresult(0x8024_0034u32 as i32);
        assert!(not_downloaded.contains("not downloaded"));
        assert!(not_downloaded.contains("0x80240034"));

        let denied = explain_hresult(0x8007_0005u32 as i32);
        assert!(denied.contains("elevated"));

        // An unmapped code must still round-trip its value rather than
        // collapsing into a useless "unknown error".
        let unknown = explain_hresult(0x8024_DEADu32 as i32);
        assert!(unknown.contains("0x8024DEAD"));
    }

    /// Every scan uses one search; no backend may see the other half of it.
    #[test]
    fn a_shared_search_is_split_into_software_and_drivers() {
        let update = |id: &str, is_driver| WuaUpdate {
            id: id.into(),
            revision: 1,
            title: id.into(),
            category_ids: Vec::new(),
            kb_ids: Vec::new(),
            is_downloaded: false,
            eula_accepted: false,
            size_bytes: None,
            reboot_pending: false,
            browse_only: false,
            auto_select: true,
            is_driver,
            hardware_ids: Vec::new(),
            driver: None,
            class: UpdateClass::Quality,
        };
        let all = SearchResult {
            updates: vec![update("patch", false), update("driver", true)],
            complete: true,
        };
        let ids = |r: SearchResult| r.updates.into_iter().map(|u| u.id).collect::<Vec<_>>();
        assert_eq!(ids(all.clone().only(CRITERIA_SOFTWARE)), ["patch"]);
        assert_eq!(ids(all.only(CRITERIA_DRIVER)), ["driver"]);
    }

    /// Reads what Windows found last time, and installs nothing. A driver whose
    /// device is not recognised could never be installed.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "depends on what Windows offers this machine"]
    async fn the_devices_of_offered_drivers_are_found() {
        use crate::driver_backup::known;

        let offered = search_with(CRITERIA_DRIVER, false).await.unwrap().updates;
        let devices = known().await.unwrap();
        println!(
            "{} drivers offered, {} devices",
            offered.len(),
            devices.len()
        );
        for update in offered {
            let own = devices
                .iter()
                .filter(|d| {
                    let ids = &update.hardware_ids;
                    ids.iter()
                        .any(|id| d.ids.iter().any(|own| own.eq_ignore_ascii_case(id)))
                })
                .count();
            println!(
                "{own} device(s): {} {:?}",
                update.title, update.hardware_ids
            );
            assert!(own > 0, "{}", update.title);
        }
    }
}
