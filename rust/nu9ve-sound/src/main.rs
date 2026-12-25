//! `nu9ve-sound-export`: the pack of WAV files for the players that take files (nu9ve-sound-v1 §4, path A).
//!
//! It writes `<voice>/<gesture>-<n>.wav`, with n from 0, the directions of `tab` and `nav` as `tab-1-0.wav` and
//! `tab+1-0.wav`, and `manifest.json` with what each file measures and its hash. Everything is made next to the output
//! folder first and then moved in; there it replaces only what the manifest of an earlier export lists.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::{fs, io};

use nu9ve_json::sha256_hex;
use nu9ve_sound::{
    RECIPE_VERSION, SAMPLE_RATE, SoundControls, SoundGesture, SoundHint, SoundMetrics, SoundTheme,
    render, target,
};
use serde_json::{Value, json};

const USAGE: &str = "\
nu9ve-sound-export <folder> [--voices a,b] [--gestures a,b] [--variants N] [--commit C]

Writes the suite's interface sounds as WAV files and their manifest.json.

  --voices    only these voices (all of them by default)
  --gestures  only these gestures (all of them by default)
  --variants  takes of each sound, 1 to 100 (3 by default)
  --commit    the commit the engine was built from, for the manifest";

const ENGINE: &str = env!("CARGO_PKG_NAME");
const MANIFEST: &str = "manifest.json";
/// How far over its target a file may be, in LU and dB: the tolerance of the engine's tests.
const TOLERANCE: f64 = 1.5;

struct Request {
    folder: PathBuf,
    voices: Vec<SoundTheme>,
    gestures: Vec<SoundGesture>,
    variants: usize,
    commit: Option<String>,
}

/// `None` asks for the usage.
fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Option<Request>, String> {
    let mut folder = None;
    let mut request = Request {
        folder: PathBuf::new(),
        voices: SoundTheme::ALL.to_vec(),
        gestures: SoundGesture::ALL.to_vec(),
        variants: 3,
        commit: None,
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("{argument} needs a value"))
        };
        match argument.as_str() {
            "--help" | "-h" => return Ok(None),
            "--voices" => {
                request.voices = chosen(&value()?, "voice", &SoundTheme::ALL, SoundTheme::code)?
            }
            "--gestures" => {
                request.gestures =
                    chosen(&value()?, "gesture", &SoundGesture::ALL, SoundGesture::code)?;
            }
            "--variants" => {
                let count = value()?;
                request.variants = count
                    .parse()
                    .ok()
                    .filter(|count| (1..=100).contains(count))
                    .ok_or_else(|| {
                        format!("--variants takes a number from 1 to 100, not {count:?}")
                    })?;
            }
            "--commit" => request.commit = Some(value()?),
            option if option.starts_with('-') => return Err(format!("unknown option {option}")),
            _ if folder.is_none() => folder = Some(PathBuf::from(argument)),
            _ => return Err(format!("one folder only: {argument:?} is a second one")),
        }
    }
    request.folder = folder.ok_or("the output folder is missing")?;
    Ok(Some(request))
}

/// The items of a comma-separated list, in the order of `all` and once each.
fn chosen<T: Copy>(
    list: &str,
    what: &str,
    all: &[T],
    code: fn(T) -> &'static str,
) -> Result<Vec<T>, String> {
    let wanted: HashSet<&str> = list.split(',').map(str::trim).collect();
    if let Some(unknown) = wanted
        .iter()
        .find(|&&name| all.iter().all(|&item| code(item) != name))
    {
        let known: Vec<&str> = all.iter().map(|&item| code(item)).collect();
        return Err(format!(
            "no {what} {unknown:?}; there are {}",
            known.join(", ")
        ));
    }
    Ok(all
        .iter()
        .copied()
        .filter(|&item| wanted.contains(code(item)))
        .collect())
}

/// One file of the pack.
#[derive(Clone, Copy)]
struct Take {
    voice: SoundTheme,
    gesture: SoundGesture,
    direction: i32,
    variant: usize,
}

impl Take {
    /// Where the players look for it, relative to the pack.
    fn path(&self) -> String {
        let turn = match self.direction {
            0 => String::new(),
            direction => format!("{direction:+}"),
        };
        format!(
            "{}/{}{turn}-{}.wav",
            self.voice.code(),
            self.gesture.code(),
            self.variant
        )
    }

    /// The file and its line of the manifest.
    fn make(&self) -> Result<(Vec<u8>, Value), String> {
        let hint = SoundHint {
            direction: self.direction,
            ..SoundHint::default()
        };
        let sound = render(
            self.gesture,
            self.voice,
            self.variant,
            SoundControls::default(),
            hint,
            true,
        );
        let measured = SoundMetrics::measure(&sound.as_16_bit(), None);
        let target = target(self.gesture);
        let path = self.path();
        if measured.loudness >= target.loudness + TOLERANCE
            || measured.true_peak >= target.true_peak_max + TOLERANCE
        {
            return Err(format!(
                "{path} measures {:.2} LUFS and {:.2} dBTP; its gesture allows {} and {}",
                measured.loudness, measured.true_peak, target.loudness, target.true_peak_max
            ));
        }
        let file = sound.to_wav();
        let hundredths = |value: f64| (value * 100.0).round() / 100.0;
        let line = json!({
            "path": path,
            "voice": self.voice.code(),
            "gesture": self.gesture.code(),
            "direction": self.direction,
            "variant": self.variant,
            "frames": sound.frames(),
            "loudness": hundredths(measured.loudness),
            "true_peak": hundredths(measured.true_peak),
            "sha256": sha256_hex(&file),
        });
        Ok((file, line))
    }
}

fn takes(request: &Request) -> Vec<Take> {
    let mut takes = Vec::new();
    for &voice in &request.voices {
        for &gesture in &request.gestures {
            // §4: these two also exist in each direction.
            let directions: &[i32] = match gesture {
                SoundGesture::Tab | SoundGesture::Nav => &[0, -1, 1],
                _ => &[0],
            };
            for &direction in directions {
                takes.extend((0..request.variants).map(|variant| Take {
                    voice,
                    gesture,
                    direction,
                    variant,
                }));
            }
        }
    }
    takes
}

/// Makes every take in `folder` with one thread per core, and gives their lines of the manifest in order.
fn make_all(takes: &[Take], folder: &Path) -> Result<Vec<Value>, String> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(takes.len());
    let (sender, results) = mpsc::channel();
    let mut lines = BTreeMap::new();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (sender, next) = (sender.clone(), &next);
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(take) = takes.get(index) else { return };
                    let made = take.make().and_then(|(file, line)| {
                        let path = folder.join(take.path());
                        fs::write(&path, file).map_err(|error| said(&path, error))?;
                        Ok(line)
                    });
                    if sender.send((index, made)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(sender);
        // An error drops the receiver, and the threads stop at their next send.
        for (index, made) in results {
            lines.insert(index, made?);
        }
        Ok::<(), String>(())
    })?;
    Ok(lines.into_values().collect())
}

fn said(path: &Path, error: io::Error) -> String {
    format!("{}: {error}", path.display())
}

/// The folder everything is made in; it goes away with whatever is left in it.
struct Workshop(PathBuf);

impl Workshop {
    /// Next to the output, so that moving a file in is a rename.
    fn beside(output: &Path) -> Result<Self, String> {
        let (Some(parent), Some(name)) = (output.parent(), output.file_name()) else {
            return Err(format!(
                "{} cannot be a pack: it has no parent folder",
                output.display()
            ));
        };
        fs::create_dir_all(parent).map_err(|error| said(parent, error))?;
        let folder = parent.join(format!(
            ".{}.{ENGINE}-{}",
            name.to_string_lossy(),
            std::process::id()
        ));
        fs::create_dir(&folder).map_err(|error| said(&folder, error))?;
        Ok(Self(folder))
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The files an earlier export left in `output`, by its manifest; none if there is no manifest. A manifest of something
/// else is an error, because this export would replace it.
fn owned(output: &Path) -> Result<HashSet<String>, String> {
    let path = output.join(MANIFEST);
    let text = match fs::read(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(error) => return Err(said(&path, error)),
    };
    let manifest: Value = serde_json::from_slice(&text).unwrap_or_default();
    if manifest["source"]["engine"] != ENGINE {
        return Err(format!(
            "{} is not a manifest of {ENGINE}; nothing was written",
            path.display()
        ));
    }
    let files = manifest["files"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    Ok(files
        .iter()
        .filter_map(|file| file["path"].as_str().map(str::to_owned))
        .collect())
}

/// Whether a file of the pack may go to `there`: nothing is there, an earlier export wrote it, or it is the same bytes.
fn free(there: &Path, made: &Path, is_owned: bool) -> Result<bool, String> {
    match fs::symlink_metadata(there) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(said(there, error)),
        Ok(found) if !found.is_file() => Ok(false),
        Ok(_) if is_owned => Ok(true),
        Ok(_) => Ok(fs::read(there).map_err(|error| said(there, error))?
            == fs::read(made).map_err(|error| said(made, error))?),
    }
}

fn export(request: &Request) -> Result<String, String> {
    let output =
        std::path::absolute(&request.folder).map_err(|error| said(&request.folder, error))?;
    let owned = owned(&output)?;
    let workshop = Workshop::beside(&output)?;
    let made = &workshop.0;
    for voice in &request.voices {
        let folder = made.join(voice.code());
        fs::create_dir(&folder).map_err(|error| said(&folder, error))?;
    }

    let takes = takes(request);
    let files = make_all(&takes, made)?;
    let mut source = json!({ "engine": ENGINE, "version": env!("CARGO_PKG_VERSION") });
    if let Some(commit) = &request.commit {
        source["commit"] = json!(commit);
    }
    let manifest = json!({
        "recipe_version": RECIPE_VERSION,
        "source": source,
        "format": { "sample_rate": SAMPLE_RATE, "channels": 2, "bits": 16 },
        "files": files,
    });
    let path = made.join(MANIFEST);
    fs::write(&path, format!("{manifest:#}\n")).map_err(|error| said(&path, error))?;

    // Every place is looked at before the first file moves.
    let mut paths: Vec<String> = takes.iter().map(Take::path).collect();
    for path in &paths {
        if !free(&output.join(path), &made.join(path), owned.contains(path))? {
            let there = output.join(path);
            return Err(format!(
                "{} is not from an earlier export; nothing was written",
                there.display()
            ));
        }
    }
    let new: HashSet<&String> = paths.iter().collect();
    let left = owned
        .iter()
        .filter(|path| !new.contains(path) && output.join(path).exists())
        .count();

    for voice in &request.voices {
        let folder = output.join(voice.code());
        fs::create_dir_all(&folder).map_err(|error| said(&folder, error))?;
    }
    // The manifest goes last: it never lists a file that is not there yet.
    paths.push(MANIFEST.to_owned());
    for path in &paths {
        let there = output.join(path);
        fs::rename(made.join(path), &there).map_err(|error| said(&there, error))?;
    }
    let mut report = format!(
        "{} files and {MANIFEST} in {}",
        takes.len(),
        output.display()
    );
    if left > 0 {
        report += &format!(
            "\n{left} files of an earlier export stay there and are no longer in the manifest"
        );
    }
    Ok(report)
}

fn main() -> ExitCode {
    let request = match parse(std::env::args().skip(1)) {
        Ok(Some(request)) => request,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(problem) => {
            eprintln!("nu9ve-sound-export: {problem}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match export(&request) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("nu9ve-sound-export: {problem}");
            ExitCode::FAILURE
        }
    }
}
