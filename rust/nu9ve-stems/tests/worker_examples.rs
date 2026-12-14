//! data/stems-worker-examples-v1.json, the examples of nu9ve-stems-worker-v1, against this crate.

use nu9ve_stems::{
    Device, Engine, StemsError, WorkerProbe, WorkerReader, WorkerRequest, WorkerResult, finish,
    worker_stems,
};
use serde_json::Value;
use std::ffi::OsString;

fn examples() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/stems-worker-examples-v1.json"
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn request(engine: &str, model: &str) -> WorkerRequest {
    WorkerRequest {
        model: model.into(),
        ..WorkerRequest::new(
            "/work/job/input.wav",
            "/work/job/out",
            "/data/models",
            Engine::from_name(engine).unwrap(),
        )
    }
}

#[test]
fn models_and_engines() {
    let examples = examples();
    for (model, stems) in examples["models"].as_object().unwrap() {
        let stems: Vec<&str> = stems
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        assert_eq!(worker_stems(model), Some(stems.as_slice()), "{model}");
    }
    for (engine, models) in examples["engine_models"].as_object().unwrap() {
        let models: Vec<&str> = models
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_str().unwrap())
            .collect();
        assert_eq!(
            Engine::from_name(engine).unwrap().models(),
            models.as_slice()
        );
    }
}

/// A separation request built from its arguments, when this crate can say it: no `--parent` or
/// `--watch-stdin` (a supervised run needs neither), every argument known.
fn from_argv(argv: &[&str]) -> Option<WorkerRequest> {
    let value = |flag: &str| {
        argv.iter()
            .position(|arg| *arg == flag)
            .and_then(|at| argv.get(at + 1))
            .copied()
    };
    let known = [
        "--engine", "--model", "--device", "--input", "--output", "--cache",
    ];
    if !argv.len().is_multiple_of(2) || argv.chunks(2).any(|pair| !known.contains(&pair[0])) {
        return None;
    }
    let device = match value("--device") {
        None => None,
        Some("cpu") => Some(Device::Cpu),
        Some("mps") => Some(Device::Mps),
        Some("cuda") => Some(Device::Cuda),
        Some(_) => return None,
    };
    Some(WorkerRequest {
        input: value("--input")?.into(),
        output: value("--output")?.into(),
        cache: value("--cache")?.into(),
        engine: Engine::from_name(value("--engine")?)?,
        model: value("--model")?.into(),
        device,
    })
}

#[test]
fn requests() {
    let mut built = 0;
    for case in examples()["requests"].as_array().unwrap() {
        let argv: Vec<&str> = case["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let Some(request) = from_argv(&argv) else {
            continue;
        };
        if case["code"].is_null() {
            assert!(request.validate().is_ok(), "{case}");
            let args: Vec<OsString> = argv.iter().map(OsString::from).collect();
            assert_eq!(request.args(), args, "{case}");
            built += 1;
        } else {
            assert!(request.validate().is_err(), "{case}");
        }
    }
    assert!(built >= 3);
}

#[test]
fn probes() {
    for case in examples()["probes"].as_array().unwrap() {
        let got = WorkerProbe::parse(case["text"].as_str().unwrap()).err();
        assert_eq!(got, case["problem"].as_str(), "{case}");
    }
}

#[test]
fn results() {
    for case in examples()["results"].as_array().unwrap() {
        let request = request(
            case["engine"].as_str().unwrap(),
            case["model"].as_str().unwrap(),
        );
        let got = WorkerResult::parse(case["text"].as_str().unwrap(), &request).err();
        assert_eq!(got, case["problem"].as_str(), "{case}");
    }
}

/// The outcome of the examples (§7) as this crate says it.
fn outcome(result: &Result<WorkerResult, StemsError>) -> (&'static str, Option<(String, String)>) {
    match result {
        Ok(_) => ("complete", None),
        Err(StemsError::Cancelled(_)) => ("cancelled", None),
        Err(StemsError::Worker { code, message }) => {
            ("failed", Some((code.clone(), message.clone())))
        }
        Err(StemsError::Failed { .. }) => ("failed", Some(("crashed".into(), String::new()))),
        Err(StemsError::Incomplete) => ("failed", Some(("incomplete".into(), String::new()))),
        Err(StemsError::BadResult(problem)) => {
            ("failed", Some(("bad_result".into(), problem.clone())))
        }
        Err(other) => panic!("not an outcome of §7: {other:?}"),
    }
}

#[test]
fn runs() {
    for case in examples()["runs"].as_array().unwrap() {
        let request = request(
            case["engine"].as_str().unwrap(),
            case["model"].as_str().unwrap(),
        );
        let mut reader = WorkerReader::new();
        for line in case["lines"].as_array().unwrap() {
            reader.feed(line.as_str().unwrap());
        }
        let expected = &case["expected"];
        let stages: Vec<&str> = expected["stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        assert_eq!(reader.stages(), stages.as_slice(), "{case}");
        assert_eq!(
            reader.fraction(),
            expected["fraction"].as_f64().unwrap(),
            "{case}"
        );
        let exit = case["exit"].as_i64().map(|code| code as i32);
        let cancelled = case["cancelled"].as_bool().unwrap().then_some("cancel");
        let result = finish(
            &reader,
            exit,
            cancelled,
            case["result"].as_str(),
            &request,
            "",
        );
        let (got, error) = outcome(&result);
        assert_eq!(got, expected["outcome"].as_str().unwrap(), "{case}");
        let want = expected["error"].as_object().map(|error| {
            (
                error["code"].as_str().unwrap().to_owned(),
                error["message"].as_str().unwrap().to_owned(),
            )
        });
        assert_eq!(error, want, "{case}");
    }
}
