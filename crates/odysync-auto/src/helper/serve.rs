//! The side with administrator rights: one request, one batch, the end.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use odysync_core::backend::Backend;
use odysync_core::model::{ApplyOutcome, UpdateCandidate};
use odysync_core::{
    Policy, ProgressEmitter, ProgressEvent, Receipt, Result, RunReport, Runner, Said,
};

use super::protocol::{Event, Item, Lines, MAX_LINE, Message, send};

/// How long the helper waits for its request.
const REQUEST_LIMIT: Duration = Duration::from_secs(60);

/// How a batch ended, as the exit code of the helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Served {
    Done,
    /// No request in time, or not a proper one. Nothing was done.
    Refused,
    /// The app went away. What was being installed is finished.
    Abandoned,
}

/// Passes progress on and remembers whether an installer may be running.
struct Reporter {
    to: UnboundedSender<Event>,
    installing: AtomicBool,
}

impl ProgressEmitter for Reporter {
    fn emit_progress(&self, event: ProgressEvent) {
        if event.phase == "installing" {
            self.installing.store(true, Ordering::Relaxed);
        }
        let _ = self.to.send(Event::Progress(event));
    }
}

/// Who updates, and who installs anew.
pub struct Sources<'a> {
    pub update: &'a dyn Backend,
    pub fresh: &'a dyn Backend,
}

/// Answer the one request that comes over `stream`.
///
/// `look_up` finds the programs behind the items, in their order: those that
/// are installed, or, if it is told `true`, those that are not and may be.
/// `sources` handle them. Both are the real ones except in tests.
pub async fn serve<S, F>(
    stream: S,
    known: impl Fn(&str) -> bool,
    look_up: impl FnOnce(bool, Vec<(String, String)>) -> F,
    sources: Sources<'_>,
    elevated: bool,
) -> Served
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    F: Future<Output = Vec<Result<UpdateCandidate>>>,
{
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = Lines::new(read);
    let request = match tokio::time::timeout(REQUEST_LIMIT, lines.next()).await {
        Ok(Some(line)) => Message::parse(line, known),
        _ => None,
    };
    let Some(Message::Update {
        fresh,
        items,
        restore_point,
    }) = request
    else {
        return Served::Refused;
    };

    let cancel = Arc::new(AtomicBool::new(false));
    let gone = Arc::new(Notify::new());
    let leave = {
        let (cancel, gone) = (Arc::clone(&cancel), Arc::clone(&gone));
        move || {
            cancel.store(true, Ordering::Relaxed);
            gone.notify_one();
        }
    };

    // From now on there is one more thing to say. Anything else, or the end of
    // the connection, means that nobody is there who should be.
    let listener = tokio::spawn({
        let (cancel, leave) = (Arc::clone(&cancel), leave.clone());
        async move {
            while let Some(line) = lines.next().await {
                match Message::parse(line, |_| false) {
                    Some(Message::Cancel) => cancel.store(true, Ordering::Relaxed),
                    _ => break,
                }
            }
            leave();
        }
    });
    let (to, mut events) = unbounded_channel::<Event>();
    let writer = tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if !send(&mut write, &event.to_line()).await {
                leave();
                return;
            }
        }
    });

    let reporter = Reporter {
        to: to.clone(),
        installing: AtomicBool::new(false),
    };
    let mut abandoned = false;
    let events = {
        let work = work(
            items,
            restore_point,
            |asked| look_up(fresh, asked),
            if fresh { sources.fresh } else { sources.update },
            (fresh, elevated),
            Arc::clone(&cancel),
            &reporter,
        );
        tokio::pin!(work);
        loop {
            tokio::select! {
                biased;
                events = &mut work => break events,
                () = gone.notified(), if !abandoned => {
                    // Dropping the work breaks off a download, however slow it is,
                    // and removes it. An installer is waited for: a program that
                    // is half installed helps nobody.
                    if !reporter.installing.load(Ordering::Relaxed) {
                        return Served::Abandoned;
                    }
                    abandoned = true;
                }
            }
        }
    };
    for event in events {
        let _ = to.send(event);
    }
    // The writer ends when nobody can send anything any more.
    drop((to, reporter));
    let _ = writer.await;
    // The app hangs up once it has read the last line.
    let _ = tokio::time::timeout(Duration::from_secs(5), listener).await;
    if abandoned {
        Served::Abandoned
    } else {
        Served::Done
    }
}

async fn work<F: Future<Output = Vec<Result<UpdateCandidate>>>>(
    items: Vec<Item>,
    restore_point: bool,
    look_up: impl FnOnce(Vec<(String, String)>) -> F,
    backend: &dyn Backend,
    (fresh, elevated): (bool, bool),
    cancel: Arc<AtomicBool>,
    reporter: &Reporter,
) -> Vec<Event> {
    let asked = items
        .iter()
        .map(|i| (i.entry.clone(), i.version.clone()))
        .collect();
    let mut events = Vec::new();
    let mut entries = Vec::new();
    let mut candidates = Vec::new();
    for (item, found) in items.into_iter().zip(look_up(asked).await) {
        match found {
            Ok(candidate) => {
                entries.push(item.entry);
                candidates.push(candidate);
            }
            Err(e) => events.push(result(
                item.entry,
                ApplyOutcome::Failed {
                    detail: e.sanitize(),
                },
                Some(e.said()),
                None,
            )),
        }
    }

    // The rules as they are without settings: those of the user can be
    // changed by every program of the user, and were applied by the app.
    let policy = Policy {
        elevated,
        ..Policy::default()
    };
    let plan = if fresh {
        policy.plan_installs(candidates)
    } else {
        policy.plan(candidates)
    };
    let mut report = RunReport::new();
    Runner::new([backend], false)
        .with_cancel(cancel)
        .run_with_progress(&plan, &mut report, restore_point, Some(reporter))
        .await;
    // The report keeps the order of the plan.
    for (entry, done) in entries.into_iter().zip(report.entries) {
        // One that does not fit into a line would end the conversation.
        let short = |r: &Receipt| r.url.len() + r.signer.len() < MAX_LINE / 4;
        let receipt = done.receipt.filter(short);
        events.push(result(entry, done.outcome, done.why, receipt));
    }
    events.push(Event::End {
        restart: report.reboot_required,
    });
    events
}

fn result(
    entry: String,
    outcome: ApplyOutcome,
    why: Option<Said>,
    receipt: Option<Receipt>,
) -> Event {
    Event::Result {
        entry,
        outcome,
        why,
        receipt,
    }
}
