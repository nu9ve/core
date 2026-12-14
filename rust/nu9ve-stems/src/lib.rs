//! Stem separation with the Demucs command line, as an external process.
//!
//! - [`locate`] finds Demucs among the app's [`Candidate`]s (its setting, its variable, the venv it
//!   installs, `PATH`): a Python is asked for its `demucs` version, a console script is taken as is.
//! - [`Request`] says what to separate: [`Model`], [`Stems`] (all or `--two-stems`), [`Format`],
//!   [`Device`], segment, jobs, shifts, overlap, a local model repo. [`command`] is its exact
//!   command line; stems land in `<output>/<model>/<stem>.<ext>`.
//! - [`Tqdm`] reads Demucs' progress bars from its output into one fraction for the whole run,
//!   every model of a bag and every shift counted, and download bars apart.
//! - [`separate`] (macOS and Linux) runs it under `nu9ve-jobs`: its own process group with a
//!   watchdog, the app's cancel, timeout and stall, SIGTERM then SIGKILL. [`collect`] answers the
//!   stems it wrote, by name.
//! - The worker of `nu9ve-stems-worker-v1`, a Python script the app ships, is the other backend:
//!   [`locate_worker`] asks each Python what it can run (`demucs-mlx`, `demucs`,
//!   `mlx-audio-separator`), [`WorkerRequest`] is its command line, [`WorkerReader`] reads its JSON
//!   event lines into the same [`Event`]s, [`finish`] reads `result.json`, and [`separate_worker`]
//!   runs it: under `nu9ve-jobs` like [`separate`] on macOS and Linux; on Windows with no console
//!   window, the worker watching the app (`--parent`) and the process tree ended on cancel.
//! - On Windows no probe opens a console window.
//!
//! Knows no app: names of variables, install folders, where stems go afterwards and any cache are
//! the app's. Nothing of Demucs is bundled: no Python, no models.
mod progress;
mod request;
mod run;
mod runtime;
mod worker;

pub use progress::{Bar, BarKind, Event, Tqdm, parse_bar};
pub use request::{
    Device, FOUR_STEMS, Format, Invocation, Model, Request, RequestError, SIX_STEMS, Stems, command,
};
#[cfg(unix)]
pub use run::separate;
pub use run::{Options, Separation, StemsError, collect, error_message, inherited_env};
pub use runtime::{
    Candidate, PROBE_TIMEOUT, ProbeError, Runtime, find_in_path, locate, probe, venv_python,
};
#[cfg(any(unix, windows))]
pub use worker::separate_worker;
pub use worker::{
    Engine, ROFORMER_VOCALS, WORKER_CONTRACT, Worker, WorkerProbe, WorkerReader, WorkerRequest,
    WorkerResult, finish, locate_worker, probe_worker, read_result, worker_command,
    worker_stem_files, worker_stems,
};
