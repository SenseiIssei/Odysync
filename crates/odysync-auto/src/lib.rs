//! Unattended care: when to work, what to do, what came of it.
//!
//! `odysync-background` is started by the task scheduler, decides within
//! milliseconds whether this is a good moment, and ends. Nothing here waits in
//! the background. `odysync care` plans the same way, see [`care`].

pub mod blocking;
pub mod care;
pub mod helper;
pub mod moment;
pub mod notify;
pub mod open_programs;
pub mod run;
pub mod store;
#[cfg(windows)]
pub mod task;
pub mod undo;
