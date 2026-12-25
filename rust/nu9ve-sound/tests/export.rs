//! The exporter as a program: what it writes, where the players look for it, and what it leaves alone.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs, process};

use nu9ve_json::sha256_hex;
use nu9ve_sound::{RenderedSound, SoundGesture, SoundMetrics, target};
use serde_json::Value;

/// A folder of its own for each test, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("nu9ve-sound-{name}-{}", process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn pack(&self) -> PathBuf {
        self.0.join("sounds")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn export(folder: &Path, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nu9ve-sound-export"))
        .arg(folder)
        .args(options)
        .output()
        .unwrap()
}

fn exported(folder: &Path, options: &[&str]) {
    let output = export(folder, options);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Every file under a folder by its path with `/`.
fn contents(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let name = path
                    .strip_prefix(folder)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                found.insert(name, fs::read(path).unwrap());
            }
        }
    }
    found
}

fn manifest(files: &BTreeMap<String, Vec<u8>>) -> Value {
    serde_json::from_slice(&files["manifest.json"]).unwrap()
}

/// The samples of a file, after checking the header every player reads.
fn read(wav: &[u8]) -> RenderedSound {
    let short = |at: usize| u16::from_le_bytes([wav[at], wav[at + 1]]);
    let long = |at: usize| u32::from_le_bytes([wav[at], wav[at + 1], wav[at + 2], wav[at + 3]]);
    assert_eq!(
        (&wav[..4], &wav[8..16], &wav[36..40]),
        (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..])
    );
    assert_eq!(
        (short(20), short(22), long(24), short(34)),
        (1, 2, 48_000, 16)
    );
    assert_eq!(
        (long(4) as usize + 8, long(40) as usize + 44),
        (wav.len(), wav.len())
    );
    let sample = |bytes: &[u8]| f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32_768.0;
    let (left, right) = wav[44..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|frame| (sample(frame), sample(&frame[2..])))
        .unzip();
    RenderedSound { left, right }
}

/// Every file is in the manifest with its hash and its measurements, and is under its gesture's loudness target and
/// true-peak maximum with the tolerance of the engine's tests, 1.5. The whole pack with optimisations; three voices of a few
/// gestures without them.
#[test]
fn every_file_lands_on_its_target() {
    let folder = Folder::new("targets");
    let everything = cfg!(not(debug_assertions));
    let part = [
        "--voices",
        "win99,pixel,light",
        "--gestures",
        "hover,select,tab,nav,success",
    ];
    exported(&folder.pack(), if everything { &[] } else { &part });
    let mut files = contents(&folder.pack());
    let manifest = manifest(&files);
    files.remove("manifest.json");
    let lines = manifest["files"].as_array().unwrap();
    assert_eq!(files.len(), if everything { 900 } else { 81 });
    assert_eq!(lines.len(), files.len());

    let (mut over, mut peak_over, mut under) = (f64::MIN, f64::MIN, 0f64);
    for line in lines {
        let path = line["path"].as_str().unwrap();
        let file = &files[path];
        assert_eq!(line["sha256"], sha256_hex(file), "{path}");
        let measured = SoundMetrics::measure(&read(file), None);
        assert!(
            (measured.loudness - line["loudness"].as_f64().unwrap()).abs() < 0.006,
            "{path}"
        );
        assert!(
            (measured.true_peak - line["true_peak"].as_f64().unwrap()).abs() < 0.006,
            "{path}"
        );

        let target = target(SoundGesture::from_code(line["gesture"].as_str().unwrap()).unwrap());
        let (loudness, peak) = (
            measured.loudness - target.loudness,
            measured.true_peak - target.true_peak_max,
        );
        assert!(loudness < 1.5, "{path}: {loudness:+.2} LU");
        assert!(peak < 1.5, "{path}: {peak:+.2} dB");
        // The engine's tests have no lower limit. The levels are calibrated over five takes without direction, so one
        // take or one direction can be softer: this only catches a file that lost its sound.
        assert!(loudness > -4.0, "{path}: {loudness:+.2} LU");
        (over, peak_over, under) = (over.max(loudness), peak_over.max(peak), under.min(loudness));
    }
    println!(
        "{} files: loudness {under:+.2} to {over:+.2} LU, peak up to {peak_over:+.2} dB",
        files.len()
    );
}

/// `SoundRecipe.PackPath` of the players: the theme, the gesture, the turn with its sign, the variant from 0.
#[test]
fn the_names_are_the_ones_the_players_ask_for() {
    let folder = Folder::new("names");
    exported(
        &folder.pack(),
        &[
            "--voices",
            "pixel",
            "--gestures",
            "tab,toggleOn",
            "--variants",
            "2",
        ],
    );
    let files = contents(&folder.pack());
    let expected = [
        "manifest.json",
        "pixel/tab+1-0.wav",
        "pixel/tab+1-1.wav",
        "pixel/tab-0.wav",
        "pixel/tab-1-0.wav",
        "pixel/tab-1-1.wav",
        "pixel/tab-1.wav",
        "pixel/toggleOn-0.wav",
        "pixel/toggleOn-1.wav",
    ];
    assert_eq!(files.keys().collect::<Vec<_>>(), expected);
    // A turn is a different sound from the same place.
    assert_ne!(files["pixel/tab+1-0.wav"], files["pixel/tab-1-0.wav"]);
}

#[test]
fn the_same_export_is_the_same_bytes() {
    let folder = Folder::new("twice");
    let options = [
        "--voices",
        "matrix,win99",
        "--gestures",
        "select,tab",
        "--variants",
        "1",
        "--commit",
        "abc123",
    ];
    exported(&folder.pack(), &options);
    exported(&folder.0.join("again"), &options);
    let files = contents(&folder.pack());
    assert!(files == contents(&folder.0.join("again")));
    let manifest = manifest(&files);
    assert_eq!(manifest["recipe_version"], 3);
    assert_eq!(manifest["source"]["engine"], "nu9ve-sound");
    assert_eq!(manifest["source"]["commit"], "abc123");
}

/// It replaces its own files, and nothing else in the folder changes.
#[test]
fn it_touches_only_its_own_files() {
    let folder = Folder::new("own");
    let pack = folder.pack();
    let small = [
        "--voices",
        "pixel",
        "--gestures",
        "select",
        "--variants",
        "2",
    ];
    fs::create_dir_all(pack.join("pixel")).unwrap();
    fs::write(pack.join("pixel/mine.wav"), "mine").unwrap();
    fs::write(pack.join("notes.txt"), "notes").unwrap();
    exported(&pack, &small);
    let first = contents(&pack);
    assert_eq!(first.len(), 5);

    // Its own file, changed since, comes back.
    fs::write(pack.join("pixel/select-0.wav"), "damaged").unwrap();
    exported(&pack, &small);
    assert!(contents(&pack) == first);

    // An earlier take that this export does not write stays.
    exported(
        &pack,
        &[
            "--voices",
            "pixel",
            "--gestures",
            "select",
            "--variants",
            "1",
        ],
    );
    assert_eq!(contents(&pack).len(), 5);
    assert_eq!(
        manifest(&contents(&pack))["files"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Someone else's file where one of the pack goes: nothing is written.
    fs::write(pack.join("pixel/hover-0.wav"), "theirs").unwrap();
    let before = contents(&pack);
    let refused = export(&pack, &["--voices", "pixel", "--gestures", "hover,select"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(contents(&pack) == before);

    // Nor over a manifest of something else.
    fs::write(pack.join("manifest.json"), "{}").unwrap();
    assert_eq!(export(&pack, &small).status.code(), Some(1));
    assert_eq!(fs::read(pack.join("manifest.json")).unwrap(), b"{}");

    // And the folder it worked in is gone.
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}

#[test]
fn a_wrong_request_writes_nothing() {
    let folder = Folder::new("wrong");
    for options in [
        &["--voices", "nobody"][..],
        &["--gestures", "select,"],
        &["--variants", "0"],
        &["--variants"],
        &["--loud"],
        &["second"],
    ] {
        let output = export(&folder.pack(), options);
        assert_eq!(output.status.code(), Some(2), "{options:?}");
        assert!(!output.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}
