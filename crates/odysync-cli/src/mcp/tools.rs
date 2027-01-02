//! The tools: what they are called, what they take and what they answer.
//!
//! Lists come in pages, so that a machine with much to report does not fill
//! an agent's context.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use odysync_auto::helper::call::is_for_helper;
use odysync_backends::startup_items::ChangeView;
use odysync_core::config::Config;
use odysync_core::model::BackendKind;
use odysync_core::{Backend, PackageId, PlannedUpdate, UpdateHistory};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[cfg(windows)]
use super::look;
use super::plans::{self, Action};
use super::{Job, Server};

pub const PER_PAGE: usize = 25;
/// Of files that come in groups.
const GROUPS_PER_PAGE: usize = 10;
const COPIES_SHOWN: usize = 10;

/// What a tool answers: its result, or in words why there is none.
pub type Answer = Result<Value, String>;

pub struct Tool {
    pub name: &'static str,
    title: &'static str,
    description: &'static str,
    /// The arguments, as a JSON Schema.
    takes: fn() -> Value,
    pub needs: Needs,
    /// It asks others on the internet.
    online: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// Answers at once from what is on file.
    Nothing,
    /// Searches the machine or asks around. One at a time.
    Turn,
    /// Part of changing something, so only there with `--allow-changes`.
    PlanTurn,
    Plan,
    /// Changes something.
    Execute,
}

impl Needs {
    pub fn changes(self) -> bool {
        matches!(self, Needs::PlanTurn | Needs::Plan | Needs::Execute)
    }
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "check_updates",
        title: "Check for updates",
        description: "List available program and driver updates that pass every safety rule. \
                      Installs nothing. Can take a minute.",
        takes: || {
            paged(json!({
                "sources": { "type": "array", "items": { "type": "string" }, "maxItems": 40,
                    "description": "Only ask these sources, by an id from source_status." },
                "include_blocked": { "type": "boolean",
                    "description": "Also list updates a safety rule holds back, and why." },
            }))
        },
        needs: Needs::Turn,
        online: true,
    },
    Tool {
        name: "update_history",
        title: "Update history",
        description: "List past update attempts and how they ended, newest first.",
        takes: || paged(json!({})),
        needs: Needs::Nothing,
        online: false,
    },
    Tool {
        name: "list_holds",
        title: "Held packages",
        description: "List packages that are held back from updating, and those excluded in the \
                      settings.",
        takes: || paged(json!({})),
        needs: Needs::Nothing,
        online: false,
    },
    Tool {
        name: "preview_cleanup",
        title: "Preview cleanup",
        description: "Measure how much disk space each cleanup category would free. Deletes \
                      nothing.",
        takes: || object(json!({}), &[]),
        needs: Needs::Turn,
        online: false,
    },
    Tool {
        name: "find_duplicates",
        title: "Find duplicate files",
        description: "Find files with the same content in a folder. Only reports. Reads file \
                      contents, so it can take as long as max_minutes.",
        takes: || {
            paged(json!({
                "folder": { "type": "string",
                    "description": "Full path of a local folder. The home folder when left out." },
                "min_mb": { "type": "integer", "minimum": 1, "maximum": 1_000_000, "default": 1,
                    "description": "Leave out smaller files, in megabytes." },
                "max_minutes": { "type": "integer", "minimum": 1, "maximum": 30, "default": 1 },
            }))
        },
        needs: Needs::Turn,
        online: false,
    },
    #[cfg(windows)]
    Tool {
        name: "find_leftovers",
        title: "Find leftovers",
        description: "List shortcuts that lead nowhere and entries of programs that are gone. \
                      With program, list the folders that one left behind instead: ask once \
                      before the user uninstalls it and again afterwards. Only reports.",
        takes: || {
            paged(json!({
                "program": { "type": "string", "maxLength": 300,
                    "description": "Name of the program exactly as Windows lists it." },
            }))
        },
        needs: Needs::Turn,
        online: false,
    },
    #[cfg(windows)]
    Tool {
        name: "who_uses_file",
        title: "Who uses this file?",
        description: "List the programs that have a file, or anything in a folder, in use. Closes \
                      nothing. A folder can take 30 seconds. An empty list only means nobody if \
                      complete is true and not_readable is 0.",
        takes: || {
            let mut takes = paged(json!({
                "path": { "type": "string",
                    "description": "Full path of a local file or folder." },
            }));
            takes["required"] = json!(["path"]);
            takes
        },
        needs: Needs::Turn,
        online: false,
    },
    #[cfg(windows)]
    Tool {
        name: "privacy_settings",
        title: "Privacy settings",
        description: "Whether Windows policies restrict the advertising ID, tailored experiences \
                      and diagnostic data. Cannot switch them.",
        takes: || object(json!({}), &[]),
        needs: Needs::Nothing,
        online: false,
    },
    #[cfg(windows)]
    Tool {
        name: "list_windows_apps",
        title: "Windows apps",
        description: "List the user's apps from the Microsoft Store and others in its format, \
                      without parts of Windows. Cannot remove them.",
        takes: || paged(json!({})),
        needs: Needs::Turn,
        online: false,
    },
    Tool {
        name: "disk_health",
        title: "Disk and battery health",
        description: "Condition, temperature and wear of the disks and the battery.",
        takes: || object(json!({}), &[]),
        needs: Needs::Turn,
        online: false,
    },
    Tool {
        name: "list_hardware",
        title: "Hardware",
        description: "List what is built in or plugged in (BIOS, graphics, network, drives, \
                      printers and so on) with maker, installed driver or firmware version, and \
                      who has updates for it. Does not say whether something is out of date.",
        takes: || paged(json!({})),
        needs: Needs::Turn,
        online: false,
    },
    Tool {
        name: "source_status",
        title: "Update sources",
        description: "List the package managers and other update sources on this machine, whether \
                      they are switched on, and who verifies their downloads.",
        takes: || {
            paged(json!({
                "include_missing": { "type": "boolean",
                    "description": "Also list sources this machine does not have." },
            }))
        },
        needs: Needs::Turn,
        online: false,
    },
    Tool {
        name: "self_check",
        title: "Check Odysync itself",
        description: "Odysync's own version, whether a newer one was released, and what this \
                      server may do.",
        takes: || object(json!({}), &[]),
        needs: Needs::Nothing,
        online: true,
    },
    Tool {
        name: "list_changes",
        title: "Changes Odysync made",
        description: "List what Odysync changed on this machine and whether it can be undone, \
                      newest first. Installed updates are in update_history.",
        takes: || paged(json!({})),
        needs: Needs::Nothing,
        online: false,
    },
    Tool {
        name: "plan_updates",
        title: "Plan updates",
        description: "Plan to install the named updates. Installs nothing; returns a plan_id and \
                      the exact list.",
        takes: || {
            object(
                json!({
                    "packages": { "type": "array", "items": { "type": "string" },
                        "minItems": 1, "maxItems": plans::MOST_PACKAGES,
                        "description": "Package ids exactly as check_updates lists them." },
                }),
                &["packages"],
            )
        },
        needs: Needs::PlanTurn,
        online: true,
    },
    Tool {
        name: "plan_cleanup",
        title: "Plan a cleanup",
        description: "Plan to delete temporary files and caches. Deletes nothing; returns a \
                      plan_id and the exact list. With no arguments it covers what is safe by \
                      default.",
        takes: || {
            object(
                json!({
                    "categories": { "type": "array", "items": { "type": "string" },
                        "minItems": 1, "maxItems": 20,
                        "description": "Category ids from preview_cleanup." },
                    "programs": { "type": "array", "items": { "type": "string" }, "maxItems": 50,
                        "description": "Ids of programs from preview_cleanup whose caches go." },
                }),
                &[],
            )
        },
        needs: Needs::PlanTurn,
        online: false,
    },
    Tool {
        name: "plan_hold",
        title: "Plan a hold",
        description: "Plan to hold a package back, so that it is no longer updated. Returns a \
                      plan_id.",
        takes: || {
            object(
                json!({
                    "package": { "type": "string", "maxLength": 300,
                        "description": "Package id as check_updates lists it." },
                    "note": { "type": "string", "maxLength": 400,
                        "description": "Why, for the user." },
                }),
                &["package"],
            )
        },
        needs: Needs::Plan,
        online: false,
    },
    Tool {
        name: "plan_release",
        title: "Plan to release a hold",
        description: "Plan to lift a hold, so that the package is updated again. Returns a \
                      plan_id. The user set the hold for a reason; ask first.",
        takes: || {
            object(
                json!({
                    "package": { "type": "string", "maxLength": 300,
                        "description": "The package as list_holds shows it." },
                }),
                &["package"],
            )
        },
        needs: Needs::Plan,
        online: false,
    },
    Tool {
        name: "plan_undo",
        title: "Plan an undo",
        description: "Plan to put back one change from list_changes, except privacy settings. \
                      Returns a plan_id.",
        takes: || {
            object(
                json!({ "change_id": { "type": "string", "maxLength": 100 } }),
                &["change_id"],
            )
        },
        needs: Needs::Plan,
        online: false,
    },
    Tool {
        name: "execute_plan",
        title: "Carry out a plan",
        description: "Carry out one plan, exactly as it was listed. Show the user the list and \
                      get their yes first. Works once, within five minutes, and only if nothing \
                      has changed since. Windows may ask the user for administrator rights meanwhile.",
        takes: || {
            object(
                json!({ "plan_id": { "type": "string", "maxLength": 100 } }),
                &["plan_id"],
            )
        },
        needs: Needs::Execute,
        online: true,
    },
];

fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn paged(mut properties: Value) -> Value {
    properties["page"] = json!({ "type": "integer", "minimum": 1, "default": 1 });
    object(properties, &[])
}

impl Tool {
    pub fn describe(&self) -> Value {
        let changes = self.needs == Needs::Execute;
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": (self.takes)(),
            "annotations": {
                "readOnlyHint": !changes,
                "destructiveHint": changes,
                "idempotentHint": !changes,
                "openWorldHint": self.online,
            },
        })
    }
}

// ── Arguments ───────────────────────────────────────────────────────────────

fn first() -> usize {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    #[serde(default = "first")]
    page: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckUpdates {
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    include_blocked: bool,
    #[serde(default = "first")]
    page: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindDuplicates {
    folder: Option<PathBuf>,
    min_mb: Option<u64>,
    max_minutes: Option<u64>,
    #[serde(default = "first")]
    page: usize,
}

#[cfg(windows)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindLeftovers {
    program: Option<String>,
    #[serde(default = "first")]
    page: usize,
}

#[cfg(windows)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhoUsesFile {
    path: PathBuf,
    #[serde(default = "first")]
    page: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceStatus {
    #[serde(default)]
    include_missing: bool,
    #[serde(default = "first")]
    page: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanUpdates {
    packages: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanCleanup {
    categories: Option<Vec<String>>,
    #[serde(default)]
    programs: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanHold {
    package: String,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanRelease {
    package: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanUndo {
    change_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecutePlan {
    plan_id: String,
}

fn read<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|e| format!("The arguments do not fit: {e}"))
}

fn within(what: &str, value: u64, from: u64, to: u64) -> Result<u64, String> {
    if (from..=to).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{what} must be from {from} to {to}."))
    }
}

// ── Pages ───────────────────────────────────────────────────────────────────

/// Everything a search found, of which the client sees one page at a time.
pub struct Found {
    /// The tool and its arguments without the page.
    what: String,
    at: Instant,
    about: Value,
    items: Vec<Value>,
    per_page: usize,
}

/// How long further pages come from the same search.
pub const KEPT_FOR: Duration = Duration::from_secs(5 * 60);

impl Found {
    pub fn new(what: String, about: Value, items: Vec<Value>, per_page: usize) -> Self {
        Self {
            what,
            at: Instant::now(),
            about,
            items,
            per_page,
        }
    }

    pub fn is_old(&self) -> bool {
        self.at.elapsed() >= KEPT_FOR
    }

    fn pages(&self) -> usize {
        self.items.len().div_ceil(self.per_page).max(1)
    }

    fn page(&self, page: usize) -> Answer {
        let pages = self.pages();
        if !(1..=pages).contains(&page) {
            return Err(format!("There is no page {page}; the last one is {pages}."));
        }
        let mut answer = self.about.clone();
        let items = self
            .items
            .iter()
            .skip((page - 1) * self.per_page)
            .take(self.per_page);
        answer["items"] = items.cloned().collect();
        answer["total"] = self.items.len().into();
        answer["page"] = page.into();
        answer["pages"] = pages.into();
        Ok(answer)
    }
}

/// One page of a list that is quickly made again.
fn list(about: Value, items: Vec<Value>, page: usize) -> Answer {
    Found::new(String::new(), about, items, PER_PAGE).page(page)
}

/// A further page of the last search, if it was the same one.
pub fn from_last(server: &Server, what: &str, page: usize) -> Option<Answer> {
    let last = server.last.lock().unwrap_or_else(|e| e.into_inner());
    let last = last.as_ref()?;
    (page > 1 && last.what == what && !last.is_old()).then(|| last.page(page))
}

/// Answer with `page` and keep the rest, if there is any, for a while.
pub fn keep(server: &Server, found: Found, page: usize) -> Answer {
    let answer = found.page(page);
    let more = found.pages() > 1;
    *server.last.lock().unwrap_or_else(|e| e.into_inner()) = more.then_some(found);
    if more {
        server.forget_later();
    }
    answer
}

// ── Calls ───────────────────────────────────────────────────────────────────

pub async fn call(server: &Server, name: &str, arguments: Value, job: &Job) -> Answer {
    match name {
        "check_updates" => check_updates(server, read(arguments)?, job).await,
        "update_history" => {
            let Page { page } = read(arguments)?;
            let history = UpdateHistory::load();
            let items = history.entries().iter().rev();
            let items = items.filter_map(|e| serde_json::to_value(e).ok());
            list(json!({}), items.collect(), page)
        }
        "list_holds" => {
            let Page { page } = read(arguments)?;
            let policy = server.config()?.policy;
            let holds = policy
                .holds
                .iter()
                .map(|h| json!({ "package": h.package, "pin": h.pin, "note": h.note }));
            let excluded = policy
                .exclude
                .iter()
                .map(|e| json!({ "package": e, "excluded_in_settings": true }));
            let taken_back = policy
                .taken_back
                .iter()
                .map(|t| json!({ "package": t.package, "taken_back": t.version }));
            let all = holds.chain(excluded).chain(taken_back);
            list(json!({}), all.collect(), page)
        }
        "preview_cleanup" => {
            let Nothing {} = read(arguments)?;
            preview_cleanup().await
        }
        "find_duplicates" => find_duplicates(server, read(arguments)?, job).await,
        #[cfg(windows)]
        "find_leftovers" => {
            let FindLeftovers { program, page } = read(arguments)?;
            match program {
                Some(program) => look::folders_of(server, &program).await,
                None => find_leftovers(server, page).await,
            }
        }
        #[cfg(windows)]
        "who_uses_file" => {
            let WhoUsesFile { path, page } = read(arguments)?;
            look::who_uses(server, path, page, job).await
        }
        #[cfg(windows)]
        "privacy_settings" => {
            let Nothing {} = read(arguments)?;
            look::privacy_settings().await
        }
        #[cfg(windows)]
        "list_windows_apps" => {
            let Page { page } = read(arguments)?;
            look::windows_apps(server, page).await
        }
        "disk_health" => {
            let Nothing {} = read(arguments)?;
            Ok(disk_health().await)
        }
        "list_hardware" => {
            let Page { page } = read(arguments)?;
            hardware(page).await
        }
        "source_status" => source_status(server, read(arguments)?).await,
        "self_check" => {
            let Nothing {} = read(arguments)?;
            self_check(server).await
        }
        "list_changes" => {
            let Page { page } = read(arguments)?;
            let changes = odysync_backends::startup_items::changes()
                .await
                .map_err(|e| e.to_string())?;
            let items = changes.iter().map(|c| {
                json!({
                    "id": c.id,
                    "at": c.at,
                    "change": c.title,
                    "can_be_undone": c.undoable,
                    "state": change_state(c),
                })
            });
            list(json!({}), items.collect(), page)
        }
        "plan_updates" => plan_updates(server, read(arguments)?, job).await,
        "plan_cleanup" => {
            let PlanCleanup {
                categories,
                programs,
            } = read(arguments)?;
            let findings = odysync_backends::cleanup::scan().await;
            let plan = plans::pick_cleanup(&findings, categories.as_deref(), &programs)?;
            let items: Vec<Value> = plan
                .categories
                .iter()
                .map(|(c, bytes)| {
                    json!({ "category": c.id(), "name": c.label(), "bytes": bytes,
                        "consequence": c.consequence() })
                })
                .collect();
            let about = json!({
                "will": "delete",
                "bytes": plan.categories.iter().map(|(_, b)| b).sum::<u64>(),
                "items": items,
                "programs": plan.programs,
            });
            Ok(server.plan(Action::Clean(plan), about))
        }
        "plan_hold" => {
            let PlanHold { package, note } = read(arguments)?;
            let action = plans::plan_hold(&server.config()?, &package, note)?;
            let about = json!({ "will": "hold", "package": package });
            Ok(server.plan(action, about))
        }
        "plan_release" => {
            let PlanRelease { package } = read(arguments)?;
            let action = plans::plan_release(&server.config()?, &package)?;
            let holds = match &action {
                Action::Release { holds, .. } => holds.clone(),
                _ => Vec::new(),
            };
            Ok(server.plan(action, json!({ "will": "release", "items": holds })))
        }
        "plan_undo" => {
            let PlanUndo { change_id } = read(arguments)?;
            let action = plans::plan_undo(&change_id).await?;
            let title = match &action {
                Action::Undo { title, .. } => title.clone(),
                _ => String::new(),
            };
            Ok(server.plan(action, json!({ "will": "undo", "change": title })))
        }
        "execute_plan" => {
            let ExecutePlan { plan_id } = read(arguments)?;
            execute(server, &plan_id, job).await
        }
        _ => Err("There is no such tool.".into()),
    }
}

/// The sources with these ids, or all of them, that are there and switched on.
/// Asking for one by name does not switch it on.
async fn sources(config: &Config, named: &[String]) -> Result<Vec<Box<dyn Backend>>, String> {
    let mut wanted = Vec::with_capacity(named.len());
    for id in named {
        let kind = BackendKind::from_id(id)
            .ok_or_else(|| format!("There is no source {id:?}; source_status lists them."))?;
        wanted.push(kind);
    }
    let asked = |kind| wanted.is_empty() || wanted.contains(&kind);
    let mut usable = Vec::new();
    for probed in odysync_backends::probe_kinds(config, &asked).await {
        if probed.usable() {
            usable.push(probed.backend);
        } else if !wanted.is_empty() {
            return Err(format!(
                "{} is not on this machine, or switched off or paused in the settings.",
                probed.backend.kind().id()
            ));
        }
    }
    Ok(usable)
}

/// Ask `sources`. Returns the plan, and who gave no answer.
async fn look(
    config: &Config,
    sources: &[Box<dyn Backend>],
    job: &Job,
) -> Result<(Vec<PlannedUpdate>, Vec<Value>), String> {
    use odysync_backends::scan::{ScanCancel, scan_sources};

    let refs: Vec<&dyn Backend> = sources.iter().map(|b| b.as_ref()).collect();
    let limit = Duration::from_secs(u64::from(config.backend_timeout_secs.max(10)));
    let answers = scan_sources(&refs, limit, &ScanCancel::new(), &|p| {
        job.progress(p.done as f64, p.total as f64, &p.name);
    })
    .await;

    let asked = answers.len();
    let mut candidates = Vec::new();
    let mut silent = Vec::new();
    for source in answers {
        match source.result {
            Ok(found) => candidates.extend(found),
            Err(e) => silent.push(json!({ "source": source.kind.id(), "why": e.to_string() })),
        }
    }
    // An empty list must not read as "up to date".
    if asked > 0 && silent.len() == asked {
        return Err("No update source answered, so there may still be updates.".into());
    }
    Ok((config.policy.plan(candidates), silent))
}

fn show_update(p: &PlannedUpdate, config: &Config) -> Value {
    let c = &p.candidate;
    let mut item = json!({
        "id": c.id.to_string(),
        "name": c.name,
        "installed": c.installed.raw(),
        "available": c.available.raw(),
        "bytes": c.size_bytes,
    });
    if !c.id.backend.in_unattended_care() {
        item["needs_somebody_there"] = true.into();
    }
    if !config.policy.elevated && is_for_helper(c) {
        item["windows_asks_user"] = true.into();
    }
    if let Some(reason) = &p.blocked_by {
        item["blocked"] = reason.to_string().into();
    }
    item
}

/// Not for what is up to date already. The rules name the first thing in the
/// way, which can be missing rights although there is nothing to install.
fn is_news(p: &PlannedUpdate) -> bool {
    let c = &p.candidate;
    let known = c.installed.is_known() && c.available.is_known();
    p.is_actionable() || !known || c.installed.is_upgrade_to(&c.available)
}

async fn check_updates(server: &Server, args: CheckUpdates, job: &Job) -> Answer {
    let what = format!("updates {:?} {}", args.sources, args.include_blocked);
    if let Some(answer) = from_last(server, &what, args.page) {
        return answer;
    }
    let config = server.config_with_rights()?;
    let sources = sources(&config, &args.sources).await?;
    let (mut plan, silent) = look(&config, &sources, job).await?;
    plan.retain(is_news);
    let blocked = plan.iter().filter(|p| !p.is_actionable()).count();
    let items = plan
        .iter()
        .filter(|p| args.include_blocked || p.is_actionable())
        .map(|p| show_update(p, &config))
        .collect();
    let about = json!({
        "sources_asked": sources.len(),
        "blocked": blocked,
        "not_answered": silent,
    });
    keep(server, Found::new(what, about, items, PER_PAGE), args.page)
}

async fn preview_cleanup() -> Answer {
    let findings = odysync_backends::cleanup::scan().await;
    let items: Vec<Value> = findings
        .iter()
        .map(|f| {
            let programs: Vec<Value> = f
                .parts
                .iter()
                .filter(|p| p.bytes > 0)
                .take(PER_PAGE)
                .map(|p| {
                    json!({ "id": p.id, "name": p.name, "bytes": p.bytes, "running": p.running })
                })
                .collect();
            json!({
                "category": f.category.id(),
                "name": f.category.label(),
                "bytes": f.bytes,
                "files": f.file_count,
                "safe_by_default": f.category.selected_by_default(),
                "can_be_planned": plans::removable(f.category),
                "consequence": f.category.consequence(),
                "note": f.note,
                "error": f.error,
                "programs": programs,
            })
        })
        .collect();
    Ok(json!({
        "safe_by_default_bytes": odysync_core::cleanup::default_reclaimable(&findings),
        "items": items,
    }))
}

/// A folder on a drive of this machine. Merely looking at a network path
/// would log on to whatever computer it names.
pub fn is_local(folder: &Path) -> bool {
    if !folder.is_absolute() {
        return false;
    }
    match folder.components().next() {
        #[cfg(windows)]
        Some(Component::Prefix(prefix)) => matches!(
            prefix.kind(),
            std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
        ),
        Some(Component::RootDir) => cfg!(not(windows)),
        _ => false,
    }
}

async fn find_duplicates(server: &Server, args: FindDuplicates, job: &Job) -> Answer {
    use odysync_backends::files;

    let min_mb = within("min_mb", args.min_mb.unwrap_or(1), 1, 1_000_000)?;
    let minutes = within("max_minutes", args.max_minutes.unwrap_or(1), 1, 30)?;
    let Some(folder) = args.folder.or_else(files::home) else {
        return Err("The home folder was not found; name a folder.".into());
    };
    if !is_local(&folder) || !folder.is_dir() {
        return Err("The folder must be the full path of a folder on this machine.".into());
    }
    let what = format!("duplicates {folder:?} {min_mb} {minutes}");
    if let Some(answer) = from_last(server, &what, args.page) {
        return answer;
    }

    let stop = job.cancel.flag();
    let progress = job.reporter();
    let report = tokio::task::spawn_blocking(move || {
        let until =
            files::Until::stopped(&stop).or_after(Duration::from_secs(minutes.saturating_mul(60)));
        let tell = &mut |done: u64, all: u64| progress.report(done as f64, all as f64, "Comparing");
        files::find_duplicates(&folder, min_mb * 1024 * 1024, until, tell).0
    })
    .await
    .map_err(|e| e.to_string())?;

    let items = report.groups.iter().map(|g| {
        json!({
            "bytes_each": g.bytes,
            "copies": g.files.len(),
            "files": g.files.iter().take(COPIES_SHOWN).map(|f| &f.path).collect::<Vec<_>>(),
        })
    });
    let about = json!({
        "spare_bytes": report.spare_bytes,
        "files_compared": report.scanned,
        "incomplete": report.truncated,
    });
    let found = Found::new(what, about, items.collect(), GROUPS_PER_PAGE);
    keep(server, found, args.page)
}

#[cfg(windows)]
async fn find_leftovers(server: &Server, page: usize) -> Answer {
    if let Some(answer) = from_last(server, "leftovers", page) {
        return answer;
    }
    let (found, _) = tokio::task::spawn_blocking(odysync_backends::orphans::find)
        .await
        .map_err(|e| e.to_string())?;
    let shortcuts = found.shortcuts.iter().map(
        |s| json!({ "kind": "shortcut", "name": s.name, "path": s.path, "leads_to": s.target }),
    );
    let programs = found.programs.iter().map(|p| {
        json!({ "kind": "program_entry", "name": p.name, "version": p.version,
            "publisher": p.publisher, "was_in": p.folder })
    });
    let items = shortcuts.chain(programs).collect();
    let found = Found::new("leftovers".into(), json!({}), items, PER_PAGE);
    keep(server, found, page)
}

async fn hardware(page: usize) -> Answer {
    let report = odysync_backends::hardware::report().await;
    let items = report.items.iter().map(|i| {
        json!({
            "kind": i.kind,
            "name": i.name,
            "manufacturer": i.manufacturer,
            "count": i.count,
            "version": i.version,
            "version_of": i.version_of,
            "driver_by": i.driver_by,
            "date": i.date,
            "update_from": i.update.way,
            "source": i.update.source,
            "manufacturer_page": i.update.url,
            "manufacturer_programs_in_winget": i.update.programs,
            "update_note": i.update.said.en,
        })
    });
    let notes: Vec<&str> = report.notes.iter().map(|n| n.en.as_str()).collect();
    list(json!({ "notes": notes }), items.collect(), page)
}

async fn disk_health() -> Value {
    let report = odysync_backends::device_health::report().await;
    let disks: Vec<Value> = report
        .disks
        .iter()
        .map(|d| {
            json!({
                "name": d.name,
                "kind": d.kind,
                "size_bytes": d.size_bytes,
                "state": d.state,
                "summary": d.summary,
                "temperature_c": d.temperature_c,
                "wear_percent": d.wear_percent,
                "power_on_hours": d.power_on_hours,
                "got_worse": d.worse.as_ref().map(|w| &w.said.en),
            })
        })
        .collect();
    let battery = report.battery.as_ref().map(|b| {
        json!({
            "state": b.state,
            "summary": b.summary,
            "capacity_percent": b.capacity_percent,
            "cycle_count": b.cycle_count,
        })
    });
    json!({
        "overall": report.overall(),
        "disks": disks,
        "battery": battery,
        "notes": report.notes,
    })
}

async fn source_status(server: &Server, args: SourceStatus) -> Answer {
    let config = server.config()?;
    let items = odysync_backends::probe_backends(&config)
        .await
        .iter()
        .filter(|p| args.include_missing || p.available)
        .map(|p| {
            let kind = p.backend.kind();
            json!({
                "id": kind.id(),
                "name": p.backend.display_name(),
                "on_this_machine": p.available,
                "switched_on": p.enabled,
                "paused_until": config.pause_for(kind).map(|p| &p.until),
                "downloads": odysync_core::verification_of(kind).label(),
            })
        })
        .collect();
    list(json!({}), items, args.page)
}

async fn self_check(server: &Server) -> Answer {
    let config = server.config_with_rights()?;
    let mut answer = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "system": odysync_core::platform::os_label(),
        "administrator_rights": config.policy.elevated,
        "can_ask_for_rights": config.policy.asks_for_rights,
        "changes_allowed": server.allow_changes,
        "restart_pending": odysync_core::platform::reboot_pending(),
    });
    match odysync_backends::self_update::check(config.proxy_url.as_deref()).await {
        Ok(check) => {
            answer["latest"] = check.latest.into();
            answer["newer_available"] = check.is_newer.into();
            answer["release_url"] = check.release_url.into();
        }
        Err(e) => answer["latest_unknown_because"] = format!("{e:#}").into(),
    }
    Ok(answer)
}

pub fn change_state(change: &ChangeView) -> &'static str {
    if change.undone {
        "This is undone already."
    } else if change.undoable {
        "This can be undone."
    } else if change.changed_since {
        "This was changed again since, by another program or by hand."
    } else {
        "Undoing this needs administrator rights."
    }
}

// ── Changes ─────────────────────────────────────────────────────────────────

/// The sources these packages come from.
fn sources_of<'a>(ids: impl Iterator<Item = &'a PackageId>) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for id in ids {
        let source = id.backend.id();
        if !sources.iter().any(|s| s == source) {
            sources.push(source.to_string());
        }
    }
    sources
}

/// Installed for every user, so it takes administrator rights.
fn for_windows_to_ask(id: &PackageId) -> bool {
    id.backend == BackendKind::Direct
        && id
            .native
            .starts_with(odysync_core::model::DIRECT_MACHINE_SCOPE)
}

async fn plan_updates(server: &Server, args: PlanUpdates, job: &Job) -> Answer {
    if args.packages.is_empty() || args.packages.len() > plans::MOST_PACKAGES {
        let most = plans::MOST_PACKAGES;
        return Err(format!("Name from 1 to {most} packages."));
    }
    let mut wanted = Vec::with_capacity(args.packages.len());
    for text in &args.packages {
        let id = plans::package_id(text).ok_or_else(|| {
            format!("{text:?} is not a package id; check_updates lists them as `source:id`.")
        })?;
        wanted.push(id);
    }
    let config = server.config_with_rights()?;
    let sources = sources(&config, &sources_of(wanted.iter())).await?;
    let (fresh, _) = look(&config, &sources, job).await?;
    let picked = plans::pick_updates(&wanted, &fresh)?;
    if picked.iter().any(|p| for_windows_to_ask(&p.candidate.id)) && !config.policy.elevated {
        super::locked(&server.declined).check(Instant::now())?;
    }
    let about = json!({
        "will": "install",
        "items": picked.iter().map(|p| show_update(p, &config)).collect::<Vec<_>>(),
        "restore_point_first": config.restore_point,
    });
    Ok(server.plan(plans::install_action(&picked), about))
}

async fn execute(server: &Server, plan_id: &str, job: &Job) -> Answer {
    // Held to the end: the server does not go away while something is changed,
    // and there is one change at a time.
    let _changing = server.changing.lock().await;
    if job.cancel.is_pressed() {
        return Err("Cancelled before anything was changed.".into());
    }
    match server.take_plan(plan_id)? {
        Action::Install(updates) => {
            let config = server.config_with_rights()?;
            // The plan may be older than the no.
            if updates.iter().any(|u| for_windows_to_ask(&u.id)) && !config.policy.elevated {
                super::locked(&server.declined).check(Instant::now())?;
            }
            let sources = sources(&config, &sources_of(updates.iter().map(|u| &u.id))).await?;
            let undo = odysync_auto::undo::Undo::here();
            let shared = plans::Shared {
                lock: &odysync_core::ApplyLock::acquire,
                history: &UpdateHistory::load,
                undo: undo.as_ref(),
            };
            let start = super::rights::start;
            let report = plans::install(
                &updates,
                &config,
                &sources,
                &shared,
                &job.cancel,
                job,
                start,
            )
            .await?;
            super::locked(&server.declined).note(&report, Instant::now());
            let items: Vec<Value> = report
                .entries
                .iter()
                .map(|e| {
                    json!({
                        "id": e.package.to_string(),
                        "name": e.name,
                        "updated": e.outcome.is_success(),
                        "why_not": e.said().map(|s| s.en),
                    })
                })
                .collect();
            Ok(json!({
                "done": "install",
                "updated": report.updated(),
                "failed": report.failed(),
                "restart_needed": report.reboot_required,
                "items": items,
            }))
        }
        Action::Clean(plan) => plans::clean(plan).await,
        action @ (Action::Hold { .. } | Action::Release { .. }) => {
            plans::change_holds(&server.config_path, &action)
        }
        action @ Action::Undo { .. } => plans::undo(&action).await,
    }
}

impl odysync_core::ProgressEmitter for Job {
    fn emit_progress(&self, event: odysync_core::ProgressEvent) {
        if let Some(percent) = event.percent {
            self.progress(f64::from(percent), 100.0, &event.package);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_well_described() {
        for tool in TOOLS {
            let shown = tool.describe();
            let name = tool.name;
            assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
            assert_eq!(TOOLS.iter().filter(|t| t.name == name).count(), 1);
            assert_eq!(shown["inputSchema"]["type"], "object", "{name}");
            assert_eq!(shown["inputSchema"]["additionalProperties"], false);
            assert_eq!(
                shown["annotations"]["readOnlyHint"],
                name != "execute_plan",
                "{name}"
            );
            assert!(!shown["description"].as_str().unwrap().contains("  "));
        }
    }

    #[test]
    fn what_is_up_to_date_is_not_listed_as_blocked() {
        use odysync_core::model::UpdateCandidate;
        use odysync_core::version::Version;

        let listed = |installed: &str, available: &str| {
            let candidate = UpdateCandidate {
                id: PackageId::new(BackendKind::Direct, "machine:git"),
                name: "Git".into(),
                installed: Version::parse(installed),
                available: Version::parse(available),
                size_bytes: None,
                expected_sha256: None,
            };
            let plan = Config::default().policy.plan(vec![candidate]);
            assert!(!plan[0].is_actionable(), "it needs administrator rights");
            is_news(&plan[0])
        };
        assert!(!listed("2.56.1", "2.56.1"));
        assert!(!listed("2.56.1", "2.55.0"));
        assert!(listed("2.56.1", "2.57.0"));
        assert!(listed("Unknown", "2.57.0"));
    }

    #[test]
    fn pages_cover_everything_once() {
        let items: Vec<Value> = (0..51).map(Value::from).collect();
        let found = Found::new(String::new(), json!({ "extra": 1 }), items, 25);
        let sizes: Vec<usize> = (1..=3)
            .map(|p| found.page(p).unwrap()["items"].as_array().unwrap().len())
            .collect();
        assert_eq!(sizes, [25, 25, 1]);
        let last = found.page(3).unwrap();
        assert_eq!(last["items"][0], 50);
        assert_eq!((&last["pages"], &last["extra"]), (&json!(3), &json!(1)));
        assert!(found.page(0).is_err());
        assert!(found.page(4).is_err());
        assert_eq!(list(json!({}), Vec::new(), 1).unwrap()["pages"], 1);
    }

    #[cfg(windows)]
    #[test]
    fn only_local_folders_are_searched() {
        assert!(is_local(Path::new(r"C:\Users")));
        for path in [
            r"\\server\share",
            r"\\?\UNC\server\share",
            r"\\.\C:\x",
            "//server/share",
            "Users",
            r"\Users",
            "C:Users",
        ] {
            assert!(!is_local(Path::new(path)), "{path}");
        }
    }
}
