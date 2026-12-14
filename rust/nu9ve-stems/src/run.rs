//! Running a request and collecting what it wrote.
use crate::progress::parse_bar;
use crate::request::{Request, RequestError};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Why a separation gave no stems.
#[derive(Debug)]
pub enum StemsError {
    Request(RequestError),
    /// The input is not a file.
    NoInput(PathBuf),
    /// A path the process needs is not UTF-8.
    BadPath(PathBuf),
    /// `<output>/<model>/` already holds files: stems from another run could pass for these.
    OutputExists(PathBuf),
    Io(io::Error),
    /// The process could not be started.
    Spawn(String),
    /// The app cancelled (its reason), or the supervisor did (`signal`, `parent_gone`).
    Cancelled(&'static str),
    Timeout(Duration),
    /// No progress bar moved for that long.
    Stalled(Duration),
    /// Demucs exited with an error. `message` is the end of its output without progress bars or
    /// terminal colors: usually the error itself (`FATAL: … is neither a single pre-trained model…`).
    Failed {
        code: Option<i32>,
        message: String,
    },
    /// It exited well but these stems are not there (empty for an unknown model that wrote nothing).
    Missing(Vec<String>),
    /// Watching the process failed.
    Supervisor(String),
    /// The worker said why it failed (`nu9ve-stems-worker-v1` §4): its `code` and `message`.
    Worker {
        code: String,
        message: String,
    },
    /// The worker exited well without saying `complete`.
    Incomplete,
    /// The worker said `complete` but its `result.json` is missing or wrong: why, as the contract's
    /// examples name it (`missing`, `not_json`, `request`, `stems`…).
    BadResult(String),
}

/// The worker's error codes that [`StemsError::code`] passes through; any other is `failed`.
const WORKER_CODES: &[&str] = &[
    "bad_request",
    "no_input",
    "bad_input",
    "missing_engine",
    "bad_output",
    "out_of_memory",
    "parent_gone",
];

impl StemsError {
    /// A stable name for the app's own message: never shown as is.
    pub fn code(&self) -> &'static str {
        match self {
            StemsError::Request(_) => "bad_request",
            StemsError::NoInput(_) => "no_input",
            StemsError::BadPath(_) => "bad_path",
            StemsError::OutputExists(_) => "output_exists",
            StemsError::Io(_) => "io",
            StemsError::Spawn(_) => "spawn_failed",
            StemsError::Cancelled(_) => "cancelled",
            StemsError::Timeout(_) => "timeout",
            StemsError::Stalled(_) => "stalled",
            StemsError::Failed { .. } => "failed",
            StemsError::Missing(_) => "missing_stems",
            StemsError::Supervisor(_) => "supervisor_error",
            StemsError::Worker { code, .. } => WORKER_CODES
                .iter()
                .find(|known| **known == code.as_str())
                .copied()
                .unwrap_or("failed"),
            StemsError::Incomplete => "incomplete",
            StemsError::BadResult(_) => "bad_result",
        }
    }
}

impl fmt::Display for StemsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StemsError::Request(error) => write!(f, "bad request: {error}"),
            StemsError::NoInput(path) => write!(f, "no input file at {}", path.display()),
            StemsError::BadPath(path) => write!(f, "path is not UTF-8: {}", path.display()),
            StemsError::OutputExists(path) => {
                write!(f, "the output folder is not empty: {}", path.display())
            }
            StemsError::Io(error) => write!(f, "{error}"),
            StemsError::Spawn(error) => write!(f, "could not start demucs: {error}"),
            StemsError::Cancelled(reason) => write!(f, "cancelled ({reason})"),
            StemsError::Timeout(limit) => write!(f, "timed out after {}s", limit.as_secs_f64()),
            StemsError::Stalled(limit) => {
                write!(f, "no progress for {}s", limit.as_secs_f64())
            }
            StemsError::Failed { code, message } => {
                match code {
                    Some(code) => write!(f, "demucs failed (exit {code})")?,
                    None => write!(f, "demucs failed (killed by a signal)")?,
                }
                if message.is_empty() {
                    Ok(())
                } else {
                    write!(f, ": {message}")
                }
            }
            StemsError::Missing(stems) if stems.is_empty() => write!(f, "demucs wrote no stems"),
            StemsError::Missing(stems) => write!(f, "missing stems: {}", stems.join(", ")),
            StemsError::Supervisor(error) => write!(f, "supervisor error: {error}"),
            StemsError::Worker { code, message } if message.is_empty() => {
                write!(f, "the worker failed ({code})")
            }
            StemsError::Worker { code, message } => {
                write!(f, "the worker failed ({code}): {message}")
            }
            StemsError::Incomplete => write!(f, "the worker ended without completing"),
            StemsError::BadResult(problem) => write!(f, "bad result.json ({problem})"),
        }
    }
}

impl std::error::Error for StemsError {}

impl From<RequestError> for StemsError {
    fn from(error: RequestError) -> Self {
        StemsError::Request(error)
    }
}

impl From<io::Error> for StemsError {
    fn from(error: io::Error) -> Self {
        StemsError::Io(error)
    }
}

/// The stems in [`Request::folder`], by name. A known model must have written every expected
/// stem as a regular file (a link does not count); for an unknown one, every regular file with
/// the format's extension is a stem. Other files are left alone.
pub fn collect(request: &Request) -> Result<BTreeMap<String, PathBuf>, StemsError> {
    let regular = |path: &Path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file());
    if let Some(expected) = request.expected() {
        let (found, missing): (Vec<_>, Vec<_>) = expected
            .into_iter()
            .map(|stem| {
                let path = request.stem_path(&stem);
                (stem, path)
            })
            .partition(|(_, path)| regular(path));
        if !missing.is_empty() {
            return Err(StemsError::Missing(
                missing.into_iter().map(|(stem, _)| stem).collect(),
            ));
        }
        return Ok(found.into_iter().collect());
    }
    let extension = request.format.extension();
    let mut stems = BTreeMap::new();
    let entries = match fs::read_dir(request.folder()) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(StemsError::Missing(Vec::new()));
        }
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some(extension) || !regular(&path) {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            stems.insert(stem.to_owned(), path.clone());
        }
    }
    if stems.is_empty() {
        return Err(StemsError::Missing(Vec::new()));
    }
    Ok(stems)
}

/// What a failed run said last: the output without progress bars, terminal colors or empty
/// lines, its last 20 lines and at most 2000 characters.
pub fn error_message(output: &str) -> String {
    let plain = strip_ansi(output);
    let lines: Vec<&str> = plain
        .split(['\r', '\n'])
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty() && parse_bar(line).is_none())
        .collect();
    let text = lines[lines.len().saturating_sub(20)..].join("\n");
    let count = text.chars().count();
    text.chars().skip(count.saturating_sub(2000)).collect()
}

/// Removes `ESC [ … letter` sequences.
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// A folder that holds anything at all.
pub(crate) fn has_entries(folder: &Path) -> io::Result<bool> {
    match fs::read_dir(folder) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// How a separation runs. On macOS and Linux the app picks the watchdog's arguments and routes them
/// to `nu9ve_jobs::watch()` first thing in `main`.
pub struct Options<'a> {
    /// The arguments that make the app's own executable the group's watchdog. Not used on Windows,
    /// where the worker watches the app itself (`--parent`).
    pub leader_args: &'a [&'a str],
    /// The whole environment of the process (none is inherited). [`separate`] adds
    /// `PYTHONUNBUFFERED=1`, `TORCH_HOME` when `models` is set, and `PYTORCH_ENABLE_MPS_FALLBACK=1`
    /// for [`Device::Mps`] unless the app set it.
    pub env: Vec<(String, String)>,
    /// Where PyTorch keeps downloaded weights (`TORCH_HOME`); its default is `~/.cache/torch`.
    pub models: Option<PathBuf>,
    pub timeout: Option<Duration>,
    /// Stop if no progress bar moves for this long. Loading PyTorch and the model happens
    /// before any bar: leave room for it.
    pub stall: Option<Duration>,
    /// Between SIGTERM and SIGKILL. Not used on Windows, where the process tree ends at once.
    pub grace: Duration,
    /// Asked every poll; `true` cancels.
    pub cancel: Option<&'a dyn Fn() -> bool>,
    /// Where Demucs' stdout and stderr go; by default `<output>/demucs.log`.
    pub log: Option<PathBuf>,
}

impl<'a> Options<'a> {
    /// The app's environment ([`inherited_env`]), 5 s of grace, no limits.
    pub fn new(leader_args: &'a [&'a str]) -> Self {
        Self {
            leader_args,
            env: inherited_env(),
            models: None,
            timeout: None,
            stall: None,
            grace: Duration::from_secs(5),
            cancel: None,
            log: None,
        }
    }
}

/// This process's environment, the variables that are UTF-8.
pub fn inherited_env() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

/// The stems of one run.
#[derive(Debug)]
pub struct Separation {
    /// `<output>/<model>/`.
    pub folder: PathBuf,
    /// Stem name to file.
    pub stems: BTreeMap<String, PathBuf>,
    pub log: PathBuf,
    pub elapsed: Duration,
    /// The stems' sample rate, when the process says it (the worker's `result.json`).
    pub rate: Option<u32>,
}

#[cfg(unix)]
pub use supervised::separate;

#[cfg(unix)]
mod supervised {
    use super::*;
    use crate::progress::{Event, Tqdm};
    use crate::request::{Device, command};
    use crate::runtime::Runtime;
    use nu9ve_jobs::{Events, Limits, Monitor, Spawn, Stop, plain_number, read_tail, spawn};
    use std::fs::File;
    use std::io::Read;
    use std::time::Instant;

    /// Runs `request` with `runtime` in its own process group and answers the stems it wrote.
    ///
    /// Progress comes from Demucs' output ([`Tqdm`]) as `on_event` calls, on this thread. The run
    /// stops on the app's cancel, a signal, the timeout or a stall: SIGTERM to the whole group,
    /// SIGKILL after the grace. If the app dies, the watchdog takes the group with it. Nothing is
    /// deleted: on any error the output folder stays as Demucs left it, for the app to remove.
    pub fn separate(
        runtime: &Runtime,
        request: &Request,
        options: &Options,
        on_event: impl FnMut(Event),
    ) -> Result<Separation, StemsError> {
        request.validate()?;
        if !request.input.is_file() {
            return Err(StemsError::NoInput(request.input.clone()));
        }
        let folder = request.folder();
        if has_entries(&folder)? {
            return Err(StemsError::OutputExists(folder));
        }
        fs::create_dir_all(&request.output)?;
        let log = options
            .log
            .clone()
            .unwrap_or_else(|| request.output.join("demucs.log"));
        let text = |path: &Path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| StemsError::BadPath(path.to_path_buf()))
        };
        let invocation = command(runtime, request);
        let program = text(&invocation.program)?;
        let args = invocation
            .args
            .iter()
            .map(|arg| text(Path::new(arg)))
            .collect::<Result<Vec<_>, _>>()?;
        let cwd = text(&request.output)?;
        let mut env = options.env.clone();
        set(&mut env, "PYTHONUNBUFFERED", "1", true);
        if let Some(models) = &options.models {
            set(&mut env, "TORCH_HOME", &text(models)?, true);
        }
        if request.device == Some(Device::Mps) {
            set(&mut env, "PYTORCH_ENABLE_MPS_FALLBACK", "1", false);
        }
        let spec = Spawn {
            command: &program,
            args: &args,
            cwd: &cwd,
            env: &env,
            log: Some(&log),
            log_append: false,
            stdout: None,
            pipe_stdout: false,
            feeder: None,
        };
        let started = Instant::now();
        let (child, group, _, feeder) =
            spawn(&spec, &[], options.leader_args).map_err(StemsError::Spawn)?;
        let mut watch = Watch {
            output: File::open(&log)?,
            tqdm: Tqdm::for_request(request),
            on_event,
            cancel: options.cancel,
            advanced: Instant::now(),
            seen: 0,
        };
        let limits = Limits {
            timeout: options.timeout.map(|limit| limit.as_secs_f64()),
            stall: options.stall.map(|limit| limit.as_secs_f64()),
            grace: options.grace.as_secs_f64(),
            poll: 0.05,
            heartbeat: f64::MAX,
            cancel_file: None,
        };
        let mut events = Events::new(plain_number);
        events.sink = Some(Box::new(|_, _| {}));
        let (status, stop, _) = nu9ve_jobs::supervise(
            child,
            group,
            feeder,
            started,
            &limits,
            &mut watch,
            &mut events,
        );
        // What it wrote between the last poll and its exit.
        watch.read();
        match stop {
            Some(Stop::Cancelled(reason)) => return Err(StemsError::Cancelled(reason)),
            Some(Stop::Timeout(_)) => {
                return Err(StemsError::Timeout(options.timeout.unwrap_or_default()));
            }
            Some(Stop::Stalled(_)) => {
                return Err(StemsError::Stalled(options.stall.unwrap_or_default()));
            }
            Some(Stop::Error(error)) => return Err(StemsError::Supervisor(error)),
            None => {}
        }
        let status = status?;
        if !status.success() {
            return Err(StemsError::Failed {
                code: status.code(),
                message: error_message(&read_tail(Some(&log))),
            });
        }
        Ok(Separation {
            stems: collect(request)?,
            folder,
            log,
            elapsed: started.elapsed(),
            rate: None,
        })
    }

    /// Sets `key`; an existing value stays unless `replace`.
    fn set(env: &mut Vec<(String, String)>, key: &str, value: &str, replace: bool) {
        match env.iter_mut().find(|(name, _)| name == key) {
            Some(entry) if replace => entry.1 = value.to_owned(),
            Some(_) => {}
            None => env.push((key.to_owned(), value.to_owned())),
        }
    }

    /// Follows the log while the supervisor polls.
    struct Watch<'a, F: FnMut(Event)> {
        output: File,
        tqdm: Tqdm,
        on_event: F,
        cancel: Option<&'a dyn Fn() -> bool>,
        advanced: Instant,
        seen: u64,
    }

    impl<F: FnMut(Event)> Watch<'_, F> {
        fn read(&mut self) {
            let mut bytes = Vec::new();
            if self.output.read_to_end(&mut bytes).is_err() || bytes.is_empty() {
                return;
            }
            let event = self.tqdm.feed(&bytes);
            if self.tqdm.seen() != self.seen {
                self.seen = self.tqdm.seen();
                self.advanced = Instant::now();
            }
            if let Some(event) = event {
                (self.on_event)(event);
            }
        }
    }

    impl<F: FnMut(Event)> Monitor for Watch<'_, F> {
        fn poll(&mut self, _: &mut Events) {
            self.read();
        }

        fn heartbeat(&mut self, _: &mut Events) {}

        fn cancel_reason(&self) -> Option<&'static str> {
            self.cancel
                .is_some_and(|cancelled| cancelled())
                .then_some("cancel")
        }

        fn advanced_at(&self) -> Option<Instant> {
            Some(self.advanced)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{Format, Model, Stems};

    const BAD_MODEL: &str = include_str!("../tests/data/demucs-4.0.0-bad-model.log");
    const SHIFTS_TWO: &[u8] = include_bytes!("../tests/data/demucs-4.0.0-htdemucs-shifts2.log");

    #[test]
    fn the_error_without_colors() {
        assert_eq!(
            error_message(BAD_MODEL),
            "FATAL: nosuchmodel is neither a single pre-trained model or a bag of models."
        );
    }

    #[test]
    fn progress_bars_are_not_the_error() {
        let mut output = String::from_utf8_lossy(SHIFTS_TWO).into_owned();
        output.push_str("Traceback (most recent call last):\nRuntimeError: out of memory\n");
        let message = error_message(&output);
        assert!(!message.contains("%|"), "{message}");
        assert!(message.starts_with("Selected model is a bag of 1 models."));
        assert!(message.ends_with("RuntimeError: out of memory"));
    }

    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("nu9ve-stems-collect-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn collects_the_expected_stems() {
        let output = scratch("expected");
        let request = Request {
            stems: Stems::Two("vocals".into()),
            format: Format::Flac,
            ..Request::new("in.wav", &output)
        };
        fs::create_dir_all(request.folder()).unwrap();
        fs::write(request.stem_path("vocals"), b"v").unwrap();
        match collect(&request) {
            Err(StemsError::Missing(missing)) => assert_eq!(missing, ["no_vocals"]),
            other => panic!("{other:?}"),
        }
        fs::write(request.stem_path("no_vocals"), b"n").unwrap();
        fs::write(request.folder().join("extra.flac"), b"e").unwrap();
        let stems = collect(&request).unwrap();
        assert_eq!(
            stems.keys().collect::<Vec<_>>(),
            ["no_vocals", "vocals"],
            "only what was asked"
        );
        assert_eq!(stems["vocals"], output.join("htdemucs/vocals.flac"));
    }

    #[test]
    fn an_unknown_model_gives_what_it_wrote() {
        let output = scratch("unknown");
        let request = Request {
            model: Model::from_name("mine"),
            ..Request::new("in.wav", &output)
        };
        assert!(
            matches!(collect(&request), Err(StemsError::Missing(missing)) if missing.is_empty())
        );
        fs::create_dir_all(request.folder()).unwrap();
        fs::write(request.folder().join("choir.wav"), b"c").unwrap();
        fs::write(request.folder().join("notes.txt"), b"t").unwrap();
        let stems = collect(&request).unwrap();
        assert_eq!(stems.keys().collect::<Vec<_>>(), ["choir"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_a_stem() {
        let output = scratch("link");
        let request = Request {
            stems: Stems::Two("vocals".into()),
            ..Request::new("in.wav", &output)
        };
        fs::create_dir_all(request.folder()).unwrap();
        let elsewhere = output.join("elsewhere.wav");
        fs::write(&elsewhere, b"x").unwrap();
        fs::write(request.stem_path("vocals"), b"v").unwrap();
        std::os::unix::fs::symlink(&elsewhere, request.stem_path("no_vocals")).unwrap();
        assert!(
            matches!(collect(&request), Err(StemsError::Missing(missing)) if missing == ["no_vocals"])
        );
    }
}
