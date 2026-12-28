//! Questions that can take forever. A driver that does not answer cannot be
//! interrupted, only left behind, so each part is asked on a thread of its own
//! and what has come by the deadline counts.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Usually all of it takes a fraction of a second.
pub const LIMIT: Duration = Duration::from_secs(10);

pub struct Asked<T> {
    answers: Receiver<T>,
    thread: Option<JoinHandle<()>>,
}

/// `ask` sends every answer as soon as it has it.
pub fn ask<T: Send + 'static>(ask: impl FnOnce(Sender<T>) + Send + 'static) -> Asked<T> {
    let (send, answers) = channel();
    let thread = std::thread::Builder::new()
        .name("odysync-hardware".into())
        .spawn(move || ask(send))
        .ok();
    Asked { answers, thread }
}

impl<T> Asked<T> {
    /// What has come by `deadline`, and whether that is everything.
    pub fn until(self, deadline: Instant) -> (Vec<T>, bool) {
        let mut got = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.answers.recv_timeout(left) {
                Ok(answer) => got.push(answer),
                Err(RecvTimeoutError::Timeout) => return (got, false),
                // Nobody is left to send: finished, or ended by a panic.
                Err(RecvTimeoutError::Disconnected) => {
                    let finished = self.thread.is_some_and(|t| t.join().is_ok());
                    return (got, finished);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_that_hangs_keeps_nobody_waiting_and_loses_nothing_said_before() {
        let (release, hold) = channel::<()>();
        let slow = ask(move |answers| {
            answers.send(1).unwrap();
            let _ = hold.recv();
        });
        let quick = ask(|answers| answers.send(2).unwrap());
        let deadline = Instant::now() + Duration::from_millis(300);
        assert_eq!(slow.until(deadline), (vec![1], false));
        // The deadline is over by now, but this one had answered before it.
        assert_eq!(quick.until(deadline).0, [2]);
        drop(release);
    }

    #[test]
    fn everything_is_everything_only_without_a_panic() {
        let soon = || Instant::now() + LIMIT;
        assert_eq!(ask(|a| a.send(1).unwrap()).until(soon()), (vec![1], true));
        let broken = ask(|_: Sender<u8>| std::panic::resume_unwind(Box::new(())));
        assert_eq!(broken.until(soon()), (vec![], false));
    }
}
