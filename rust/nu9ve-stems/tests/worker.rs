//! The worker backend against a shell script standing in for Python and the worker. Its own main
//! (`harness = false`): the watchdog re-runs the current executable with the leader arguments, so
//! this binary is also the group leader when it gets `--watchdog`.

#[cfg(unix)]
fn main() {
    unix::main();
}

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod unix {
    use nu9ve_stems::{
        Candidate, Device, Engine, Event, Options, PROBE_TIMEOUT, ROFORMER_VOCALS, Runtime,
        StemsError, WorkerRequest, locate_worker, probe_worker, separate_worker,
    };
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const LEADER: &[&str] = &["--watchdog"];

    /// Takes `-I <script>` like the worker's interpreter, answers the probe, and otherwise speaks
    /// the worker's protocol: events on stdout, chatter on stderr, stems and result.json in the
    /// output. `FAKE_MODE` picks a failure.
    const FAKE_PYTHON: &str = r#"#!/bin/sh
test "$1" = -I || { echo "not isolated" >&2; exit 9; }
test -f "$2" || { echo "no script at $2" >&2; exit 8; }
shift 2
if [ "$1" = --probe ]; then
  case "$FAKE_MODE" in
    probe_bad) echo 'Traceback (most recent call last):'; echo 'SyntaxError: bad' >&2; exit 1;;
    probe_none) echo '{"contract":"nu9ve-stems-worker/1","packages":{},"python":"3.9.6","appleSilicon":false,"engines":[]}'; exit 0;;
  esac
  devices=
  if [ "$2" = --devices ]; then devices=',"mps":true,"cuda":false'; fi
  echo "{\"contract\":\"nu9ve-stems-worker/1\",\"packages\":{\"demucs\":\"4.0.1\",\"demucs-mlx\":\"1.6.1\"},\"python\":\"3.11.9\",\"appleSilicon\":true,\"engines\":[\"demucs-mlx\",\"demucs\"]$devices}"
  exit 0
fi
all="$*"
engine=; model=; out=; input=
while [ $# -gt 0 ]; do
  case "$1" in
    --engine) engine=$2; shift 2;;
    --model) model=$2; shift 2;;
    --output) out=$2; shift 2;;
    --input) input=$2; shift 2;;
    --cache|--device) shift 2;;
    *) shift;;
  esac
done
echo "$all" > "$out/args.txt"
echo "$(pwd)|$FAKE_MODE" > "$out/env.txt"
echo "loading the model from the cache" >&2
echo '{"stage":"loading"}'
case "$FAKE_MODE" in
  error) echo '{"stage":"error","code":"missing_engine","message":"Engine demucs cannot load: No module named torch"}'; exit 1;;
  crash) printf 'Traceback (most recent call last):\n  File "worker.py"\nSegmentation fault\n' >&2; exit 1;;
  hang) sleep 60 & echo $! > "$out/grandchild.pid"; sleep 60; exit 0;;
  noise) echo 'a native library printed this'; echo '{"stage":"separating","fraction":0.6}'; echo '{"stage":"separating","fraction":0.3}';;
esac
for fraction in 0.0 0.25 0.5 0.75 1.0; do
  echo "{\"stage\":\"separating\",\"fraction\":$fraction}"
  sleep 0.03
done
echo '{"stage":"writing"}'
case "$model" in
  htdemucs_6s) stems="drums bass other vocals guitar piano";;
  roformer-vocals) stems="vocals instrumental";;
  *) stems="drums bass other vocals";;
esac
json=
for stem in $stems; do
  printf 'RIFF' > "$out/$stem.wav"
  json="$json{\"name\":\"$stem\",\"file\":\"$stem.wav\"},"
done
case "$FAKE_MODE" in
  missing) rm "$out/vocals.wav";;
  bad_result) model=htdemucs_6s;;
  incomplete) exit 0;;
esac
printf '{"version":1,"contract":"nu9ve-stems-worker/1","engine":"%s","model":"%s","rate":48000,"stems":[%s]}' "$engine" "$model" "${json%,}" > "$out/result.json"
echo '{"stage":"complete"}'
"#;

    pub fn main() {
        if std::env::args().any(|arg| arg == "--watchdog") {
            std::process::exit(nu9ve_jobs::watch());
        }
        let tests: &[(&str, fn())] = &[
            ("probe and locate", probe_and_locate),
            ("all stems with progress", all_stems_with_progress),
            ("voice and instrumental", voice_and_instrumental),
            ("stdout noise is skipped", stdout_noise_is_skipped),
            ("the worker's error", the_workers_error),
            ("a crash keeps stderr", a_crash_keeps_stderr),
            ("exit 0 without complete", exit_zero_without_complete),
            ("a result for another model", a_result_for_another_model),
            ("a stem that is not there", a_stem_that_is_not_there),
            ("cancel kills the group", cancel_kills_the_group),
            ("stall", stall),
            ("refused before starting", refused_before_starting),
        ];
        let filter: Vec<String> = std::env::args()
            .skip(1)
            .filter(|a| !a.starts_with('-'))
            .collect();
        let mut passed = 0;
        for (name, test) in tests {
            if !filter.is_empty() && !filter.iter().any(|f| name.contains(f.as_str())) {
                continue;
            }
            test();
            println!("test {name} ... ok");
            passed += 1;
        }
        println!("test result: ok. {passed} passed");
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("nu9ve-stems-worker-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("env/bin")).unwrap();
            fs::write(path.join("song.wav"), b"RIFF").unwrap();
            fs::write(path.join("nu9ve_stems_worker.py"), b"# stand-in\n").unwrap();
            let python = path.join("env/bin/python");
            fs::write(&python, FAKE_PYTHON).unwrap();
            fs::set_permissions(&python, fs::Permissions::from_mode(0o755)).unwrap();
            Self(path)
        }

        fn python(&self) -> PathBuf {
            self.0.join("env/bin/python")
        }

        fn script(&self) -> PathBuf {
            self.0.join("nu9ve_stems_worker.py")
        }

        fn runtime(&self) -> Runtime {
            Runtime::worker(self.python(), self.script())
        }

        fn request(&self) -> WorkerRequest {
            WorkerRequest::new(
                self.0.join("song.wav"),
                self.0.join("out"),
                self.0.join("cache"),
                Engine::Demucs,
            )
        }

        fn out(&self, file: &str) -> PathBuf {
            self.0.join("out").join(file)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn options(mode: &str) -> Options<'static> {
        let mut options = Options::new(LEADER);
        options.env.push(("FAKE_MODE".into(), mode.into()));
        options.grace = Duration::from_millis(500);
        options
    }

    fn run(scratch: &Scratch, request: &WorkerRequest, mode: &str) -> Result<(), StemsError> {
        separate_worker(&scratch.runtime(), request, &options(mode), |_| {}).map(|_| ())
    }

    fn alive(pid: &str) -> bool {
        std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn wait_for(path: &Path) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !path.exists() {
            assert!(
                Instant::now() < deadline,
                "{} never appeared",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn probe_and_locate() {
        let scratch = Scratch::new("probe");
        let worker =
            probe_worker(&scratch.python(), &scratch.script(), false, PROBE_TIMEOUT).unwrap();
        assert_eq!(worker.engine(), Some(Engine::DemucsMlx));
        assert_eq!(worker.probe.engines, [Engine::DemucsMlx, Engine::Demucs]);
        assert_eq!(worker.probe.mps, None);
        assert_eq!(
            worker.runtime(Engine::Demucs).version.as_deref(),
            Some("4.0.1")
        );
        let devices =
            probe_worker(&scratch.python(), &scratch.script(), true, PROBE_TIMEOUT).unwrap();
        assert_eq!(
            (devices.probe.mps, devices.probe.cuda),
            (Some(true), Some(false))
        );
        let missing = scratch.0.join("nothing/python");
        let no_script = probe_worker(
            &scratch.python(),
            &scratch.0.join("gone.py"),
            false,
            PROBE_TIMEOUT,
        )
        .unwrap_err();
        assert_eq!(no_script.code(), "no_worker");
        let found = locate_worker(
            &[
                Candidate::Executable(scratch.python()),
                Candidate::Python(missing),
                Candidate::Python(scratch.python()),
            ],
            &scratch.script(),
            false,
            PROBE_TIMEOUT,
        )
        .unwrap();
        assert_eq!(found.python, scratch.python());
        assert_eq!(found.script, scratch.script());

        // The probe's own failures: interpreters that run the fake one in another mode.
        let wrapper = |mode: &str| {
            let path = scratch.0.join(format!("env/bin/python-{mode}"));
            let body = format!(
                "#!/bin/sh\nFAKE_MODE={mode} exec '{}' \"$@\"\n",
                scratch.python().display()
            );
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let none = probe_worker(
            &wrapper("probe_none"),
            &scratch.script(),
            false,
            PROBE_TIMEOUT,
        );
        let bad = probe_worker(
            &wrapper("probe_bad"),
            &scratch.script(),
            false,
            PROBE_TIMEOUT,
        );
        assert_eq!(none.unwrap_err().code(), "no_engine");
        let bad = bad.unwrap_err();
        assert_eq!(bad.code(), "bad_reply");
        assert_eq!(bad.to_string(), "bad probe reply (exit): SyntaxError: bad");
    }

    fn all_stems_with_progress() {
        let scratch = Scratch::new("all");
        let request = WorkerRequest {
            model: "htdemucs_ft".into(),
            device: Some(Device::Cuda),
            ..scratch.request()
        };
        let mut events = Vec::new();
        let separation = separate_worker(&scratch.runtime(), &request, &options("ok"), |event| {
            events.push(event)
        })
        .unwrap();
        assert_eq!(
            separation.stems.keys().collect::<Vec<_>>(),
            ["bass", "drums", "other", "vocals"]
        );
        assert_eq!(separation.stems["vocals"], scratch.out("vocals.wav"));
        assert_eq!(separation.folder, scratch.0.join("out"));
        assert_eq!(separation.rate, Some(48000));
        assert_eq!(
            events,
            [
                Event::Loading,
                Event::Separating { fraction: 0.0 },
                Event::Separating { fraction: 0.25 },
                Event::Separating { fraction: 0.5 },
                Event::Separating { fraction: 0.75 },
                Event::Separating { fraction: 1.0 },
                Event::Writing
            ]
        );
        let args = fs::read_to_string(scratch.out("args.txt")).unwrap();
        assert!(
            args.starts_with("--engine demucs --model htdemucs_ft --device cuda --input "),
            "{args}"
        );
        assert!(scratch.0.join("cache").is_dir());
        let env = fs::read_to_string(scratch.out("env.txt")).unwrap();
        let out = fs::canonicalize(scratch.0.join("out")).unwrap();
        assert_eq!(env.trim(), format!("{}|ok", out.display()));
        let log = fs::read_to_string(&separation.log).unwrap();
        assert_eq!(separation.log, scratch.out("worker.log"));
        assert!(log.contains("loading the model from the cache"));
        assert!(!log.contains("stage"), "events stay out of the log");
    }

    fn voice_and_instrumental() {
        let scratch = Scratch::new("roformer");
        let request = WorkerRequest::new(
            scratch.0.join("song.wav"),
            scratch.0.join("out"),
            scratch.0.join("cache"),
            Engine::MlxAudioSeparator,
        );
        assert_eq!(request.model, ROFORMER_VOCALS);
        let separation =
            separate_worker(&scratch.runtime(), &request, &options("ok"), |_| {}).unwrap();
        assert_eq!(
            separation.stems.keys().collect::<Vec<_>>(),
            ["instrumental", "vocals"]
        );
    }

    fn stdout_noise_is_skipped() {
        let scratch = Scratch::new("noise");
        let mut fractions = Vec::new();
        separate_worker(
            &scratch.runtime(),
            &scratch.request(),
            &options("noise"),
            |event| {
                if let Event::Separating { fraction } = event {
                    fractions.push(fraction);
                }
            },
        )
        .unwrap();
        assert_eq!(fractions, [0.6, 0.75, 1.0], "never down");
    }

    fn the_workers_error() {
        let scratch = Scratch::new("error");
        match run(&scratch, &scratch.request(), "error") {
            Err(error @ StemsError::Worker { .. }) => {
                assert_eq!(error.code(), "missing_engine");
                assert_eq!(
                    error.to_string(),
                    "the worker failed (missing_engine): Engine demucs cannot load: No module named torch"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    fn a_crash_keeps_stderr() {
        let scratch = Scratch::new("crash");
        match run(&scratch, &scratch.request(), "crash") {
            Err(StemsError::Failed { code, message }) => {
                assert_eq!(code, Some(1));
                assert!(message.ends_with("Segmentation fault"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    fn exit_zero_without_complete() {
        let scratch = Scratch::new("incomplete");
        let error = run(&scratch, &scratch.request(), "incomplete").unwrap_err();
        assert_eq!(error.code(), "incomplete");
    }

    fn a_result_for_another_model() {
        let scratch = Scratch::new("bad-result");
        match run(&scratch, &scratch.request(), "bad_result") {
            Err(StemsError::BadResult(problem)) => assert_eq!(problem, "request"),
            other => panic!("{other:?}"),
        }
    }

    fn a_stem_that_is_not_there() {
        let scratch = Scratch::new("missing");
        match run(&scratch, &scratch.request(), "missing") {
            Err(StemsError::Missing(missing)) => assert_eq!(missing, ["vocals"]),
            other => panic!("{other:?}"),
        }
    }

    fn cancel_kills_the_group() {
        let scratch = Scratch::new("cancel");
        let pid_file = scratch.out("grandchild.pid");
        let cancelled = Cell::new(false);
        let check = || {
            if pid_file.exists() {
                cancelled.set(true);
            }
            cancelled.get()
        };
        let mut options = options("hang");
        options.cancel = Some(&check);
        let started = Instant::now();
        match separate_worker(&scratch.runtime(), &scratch.request(), &options, |_| {}) {
            Err(StemsError::Cancelled(reason)) => assert_eq!(reason, "cancel"),
            other => panic!("{other:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(10));
        wait_for(&pid_file);
        let pid = fs::read_to_string(&pid_file).unwrap();
        assert!(!alive(&pid), "the grandchild {pid} outlived the cancel");
    }

    fn stall() {
        let scratch = Scratch::new("stall");
        let mut options = options("hang");
        options.stall = Some(Duration::from_millis(400));
        match separate_worker(&scratch.runtime(), &scratch.request(), &options, |_| {}) {
            Err(StemsError::Stalled(limit)) => assert_eq!(limit, Duration::from_millis(400)),
            other => panic!("{other:?}"),
        }
        let pid = fs::read_to_string(scratch.out("grandchild.pid")).unwrap();
        assert!(!alive(&pid));
    }

    fn refused_before_starting() {
        let scratch = Scratch::new("refused");
        let no_input = WorkerRequest {
            input: scratch.0.join("nothing.wav"),
            ..scratch.request()
        };
        assert_eq!(
            run(&scratch, &no_input, "ok").unwrap_err().code(),
            "no_input"
        );
        let other_engine = WorkerRequest {
            model: ROFORMER_VOCALS.into(),
            ..scratch.request()
        };
        assert_eq!(
            run(&scratch, &other_engine, "ok").unwrap_err().code(),
            "bad_request"
        );
        fs::create_dir_all(scratch.0.join("out")).unwrap();
        fs::write(scratch.out("vocals.wav"), b"old").unwrap();
        assert_eq!(
            run(&scratch, &scratch.request(), "ok").unwrap_err().code(),
            "output_exists"
        );
        assert!(!scratch.out("args.txt").exists(), "never started");
    }
}
