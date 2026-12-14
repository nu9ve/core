//! The stem worker of `nu9ve-stems-worker-v1`: a Python script the app ships (its pinned copy of
//! `python/nu9ve-stems-worker`), run with a Python of the person's that has an engine installed.
//!
//! [`probe_worker`] asks one interpreter what it can run, [`locate_worker`] takes the first that can.
//! [`WorkerRequest`] is one separation and its exact arguments; [`WorkerReader`] turns the worker's
//! stdout lines into [`Event`]s, never going down; [`finish`] decides how a run ended and reads its
//! `result.json`. [`separate_worker`] does it all: under `nu9ve-jobs` on macOS and Linux, with only
//! `std` and `--parent` on Windows.
use crate::progress::Event;
use crate::request::{Device, Invocation, RequestError};
use crate::run::StemsError;
use crate::runtime::{Candidate, ProbeError, Runtime, is_executable, last_line, run_quietly};
use serde_json::Value;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The contract's name, in the probe reply and in `result.json`.
pub const WORKER_CONTRACT: &str = "nu9ve-stems-worker/1";

/// The voice and instrumental model of [`Engine::MlxAudioSeparator`].
pub const ROFORMER_VOCALS: &str = "roformer-vocals";

/// The largest `result.json` read (§5).
const RESULT_LIMIT: u64 = 64 * 1024;

const DEMUCS_MODELS: &[&str] = &["htdemucs", "htdemucs_ft", "htdemucs_6s"];
const FOUR: &[&str] = &["drums", "bass", "other", "vocals"];
const SIX: &[&str] = &["drums", "bass", "other", "vocals", "guitar", "piano"];
const VOCALS: &[&str] = &["vocals", "instrumental"];

/// An engine of the worker. Each is also the name of its Python distribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Engine {
    /// Demucs on Metal: Apple Silicon only.
    DemucsMlx,
    /// Demucs 4 on PyTorch: CUDA, MPS or the CPU.
    Demucs,
    /// Mel-Band RoFormer, voice and instrumental: Apple Silicon only.
    MlxAudioSeparator,
}

impl Engine {
    /// Every engine, in the worker's order of preference.
    pub const ALL: [Engine; 3] = [Engine::DemucsMlx, Engine::Demucs, Engine::MlxAudioSeparator];

    pub fn name(self) -> &'static str {
        match self {
            Engine::DemucsMlx => "demucs-mlx",
            Engine::Demucs => "demucs",
            Engine::MlxAudioSeparator => "mlx-audio-separator",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|engine| engine.name() == name)
    }

    /// The models it runs; the first is the default.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            Engine::DemucsMlx | Engine::Demucs => DEMUCS_MODELS,
            Engine::MlxAudioSeparator => &[ROFORMER_VOCALS],
        }
    }

    /// Whether it needs Apple Silicon.
    pub fn needs_apple_silicon(self) -> bool {
        self != Engine::Demucs
    }
}

/// The stems a worker model writes, in its order; `None` for a model the worker does not know.
pub fn worker_stems(model: &str) -> Option<&'static [&'static str]> {
    match model {
        "htdemucs" | "htdemucs_ft" => Some(FOUR),
        "htdemucs_6s" => Some(SIX),
        ROFORMER_VOCALS => Some(VOCALS),
        _ => None,
    }
}

/// What a Python with the worker can run (§2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerProbe {
    /// Each engine package installed, by distribution name, with its version.
    pub packages: BTreeMap<String, String>,
    pub python: String,
    pub apple_silicon: bool,
    /// The engines usable here, in order of preference.
    pub engines: Vec<Engine>,
    /// With `devices`: whether PyTorch sees Metal and CUDA.
    pub mps: Option<bool>,
    pub cuda: Option<bool>,
}

impl WorkerProbe {
    /// Reads a probe reply; the error is why it is not one (the names of the contract's examples).
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let reply: Value = serde_json::from_str(text.trim()).map_err(|_| "not_json")?;
        let reply = reply.as_object().ok_or("not_object")?;
        if reply.get("contract").and_then(Value::as_str) != Some(WORKER_CONTRACT) {
            return Err("contract");
        }
        let mut packages = BTreeMap::new();
        for (name, version) in reply
            .get("packages")
            .and_then(Value::as_object)
            .ok_or("packages")?
        {
            let version = version.as_str().ok_or("packages")?;
            if version.is_empty()
                || version.chars().count() > 64
                || version.contains(char::is_whitespace)
            {
                return Err("packages");
            }
            packages.insert(name.clone(), version.to_owned());
        }
        let python = reply
            .get("python")
            .and_then(Value::as_str)
            .ok_or("fields")?;
        let apple_silicon = reply
            .get("appleSilicon")
            .and_then(Value::as_bool)
            .ok_or("fields")?;
        let mut engines = Vec::new();
        for engine in reply
            .get("engines")
            .and_then(Value::as_array)
            .ok_or("engines")?
        {
            let engine = engine
                .as_str()
                .and_then(Engine::from_name)
                .ok_or("engines")?;
            let in_order = engines.last().is_none_or(|last| *last < engine);
            if !in_order
                || !packages.contains_key(engine.name())
                || (engine.needs_apple_silicon() && !apple_silicon)
            {
                return Err("engines");
            }
            engines.push(engine);
        }
        let device = |name: &str| match reply.get(name) {
            None => Ok(None),
            Some(value) => value.as_bool().map(Some).ok_or("devices"),
        };
        Ok(Self {
            packages,
            python: python.to_owned(),
            apple_silicon,
            engines,
            mps: device("mps")?,
            cuda: device("cuda")?,
        })
    }
}

/// A Python that runs the worker, and what it can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worker {
    pub python: PathBuf,
    /// The worker script, absolute.
    pub script: PathBuf,
    pub probe: WorkerProbe,
}

impl Worker {
    /// The engine it prefers.
    pub fn engine(&self) -> Option<Engine> {
        self.probe.engines.first().copied()
    }

    /// `<python> -I <script>`, with the version of `engine`'s package.
    pub fn runtime(&self, engine: Engine) -> Runtime {
        Runtime {
            version: self.probe.packages.get(engine.name()).cloned(),
            ..Runtime::worker(&self.python, &self.script)
        }
    }
}

/// Asks `python` what the worker can run with it (`--probe`, and `--devices` when asked, which
/// imports PyTorch and takes seconds), killing it after `timeout`. An interpreter with no usable
/// engine is [`ProbeError::NoEngine`].
pub fn probe_worker(
    python: &Path,
    script: &Path,
    devices: bool,
    timeout: Duration,
) -> Result<Worker, ProbeError> {
    if !is_executable(python) {
        return Err(ProbeError::NotExecutable(python.to_path_buf()));
    }
    // The probe runs in the interpreter's folder: a relative script would not be found there.
    let script = std::path::absolute(script).map_err(ProbeError::Io)?;
    if !script.is_file() {
        return Err(ProbeError::NoWorker(script));
    }
    let mut command = Command::new(python);
    command.arg("-I").arg(&script).arg("--probe");
    if devices {
        command.arg("--devices");
    }
    let (status, stdout, stderr) = run_quietly(command, python, timeout)?;
    let stderr_tail = last_line(&String::from_utf8_lossy(&stderr));
    let reply = String::from_utf8_lossy(&stdout);
    let first = reply.lines().next().unwrap_or_default();
    if !status.success() {
        return Err(ProbeError::BadReply {
            problem: "exit",
            stderr_tail,
        });
    }
    let probe = WorkerProbe::parse(first).map_err(|problem| ProbeError::BadReply {
        problem,
        stderr_tail,
    })?;
    if probe.engines.is_empty() {
        return Err(ProbeError::NoEngine);
    }
    Ok(Worker {
        python: python.to_path_buf(),
        script,
        probe,
    })
}

/// The first Python among `candidates` that runs the worker with some engine, in the app's order.
/// A [`Candidate::Executable`] is not a Python and is skipped; the same path is asked once.
pub fn locate_worker(
    candidates: &[Candidate],
    script: &Path,
    devices: bool,
    timeout: Duration,
) -> Option<Worker> {
    let mut seen: Vec<&Path> = Vec::new();
    candidates.iter().find_map(|candidate| {
        let Candidate::Python(python) = candidate else {
            return None;
        };
        if seen.contains(&python.as_path()) {
            return None;
        }
        seen.push(python);
        probe_worker(python, script, devices, timeout).ok()
    })
}

/// One separation by the worker (§1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerRequest {
    /// A WAV: 32-bit float or 16, 24 or 32-bit PCM, mono or stereo.
    pub input: PathBuf,
    /// A new or empty folder: the stems and `result.json` land straight in it.
    pub output: PathBuf,
    /// Where the engines keep their models.
    pub cache: PathBuf,
    pub engine: Engine,
    /// One of [`Engine::models`].
    pub model: String,
    /// Only [`Engine::Demucs`] uses it; without it, CUDA when PyTorch has it, else the CPU.
    pub device: Option<Device>,
}

impl WorkerRequest {
    /// The engine's default model on its default device.
    pub fn new(
        input: impl Into<PathBuf>,
        output: impl Into<PathBuf>,
        cache: impl Into<PathBuf>,
        engine: Engine,
    ) -> Self {
        Self {
            input: input.into(),
            output: output.into(),
            cache: cache.into(),
            engine,
            model: engine.models()[0].to_owned(),
            device: None,
        }
    }

    /// The model must be one of the engine's.
    pub fn validate(&self) -> Result<(), RequestError> {
        if self.engine.models().contains(&self.model.as_str()) {
            Ok(())
        } else {
            Err(RequestError::ModelName)
        }
    }

    /// The stems that must come out, in the model's order.
    pub fn expected(&self) -> &'static [&'static str] {
        worker_stems(&self.model).unwrap_or_default()
    }

    /// The worker's arguments for this request, after the runtime's own.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec![
            "--engine".into(),
            self.engine.name().into(),
            "--model".into(),
            self.model.as_str().into(),
        ];
        if let Some(device) = self.device {
            args.push("--device".into());
            args.push(device.name().into());
        }
        for (flag, path) in [
            ("--input", &self.input),
            ("--output", &self.output),
            ("--cache", &self.cache),
        ] {
            args.push(flag.into());
            args.push(path.as_os_str().into());
        }
        args
    }

    /// `<output>/result.json`.
    pub fn result_path(&self) -> PathBuf {
        self.output.join("result.json")
    }
}

/// The runtime's program and arguments, then the request's.
pub fn worker_command(runtime: &Runtime, request: &WorkerRequest) -> Invocation {
    let mut args = runtime.args.clone();
    args.extend(request.args());
    Invocation {
        program: runtime.program.clone(),
        args,
    }
}

/// What the worker says on stdout, line by line (§3, §7).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerReader {
    fraction: f64,
    stage: Option<&'static str>,
    stages: Vec<&'static str>,
    error: Option<(String, String)>,
    complete: bool,
    lines: u64,
}

impl WorkerReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads one line. Answers the event it means for the app: a stage that starts, or a fraction
    /// higher than any before. Lines that are not events, unknown stages and fractions outside
    /// 0 to 1 are skipped.
    pub fn feed(&mut self, line: &str) -> Option<Event> {
        let event: Value = serde_json::from_str(line.trim()).ok()?;
        let stage = match event.get("stage")?.as_str()? {
            "loading" => "loading",
            "separating" => "separating",
            "writing" => "writing",
            "complete" => "complete",
            "error" => "error",
            _ => return None,
        };
        let fraction = event.get("fraction").and_then(Value::as_f64);
        if stage == "separating" && !fraction.is_some_and(|f| (0.0..=1.0).contains(&f)) {
            return None;
        }
        self.lines += 1;
        let started = self.stage != Some(stage);
        if started {
            self.stage = Some(stage);
            self.stages.push(stage);
        }
        match stage {
            "loading" => started.then_some(Event::Loading),
            "writing" => started.then_some(Event::Writing),
            "separating" => {
                let fraction = fraction.unwrap_or_default();
                if fraction > self.fraction || (started && fraction == self.fraction) {
                    self.fraction = self.fraction.max(fraction);
                    Some(Event::Separating {
                        fraction: self.fraction,
                    })
                } else {
                    None
                }
            }
            "complete" => {
                self.complete = true;
                None
            }
            _ => {
                let code = event
                    .get("code")
                    .and_then(Value::as_str)
                    .filter(|code| is_code(code))
                    .unwrap_or("failed");
                let message = event.get("message").and_then(Value::as_str).unwrap_or("");
                self.error = Some((code.to_owned(), message.to_owned()));
                None
            }
        }
    }

    /// The highest fraction seen, 0 to 1.
    pub fn fraction(&self) -> f64 {
        self.fraction
    }

    /// The stages seen, in order, without repeats.
    pub fn stages(&self) -> &[&'static str] {
        &self.stages
    }

    /// The last error the worker said: its code (`failed` when it gave none) and message.
    pub fn error(&self) -> Option<(&str, &str)> {
        self.error
            .as_ref()
            .map(|(code, message)| (code.as_str(), message.as_str()))
    }

    pub fn complete(&self) -> bool {
        self.complete
    }

    /// How many event lines it has read: when this grows, the worker is working.
    pub fn seen(&self) -> u64 {
        self.lines
    }
}

/// `^[a-z][a-z0-9_]{0,63}$`.
fn is_code(code: &str) -> bool {
    let mut chars = code.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && code.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A valid `result.json` (§5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerResult {
    pub engine: Engine,
    pub model: String,
    pub rate: u32,
    /// Stem names in the model's order, each with its file name (`<name>.wav`).
    pub stems: Vec<(String, String)>,
}

impl WorkerResult {
    /// Reads the text of `result.json` for `request`; the error is why it is not valid.
    pub fn parse(text: &str, request: &WorkerRequest) -> Result<Self, &'static str> {
        if text.len() as u64 > RESULT_LIMIT {
            return Err("too_large");
        }
        let result: Value = serde_json::from_str(text).map_err(|_| "not_json")?;
        let result = result.as_object().ok_or("version")?;
        if result.get("version").and_then(Value::as_u64) != Some(1) {
            return Err("version");
        }
        if result.get("engine").and_then(Value::as_str) != Some(request.engine.name())
            || result.get("model").and_then(Value::as_str) != Some(request.model.as_str())
        {
            return Err("request");
        }
        let rate = result
            .get("rate")
            .and_then(Value::as_u64)
            .filter(|rate| (1..=768_000).contains(rate))
            .ok_or("rate")?;
        let mut stems = Vec::new();
        for stem in result
            .get("stems")
            .and_then(Value::as_array)
            .ok_or("stems")?
        {
            let stem = stem.as_object().ok_or("stems")?;
            let name = stem.get("name").and_then(Value::as_str).ok_or("stems")?;
            stems.push((name.to_owned(), stem.get("file").cloned()));
        }
        let mut names: Vec<&str> = stems.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        let mut expected = request.expected().to_vec();
        expected.sort_unstable();
        if names != expected {
            return Err("stems");
        }
        let stems = stems
            .into_iter()
            .map(|(name, file)| match file.as_ref().and_then(Value::as_str) {
                Some(file) if file == format!("{name}.wav") => Ok((name, file.to_owned())),
                _ => Err("file"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            engine: request.engine,
            model: request.model.clone(),
            rate: rate as u32,
            stems,
        })
    }
}

/// How a finished run ended (§7), in this order: the app cancelled; the worker said an error; it
/// exited badly (`exit` is `None` for a signal) with `log_tail` as the message; it exited well
/// without `complete`; `result` (the text of `result.json`, `None` when missing) is not valid.
/// Answers the result otherwise.
pub fn finish(
    reader: &WorkerReader,
    exit: Option<i32>,
    cancelled: Option<&'static str>,
    result: Option<&str>,
    request: &WorkerRequest,
    log_tail: &str,
) -> Result<WorkerResult, StemsError> {
    if let Some(reason) = cancelled {
        return Err(StemsError::Cancelled(reason));
    }
    if let Some((code, message)) = reader.error() {
        return Err(StemsError::Worker {
            code: code.to_owned(),
            message: message.to_owned(),
        });
    }
    if exit != Some(0) {
        return Err(StemsError::Failed {
            code: exit,
            message: crate::run::error_message(log_tail),
        });
    }
    if !reader.complete() {
        return Err(StemsError::Incomplete);
    }
    let text = result.ok_or_else(|| StemsError::BadResult("missing".into()))?;
    WorkerResult::parse(text, request).map_err(|problem| StemsError::BadResult(problem.into()))
}

/// `result.json` of `request`, at most 64 KiB: `None` when it is not there.
pub fn read_result(request: &WorkerRequest) -> Result<Option<String>, StemsError> {
    let path = request.result_path();
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    file.take(RESULT_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > RESULT_LIMIT {
        return Err(StemsError::BadResult("too_large".into()));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| StemsError::BadResult("not_json".into()))
}

/// The stem files of a valid result, by name: each must be a regular file in the output folder (a
/// link does not count).
pub fn worker_stem_files(
    result: &WorkerResult,
    request: &WorkerRequest,
) -> Result<BTreeMap<String, PathBuf>, StemsError> {
    let mut found = BTreeMap::new();
    let mut missing = Vec::new();
    for (name, file) in &result.stems {
        let path = request.output.join(file);
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
            found.insert(name.clone(), path);
        } else {
            missing.push(name.clone());
        }
    }
    if missing.is_empty() {
        Ok(found)
    } else {
        Err(StemsError::Missing(missing))
    }
}

#[cfg(windows)]
pub use direct::separate_worker;
#[cfg(unix)]
pub use supervised::separate_worker;

/// What both runs check and create before starting the worker; answers the log's path.
#[cfg(any(unix, windows))]
fn prepare(request: &WorkerRequest, options: &crate::run::Options) -> Result<PathBuf, StemsError> {
    request.validate()?;
    if !request.input.is_file() {
        return Err(StemsError::NoInput(request.input.clone()));
    }
    if crate::run::has_entries(&request.output)? {
        return Err(StemsError::OutputExists(request.output.clone()));
    }
    fs::create_dir_all(&request.output)?;
    fs::create_dir_all(&request.cache)?;
    Ok(options
        .log
        .clone()
        .unwrap_or_else(|| request.output.join("worker.log")))
}

/// The run on Windows, where `nu9ve-jobs` has no process groups: only `std`. Built on macOS and
/// Linux too for its tests.
#[cfg(any(windows, test))]
mod direct {
    use super::*;
    use crate::run::{Options, Separation};
    use crate::runtime::hide_console;
    use std::fs::File;
    use std::io::{BufRead, BufReader, Seek, SeekFrom};
    use std::process::{Child, Stdio};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    const POLL: Duration = Duration::from_millis(50);

    /// Runs `request` with the worker and answers its stems, with no console window.
    ///
    /// The worker gets `--parent` with this process's id, so it ends by itself if the app dies
    /// (through a venv's launcher too). Events come from its stdout ([`WorkerReader`]) as
    /// `on_event` calls, on this thread; stderr goes to the log, `<output>/worker.log` unless
    /// [`Options::log`] says otherwise. The environment is [`Options::env`] as is. Cancel, the
    /// timeout or a stall end the worker's whole process tree at once (`taskkill /T /F`): Windows
    /// has no SIGTERM, so [`Options::grace`] and [`Options::leader_args`] are not used. Nothing is
    /// deleted: on any error the output folder stays as the worker left it, for the app to remove.
    pub fn separate_worker(
        runtime: &Runtime,
        request: &WorkerRequest,
        options: &Options,
        on_event: impl FnMut(Event),
    ) -> Result<Separation, StemsError> {
        let log = prepare(request, options)?;
        let invocation = worker_command(runtime, request);
        let mut command = Command::new(&invocation.program);
        command
            .args(&invocation.args)
            .arg("--parent")
            .arg(std::process::id().to_string())
            .current_dir(&request.output)
            .env_clear()
            .envs(options.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(File::create(&log)?);
        hide_console(&mut command);
        let started = Instant::now();
        let mut child = command
            .spawn()
            .map_err(|error| StemsError::Spawn(error.to_string()))?;
        let Some(stdout) = child.stdout.take() else {
            end_tree(&mut child);
            return Err(StemsError::Spawn("no stdout pipe".into()));
        };
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut watch = Watch {
            reader: WorkerReader::new(),
            on_event,
            advanced: Instant::now(),
            seen: 0,
        };
        let mut cancelled = None;
        let status = loop {
            while let Ok(line) = lines.try_recv() {
                watch.read(&line);
            }
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(error) => {
                    end_tree(&mut child);
                    return Err(StemsError::Supervisor(error.to_string()));
                }
            }
            if options.cancel.is_some_and(|cancel| cancel()) {
                end_tree(&mut child);
                cancelled = Some("cancel");
                break None;
            }
            if let Some(limit) = options.timeout
                && started.elapsed() >= limit
            {
                end_tree(&mut child);
                return Err(StemsError::Timeout(limit));
            }
            if let Some(limit) = options.stall
                && watch.advanced.elapsed() >= limit
            {
                end_tree(&mut child);
                return Err(StemsError::Stalled(limit));
            }
            thread::sleep(POLL);
        };
        // The worker is gone: read what is left of its stdout. A child it left behind may still
        // hold the pipe, so this waits a little, not for the end.
        while let Ok(line) = lines.recv_timeout(Duration::from_secs(2)) {
            watch.read(&line);
        }
        let exit = status.and_then(|status| status.code());
        let result = if cancelled.is_none() && exit == Some(0) {
            read_result(request)?
        } else {
            None
        };
        let result = finish(
            &watch.reader,
            exit,
            cancelled,
            result.as_deref(),
            request,
            &tail(&log),
        )?;
        Ok(Separation {
            stems: worker_stem_files(&result, request)?,
            folder: request.output.clone(),
            log,
            elapsed: started.elapsed(),
            rate: Some(result.rate),
        })
    }

    /// Ends the worker and anything it started: on Windows a venv's `python.exe` is a launcher
    /// whose child is the real interpreter.
    fn end_tree(child: &mut Child) {
        #[cfg(windows)]
        {
            let mut taskkill = Command::new("taskkill");
            taskkill
                .args(["/T", "/F", "/PID", &child.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            hide_console(&mut taskkill);
            let _ = taskkill.status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }

    /// The last 16 KiB of the log, where the worker's error is.
    fn tail(path: &Path) -> String {
        let Ok(mut file) = File::open(path) else {
            return String::new();
        };
        let length = file.metadata().map_or(0, |meta| meta.len());
        let _ = file.seek(SeekFrom::Start(length.saturating_sub(16_384)));
        let mut bytes = Vec::new();
        let _ = file.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The direct run against a shell script standing in for Python and the worker, on macOS and
    /// Linux: the same code Windows runs, but for `taskkill` and `CREATE_NO_WINDOW`.
    #[cfg(all(test, unix))]
    mod tests {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        const FAKE: &str = r#"#!/bin/sh
shift 2
out=; parent=
while [ $# -gt 0 ]; do
  case "$1" in
    --output) out=$2; shift 2;;
    --parent) parent=$2; shift 2;;
    *) shift;;
  esac
done
echo "$parent" > "$out/parent.txt"
echo "loading" >&2
echo '{"stage":"loading"}'
case "$FAKE_MODE" in
  error) echo '{"stage":"error","code":"missing_engine","message":"no torch"}'; exit 1;;
  hang) sleep 30; exit 0;;
  quiet) sleep 30; exit 0;;
esac
for f in 0.0 0.5 1.0; do echo "{\"stage\":\"separating\",\"fraction\":$f}"; done
echo '{"stage":"writing"}'
json=
for stem in drums bass other vocals; do
  printf 'RIFF' > "$out/$stem.wav"
  json="$json{\"name\":\"$stem\",\"file\":\"$stem.wav\"},"
done
printf '{"version":1,"contract":"nu9ve-stems-worker/1","engine":"demucs-mlx","model":"htdemucs","rate":44100,"stems":[%s]}' "${json%,}" > "$out/result.json"
echo '{"stage":"complete"}'
"#;

        struct Scratch(PathBuf);

        impl Scratch {
            fn new(name: &str) -> Self {
                let path = std::env::temp_dir()
                    .join(format!("nu9ve-stems-direct-{}-{name}", std::process::id()));
                let _ = fs::remove_dir_all(&path);
                fs::create_dir_all(&path).unwrap();
                fs::write(path.join("song.wav"), b"RIFF").unwrap();
                fs::write(path.join("worker.py"), b"# stand-in\n").unwrap();
                fs::write(path.join("python"), FAKE).unwrap();
                fs::set_permissions(path.join("python"), fs::Permissions::from_mode(0o755))
                    .unwrap();
                Self(path)
            }

            fn run<'a>(
                &self,
                mode: &str,
                configure: impl FnOnce(&mut Options<'a>),
            ) -> (Result<Separation, StemsError>, Vec<Event>) {
                let request = WorkerRequest::new(
                    self.0.join("song.wav"),
                    self.0.join("out"),
                    self.0.join("cache"),
                    Engine::DemucsMlx,
                );
                let runtime = Runtime::worker(self.0.join("python"), self.0.join("worker.py"));
                let mut options: Options<'a> = Options::new(&[]);
                options.env.push(("FAKE_MODE".into(), mode.into()));
                configure(&mut options);
                let mut events = Vec::new();
                let result =
                    separate_worker(&runtime, &request, &options, |event| events.push(event));
                (result, events)
            }
        }

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn all_stems_and_the_parent() {
            let scratch = Scratch::new("ok");
            let (result, events) = scratch.run("ok", |_| {});
            let separation = result.unwrap();
            assert_eq!(
                separation.stems.keys().collect::<Vec<_>>(),
                ["bass", "drums", "other", "vocals"]
            );
            assert_eq!(separation.rate, Some(44100));
            assert!(events.len() >= 3, "{events:?}");
            let parent = fs::read_to_string(scratch.0.join("out/parent.txt")).unwrap();
            assert_eq!(parent.trim(), std::process::id().to_string());
            let log = fs::read_to_string(&separation.log).unwrap();
            assert!(log.contains("loading"), "{log}");
        }

        #[test]
        fn the_workers_error() {
            let scratch = Scratch::new("error");
            let error = scratch.run("error", |_| {}).0.unwrap_err();
            assert_eq!(error.code(), "missing_engine");
        }

        #[test]
        fn cancel_timeout_and_stall_end_it() {
            let scratch = Scratch::new("cancel");
            let started = Instant::now();
            let cancel = || started.elapsed() > Duration::from_millis(300);
            let error = scratch
                .run("hang", |options| options.cancel = Some(&cancel))
                .0
                .unwrap_err();
            assert_eq!(error.code(), "cancelled");
            assert!(started.elapsed() < Duration::from_secs(10));

            let scratch = Scratch::new("timeout");
            let error = scratch
                .run("hang", |options| {
                    options.timeout = Some(Duration::from_millis(300))
                })
                .0
                .unwrap_err();
            assert_eq!(error.code(), "timeout");

            let scratch = Scratch::new("stall");
            let error = scratch
                .run("quiet", |options| {
                    options.stall = Some(Duration::from_millis(300))
                })
                .0
                .unwrap_err();
            assert_eq!(error.code(), "stalled");
        }

        #[test]
        fn a_used_output_is_refused() {
            let scratch = Scratch::new("used");
            fs::create_dir_all(scratch.0.join("out")).unwrap();
            fs::write(scratch.0.join("out/old.wav"), b"RIFF").unwrap();
            let error = scratch.run("ok", |_| {}).0.unwrap_err();
            assert!(matches!(error, StemsError::OutputExists(_)), "{error:?}");
        }
    }

    struct Watch<F: FnMut(Event)> {
        reader: WorkerReader,
        on_event: F,
        advanced: Instant,
        seen: u64,
    }

    impl<F: FnMut(Event)> Watch<F> {
        fn read(&mut self, line: &str) {
            let event = self.reader.feed(line);
            if self.reader.seen() != self.seen {
                self.seen = self.reader.seen();
                self.advanced = Instant::now();
            }
            if let Some(event) = event {
                (self.on_event)(event);
            }
        }
    }
}

#[cfg(unix)]
mod supervised {
    use super::*;
    use crate::run::{Options, Separation};
    use nu9ve_jobs::{Events, Limits, Monitor, Spawn, Stop, plain_number, read_tail, spawn};
    use std::sync::mpsc::Receiver;
    use std::time::Instant;

    /// Runs `request` with the worker in its own process group and answers its stems.
    ///
    /// `runtime` is [`Worker::runtime`] (or [`Runtime::worker`]). Events come from the worker's
    /// stdout ([`WorkerReader`]) as `on_event` calls, on this thread; stderr goes to the log,
    /// `<output>/worker.log` unless [`Options::log`] says otherwise. The environment is
    /// [`Options::env`] as is: the worker sets its own variables, and `-I` ignores `PYTHON*`.
    /// [`Options::models`] is not used: the cache is [`WorkerRequest::cache`]. Cancel, a signal,
    /// the timeout or a stall (no event line for that long; loading the model comes first) send
    /// SIGTERM to the group, then SIGKILL after the grace. Nothing is deleted: on any error the
    /// output folder stays as the worker left it, for the app to remove.
    pub fn separate_worker(
        runtime: &Runtime,
        request: &WorkerRequest,
        options: &Options,
        on_event: impl FnMut(Event),
    ) -> Result<Separation, StemsError> {
        let log = prepare(request, options)?;
        let text = |path: &Path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| StemsError::BadPath(path.to_path_buf()))
        };
        let invocation = worker_command(runtime, request);
        let program = text(&invocation.program)?;
        let args = invocation
            .args
            .iter()
            .map(|arg| text(Path::new(arg)))
            .collect::<Result<Vec<_>, _>>()?;
        let cwd = text(&request.output)?;
        let spec = Spawn {
            command: &program,
            args: &args,
            cwd: &cwd,
            env: &options.env,
            log: Some(&log),
            log_append: false,
            stdout: None,
            pipe_stdout: true,
            feeder: None,
        };
        let started = Instant::now();
        let (child, group, lines, feeder) =
            spawn(&spec, &[], options.leader_args).map_err(StemsError::Spawn)?;
        let mut watch = Watch {
            lines: lines.ok_or_else(|| StemsError::Spawn("no stdout pipe".into()))?,
            reader: WorkerReader::new(),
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
        // The group is gone, so stdout ends: read what is left of it.
        while let Ok(line) = watch.lines.recv_timeout(Duration::from_secs(2)) {
            watch.read(&line);
        }
        let cancelled = match stop {
            Some(Stop::Cancelled(reason)) => Some(reason),
            Some(Stop::Timeout(_)) => {
                return Err(StemsError::Timeout(options.timeout.unwrap_or_default()));
            }
            Some(Stop::Stalled(_)) => {
                return Err(StemsError::Stalled(options.stall.unwrap_or_default()));
            }
            Some(Stop::Error(error)) => return Err(StemsError::Supervisor(error)),
            None => None,
        };
        let exit = match &status {
            Ok(status) => status.code(),
            Err(_) if cancelled.is_some() => None,
            Err(error) => return Err(StemsError::Supervisor(error.to_string())),
        };
        let result = if cancelled.is_none() && exit == Some(0) {
            read_result(request)?
        } else {
            None
        };
        let result = finish(
            &watch.reader,
            exit,
            cancelled,
            result.as_deref(),
            request,
            &read_tail(Some(&log)),
        )?;
        Ok(Separation {
            stems: worker_stem_files(&result, request)?,
            folder: request.output.clone(),
            log,
            elapsed: started.elapsed(),
            rate: Some(result.rate),
        })
    }

    /// Reads the worker's stdout while the supervisor polls.
    struct Watch<'a, F: FnMut(Event)> {
        lines: Receiver<String>,
        reader: WorkerReader,
        on_event: F,
        cancel: Option<&'a dyn Fn() -> bool>,
        advanced: Instant,
        seen: u64,
    }

    impl<F: FnMut(Event)> Watch<'_, F> {
        fn read(&mut self, line: &str) {
            let event = self.reader.feed(line);
            if self.reader.seen() != self.seen {
                self.seen = self.reader.seen();
                self.advanced = Instant::now();
            }
            if let Some(event) = event {
                (self.on_event)(event);
            }
        }
    }

    impl<F: FnMut(Event)> Monitor for Watch<'_, F> {
        fn poll(&mut self, _: &mut Events) {
            while let Ok(line) = self.lines.try_recv() {
                self.read(&line);
            }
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

    fn request(engine: Engine, model: &str) -> WorkerRequest {
        WorkerRequest {
            model: model.into(),
            ..WorkerRequest::new("/in.wav", "/out", "/cache", engine)
        }
    }

    #[test]
    fn engines_by_name_and_their_models() {
        for engine in Engine::ALL {
            assert_eq!(Engine::from_name(engine.name()), Some(engine));
            for model in engine.models() {
                assert!(worker_stems(model).is_some());
            }
        }
        assert_eq!(Engine::from_name("spleeter"), None);
        assert!(!Engine::Demucs.needs_apple_silicon());
        assert_eq!(worker_stems("htdemucs_6s").map(<[_]>::len), Some(6));
        assert_eq!(worker_stems("mdx"), None);
    }

    #[test]
    fn the_command_line() {
        let runtime = Runtime::worker("/env/bin/python", "/app/nu9ve_stems_worker.py");
        let mut request = request(Engine::Demucs, "htdemucs_ft");
        request.device = Some(Device::Mps);
        let invocation = worker_command(&runtime, &request);
        assert_eq!(invocation.program, Path::new("/env/bin/python"));
        let args: Vec<&str> = invocation
            .args
            .iter()
            .map(|arg| arg.to_str().unwrap())
            .collect();
        assert_eq!(
            args,
            [
                "-I",
                "/app/nu9ve_stems_worker.py",
                "--engine",
                "demucs",
                "--model",
                "htdemucs_ft",
                "--device",
                "mps",
                "--input",
                "/in.wav",
                "--output",
                "/out",
                "--cache",
                "/cache"
            ]
        );
        assert_eq!(request.result_path(), Path::new("/out/result.json"));
    }

    #[test]
    fn a_model_of_another_engine_is_refused() {
        assert_eq!(
            WorkerRequest::new("/in.wav", "/out", "/cache", Engine::MlxAudioSeparator).model,
            ROFORMER_VOCALS
        );
        assert!(request(Engine::Demucs, "htdemucs").validate().is_ok());
        assert!(request(Engine::Demucs, ROFORMER_VOCALS).validate().is_err());
        assert!(
            request(Engine::MlxAudioSeparator, "htdemucs")
                .validate()
                .is_err()
        );
        assert!(request(Engine::DemucsMlx, "mdx_extra").validate().is_err());
    }

    #[test]
    fn the_reader_never_goes_down() {
        let mut reader = WorkerReader::new();
        let events: Vec<Event> = [
            r#"{"stage":"loading"}"#,
            "Downloading weights…",
            r#"{"stage":"separating","fraction":0.0}"#,
            r#"{"stage":"separating","fraction":0.5}"#,
            r#"{"stage":"separating","fraction":0.25}"#,
            r#"{"stage":"separating","fraction":1.5}"#,
            r#"{"stage":"separating","fraction":"x"}"#,
            r#"{"stage":"downloading","fraction":0.9}"#,
            r#"{"stage":"separating","fraction":1}"#,
            r#"{"stage":"writing"}"#,
            r#"{"stage":"complete"}"#,
        ]
        .iter()
        .filter_map(|line| reader.feed(line))
        .collect();
        assert_eq!(
            events,
            [
                Event::Loading,
                Event::Separating { fraction: 0.0 },
                Event::Separating { fraction: 0.5 },
                Event::Separating { fraction: 1.0 },
                Event::Writing
            ]
        );
        assert!(reader.complete());
        assert_eq!(
            reader.stages(),
            ["loading", "separating", "writing", "complete"]
        );
        assert_eq!(reader.seen(), 7);
    }

    #[test]
    fn errors_keep_their_code() {
        let mut reader = WorkerReader::new();
        reader.feed(r#"{"stage":"error","code":"bad_input","message":"Input is not a WAV file"}"#);
        assert_eq!(
            reader.error(),
            Some(("bad_input", "Input is not a WAV file"))
        );
        reader.feed(r#"{"stage":"error","code":"Not A Code","message":7}"#);
        assert_eq!(reader.error(), Some(("failed", "")));
        let error = finish(
            &reader,
            Some(1),
            None,
            None,
            &request(Engine::Demucs, "htdemucs"),
            "",
        )
        .unwrap_err();
        assert_eq!(error.code(), "failed");
        let known = StemsError::Worker {
            code: "missing_engine".into(),
            message: String::new(),
        };
        assert_eq!(known.code(), "missing_engine");
        assert_eq!(known.to_string(), "the worker failed (missing_engine)");
    }

    #[test]
    fn a_result_for_the_request() {
        let request = request(Engine::MlxAudioSeparator, ROFORMER_VOCALS);
        let text = r#"{"version":1,"engine":"mlx-audio-separator","model":"roformer-vocals","rate":44100,"stems":[{"name":"vocals","file":"vocals.wav"},{"name":"instrumental","file":"instrumental.wav"}],"extra":true}"#;
        let result = WorkerResult::parse(text, &request).unwrap();
        assert_eq!(result.rate, 44100);
        assert_eq!(
            result.stems,
            [
                ("vocals".to_owned(), "vocals.wav".to_owned()),
                ("instrumental".to_owned(), "instrumental.wav".to_owned())
            ]
        );
        let other = text.replace("instrumental.wav", "../instrumental.wav");
        assert_eq!(WorkerResult::parse(&other, &request), Err("file"));
        let version = text.replace(r#""version":1"#, r#""version":1.0"#);
        assert_eq!(WorkerResult::parse(&version, &request), Err("version"));
    }

    #[test]
    fn the_probe_reply() {
        let probe = WorkerProbe::parse(
            r#"{"contract":"nu9ve-stems-worker/1","packages":{"demucs":"4.0.1","demucs-mlx":"1.6.1"},"python":"3.11.9","appleSilicon":true,"engines":["demucs-mlx","demucs"],"mps":true}"#,
        )
        .unwrap();
        assert_eq!(probe.engines, [Engine::DemucsMlx, Engine::Demucs]);
        assert_eq!((probe.mps, probe.cuda), (Some(true), None));
        let worker = Worker {
            python: "/env/bin/python".into(),
            script: "/app/w.py".into(),
            probe,
        };
        assert_eq!(worker.engine(), Some(Engine::DemucsMlx));
        let runtime = worker.runtime(Engine::Demucs);
        assert_eq!(runtime.version.as_deref(), Some("4.0.1"));
        assert_eq!(runtime.args, [OsString::from("-I"), "/app/w.py".into()]);
    }
}
