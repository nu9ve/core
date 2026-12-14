//! nu9ve-artifact-v1 in Rust against data/artifact-examples-v1.json and the example package, both written by
//! the Python reference (scripts/artifact-examples.py).

use nu9ve_artifact::{DOCX, MARKDOWN, PDF, PNG, manifest_problem, open_package, png_size};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn examples() -> Value {
    let text = fs::read_to_string(data().join("artifact-examples-v1.json")).expect("examples");
    serde_json::from_str(&text).expect("JSON")
}

fn package() -> PathBuf {
    data().join(
        examples()["package"]
            .as_str()
            .unwrap()
            .trim_start_matches("data/"),
    )
}

fn parse(text: &Value) -> Value {
    serde_json::from_str(text.as_str().expect("text")).expect("JSON")
}

#[test]
fn valid_manifests_have_no_problem() {
    for case in examples()["valid"].as_array().unwrap() {
        assert_eq!(
            manifest_problem(&parse(&case["text"])),
            None,
            "{}",
            case["name"]
        );
    }
}

#[test]
fn invalid_manifests_name_the_same_problem() {
    let examples = examples();
    let cases = examples["invalid"].as_array().unwrap();
    assert!(cases.len() >= 40);
    for case in cases {
        assert_eq!(
            manifest_problem(&parse(&case["text"])),
            case["problem"].as_str(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn the_example_package_opens() {
    let opened = open_package(&package(), false).expect("example package");
    assert_eq!(opened.id(), "bench-atlas-dsm-2026-11");
    assert_eq!(opened.size(), (960, 540));
    assert_eq!(opened.motion_kind(), Some("frames"));
    let poster = opened.poster();
    assert_eq!(poster.media_type, PNG);
    let bytes = fs::read(opened.path_of(&poster)).unwrap();
    assert_eq!(png_size(&bytes), Some((960, 540)));
    let frames = opened.frames();
    assert_eq!(frames.len(), 24);
    // The last frame is the poster (contract §8.1, «conviene»).
    assert_eq!(frames.last().unwrap().sha256, poster.sha256);
    assert_eq!(opened.manifest_sha256.len(), 64);
}

#[test]
fn the_canvas_package_opens_with_its_documents() {
    let root = data().join("artifact-example-v1/canvas-outputs.nu9ve-artifact");
    let opened = open_package(&root, false).expect("canvas package");
    assert_eq!(opened.motion_kind(), None);
    let pdf = opened.pdf().expect("a PDF in the render");
    assert_eq!(pdf.media_type, PDF);
    assert!(
        fs::read(opened.path_of(&pdf))
            .unwrap()
            .starts_with(b"%PDF-")
    );
    let documents = opened.documents();
    let types: Vec<&str> = documents.iter().map(|d| d.media_type.as_str()).collect();
    assert_eq!(types, [MARKDOWN, DOCX, PNG, PNG]);
    // A package of the first minor has neither.
    let old = open_package(&package(), false).unwrap();
    assert!(old.pdf().is_none() && old.documents().is_empty());
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn scratch() -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("nu9ve-artifact-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The changes of a consumer case, as data/artifact-examples-v1.json's note describes them.
fn apply(root: &Path, outside: &Path, change: &Value) -> bool {
    let file = || root.join(change["file"].as_str().unwrap());
    match change["op"].as_str().unwrap() {
        "flip_byte" => {
            let mut bytes = fs::read(file()).unwrap();
            *bytes.last_mut().unwrap() ^= 0xff;
            fs::write(file(), bytes).unwrap();
        }
        "append_byte" => {
            let mut bytes = fs::read(file()).unwrap();
            bytes.push(0);
            fs::write(file(), bytes).unwrap();
        }
        "remove" => fs::remove_file(file()).unwrap(),
        "symlink" => {
            #[cfg(unix)]
            {
                let copy = outside.join(file().file_name().unwrap());
                fs::copy(file(), &copy).unwrap();
                fs::remove_file(file()).unwrap();
                std::os::unix::fs::symlink(&copy, file()).unwrap();
            }
            #[cfg(not(unix))]
            {
                let _ = outside;
                return false;
            }
        }
        "set" => {
            let path = root.join("artifact.json");
            let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let keys: Vec<&str> = change["path"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k.as_str().unwrap())
                .collect();
            let (last, parents) = keys.split_last().unwrap();
            let mut node = &mut manifest;
            for key in parents {
                node = &mut node[*key];
            }
            node[*last] = change["value"].clone();
            fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
        }
        "replace_manifest" => {
            fs::write(root.join("artifact.json"), change["text"].as_str().unwrap()).unwrap();
        }
        op @ ("replace_file" | "replace_file_from") => {
            let bytes = if op == "replace_file" {
                change["text"].as_str().unwrap().as_bytes().to_vec()
            } else {
                fs::read(root.join(change["from"].as_str().unwrap())).unwrap()
            };
            fs::write(file(), &bytes).unwrap();
            let path = root.join("artifact.json");
            let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            relist(&mut manifest, change["file"].as_str().unwrap(), &bytes);
            fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
        }
        other => panic!("unknown change {other}"),
    }
    true
}

/// Sets `bytes` and `sha256` of every file entry listed with `target` as its path.
fn relist(node: &mut Value, target: &str, bytes: &[u8]) {
    match node {
        Value::Object(map) => {
            if map.get("path").and_then(Value::as_str) == Some(target) && map.contains_key("sha256")
            {
                let digest: String = Sha256::digest(bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                map.insert("bytes".into(), Value::from(bytes.len()));
                map.insert("sha256".into(), Value::from(digest));
            }
            map.values_mut().for_each(|v| relist(v, target, bytes));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| relist(v, target, bytes)),
        _ => {}
    }
}

#[test]
fn consumer_cases_name_the_same_problem() {
    let examples = examples();
    for case in examples["consumer"].as_array().unwrap() {
        let dir = scratch();
        let root = dir.join("package");
        let outside = dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let source = case["package"]
            .as_str()
            .map_or_else(package, |p| data().join(p.trim_start_matches("data/")));
        copy_dir(&source, &root);
        let applied = case["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|change| apply(&root, &outside, change));
        if applied {
            let allow = case["allow_personal"].as_bool().unwrap();
            let got = open_package(&root, allow).err().map(|p| p.code);
            assert_eq!(got, case["problem"].as_str(), "{}", case["name"]);
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
