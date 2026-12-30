//! speech_v1 end to end (nu9ve-speech-v1): a QA agent with its own catalog, whose runner and weights a server on this
//! machine gives. An app installs a model, sends a recording and reads its transcript. No network, no real model.
#![cfg(any(target_os = "macos", target_os = "linux", windows))]

use nu9ve_ipc::Record;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// A `whisper-cli` in an archive, as the real one comes.
fn archive() -> &'static Vec<u8> {
    static MADE: OnceLock<Vec<u8>> = OnceLock::new();
    MADE.get_or_init(|| {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("fake-whisper-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Release")).unwrap();
        let program = format!("whisper-cli{}", std::env::consts::EXE_SUFFIX);
        let built = Command::new(std::env::var_os("RUSTC").unwrap_or("rustc".into()))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["--edition", "2024", "tests/common/fake_whisper.rs", "-o"])
            .arg(folder.join("Release").join(&program))
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let tar = if cfg!(windows) {
            r"C:\Windows\System32\tar.exe"
        } else {
            "/usr/bin/tar"
        };
        let packed = Command::new(tar)
            .current_dir(&folder)
            .args(["-czf", "runner.tar.gz", &format!("Release/{program}")])
            .status()
            .unwrap();
        assert!(packed.success());
        let bytes = std::fs::read(folder.join("runner.tar.gz")).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        bytes
    })
}

fn serve_files(files: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let path = head.split(' ').nth(1).unwrap_or("").to_owned();
            let (status, body) = match files.get(&path) {
                Some(body) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &b""[..]),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(body);
        }
    });
    base
}

struct Setup {
    tmp: tempfile::TempDir,
    record: Record,
    agent: Child,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = nu9ve_ipc::request(
            &self.record,
            "engine_shutdown",
            None,
            None,
            Duration::from_secs(5),
        );
        if !eventually(10, || self.agent.try_wait().is_ok_and(|s| s.is_some())) {
            let _ = self.agent.kill();
            let _ = self.agent.wait();
        }
    }
}

fn eventually(secs: u64, mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_nu9ve"));
    c.args(args)
        .env("NU9VE_AGENT_DIR", root.join("agent"))
        .env("NU9VE_DEVICE_FILE", root.join("device.json"))
        .env("NU9VE_ENGINES_DIR", root.join("engines"))
        .env("NU9VE_VOLUMES_DIR", root.join("volumes"))
        .env("NU9VE_MODELS_CATALOG", root.join("catalog.json"))
        .env("NU9VE_MACHINE", root.join("machine.json"))
        .env_remove("NU9VE_SETTINGS_DIR")
        .env_remove("NU9VE_MODELS_DIR")
        .env_remove("NU9VE_WHISPER_CLI")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c
}

const MODELS: [&str; 4] = ["good", "slow", "broken", "tampered"];

fn setup() -> Setup {
    setup_with(|_| ())
}

/// With what a test changes of the catalog.
fn setup_with(change: impl Fn(&mut Value)) -> Setup {
    let tmp = tempfile::Builder::new().prefix("voz ñ ").tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("volumes")).unwrap();
    let weights = |name: &str| format!("{name} weights").into_bytes();
    let mut files: HashMap<String, Vec<u8>> = MODELS
        .iter()
        .map(|m| (format!("/{m}.bin"), weights(m)))
        .collect();
    files.insert("/runner.tar.gz".into(), archive().clone());
    files.insert("/tampered.bin".into(), b"tampered WEIGHTS".to_vec());
    let base = serve_files(files);
    let file = |path: &str, body: &[u8]| {
        json!({"path": path, "url": format!("{base}/{path}"), "bytes": body.len(),
               "sha256": nu9ve_json::sha256_hex(body)})
    };
    let mut build = file("runner.tar.gz", archive());
    build["os"] = std::env::consts::OS.into();
    build["arch"] = std::env::consts::ARCH.into();
    let models: Vec<Value> = MODELS
        .iter()
        .map(|m| {
            json!({"id": m, "task": "asr", "title": m, "runs": "local", "runner": "whisper-cpp", "revision": "r1",
                   "license": "MIT", "commercial": true, "languages": ["*"], "memory_bytes": 1000,
                   "files": [file(&format!("{m}.bin"), &weights(m))]})
        })
        .collect();
    let mut catalog = json!({"contract": "nu9ve-models-catalog/1", "defaults": {"asr": "good"}, "models": models,
        "runners": [{"id": "whisper-cpp", "revision": "b1", "title": "whisper.cpp", "license": "MIT",
                     "program": "whisper-cli", "builds": [build]}]});
    change(&mut catalog);
    std::fs::write(root.join("catalog.json"), catalog.to_string()).unwrap();
    // A modest machine, the same wherever this runs.
    let machine = json!({"os": "test", "arch": "test", "cpu": "Modest", "cpu_features": [], "cores": 2,
                         "memory_bytes": 8_000, "gpus": []});
    std::fs::write(root.join("machine.json"), machine.to_string()).unwrap();
    start(tmp, |c| c)
}

/// The agent of `tmp`, with what a test changes of its command.
fn start(tmp: tempfile::TempDir, change: impl Fn(&mut Command) -> &mut Command) -> Setup {
    let root = tmp.path();
    let mut init = command(root, &["agent", "init"]);
    assert!(change(&mut init).status().unwrap().success());
    let mut serve = command(root, &["agent", "serve"]);
    let agent = change(&mut serve).spawn().unwrap();
    let engines = root.join("engines");
    let suite = || match nu9ve_ipc::read_entry(&engines, "suite").ok()?? {
        nu9ve_ipc::Entry {
            state: nu9ve_ipc::State::Live(r),
            ..
        } => Some(r),
        _ => None,
    };
    assert!(eventually(20, || suite().is_some()));
    let record = suite().unwrap();
    Setup { tmp, record, agent }
}

impl Setup {
    fn ask(&self, method: &str, params: Value) -> Result<Value, String> {
        nu9ve_ipc::request(
            &self.record,
            method,
            Some(params),
            None,
            Duration::from_secs(10),
        )
        .map_err(|e| e.code.to_string())
    }

    fn progress(&self, id: &str) -> Value {
        let record = self
            .ask("action_progress", json!({"progress_id": id}))
            .unwrap();
        assert_eq!(nu9ve_progress::problem(&record, id), None, "{record}");
        record
    }

    /// The record once the action ended.
    fn ended(&self, id: &str) -> Value {
        assert!(eventually(20, || self.progress(id)["state"] != "running"));
        self.progress(id)
    }

    fn install(&self, model: &str) -> Value {
        let id = format!("install-{model}");
        self.ask("model_install", json!({"model": model, "progress_id": id}))
            .unwrap();
        self.ended(&id)
    }

    fn state(&self, model: &str) -> Value {
        let all = self.ask("model_local_state", json!({})).unwrap();
        let mut models = all["models"].as_array().unwrap().iter();
        models.find(|m| m["id"] == model).unwrap().clone()
    }

    /// One second of a tone at 48 kHz.
    fn recording(&self) -> PathBuf {
        let path = self.tmp.path().join("grabación.wav");
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        wav.extend(48_000_u32.to_le_bytes());
        wav.extend(96_000_u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(96_000_u32.to_le_bytes());
        for i in 0..48_000 {
            let value = (f64::from(i) * 0.05).sin() * 9_000.0;
            wav.extend((value as i16).to_le_bytes());
        }
        std::fs::write(&path, wav).unwrap();
        path
    }
}

#[test]
fn an_app_installs_a_model_and_reads_what_was_said() {
    let s = setup();
    let info = s.ask("engine_info", json!({})).unwrap();
    for capability in ["speech_v1", "action_progress_v1"] {
        assert!(
            info["capabilities"]
                .as_array()
                .unwrap()
                .contains(&json!(capability))
        );
    }
    let before = s.state("good");
    assert_eq!(
        (&before["state"], &before["default"]),
        (&json!("missing"), &json!(true))
    );
    let whole = archive().len() as u64 + before["bytes"].as_u64().unwrap();
    assert_eq!(before["download_bytes"], whole);

    let audio = s.recording();
    let asked = json!({"progress_id": "voz-1", "audio": audio, "language": "es-MX"});
    assert_eq!(
        s.ask("transcribe", asked.clone()),
        Err("model_missing".into())
    );
    let done = s.install("good");
    assert_eq!(done["state"], "complete", "{done}");
    assert_eq!(done["overall_total"], whole);
    let after = s.state("good");
    assert_eq!(
        (&after["state"], &after["download_bytes"]),
        (&json!("installed"), &json!(0))
    );

    s.ask("transcribe", asked.clone()).unwrap();
    let done = s.ended("voz-1");
    assert_eq!(done["state"], "complete", "{done}");
    assert_eq!(done["outcome"]["summary"], "3 palabras transcritas.");
    let result = s
        .ask("transcribe_result", json!({"progress_id": "voz-1"}))
        .unwrap();
    let bytes = std::fs::read(result["path"].as_str().unwrap()).unwrap();
    assert_eq!(result["sha256"], nu9ve_json::sha256_hex(&bytes));
    assert_eq!(result["bytes"], bytes.len());
    assert_eq!(nu9ve_transcript::problem(&bytes), None);
    let transcript = nu9ve_transcript::parse(&bytes).unwrap();
    assert_eq!(transcript["text"], "Hola, ¿qué tal?");
    assert_eq!(
        (
            &transcript["language"],
            &transcript["model"],
            &transcript["revision"]
        ),
        (&json!("es-MX"), &json!("good"), &json!("r1"))
    );
    assert_eq!(transcript["duration"], 1.0);
    // The audio it worked with is gone, and the same id can be asked for again.
    let work = s.tmp.path().join("agent/speech/work");
    assert_eq!(std::fs::read_dir(work).unwrap().count(), 0);
    // §3.1: a Windows just installed does not have it, and it comes back if a cleaner takes it.
    let runtime = s
        .tmp
        .path()
        .join("agent/models/whisper-cpp@b1/Release/vcruntime140.dll");
    assert_eq!(runtime.is_file(), cfg!(windows));
    if cfg!(windows) {
        std::fs::remove_file(&runtime).unwrap();
    }
    s.ask("transcribe", asked).unwrap();
    assert_eq!(s.ended("voz-1")["state"], "complete");
    assert_eq!(runtime.is_file(), cfg!(windows));

    assert_eq!(
        s.ask("model_remove", json!({"model": "good"})),
        Ok(json!({"removed": true}))
    );
    assert_eq!(s.state("good")["state"], "missing");
}

/// `good` asks for more than the machine of the tests has; `slow` and `broken` do not.
fn setup_choice() -> Setup {
    setup_with(|c| {
        c["order"] = json!({"asr": ["good", "slow", "broken", "tampered"]});
        c["models"][0]["fits"] =
            json!([{"memory_bytes": 16_000}, {"gpu": "metal", "memory_bytes": 1}]);
        c["models"].as_array_mut().unwrap().push(
            json!({"id": "maker/writer-1", "task": "llm", "title": "Writer", "runs": "cloud", "provider": "openrouter"}),
        );
        c["candidates"] = json!([{"id": "next", "task": "asr", "title": "Next", "runs": "local", "license": "MIT",
            "commercial": true, "languages": ["*"], "source": "https://example.com", "why": "New",
            "checked_at": "2026-12-29"}]);
    })
}

#[test]
fn the_model_is_the_one_for_this_machine_until_the_person_says_another() {
    let s = setup_choice();
    let options = |params: Value| s.ask("model_options", params).unwrap();
    let first = options(json!({}));
    assert_eq!(first["machine"]["cpu"], "Modest");
    assert_eq!(first["recommended"], "slow");
    assert_eq!(
        (&first["chosen"]["model"], &first["chosen"]["source"]),
        (&json!("slow"), &json!("machine"))
    );
    assert_eq!(first["preference"], Value::Null);
    assert_eq!(first["candidates"][0]["id"], "next");
    let good = s.state("good");
    assert_eq!(
        (&good["fit"], &good["default"], &good["recommended"]),
        (&json!("memory"), &json!(false), &json!(false))
    );
    assert_eq!(s.state("slow")["default"], true);

    // Without the one that suits it, the one that is here works.
    s.install("good");
    assert_eq!(options(json!({}))["chosen"]["source"], "installed");
    let audio = s.recording();
    let done = s
        .ask("transcribe", json!({"progress_id": "voz", "audio": audio}))
        .unwrap();
    assert_eq!(done["model"], "good");
    assert_eq!(s.ended("voz")["state"], "complete");
    let measured = &s.state("good")["measured"];
    assert_eq!(
        (&measured["runs"], &measured["audio_seconds"]),
        (&json!(1), &json!(1.0))
    );

    // An app can say its own, for a language; the others keep theirs.
    let said = s
        .ask(
            "model_prefer",
            json!({"model": "broken", "app": "example-app", "language": "es"}),
        )
        .unwrap();
    assert_eq!(said["chosen"]["model"], "broken");
    assert_eq!(said["preference"]["layer"], "app");
    let of = |params: Value| options(params)["chosen"]["model"].clone();
    assert_eq!(
        of(json!({"app": "example-app", "language": "es-MX"})),
        "broken"
    );
    assert_eq!(of(json!({"app": "example-app", "language": "en"})), "good");
    assert_eq!(of(json!({"language": "es-MX"})), "good");
    // What the person asked for is not changed for another behind their back.
    assert_eq!(
        s.ask(
            "transcribe",
            json!({"progress_id": "otra", "audio": audio, "app": "example-app", "language": "es"})
        ),
        Err("model_missing".into())
    );

    s.ask("model_prefer", json!({"model": "tampered"})).unwrap();
    assert_eq!(of(json!({})), "tampered");
    s.ask("model_prefer", json!({"model": null})).unwrap();
    assert_eq!(of(json!({})), "good");
    for (params, code) in [
        (json!({"model": "gone"}), "model_unknown"),
        (json!({"model": "next"}), "model_unknown"),
        (json!({"model": "maker/writer-1"}), "model_unknown"),
        (json!({}), "invalid_params"),
        (json!({"model": "good", "task": "ocr"}), "invalid_params"),
        (json!({"model": "good", "app": "../x"}), "invalid_params"),
    ] {
        assert_eq!(
            s.ask("model_prefer", params.clone()),
            Err(code.into()),
            "{params}"
        );
    }
}

#[test]
fn a_cloud_model_can_be_preferred_the_day_it_is_out() {
    let s = setup_choice();
    let options = s.ask("model_options", json!({"task": "llm"})).unwrap();
    assert_eq!(options["chosen"], Value::Null);
    assert_eq!(
        (&options["models"][0]["id"], &options["models"][0]["ready"]),
        (&json!("maker/writer-1"), &json!(false))
    );
    let said = s
        .ask(
            "model_prefer",
            json!({"task": "llm", "model": "maker/writer-2"}),
        )
        .unwrap();
    assert_eq!(
        (
            &said["chosen"]["model"],
            &said["chosen"]["runs"],
            &said["preference"]["problem"]
        ),
        (&json!("maker/writer-2"), &json!("cloud"), &Value::Null)
    );
    // An alias changes under one's feet: not even by hand.
    for alias in ["openrouter/auto", "maker/writer-latest", "slow"] {
        assert_eq!(
            s.ask("model_prefer", json!({"task": "llm", "model": alias})),
            Err("model_unknown".into())
        );
    }
}

#[test]
fn what_is_heavy_waits_its_turn_and_is_cancelled() {
    let s = setup();
    s.install("good");
    s.install("slow");
    let audio = s.recording();
    let ask = |id: &str, model: &str| {
        s.ask(
            "transcribe",
            json!({"progress_id": id, "audio": audio, "model": model}),
        )
    };
    ask("first", "slow").unwrap();
    ask("second", "good").unwrap();
    assert_eq!(ask("first", "good"), Err("action_running".into()));
    assert!(eventually(10, || s.progress("first")["overall_done"] == 40));
    // One at a time: the second one waits, and says so.
    let second = s.progress("second");
    assert_eq!(
        (&second["state"], &second["stage"]),
        (&json!("running"), &json!("preparing"))
    );
    assert_eq!(
        s.ask("model_remove", json!({"model": "slow"})),
        Err("action_running".into())
    );
    let not_yet = s.ask("transcribe_result", json!({"progress_id": "first"}));
    assert_eq!(not_yet, Err("not_found".into()));

    let cancelled = s
        .ask("action_cancel", json!({"progress_id": "first"}))
        .unwrap();
    assert_eq!(cancelled["cancelled"], true);
    assert_eq!(s.ended("first")["state"], "cancelled");
    assert_eq!(s.ended("second")["state"], "complete");
    let gone = s
        .ask("action_cancel", json!({"progress_id": "first"}))
        .unwrap();
    assert_eq!(gone["cancelled"], false);

    // The agent stops at once with one running, and its program with it.
    ask("third", "slow").unwrap();
    assert!(eventually(10, || s.progress("third")["overall_done"] == 40));
    let started = Instant::now();
    let root = s.tmp.path().to_owned();
    let mut s = s;
    s.ask("engine_shutdown", json!({})).unwrap();
    assert!(eventually(10, || s.agent.try_wait().unwrap().is_some()));
    assert!(started.elapsed() < Duration::from_secs(10));
    let records = std::fs::read_dir(root.join("agent/speech/actions")).unwrap();
    let states: Vec<Value> = records
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".action.json"))
        .map(|e| serde_json::from_slice(&std::fs::read(e.path()).unwrap()).unwrap())
        .collect();
    let third = states.iter().find(|r| r["progress_id"] == "third").unwrap();
    assert_eq!(third["state"], "cancelled");
}

#[test]
fn what_goes_wrong_says_so() {
    let s = setup();
    let tampered = s.install("tampered");
    assert_eq!(tampered["error"]["code"], "download_mismatch", "{tampered}");
    assert_eq!(s.state("tampered")["state"], "missing");
    s.install("broken");
    let audio = s.recording();
    let ask = |params: Value| s.ask("transcribe", params);
    ask(json!({"progress_id": "a", "audio": audio, "model": "broken"})).unwrap();
    let failed = s.ended("a");
    assert_eq!(failed["error"]["code"], "runner_failed", "{failed}");
    let noise = s.tmp.path().join("noise.m4a");
    std::fs::write(&noise, b"not a recording").unwrap();
    ask(json!({"progress_id": "b", "audio": noise, "model": "broken"})).unwrap();
    assert_eq!(s.ended("b")["error"]["code"], "bad_audio");

    let gone = s.tmp.path().join("gone.wav");
    let cases = [
        (
            json!({"progress_id": "c", "audio": gone, "model": "broken"}),
            "no_audio",
        ),
        (
            json!({"progress_id": "c", "audio": "relative.wav", "model": "broken"}),
            "invalid_params",
        ),
        (
            json!({"progress_id": "c", "audio": audio, "model": "other"}),
            "model_unknown",
        ),
        (
            json!({"progress_id": "C!", "audio": audio}),
            "invalid_params",
        ),
        (
            json!({"progress_id": "c", "audio": audio, "language": "Spanish"}),
            "invalid_params",
        ),
        (
            json!({"progress_id": "c", "audio": audio, "extra": 1}),
            "invalid_params",
        ),
    ];
    for (params, code) in cases {
        assert_eq!(ask(params), Err(code.into()));
    }
    assert_eq!(s.progress("c")["state"], "unknown");
}

/// By hand, with the catalog of the suite: it downloads whisper.cpp and the model once to `NU9VE_TEST_MODELS`, and
/// prints what was said in the recording `NU9VE_TEST_AUDIO`. `NU9VE_TEST_MODEL` is `whisper-small-q5` if not given, and
/// without `NU9VE_TEST_LANGUAGE` the model finds out the language.
#[test]
#[ignore = "downloads a real model"]
fn a_real_model_hears_a_recording() {
    let env = |name: &str| std::env::var(name).ok();
    let (models, audio) = (
        env("NU9VE_TEST_MODELS").unwrap(),
        env("NU9VE_TEST_AUDIO").unwrap(),
    );
    let model = env("NU9VE_TEST_MODEL").unwrap_or("whisper-small-q5".into());
    let tmp = tempfile::Builder::new().prefix("voz ñ ").tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("volumes")).unwrap();
    let s = start(tmp, |c| {
        c.env_remove("NU9VE_MODELS_CATALOG")
            .env("NU9VE_MODELS_DIR", &models)
    });
    let follow = |id: &str| {
        let (started, mut last) = (Instant::now(), 0);
        let ended = eventually(1200, || {
            let record = s.progress(id);
            let percent = record["overall_done"].as_u64().unwrap_or(0) * 100
                / record["overall_total"].as_u64().unwrap_or(1).max(1);
            if percent >= last + 10 {
                last = percent;
                println!(
                    "{id}: {percent} % at {:.1} s",
                    started.elapsed().as_secs_f64()
                );
            }
            record["state"] != "running"
        });
        assert!(ended);
        let record = s.progress(id);
        println!(
            "{id}: {:.1} s, {}",
            started.elapsed().as_secs_f64(),
            record["outcome"]
        );
        assert_eq!(record["state"], "complete", "{record}");
    };
    println!("{}", s.state(&model));
    s.ask(
        "model_install",
        json!({"model": model, "progress_id": "install"}),
    )
    .unwrap();
    follow("install");
    let mut request = json!({"model": model, "progress_id": "voice", "audio": audio});
    if let Some(language) = env("NU9VE_TEST_LANGUAGE") {
        request["language"] = json!(language);
    }
    s.ask("transcribe", request).unwrap();
    follow("voice");
    let result = s
        .ask("transcribe_result", json!({"progress_id": "voice"}))
        .unwrap();
    let bytes = std::fs::read(result["path"].as_str().unwrap()).unwrap();
    assert_eq!(nu9ve_transcript::problem(&bytes), None);
    let transcript = nu9ve_transcript::parse(&bytes).unwrap();
    println!(
        "{} s, {}: {}",
        transcript["duration"], transcript["language"], transcript["text"]
    );
    for segment in transcript["segments"].as_array().unwrap() {
        println!("{segment}");
    }
    println!("{}", transcript["events"]);
    for word in transcript["words"].as_array().unwrap() {
        println!("{word}");
    }
}
