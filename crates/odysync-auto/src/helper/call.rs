//! The side of the app: ask, pass on the progress, and keep the results.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;

use odysync_core::model::{
    ApplyOutcome, BackendKind, DIRECT_MACHINE_SCOPE, SkipReason, UpdateCandidate,
};
use odysync_core::{ProgressEmitter, ProgressEvent, Receipt, RunReport, Said, UpdateHistory};

use super::protocol::{Event, Item, Lines, MAX_ITEMS, Message, Scope, is_version, send};

/// Whether `candidate` is an update the helper is there for.
pub fn is_for_helper(candidate: &UpdateCandidate) -> bool {
    candidate.id.backend == BackendKind::Direct && candidate.requires_elevation()
}

fn item(candidate: &UpdateCandidate) -> Option<Item> {
    let entry = candidate.id.native.strip_prefix(DIRECT_MACHINE_SCOPE)?;
    let version = candidate.available.raw().trim();
    is_version(version).then(|| Item {
        entry: entry.into(),
        scope: Scope::Machine,
        version: version.into(),
    })
}

/// Why the helper did not get to work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    /// The user said no to Windows.
    Declined,
    /// The reason is for the log.
    Failed(String),
}

impl NotStarted {
    fn outcome(&self) -> (ApplyOutcome, Option<Said>) {
        match self {
            Self::Declined => {
                let reason = SkipReason::RequiresElevation;
                let en = "Windows asked whether Odysync may install this, and the answer was no";
                (
                    ApplyOutcome::Skipped { reason },
                    Some(Said::new("apply.declined", en)),
                )
            }
            Self::Failed(detail) => {
                tracing::warn!(%detail, "the helper could not be started");
                let en = "the installation could not be started with administrator rights";
                failed(Said::new("apply.helperStart", en))
            }
        }
    }
}

fn failed(why: Said) -> (ApplyOutcome, Option<Said>) {
    let detail = why.en.clone();
    (ApplyOutcome::Failed { detail }, Some(why))
}

/// One part of a longer run, shown as such: the bar neither starts anew nor
/// reaches the end between the parts.
pub struct Part<'a> {
    pub to: &'a dyn ProgressEmitter,
    /// Updates finished before this part, in it, and in all parts.
    pub before: usize,
    pub part: usize,
    pub all: usize,
}

impl ProgressEmitter for Part<'_> {
    fn emit_progress(&self, mut event: ProgressEvent) {
        // The run is only over after its last part.
        if event.phase == "done" && self.before + self.part < self.all {
            return;
        }
        event.current += self.before;
        event.total = self.all;
        event.percent = event.percent.map(|p| {
            let updates = self.before as f64 + f64::from(p) / 100.0 * self.part as f64;
            (updates / self.all.max(1) as f64 * 100.0).round() as u8
        });
        self.to.emit_progress(event);
    }
}

/// Somebody pressing cancel, now or while the helper works.
#[derive(Debug, Default)]
pub struct Cancel {
    flag: Arc<AtomicBool>,
    pressed: Notify,
}

impl Cancel {
    pub fn press(&self) {
        self.flag.store(true, Ordering::Relaxed);
        self.pressed.notify_one();
    }

    /// Ready for the next run.
    pub fn reset(&self) {
        self.flag.store(false, Ordering::Relaxed);
    }

    pub fn is_pressed(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }

    /// For [`Runner::with_cancel`](odysync_core::Runner::with_cancel).
    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.flag)
    }

    /// Returns once it is pressed. One from an earlier run does not count.
    pub async fn pressed(&self) {
        while !self.is_pressed() {
            self.pressed.notified().await;
        }
    }
}

type Results = HashMap<String, (ApplyOutcome, Option<Said>)>;

/// What the helper said before the connection ended.
#[derive(Default)]
struct Heard {
    results: Results,
    receipts: HashMap<String, Receipt>,
    /// Whether it got to its end, and wants a restart then.
    end: Option<bool>,
}

async fn converse<S: AsyncRead + AsyncWrite>(
    stream: S,
    request: &Message,
    cancel: &Cancel,
    emitter: Option<&dyn ProgressEmitter>,
) -> Heard {
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = Lines::new(read);
    let mut heard = Heard::default();
    if !send(&mut write, &request.to_line()).await {
        return heard;
    }
    let mut told = false;
    loop {
        let event = {
            // One future per line: dropping it would lose what it has read.
            let next = lines.next();
            tokio::pin!(next);
            loop {
                tokio::select! {
                    line = &mut next => break line.and_then(Event::parse),
                    // At once, or the helper begins with the next program.
                    () = cancel.pressed(), if !told => {
                        told = true;
                        let _ = send(&mut write, &Message::Cancel.to_line()).await;
                    }
                }
            }
        };
        let Some(event) = event else { break };
        match event {
            Event::Progress(progress) => {
                if let Some(emitter) = emitter {
                    emitter.emit_progress(progress);
                }
            }
            Event::Result {
                entry,
                outcome,
                why,
                receipt,
            } => {
                if let Some(receipt) = receipt {
                    heard.receipts.insert(entry.clone(), receipt);
                }
                heard.results.insert(entry, (outcome, why));
            }
            Event::End { restart } => {
                heard.end = Some(restart);
                break;
            }
        }
    }
    heard
}

/// Have `candidates` updated by a helper, all in one batch.
///
/// They were planned already. `connect` starts the helper and asks the user;
/// it is not called when nothing is left to do.
pub async fn update<S, F>(
    candidates: &[UpdateCandidate],
    restore_point: bool,
    cancel: &Cancel,
    emitter: Option<&dyn ProgressEmitter>,
    connect: impl FnOnce() -> F,
    report: &mut RunReport,
    history: Option<&mut UpdateHistory>,
) where
    S: AsyncRead + AsyncWrite,
    F: Future<Output = Result<S, NotStarted>>,
{
    let ask = |items| Message::Update {
        fresh: false,
        items,
        restore_point,
    };
    batch(candidates, ask, cancel, emitter, connect, report, history).await;
}

/// The same for programs that are not installed yet.
pub async fn install<S, F>(
    candidates: &[UpdateCandidate],
    restore_point: bool,
    cancel: &Cancel,
    emitter: Option<&dyn ProgressEmitter>,
    connect: impl FnOnce() -> F,
    report: &mut RunReport,
    history: Option<&mut UpdateHistory>,
) where
    S: AsyncRead + AsyncWrite,
    F: Future<Output = Result<S, NotStarted>>,
{
    let ask = |items| Message::Update {
        fresh: true,
        items,
        restore_point,
    };
    batch(candidates, ask, cancel, emitter, connect, report, history).await;
}

async fn batch<S, F>(
    candidates: &[UpdateCandidate],
    ask: impl FnOnce(Vec<Item>) -> Message,
    cancel: &Cancel,
    emitter: Option<&dyn ProgressEmitter>,
    connect: impl FnOnce() -> F,
    report: &mut RunReport,
    mut history: Option<&mut UpdateHistory>,
) where
    S: AsyncRead + AsyncWrite,
    F: Future<Output = Result<S, NotStarted>>,
{
    let cancelled = || ApplyOutcome::Skipped {
        reason: SkipReason::Cancelled,
    };
    // What needs no question is settled before one is asked.
    let mut settled: Vec<Option<(ApplyOutcome, Option<Said>)>> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    for candidate in candidates {
        let answer = if let Some(why) = odysync_core::runner::no_space(candidate.size_bytes) {
            Some(failed(why))
        } else {
            match item(candidate) {
                Some(item) if items.len() < MAX_ITEMS => {
                    items.push(item);
                    None
                }
                _ => {
                    let reason = SkipReason::RequiresElevation;
                    Some((ApplyOutcome::Skipped { reason }, None))
                }
            }
        };
        settled.push(answer);
    }

    let mut heard = Heard::default();
    let mut otherwise = (cancelled(), None);
    if !items.is_empty() && !cancel.is_pressed() {
        match connect().await {
            Err(why) => otherwise = why.outcome(),
            // Cancelled while Windows was asking: the helper hears nothing
            // but the end of the connection.
            Ok(_) if cancel.is_pressed() => {}
            Ok(stream) => {
                heard = converse(stream, &ask(items), cancel, emitter).await;
                let en = "the installation ended before it said what came of it; check again \
                          to see what is installed";
                otherwise = failed(Said::new("apply.helperEnded", en));
            }
        }
    }

    for (candidate, settled) in candidates.iter().zip(settled) {
        let entry = candidate.id.native.strip_prefix(DIRECT_MACHINE_SCOPE);
        let receipt = entry.and_then(|e| heard.receipts.remove(e));
        let (outcome, why) = settled
            .or_else(|| heard.results.remove(entry.unwrap_or_default()))
            .unwrap_or_else(|| otherwise.clone());
        if let Some(history) = history.as_deref_mut()
            && !matches!(outcome, ApplyOutcome::Skipped { .. })
        {
            history.record(
                &candidate.id,
                &candidate.name,
                candidate.installed.raw(),
                candidate.available.raw(),
                &outcome,
                receipt.clone(),
            );
            if let Err(e) = history.save() {
                tracing::warn!(error = %e, "failed to save update history");
            }
        }
        report.push_with(candidate.id.clone(), candidate.name.clone(), outcome, why);
        if let Some(entry) = report.entries.last_mut() {
            entry.receipt = receipt;
        }
    }
    report.reboot_required |= heard.end == Some(true);
}
