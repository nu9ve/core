//! Where Demucs is: candidates from the app, each checked before it is used.
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// How long [`probe`] waits for an interpreter to answer. A cold Python on a slow disk can take
/// seconds; the check imports nothing heavy.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(12);

/// Asks the interpreter for the installed Demucs distribution, without importing it (importing
/// Demucs loads PyTorch, which takes seconds).
const PROBE_SCRIPT: &str = "import importlib.metadata as m; print(m.version('demucs'))";

/// A place the app thinks Demucs may be. The app builds the list: its setting, its environment
/// variable, the virtual environment it installs, `PATH`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Candidate {
    /// A Python interpreter with the `demucs` package: runs `<python> -m demucs`.
    Python(PathBuf),
    /// A `demucs` console script: runs it directly.
    Executable(PathBuf),
}

impl Candidate {
    pub fn path(&self) -> &Path {
        match self {
            Candidate::Python(path) | Candidate::Executable(path) => path,
        }
    }
}

/// How to start Demucs: a program and the arguments that come before the request's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The `demucs` distribution's version, when it was asked (a [`Candidate::Python`]).
    pub version: Option<String>,
}

impl Runtime {
    /// `<python> -m demucs`.
    pub fn python(python: impl Into<PathBuf>) -> Self {
        Self {
            program: python.into(),
            args: vec!["-m".into(), "demucs".into()],
            version: None,
        }
    }

    /// `<python> -I <script>`: the stem worker of `nu9ve-stems-worker-v1`, isolated from the app's
    /// environment. [`crate::probe_worker`] makes one with the engine's version.
    pub fn worker(python: impl Into<PathBuf>, script: impl Into<PathBuf>) -> Self {
        let script: PathBuf = script.into();
        Self {
            program: python.into(),
            args: vec!["-I".into(), script.into_os_string()],
            version: None,
        }
    }

    /// The `demucs` console script.
    pub fn executable(path: impl Into<PathBuf>) -> Self {
        Self {
            program: path.into(),
            args: Vec::new(),
            version: None,
        }
    }
}

/// The interpreter inside a virtual environment: `bin/python`, or `Scripts\python.exe` on Windows.
pub fn venv_python(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join("python.exe")
    } else {
        venv.join("bin").join("python")
    }
}

/// The first executable file called `name` in the folders of `PATH`.
pub fn find_in_path(name: &OsStr) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(|folder| folder.join(name))
        .find(|candidate| is_executable(candidate))
}

#[cfg(unix)]
pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
pub(crate) fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Why a candidate was not used.
#[derive(Debug)]
pub enum ProbeError {
    /// No executable file at that path.
    NotExecutable(PathBuf),
    /// It could not be started.
    Io(io::Error),
    /// The interpreter did not answer in time; it was killed.
    Timeout(Duration),
    /// The interpreter answered, but has no `demucs` package. `stderr_tail` is the end of what it said.
    NoDemucs { stderr_tail: String },
    /// No worker script at that path.
    NoWorker(PathBuf),
    /// The worker's probe reply is not one of `nu9ve-stems-worker-v1` §2: `problem` says why (the
    /// names of the contract's examples), `stderr_tail` is the end of what it said.
    BadReply {
        problem: &'static str,
        stderr_tail: String,
    },
    /// The worker answered, but no engine can run with this interpreter on this machine.
    NoEngine,
}

impl ProbeError {
    pub fn code(&self) -> &'static str {
        match self {
            ProbeError::NotExecutable(_) => "not_executable",
            ProbeError::Io(_) => "io",
            ProbeError::Timeout(_) => "timeout",
            ProbeError::NoDemucs { .. } => "no_demucs",
            ProbeError::NoWorker(_) => "no_worker",
            ProbeError::BadReply { .. } => "bad_reply",
            ProbeError::NoEngine => "no_engine",
        }
    }
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProbeError::NotExecutable(path) => write!(f, "no executable at {}", path.display()),
            ProbeError::Io(error) => write!(f, "could not start the interpreter: {error}"),
            ProbeError::Timeout(limit) => write!(f, "no answer after {}s", limit.as_secs_f64()),
            ProbeError::NoDemucs { stderr_tail } if stderr_tail.is_empty() => {
                write!(f, "no demucs package")
            }
            ProbeError::NoDemucs { stderr_tail } => write!(f, "no demucs package: {stderr_tail}"),
            ProbeError::NoWorker(path) => write!(f, "no worker script at {}", path.display()),
            ProbeError::BadReply {
                problem,
                stderr_tail,
            } if stderr_tail.is_empty() => write!(f, "bad probe reply ({problem})"),
            ProbeError::BadReply {
                problem,
                stderr_tail,
            } => write!(f, "bad probe reply ({problem}): {stderr_tail}"),
            ProbeError::NoEngine => write!(f, "no separation engine"),
        }
    }
}

impl std::error::Error for ProbeError {}

/// Checks one candidate. A Python is asked for its `demucs` version, with `timeout`; a console
/// script only has to be an executable file (asking it would load PyTorch).
pub fn probe(candidate: &Candidate, timeout: Duration) -> Result<Runtime, ProbeError> {
    let path = candidate.path();
    if !is_executable(path) {
        return Err(ProbeError::NotExecutable(path.to_path_buf()));
    }
    let python = match candidate {
        Candidate::Executable(path) => return Ok(Runtime::executable(path)),
        Candidate::Python(python) => python,
    };
    // -E: no PYTHONPATH or PYTHONHOME from the app's environment. The interpreter's own folder as the
    // working directory, so a stray file in the app's directory cannot stand in for a module.
    let mut command = Command::new(python);
    command.args(["-E", "-c", PROBE_SCRIPT]);
    let (status, stdout, stderr) = run_quietly(command, python, timeout)?;
    let version = String::from_utf8_lossy(&stdout)
        .lines()
        .next()
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    if !status.success() || version.is_empty() {
        return Err(ProbeError::NoDemucs {
            stderr_tail: last_line(&String::from_utf8_lossy(&stderr)),
        });
    }
    Ok(Runtime {
        version: Some(version),
        ..Runtime::python(python)
    })
}

/// On Windows a console program started from a GUI app opens a console window: this keeps it
/// hidden (`CREATE_NO_WINDOW`). Nothing elsewhere.
pub(crate) fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Runs `command` with stdin closed, in the interpreter's folder, and answers its status and output; kills it
/// after `timeout`.
pub(crate) fn run_quietly(
    mut command: Command,
    python: &Path,
    timeout: Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), ProbeError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    if let Some(folder) = python.parent().filter(|folder| folder.is_dir()) {
        command.current_dir(folder);
    }
    let mut child = command.spawn().map_err(ProbeError::Io)?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProbeError::Timeout(timeout));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProbeError::Io(error));
            }
        }
    };
    Ok((
        status,
        stdout.join().unwrap_or_default(),
        stderr.join().unwrap_or_default(),
    ))
}

/// The first candidate that passes [`probe`], in the app's order. The same path is checked once.
pub fn locate(candidates: &[Candidate], timeout: Duration) -> Option<Runtime> {
    let mut seen: Vec<&Candidate> = Vec::new();
    candidates
        .iter()
        .filter(|candidate| {
            let fresh = !seen.contains(candidate);
            seen.push(candidate);
            fresh
        })
        .find_map(|candidate| probe(candidate, timeout).ok())
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

/// The last non-empty line, at most 300 characters: a traceback ends with the error itself.
pub(crate) fn last_line(text: &str) -> String {
    let line = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    line.chars().take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtimes_put_their_own_arguments_first() {
        let python = Runtime::python("/env/bin/python");
        assert_eq!(python.args, vec![OsString::from("-m"), "demucs".into()]);
        assert!(Runtime::executable("/usr/local/bin/demucs").args.is_empty());
    }

    #[test]
    fn venv_python_is_where_the_system_puts_it() {
        let path = venv_python(Path::new("/data/env"));
        if cfg!(windows) {
            assert!(path.ends_with("Scripts/python.exe"));
        } else {
            assert_eq!(path, Path::new("/data/env/bin/python"));
        }
    }

    #[test]
    fn a_missing_candidate_is_not_executable() {
        let missing = Candidate::Python(PathBuf::from("/nonexistent/bin/python"));
        let error = probe(&missing, PROBE_TIMEOUT).unwrap_err();
        assert_eq!(error.code(), "not_executable");
        assert_eq!(locate(&[missing.clone(), missing], PROBE_TIMEOUT), None);
    }

    #[test]
    fn the_last_line_of_a_traceback() {
        let text = "Traceback (most recent call last):\n  File \"<string>\", line 1\nimportlib.metadata.PackageNotFoundError: demucs\n\n";
        assert_eq!(
            last_line(text),
            "importlib.metadata.PackageNotFoundError: demucs"
        );
    }

    #[cfg(unix)]
    mod unix {
        use super::super::*;
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        fn script(name: &str, body: &str) -> PathBuf {
            let folder = std::env::temp_dir()
                .join(format!("nu9ve-stems-probe-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            let path = folder.join("python");
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        #[test]
        fn a_python_with_demucs_answers_its_version() {
            let python = script("ok", "test \"$1\" = -E || exit 9\necho 4.0.1");
            let runtime = probe(&Candidate::Python(python.clone()), PROBE_TIMEOUT).unwrap();
            assert_eq!(runtime.version.as_deref(), Some("4.0.1"));
            assert_eq!(runtime.program, python);
            assert_eq!(runtime.args, vec![OsString::from("-m"), "demucs".into()]);
        }

        #[test]
        fn a_python_without_demucs_is_skipped_for_the_next() {
            let without = script(
                "without",
                "echo 'Traceback' >&2\necho 'PackageNotFoundError: demucs' >&2\nexit 1",
            );
            let with = script("with", "echo 4.0.0");
            let error = probe(&Candidate::Python(without.clone()), PROBE_TIMEOUT).unwrap_err();
            assert_eq!(error.code(), "no_demucs");
            assert!(error.to_string().ends_with("PackageNotFoundError: demucs"));
            let found = locate(
                &[Candidate::Python(without), Candidate::Python(with.clone())],
                PROBE_TIMEOUT,
            )
            .unwrap();
            assert_eq!(found.program, with);
        }

        #[test]
        fn a_python_that_hangs_is_killed() {
            let python = script("hang", "exec sleep 30");
            let started = Instant::now();
            let error = probe(&Candidate::Python(python), Duration::from_millis(200)).unwrap_err();
            assert_eq!(error.code(), "timeout");
            assert!(started.elapsed() < Duration::from_secs(5));
        }

        #[test]
        fn a_console_script_is_taken_as_is() {
            let demucs = script("console", "exit 1");
            let runtime = probe(&Candidate::Executable(demucs.clone()), PROBE_TIMEOUT).unwrap();
            assert_eq!(runtime, Runtime::executable(demucs));
        }
    }
}
