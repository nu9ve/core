//! `speech_v1` (nu9ve-speech-v1): the models of this machine and speech to text, for all the apps. What is heavy goes
//! one at a time through a queue, whoever asks for it, and each thing is an action (nu9ve-action-v1) that the app
//! follows with `action_progress`. Methods of the `suite` engine, for apps; not MCP tools.
//!
//! - `model_local_state`: the models of the catalog and which ones are here.
//! - `model_install`, `model_remove`: their weights, only when a person asked for them.
//! - `transcribe`, `transcribe_result`: a recording of this machine to a nu9ve-transcript-v1 file.
//! - `action_progress`, `action_cancel`: of the actions above.
//!
//! And `model_choice_v1`, for any task and also for the models of the cloud:
//! - `model_options`: what this machine is, the models there are for a task, the one that is used and why.
//! - `model_prefer`: the one the person wants, kept as the setting `models.<task>` (nu9ve-settings-v1).

use nu9ve_engine::RpcError;
use nu9ve_progress::{End, Measure, Progress, Start, Store as Records};
use nu9ve_settings::Layer;
use nu9ve_speech::catalog::{Catalog, Model, Runner, Tried};
use nu9ve_speech::choice::{self, Choice, Here};
use nu9ve_speech::machine::{self, Machine};
use nu9ve_speech::store::Store;
use nu9ve_speech::{Cancel, Failure, audio, whisper};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

pub const CAPABILITIES: [&str; 3] = ["speech_v1", "action_progress_v1", "model_choice_v1"];
pub const METHODS: [&str; 9] = [
    "model_options",
    "model_prefer",
    "model_local_state",
    "model_install",
    "model_remove",
    "transcribe",
    "transcribe_result",
    "action_progress",
    "action_cancel",
];
const TASK: &str = "asr";
/// The tasks somebody can prefer a model for: the keys `models.<task>` of nu9ve-settings-v1 §4.
const TASKS: [&str; 2] = [TASK, "llm"];
/// In QA only: another catalog, another machine, and the program instead of the installed runner.
const CATALOG_OVERRIDE: &str = "NU9VE_MODELS_CATALOG";
const MACHINE_OVERRIDE: &str = "NU9VE_MACHINE";
const PROGRAM_OVERRIDE: &str = "NU9VE_WHISPER_CLI";

pub fn owns(method: &str) -> bool {
    METHODS.contains(&method)
}

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new("invalid_params", message)
}

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::new("internal_error", e.to_string())
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the person reads when an action fails (§6).
fn words(e: &Failure) -> &'static str {
    match e.code {
        "no_audio" => "No se encontró la grabación.",
        "bad_audio" => "No se pudo leer el audio de la grabación.",
        "download_failed" => "La descarga se cortó. Al reintentar sigue donde iba.",
        "download_mismatch" => "Lo que se bajó no es lo que dice el catálogo, y se borró.",
        "runner_failed" => "El programa que transcribe no pudo terminar.",
        _ => "No se pudo escribir en la carpeta de modelos.",
    }
}

/// The records of the actions, one file each, and beside them the transcripts.
struct Files {
    folder: PathBuf,
    /// The beat and the writer of a record never cross.
    one: Mutex<()>,
}

impl Files {
    fn at(&self, progress_id: &str, kind: &str) -> PathBuf {
        let name = &nu9ve_json::sha256_hex(progress_id.as_bytes())[..32];
        self.folder.join(format!("{name}.{kind}.json"))
    }

    fn read(&self, progress_id: &str) -> io::Result<Option<Value>> {
        match fs::read(self.at(progress_id, "action")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn write(&self, progress_id: &str, record: &Value) -> io::Result<()> {
        let path = self.at(progress_id, "action");
        nu9ve_fs::atomic_write(&path, record.to_string().as_bytes()).map_err(io::Error::other)
    }

    /// Closes the actions of an agent that is gone (`first`) and retires what finished a day ago.
    fn tidy(&self, first: bool) {
        let now = nu9ve_progress::now_utc();
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(record) = path
                .to_str()
                .filter(|p| p.ends_with(".action.json"))
                .and_then(|p| fs::read(p).ok())
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let Some(id) = record["progress_id"].as_str() else {
                continue;
            };
            if nu9ve_progress::expired(&record, &now, nu9ve_progress::KEEP_SECONDS) {
                let _ = fs::remove_file(self.at(id, "transcript"));
                let _ = fs::remove_file(&path);
            } else if first
                && let Some(closed) =
                    nu9ve_progress::close_abandoned(&record, &now, Some(false), None)
            {
                let _ = self.write(id, &closed);
            }
        }
    }
}

impl Records for Files {
    fn load(&self, progress_id: &str) -> io::Result<Option<Value>> {
        self.read(progress_id)
    }

    fn save(&self, progress_id: &str, record: &Value) -> io::Result<()> {
        let _one = held(&self.one);
        self.write(progress_id, record)
    }

    fn touch(&self, progress_id: &str, now: &str) -> io::Result<bool> {
        let _one = held(&self.one);
        match self.read(progress_id)? {
            Some(mut record) if nu9ve_progress::is_running(&record) => {
                if record["updated_at"].as_str().is_none_or(|at| at < now) {
                    record["updated_at"] = json!(now);
                    self.write(progress_id, &record)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

/// An action that waits or runs.
struct Active {
    cancel: Cancel,
    model: String,
    installs: bool,
}

struct Inner {
    folder: PathBuf,
    catalog: Catalog,
    store: Store,
    records: Arc<Files>,
    active: Mutex<HashMap<String, Active>>,
    machine: Machine,
    /// Of nu9ve-settings-v1. `None`: nobody can prefer a model here.
    settings: Option<PathBuf>,
}

/// Who asks: a preference may be of an app, of a profile or of the machine, and of a language.
#[derive(Clone, Default)]
struct Who {
    app: Option<String>,
    profile: Option<String>,
    language: Option<String>,
}

/// What the person prefers, and which layer says it.
#[derive(Clone)]
struct Preference {
    model: String,
    layer: &'static str,
}

/// The most specific layer that says a model for a task, first for its language.
fn preferred(settings: &Path, task: &str, who: &Who) -> Option<Preference> {
    let app = who.app.as_deref().unwrap_or("suite");
    let read = nu9ve_settings::read_layers(settings, app, who.profile.as_deref());
    let layers: Vec<_> = read.iter().map(|(l, _, r)| (*l, &r.entries)).collect();
    // `es-MX` and then `es`.
    let language = who.language.as_deref();
    let own = language.and_then(|l| l.split('-').next());
    let mut qualifiers: Vec<&str> = language.into_iter().chain(own).collect();
    qualifiers.dedup();
    let found = nu9ve_settings::resolve(&layers, &format!("models.{task}"), &qualifiers)?;
    Some(Preference {
        model: found.value.as_str()?.to_owned(),
        layer: found.layer.as_str(),
    })
}

/// The language model the person prefers, for a `model_call` that names none.
pub fn preferred_llm(agent_dir: &Path, app: Option<&str>, profile: Option<&str>) -> Option<String> {
    let who = Who {
        app: app.map(str::to_owned),
        profile: profile.map(str::to_owned),
        language: None,
    };
    Some(preferred(&settings_dir(agent_dir)?, "llm", &who)?.model)
}

/// How fast a model has gone on this machine, over all it has heard.
const MEASURED: &str = "measured.json";

type Job = Box<dyn FnOnce() + Send>;

/// Where the preferences are. In QA, never those of the person.
fn settings_dir(agent_dir: &Path) -> Option<PathBuf> {
    if super::qa() && std::env::var_os("NU9VE_SETTINGS_DIR").is_none() {
        return Some(agent_dir.join("settings"));
    }
    nu9ve_settings::directory(None)
}

pub struct Service {
    agent_dir: PathBuf,
    inner: Arc<Inner>,
    /// One transcription at a time: each model takes from hundreds of megabytes to gigabytes of memory.
    heavy: Mutex<mpsc::Sender<Job>>,
    downloads: Mutex<mpsc::Sender<Job>>,
}

fn queue(name: &str) -> io::Result<Mutex<mpsc::Sender<Job>>> {
    let (sender, jobs) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            for job in jobs {
                // One that breaks does not take the queue with it; its record stops beating.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                    super::serve::log("speech: an action broke");
                }
            }
        })?;
    Ok(Mutex::new(sender))
}

fn args_only(args: &Map<String, Value>, known: &[&str]) -> Result<(), RpcError> {
    match args.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(invalid(format!("No conozco {k}."))),
        None => Ok(()),
    }
}

fn text<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, RpcError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.is_empty() && !s.contains('\0') => Ok(Some(s)),
        Some(_) => Err(invalid(format!("{key} es texto."))),
    }
}

fn progress_id(args: &Map<String, Value>) -> Result<&str, RpcError> {
    text(args, "progress_id")?
        .filter(|id| nu9ve_progress::valid_id(id))
        .ok_or_else(|| invalid("progress_id no es válido."))
}

/// BCP 47, as far as it matters here.
fn is_language(tag: &str) -> bool {
    let mut parts = tag.split('-');
    parts
        .next()
        .is_some_and(|p| (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase()))
        && tag.len() <= 35
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn task(args: &Map<String, Value>) -> Result<&'static str, RpcError> {
    let asked = text(args, "task")?.unwrap_or(TASK);
    let known = TASKS.into_iter().find(|t| *t == asked);
    known.ok_or_else(|| invalid(format!("task es {}.", TASKS.join(" o "))))
}

fn who(args: &Map<String, Value>) -> Result<Who, RpcError> {
    let of = |key| text(args, key).map(|t| t.map(str::to_owned));
    let who = Who {
        app: of("app")?,
        profile: of("profile_id")?,
        language: of("language")?,
    };
    if who.language.as_deref().is_some_and(|l| !is_language(l)) {
        return Err(invalid("language es un idioma, como es o es-MX."));
    }
    if who
        .app
        .as_deref()
        .is_some_and(|a| !nu9ve_settings::is_app(a))
    {
        return Err(invalid("app no es válida."));
    }
    let profile = who.profile.as_deref();
    if profile.is_some_and(|p| !nu9ve_settings::is_profile_id(p)) {
        return Err(invalid("profile_id no es válido."));
    }
    Ok(who)
}

impl Inner {
    /// The program of a runner: the one of the catalog, or on a system it has no build for, the one the person
    /// installed with Homebrew.
    fn program(&self, runner: &Runner) -> Option<PathBuf> {
        if super::qa()
            && let Some(path) = std::env::var_os(PROGRAM_OVERRIDE)
        {
            return Some(path.into());
        }
        match &runner.item {
            Some(item) => self.store.program(item, &runner.program),
            None => ["/opt/homebrew/bin", "/usr/local/bin"]
                .iter()
                .map(|folder| Path::new(folder).join(&runner.program))
                .find(|p| p.is_file()),
        }
    }

    fn runner(&self, model: &Model) -> Result<&Runner, RpcError> {
        self.catalog
            .runner(&model.runner)
            .ok_or_else(|| internal("the catalog has no such runner"))
    }

    /// Ready to work: its weights and its program.
    fn ready(&self, model: &Model) -> Option<(PathBuf, PathBuf)> {
        let weights = self.store.installed(&model.item)?;
        let program = self.program(self.catalog.runner(&model.runner)?)?;
        Some((program, weights.join(&model.item.files[0].path)))
    }

    /// What is still to download for a model.
    fn missing(&self, model: &Model) -> Vec<nu9ve_speech::catalog::Item> {
        let runner = self
            .catalog
            .runner(&model.runner)
            .filter(|r| self.program(r).is_none())
            .and_then(|r| r.item.clone());
        let weights = self
            .store
            .installed(&model.item)
            .is_none()
            .then(|| model.item.clone());
        runner.into_iter().chain(weights).collect()
    }

    fn here(&self, model: &Model) -> Here {
        Here {
            supported: self
                .catalog
                .runner(&model.runner)
                .is_some_and(|r| r.item.is_some() || self.program(r).is_some()),
            installed: self.ready(model).is_some(),
            download_bytes: self.missing(model).iter().map(|i| i.bytes()).sum(),
            disk_free: machine::disk_free(self.store.root()),
        }
    }

    fn preference(&self, task: &str, who: &Who) -> Option<Preference> {
        preferred(self.settings.as_deref()?, task, who)
    }

    fn choose(&self, task: &str, who: &Who, preference: Option<&Preference>) -> Choice<'_> {
        choice::choose(
            &self.catalog,
            task,
            who.language.as_deref(),
            &self.machine,
            preference.map(|p| p.model.as_str()),
            |m| self.here(m),
        )
    }

    fn measured(&self) -> Value {
        fs::read(self.folder.join(MEASURED))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    /// Adds one transcription to what is known of a model here. Only one runs at a time, so nobody else writes.
    fn measure(&self, model: &Model, audio: f64, work: Duration) {
        let mut all = self.measured();
        let row = &mut all[measured_key(model)];
        let sum =
            |old: &Value, new: f64| ((old.as_f64().unwrap_or(0.0) + new) * 10.0).round() / 10.0;
        *row = json!({
            "runs": row["runs"].as_u64().unwrap_or(0) + 1,
            "audio_seconds": sum(&row["audio_seconds"], audio),
            "work_seconds": sum(&row["work_seconds"], work.as_secs_f64()),
        });
        let path = self.folder.join(MEASURED);
        if let Err(e) = nu9ve_fs::atomic_write(&path, all.to_string().as_bytes()) {
            super::serve::log(&format!("speech: not measured: {e}"));
        }
    }

    fn state(&self, who: &Who) -> Value {
        let preference = self.preference(TASK, who);
        let choice = self.choose(TASK, who, preference.as_ref());
        let default = choice.chosen.map(|(m, _)| m.item.id.clone());
        let recommended = choice.recommended.map(|m| &m.item.id);
        let measured = self.measured();
        let installing: HashMap<String, String> = held(&self.active)
            .iter()
            .filter(|(_, a)| a.installs)
            .map(|(id, a)| (a.model.clone(), id.clone()))
            .collect();
        let models: Vec<Value> = self
            .catalog
            .models
            .iter()
            .map(|m| {
                let id = &m.item.id;
                let here = self.here(m);
                let state = if installing.contains_key(id) {
                    "installing"
                } else if here.installed {
                    "installed"
                } else {
                    "missing"
                };
                json!({
                    "id": id, "task": m.task, "title": m.title, "revision": m.item.revision, "license": m.license,
                    "commercial": m.commercial, "languages": m.languages, "bytes": m.item.bytes(),
                    "memory_bytes": m.memory_bytes, "default": default.as_ref() == Some(id), "supported": here.supported,
                    "state": state, "download_bytes": here.download_bytes,
                    "progress_id": installing.get(id), "recommended": recommended == Some(id),
                    "fit": choice::fit(m, &self.machine, here).as_str(), "tried": tried(&m.tried),
                    "measured": measured[measured_key(m)],
                })
            })
            .collect();
        json!({"models": models, "folder": self.store.root(), "machine": self.machine.to_json()})
    }

    /// Everything a person needs to choose the model of a task.
    fn options(&self, agent_dir: &Path, task: &str, who: &Who) -> Value {
        let preference = self.preference(task, who);
        let choice = self.choose(task, who, preference.as_ref());
        let mut problem = choice.preference_problem;
        let mut chosen = choice.chosen.map(|(m, source)| {
            json!({"model": m.item.id, "title": m.title, "runs": "local", "source": source.as_str()})
        });
        // A cloud model is known by its provider, not by this catalog: a new one can be preferred the day it is out.
        if let Some(p) = preference
            .as_ref()
            .filter(|p| self.catalog.model(&p.model).is_none())
            .filter(|p| cloud_ok(task, &p.model))
        {
            let known = self.catalog.cloud.iter().find(|c| c.id == p.model);
            problem = None;
            chosen = Some(
                json!({"model": p.model, "title": known.map_or(&p.model, |c| &c.title), "runs": "cloud",
                                 "source": "preference"}),
            );
        }
        let mut models: Vec<Value> = self.state(who)["models"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter(|m| m["task"] == task)
            .map(|m| {
                m["runs"] = "local".into();
                m.take()
            })
            .collect();
        for c in self.catalog.cloud.iter().filter(|c| c.task == task) {
            models.push(json!({"id": c.id, "task": c.task, "title": c.title, "runs": "cloud", "provider": c.provider,
                "ready": super::models::has_key(agent_dir, &c.provider), "tried": tried(&c.tried)}));
        }
        let candidates: Vec<Value> = self
            .catalog
            .candidates
            .iter()
            .filter(|c| c.task == task)
            .map(|c| {
                json!({"id": c.id, "title": c.title, "runs": c.runs, "license": c.license, "commercial": c.commercial,
                       "languages": c.languages, "source": c.source, "why": c.why, "checked_at": c.checked_at})
            })
            .collect();
        json!({"task": task, "machine": self.machine.to_json(), "chosen": chosen,
               "recommended": choice.recommended.map(|m| &m.item.id),
               "preference": preference.map(|p| json!({"model": p.model, "layer": p.layer, "problem": problem})),
               "models": models, "candidates": candidates})
    }

    fn install(
        &self,
        model: &Model,
        cancel: &Cancel,
        progress: &mut Progress<Files>,
    ) -> Result<String, Failure> {
        let missing = self.missing(model);
        let total: u64 = missing.iter().map(|i| i.bytes()).sum();
        let mut before = 0;
        for item in &missing {
            cancel.check()?;
            self.store.install(item, cancel, &mut |now| {
                measure(progress, "copying", before + now, total);
            })?;
            before += item.bytes();
        }
        Ok(format!("{} quedó instalado.", model.title))
    }

    fn transcribe(
        &self,
        asked: &Asked,
        cancel: &Cancel,
        progress: &mut Progress<Files>,
    ) -> Result<String, Failure> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        cancel.check()?;
        let kept = |e: io::Error| Failure::new("store_failed", e.to_string());
        let (program, weights) = self
            .ready(&asked.model)
            .ok_or_else(|| Failure::new("runner_failed", "the model is gone"))?;
        let name = format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let work = Work(self.folder.join("work").join(name));
        fs::create_dir_all(&work.0).map_err(kept)?;
        let duration = audio::prepare(&asked.audio, &whisper::input(&work.0), cancel)?;
        measure(progress, "analyzing", 0, 100);
        let request = whisper::Request {
            program: &program,
            weights: &weights,
            model: &asked.model.item.id,
            revision: &asked.model.item.revision,
            folder: &work.0,
            duration,
            language: asked.language.as_deref(),
        };
        let began = Instant::now();
        let transcript = whisper::transcribe(&request, cancel, &mut |done| {
            measure(progress, "analyzing", done.into(), 100);
        })?;
        self.measure(&asked.model, duration, began.elapsed());
        nu9ve_fs::atomic_write(
            &self.records.at(&asked.progress_id, "transcript"),
            transcript.to_string().as_bytes(),
        )
        .map_err(|e| Failure::new("store_failed", e.to_string()))?;
        let count = transcript["words"].as_array().map_or(0, Vec::len);
        Ok(match count {
            0 => "No se oyó a nadie hablar.".into(),
            1 => "1 palabra transcrita.".into(),
            n => format!("{n} palabras transcritas."),
        })
    }
}

fn measured_key(model: &Model) -> String {
    format!("{}@{}", model.item.id, model.item.revision)
}

fn tried(all: &[Tried]) -> Vec<Value> {
    all.iter()
        .map(|t| json!({"what": t.what, "os": t.os, "arch": t.arch, "at": t.at}))
        .collect()
}

/// Whether a model that is not of this machine can be asked for by its name.
fn cloud_ok(task: &str, model: &str) -> bool {
    task == "llm" && nu9ve_models::openrouter::model_allowed(model)
}

/// The folder of one transcription, which holds its audio: it goes with it.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Asked {
    progress_id: String,
    audio: PathBuf,
    model: Model,
    language: Option<String>,
}

fn measure(progress: &mut Progress<Files>, stage: &str, done: u64, total: u64) {
    let measure = Measure {
        done,
        total: Some(total),
        stage: Some(stage.into()),
        ..Measure::default()
    };
    if let Err(e) = progress.report(measure, false) {
        super::serve::log(&format!("speech progress: {e}"));
    }
}

impl Service {
    /// `None`, said in the log, when this machine has no folder for the models.
    pub fn start(agent_dir: &Path) -> Option<Self> {
        let catalog = match std::env::var_os(CATALOG_OVERRIDE).filter(|_| super::qa()) {
            None => Ok(Catalog::built_in()),
            Some(path) => fs::read(path)
                .map_err(|e| Failure::new("bad_catalog", e.to_string()))
                .and_then(|b| Catalog::parse(&b)),
        };
        let root = if super::qa() && std::env::var_os("NU9VE_MODELS_DIR").is_none() {
            Some(agent_dir.join("models"))
        } else {
            nu9ve_speech::store::default_root()
        };
        let folder = agent_dir.join("speech");
        let started = catalog.map_err(io::Error::other).and_then(|catalog| {
            let root = root.ok_or_else(|| io::Error::other("no folder for the models"))?;
            let records = Files {
                folder: folder.join("actions"),
                one: Mutex::new(()),
            };
            fs::create_dir_all(&records.folder)?;
            // The audio of a transcription that an agent left halfway.
            let _ = fs::remove_dir_all(folder.join("work"));
            records.tidy(true);
            let machine = std::env::var_os(MACHINE_OVERRIDE)
                .filter(|_| super::qa())
                .and_then(|path| serde_json::from_slice(&fs::read(path).ok()?).ok())
                .and_then(|v| Machine::from_json(&v))
                .unwrap_or_else(Machine::detect);
            Ok(Self {
                agent_dir: agent_dir.to_owned(),
                inner: Arc::new(Inner {
                    machine,
                    settings: settings_dir(agent_dir),
                    folder,
                    catalog,
                    store: Store::new(root),
                    records: Arc::new(records),
                    active: Mutex::default(),
                }),
                heavy: queue("speech")?,
                downloads: queue("model downloads")?,
            })
        });
        started
            .map_err(|e| super::serve::log(&format!("no speech: {e}")))
            .ok()
    }

    /// Cancels everything and waits a little for its programs to end: the agent stops.
    pub fn stop(&self) {
        for active in held(&self.inner.active).values() {
            active.cancel.cancel();
        }
        let until = Instant::now() + Duration::from_secs(3);
        while !held(&self.inner.active).is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn method(&self, method: &str, args: &Map<String, Value>) -> Result<Value, RpcError> {
        match method {
            "model_local_state" => {
                args_only(args, &["language", "app", "profile_id"])?;
                Ok(self.inner.state(&who(args)?))
            }
            "model_options" => {
                args_only(args, &["task", "language", "app", "profile_id"])?;
                Ok(self
                    .inner
                    .options(&self.agent_dir, task(args)?, &who(args)?))
            }
            "model_prefer" => self.model_prefer(args),
            "model_install" => self.model_install(args),
            "model_remove" => self.model_remove(args),
            "transcribe" => self.transcribe(args),
            "transcribe_result" => self.transcribe_result(args),
            "action_progress" => {
                args_only(args, &["progress_id"])?;
                let id = progress_id(args)?;
                let record = self.inner.records.read(id).map_err(internal)?;
                Ok(record.unwrap_or_else(|| nu9ve_progress::unknown(id)))
            }
            "action_cancel" => {
                args_only(args, &["progress_id"])?;
                let id = progress_id(args)?;
                let active = held(&self.inner.active);
                let found = active.get(id);
                if let Some(active) = found {
                    active.cancel.cancel();
                }
                Ok(json!({"cancelled": found.is_some()}))
            }
            _ => Err(RpcError::new("unknown_method", "No hay ese método.")),
        }
    }

    /// The one that is named, or the one this machine uses.
    fn model(&self, id: Option<&str>, who: &Who) -> Result<Model, RpcError> {
        match id {
            Some(id) => self.inner.catalog.model(id),
            None => {
                let preference = self.inner.preference(TASK, who);
                let choice = self.inner.choose(TASK, who, preference.as_ref());
                choice.chosen.map(|(m, _)| m)
            }
        }
        .cloned()
        .ok_or_else(|| RpcError::new("model_unknown", "Ese modelo no está en el catálogo."))
    }

    fn model_prefer(&self, args: &Map<String, Value>) -> Result<Value, RpcError> {
        args_only(args, &["task", "model", "language", "app", "profile_id"])?;
        let (task, who) = (task(args)?, who(args)?);
        let model = match args.get("model") {
            None => return Err(invalid("Falta model; null quita la preferencia.")),
            Some(_) => text(args, "model")?,
        };
        if let Some(model) = model {
            match self.inner.catalog.model(model) {
                Some(m) if m.task == task => {}
                None if cloud_ok(task, model) => {}
                _ => {
                    return Err(RpcError::new(
                        "model_unknown",
                        "Ese modelo no sirve para esa tarea o no está en el catálogo.",
                    ));
                }
            }
        }
        let layer = match (&who.app, &who.profile) {
            (None, None) => Layer::Machine,
            (Some(_), None) => Layer::App,
            (None, Some(_)) => Layer::Profile,
            (Some(_), Some(_)) => Layer::ProfileApp,
        };
        let app = who.app.as_deref().unwrap_or("suite");
        let (Some(root), Some(file)) = (
            &self.inner.settings,
            nu9ve_settings::layer_file(layer, app, who.profile.as_deref()),
        ) else {
            return Err(internal("no folder for the settings"));
        };
        let key = match &who.language {
            None => format!("models.{task}"),
            Some(language) => format!("models.{task}@{language}"),
        };
        let change = Map::from_iter([(key, json!(model))]);
        nu9ve_settings::write(root, &file, &change).map_err(internal)?;
        Ok(self.inner.options(&self.agent_dir, task, &who))
    }

    /// Opens the action and leaves its work in a queue.
    fn begin(
        &self,
        queue: &Mutex<mpsc::Sender<Job>>,
        id: &str,
        start: &Start,
        model: &str,
        work: impl FnOnce(&Inner, &Cancel, &mut Progress<Files>) -> Result<String, Failure>
        + Send
        + 'static,
    ) -> Result<(), RpcError> {
        let cancel = Cancel::default();
        let running = || RpcError::new("action_running", "Esa acción ya está en curso.");
        {
            let mut active = held(&self.inner.active);
            if active.contains_key(id) {
                return Err(running());
            }
            active.insert(
                id.to_owned(),
                Active {
                    cancel: cancel.clone(),
                    model: model.to_owned(),
                    installs: start.action == INSTALL,
                },
            );
        }
        let inner = self.inner.clone();
        // It leaves the list on every way out, also if it breaks.
        let mut listed = Listed(inner.clone(), Some(id.to_owned()));
        self.inner.records.tidy(false);
        let _ = fs::remove_file(self.inner.records.at(id, "transcript"));
        let mut progress =
            Progress::open(self.inner.records.clone(), start, Some(false)).map_err(internal)?;
        let job = move || {
            let done = work(&inner, &cancel, &mut progress);
            let end = match &done {
                Ok(summary) => End::Complete {
                    summary,
                    warnings: vec![],
                    receipt: None,
                },
                Err(e) if e.code == "cancelled" => End::Cancelled {
                    summary: None,
                    resumable: true,
                },
                Err(e) => {
                    super::serve::log(&format!("speech: {e}"));
                    End::Failed {
                        code: e.code,
                        message: words(e),
                        resumable: e.code == "download_failed",
                        summary: None,
                    }
                }
            };
            // Ended and out of the list at once: who reads that it ended can ask for the same again.
            let mut active = held(&inner.active);
            if let Err(e) = progress.finish(&end) {
                super::serve::log(&format!("speech progress: {e}"));
            }
            if let Some(id) = listed.1.take() {
                active.remove(&id);
            }
        };
        held(queue)
            .send(Box::new(job))
            .map_err(|_| internal("the queue is gone"))
    }

    fn model_install(&self, args: &Map<String, Value>) -> Result<Value, RpcError> {
        args_only(
            args,
            &["model", "progress_id", "language", "app", "profile_id"],
        )?;
        let id = progress_id(args)?;
        let model = self.model(text(args, "model")?, &who(args)?)?;
        let runner = self.inner.runner(&model)?;
        if runner.item.is_none() && self.inner.program(runner).is_none() {
            return Err(RpcError::new(
                "runner_missing",
                format!(
                    "Falta {}, que en este sistema se instala aparte.",
                    runner.title
                ),
            ));
        }
        // Two apps may ask for it at once: one download.
        if let Some((_, other)) = held(&self.inner.active)
            .iter()
            .map(|(id, a)| (a, id))
            .find(|(a, _)| a.installs && a.model == model.item.id)
        {
            return Ok(json!({"progress_id": other, "model": model.item.id}));
        }
        let total = self.inner.missing(&model).iter().map(|i| i.bytes()).sum();
        let start = Start {
            cancellable: true,
            overall_total: Some(total),
            label: Some(&model.title),
            ..Start::new(id, INSTALL, "preparing", "bytes")
        };
        let of = model.clone();
        self.begin(
            &self.downloads,
            id,
            &start,
            &model.item.id,
            move |inner, cancel, progress| inner.install(&of, cancel, progress),
        )?;
        Ok(json!({"progress_id": id, "model": model.item.id}))
    }

    fn model_remove(&self, args: &Map<String, Value>) -> Result<Value, RpcError> {
        args_only(args, &["model"])?;
        let id = text(args, "model")?.ok_or_else(|| invalid("Falta model."))?;
        let model = self.model(Some(id), &Who::default())?;
        let active = held(&self.inner.active);
        if active.values().any(|a| a.model == id) {
            return Err(RpcError::new(
                "action_running",
                "Ese modelo se está usando o instalando.",
            ));
        }
        let failed = |e: Failure| RpcError::new(e.code, words(&e));
        let removed = self.inner.store.remove(&model.item).map_err(failed)?;
        self.inner
            .store
            .forget_partial(&model.item)
            .map_err(failed)?;
        Ok(json!({"removed": removed}))
    }

    fn transcribe(&self, args: &Map<String, Value>) -> Result<Value, RpcError> {
        args_only(
            args,
            &[
                "progress_id",
                "audio",
                "model",
                "language",
                "app",
                "profile_id",
            ],
        )?;
        let id = progress_id(args)?;
        let audio = PathBuf::from(text(args, "audio")?.ok_or_else(|| invalid("Falta audio."))?);
        if !audio.is_absolute() {
            return Err(invalid("audio es una ruta absoluta."));
        }
        let who = who(args)?;
        let language = who.language.clone();
        let model = self.model(text(args, "model")?, &who)?;
        if model.task != TASK {
            return Err(invalid("Ese modelo no transcribe."));
        }
        if !audio.is_file() {
            return Err(RpcError::new("no_audio", "No se encontró la grabación."));
        }
        if self.inner.ready(&model).is_none() {
            return Err(RpcError::new(
                "model_missing",
                format!("{} no está instalado.", model.title),
            ));
        }
        let (name, title) = (model.item.id.clone(), model.title.clone());
        let start = Start {
            cancellable: true,
            label: Some(&title),
            ..Start::new(id, TRANSCRIBE, "preparing", "work")
        };
        let asked = Asked {
            progress_id: id.to_owned(),
            audio,
            model,
            language,
        };
        self.begin(
            &self.heavy,
            id,
            &start,
            &name,
            move |inner, cancel, progress| inner.transcribe(&asked, cancel, progress),
        )?;
        Ok(json!({"progress_id": id, "model": name}))
    }

    /// Where it is, not the text: hours of talk do not fit in one message.
    fn transcribe_result(&self, args: &Map<String, Value>) -> Result<Value, RpcError> {
        args_only(args, &["progress_id"])?;
        let id = progress_id(args)?;
        let path = self.inner.records.at(id, "transcript");
        let record = self.inner.records.read(id).map_err(internal)?;
        if record
            .as_ref()
            .is_none_or(|r| r["state"] != "complete" || r["action"] != TRANSCRIBE)
        {
            return Err(RpcError::new(
                "not_found",
                "Esa acción no tiene una transcripción terminada.",
            ));
        }
        let bytes = fs::read(&path).map_err(internal)?;
        Ok(json!({"path": path, "bytes": bytes.len(), "sha256": nu9ve_json::sha256_hex(&bytes)}))
    }
}

const INSTALL: &str = "model_install";
const TRANSCRIBE: &str = "transcribe";

/// The place of an action in the list, given back on every way out.
struct Listed(Arc<Inner>, Option<String>);

impl Drop for Listed {
    fn drop(&mut self) {
        if let Some(id) = self.1.take() {
            held(&self.0.active).remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        assert!(
            ["es", "es-MX", "zh-Hant-TW", "yue"]
                .iter()
                .all(|l| is_language(l))
        );
        assert!(
            !["", "ES", "español", "es-", "-", "es_MX"]
                .iter()
                .any(|l| is_language(l))
        );
        assert!(nu9ve_progress::valid_action(INSTALL) && nu9ve_progress::valid_action(TRANSCRIBE));
    }
}
