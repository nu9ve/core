//! `separate` against a shell script standing in for Demucs. Its own main (`harness = false`): the
//! watchdog re-runs the current executable with the leader arguments, so this binary is also the
//! group leader when it gets `--watchdog`.

#[cfg(unix)]
fn main() {
    unix::main();
}

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod unix {
    use nu9ve_stems::{
        Device, Event, Format, Model, Options, Request, Runtime, Stems, StemsError, separate,
    };
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const LEADER: &[&str] = &["--watchdog"];

    /// Parses Demucs' arguments, draws its bars on stderr with `\r`, and writes the stems the way
    /// `--filename {stem}.{ext}` does. `FAKE_MODE` picks a failure.
    const FAKE_DEMUCS: &str = r#"#!/bin/sh
all="$*"
model=htdemucs; out=; two=; ext=wav; input=
while [ $# -gt 0 ]; do
  case "$1" in
    -n) model=$2; shift 2;;
    -o) out=$2; shift 2;;
    --two-stems) two=$2; shift 2;;
    --mp3) ext=mp3; shift;;
    --flac) ext=flac; shift;;
    --) input=$2; shift 2;;
    --filename|--mp3-bitrate|-d|--segment|--shifts|-j|--overlap|--repo) shift 2;;
    *) shift;;
  esac
done
mkdir -p "$out"
echo "$all" > "$out/args.txt"
echo "$TORCH_HOME|$PYTHONUNBUFFERED|$PYTORCH_ENABLE_MPS_FALLBACK|$(pwd)" > "$out/env.txt"
test -f "$input" || { echo "no input" >&2; exit 3; }
case "$FAKE_MODE" in
  fail)
    printf '\033[1mFATAL:\033[0m %s is neither a single pre-trained model or a bag of models.\n' "$model" >&2
    exit 1;;
  hang)
    sleep 60 &
    echo $! > "$out/grandchild.pid"
    sleep 60
    exit 0;;
esac
if [ "$model" = htdemucs_ft ]; then bag=4; else bag=1; fi
echo "Selected model is a bag of $bag models. You will see that many progress bars per track."
echo "Separated tracks will be stored in $out/$model"
echo "Separating track $input"
i=0
while [ $i -lt $bag ]; do
  printf '\r  0%%|          | 0.0/4.0 [00:00<?, ?seconds/s]' >&2; sleep 0.06
  printf '\r 50%%|#####     | 2.0/4.0 [00:01<00:01,  1.90seconds/s]' >&2; sleep 0.06
  printf '\r100%%|##########| 4.0/4.0 [00:02<00:00,  1.95seconds/s]' >&2
  printf '\r100%%|##########| 4.0/4.0 [00:02<00:00,  1.95seconds/s]\n' >&2
  i=$((i + 1))
done
mkdir -p "$out/$model"
if [ -n "$two" ]; then stems="$two no_$two"; else stems="drums bass other vocals"; fi
if [ "$FAKE_MODE" = missing ]; then stems="drums bass other"; fi
for stem in $stems; do printf 'RIFF' > "$out/$model/$stem.$ext"; done
"#;

    pub fn main() {
        if std::env::args().any(|arg| arg == "--watchdog") {
            std::process::exit(nu9ve_jobs::watch());
        }
        let tests: &[(&str, fn())] = &[
            ("all stems with progress", all_stems_with_progress),
            ("two stems, mp3, mps", two_stems_mp3_mps),
            ("a failure keeps its message", a_failure_keeps_its_message),
            ("missing stems", missing_stems),
            ("cancel kills the group", cancel_kills_the_group),
            ("timeout", timeout),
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
            let path =
                std::env::temp_dir().join(format!("nu9ve-stems-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("song.wav"), b"RIFF").unwrap();
            let demucs = path.join("demucs");
            fs::write(&demucs, FAKE_DEMUCS).unwrap();
            fs::set_permissions(&demucs, fs::Permissions::from_mode(0o755)).unwrap();
            Self(path)
        }

        fn runtime(&self) -> Runtime {
            Runtime::executable(self.0.join("demucs"))
        }

        fn request(&self) -> Request {
            Request::new(self.0.join("song.wav"), self.0.join("out"))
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

    fn all_stems_with_progress() {
        let scratch = Scratch::new("all");
        let request = Request {
            model: Model::HtdemucsFt,
            ..scratch.request()
        };
        let mut options = options("ok");
        options.models = Some(scratch.0.join("models"));
        let mut events = Vec::new();
        let separation = separate(&scratch.runtime(), &request, &options, |event| {
            events.push(event)
        })
        .unwrap();
        assert_eq!(
            separation.stems.keys().collect::<Vec<_>>(),
            ["bass", "drums", "other", "vocals"]
        );
        assert_eq!(
            separation.stems["vocals"],
            scratch.0.join("out/htdemucs_ft/vocals.wav")
        );
        assert_eq!(separation.folder, scratch.0.join("out/htdemucs_ft"));
        let fractions: Vec<f64> = events
            .iter()
            .map(|event| match event {
                Event::Separating { fraction } => *fraction,
                other => panic!("only separating here: {other:?}"),
            })
            .collect();
        assert!(fractions.len() >= 4, "{fractions:?}");
        assert!(fractions.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(fractions.last(), Some(&1.0));
        let env = fs::read_to_string(scratch.0.join("out/env.txt")).unwrap();
        let models = scratch.0.join("models");
        let out = fs::canonicalize(scratch.0.join("out")).unwrap();
        assert_eq!(
            env.trim(),
            format!("{}|1||{}", models.display(), out.display())
        );
        let log = fs::read_to_string(&separation.log).unwrap();
        assert!(log.contains("bag of 4 models"));
    }

    fn two_stems_mp3_mps() {
        let scratch = Scratch::new("two");
        let request = Request {
            stems: Stems::Two("vocals".into()),
            format: Format::Mp3 { bitrate_kbps: 256 },
            device: Some(Device::Mps),
            ..scratch.request()
        };
        let separation = separate(&scratch.runtime(), &request, &options("ok"), |_| {}).unwrap();
        assert_eq!(
            separation.stems.keys().collect::<Vec<_>>(),
            ["no_vocals", "vocals"]
        );
        assert!(separation.stems["no_vocals"].ends_with("out/htdemucs/no_vocals.mp3"));
        let args = fs::read_to_string(scratch.0.join("out/args.txt")).unwrap();
        assert!(
            args.contains("--two-stems vocals --mp3 --mp3-bitrate 256 -d mps --"),
            "{args}"
        );
        let env = fs::read_to_string(scratch.0.join("out/env.txt")).unwrap();
        assert!(env.starts_with("|1|1|"), "{env}");
    }

    fn a_failure_keeps_its_message() {
        let scratch = Scratch::new("fail");
        let request = Request {
            model: Model::from_name("nosuchmodel"),
            ..scratch.request()
        };
        match separate(&scratch.runtime(), &request, &options("fail"), |_| {}) {
            Err(StemsError::Failed { code, message }) => {
                assert_eq!(code, Some(1));
                assert_eq!(
                    message,
                    "FATAL: nosuchmodel is neither a single pre-trained model or a bag of models."
                );
            }
            other => panic!("{other:?}"),
        }
    }

    fn missing_stems() {
        let scratch = Scratch::new("missing");
        match separate(
            &scratch.runtime(),
            &scratch.request(),
            &options("missing"),
            |_| {},
        ) {
            Err(error @ StemsError::Missing(_)) => {
                assert_eq!(error.code(), "missing_stems");
                assert_eq!(error.to_string(), "missing stems: vocals");
            }
            other => panic!("{other:?}"),
        }
    }

    fn cancel_kills_the_group() {
        let scratch = Scratch::new("cancel");
        let pid_file = scratch.0.join("out/grandchild.pid");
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
        match separate(&scratch.runtime(), &scratch.request(), &options, |_| {}) {
            Err(StemsError::Cancelled(reason)) => assert_eq!(reason, "cancel"),
            other => panic!("{other:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(10));
        wait_for(&pid_file);
        let pid = fs::read_to_string(&pid_file).unwrap();
        assert!(!alive(&pid), "the grandchild {pid} outlived the cancel");
    }

    fn timeout() {
        let scratch = Scratch::new("timeout");
        let mut options = options("hang");
        options.timeout = Some(Duration::from_millis(400));
        match separate(&scratch.runtime(), &scratch.request(), &options, |_| {}) {
            Err(error @ StemsError::Timeout(_)) => assert_eq!(error.code(), "timeout"),
            other => panic!("{other:?}"),
        }
        // Under load the timeout can come before the script starts its grandchild: then nothing is left to outlive it.
        if let Ok(pid) = fs::read_to_string(scratch.0.join("out/grandchild.pid")) {
            assert!(!alive(&pid), "the grandchild {pid} outlived the timeout");
        }
    }

    fn stall() {
        let scratch = Scratch::new("stall");
        let mut options = options("hang");
        options.stall = Some(Duration::from_millis(400));
        match separate(&scratch.runtime(), &scratch.request(), &options, |_| {}) {
            Err(StemsError::Stalled(limit)) => assert_eq!(limit, Duration::from_millis(400)),
            other => panic!("{other:?}"),
        }
    }

    fn refused_before_starting() {
        let scratch = Scratch::new("refused");
        let runtime = scratch.runtime();
        let no_input = Request::new(scratch.0.join("nothing.wav"), scratch.0.join("out"));
        assert_eq!(
            separate(&runtime, &no_input, &options("ok"), |_| {})
                .unwrap_err()
                .code(),
            "no_input"
        );
        let request = scratch.request();
        fs::create_dir_all(request.folder()).unwrap();
        fs::write(request.folder().join("vocals.wav"), b"old").unwrap();
        assert_eq!(
            separate(&runtime, &request, &options("ok"), |_| {})
                .unwrap_err()
                .code(),
            "output_exists"
        );
        assert!(!scratch.0.join("out/args.txt").exists(), "never started");
        let bad = Request {
            shifts: Some(0),
            ..scratch.request()
        };
        assert_eq!(
            separate(&runtime, &bad, &options("ok"), |_| {})
                .unwrap_err()
                .code(),
            "bad_request"
        );
    }
}
