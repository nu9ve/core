//! Supervise one process of a job: its own process group with a watchdog, cancellation (signal,
//! parent gone, cancel file or the app's own source), timeout and stall, SIGTERM then SIGKILL, an
//! NDJSON event stream, and atomic publication of the files it wrote.
//!
//! Boundary: nothing here knows an app. No manifest, queue, exit codes, schema names, progress
//! formats or Python semantics: the app passes them. The watchdog's leader arguments (the app routes
//! them to [`watch`]), the JSON rendering of numbers in [`Events`], a [`Monitor`] for progress,
//! heartbeats and extra cancel sources, and a [`Transform`] for its own event shapes.
//!
//! On Windows the group is a Job Object, which needs no watchdog. Stopping asks first, through an
//! event that a process with [`sys::install_cancellation_handlers`] hears or through the cancel
//! file, and cuts the job after the grace period; when nobody can hear it, it cuts at once
//! (nu9ve-engine-v1 §6.2).
//!
//! * [`sys`]: signals (or their Windows counterpart), exclusive placement.
//! * `group`: the process group and its watchdog (lifetime pipe), or the Job Object.
//! * `events`: NDJSON events on stdout.
//! * `process`: spawn, cancel, timeout, stall, asking to stop then cutting, pins.
//! * `publish`: atomic publication of `partial` outputs.
#![cfg(any(unix, windows))]

mod events;
#[cfg_attr(windows, path = "group_windows.rs")]
mod group;
mod process;
mod publish;
#[cfg_attr(windows, path = "sys_windows.rs")]
pub mod sys;

pub use events::{Events, Number, Sink, Transform, fields, plain_number};
pub use group::{Group, watch};
pub use process::{
    Feeder, Limits, Monitor, Pin, PinError, Spawn, Spawned, Stop, cancel_reason, exit_code,
    exit_signal, mtime_ns, read_tail, spawn, supervise,
};
pub use publish::{Output, PublishError, publish};
