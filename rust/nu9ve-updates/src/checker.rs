use crate::{Answer, AvailableRelease, ReleaseVersion};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CHECK_INTERVAL: f64 = 24.0 * 3600.0;
pub const RETRY_INTERVAL: f64 = 3600.0;
pub const LATER_INTERVAL: f64 = 3.0 * 24.0 * 3600.0;

/// Unix seconds, the time of everything here.
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// What the machine remembers between launches (§4).
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub automatic: bool,
    pub last_check: Option<f64>,
    pub found: Option<AvailableRelease>,
    pub skipped: Option<String>,
    pub later_until: Option<f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            automatic: true,
            last_check: None,
            found: None,
            skipped: None,
            later_until: None,
        }
    }
}

impl State {
    /// The file, the same one that Swift and C# write. What cannot be read starts from zero.
    pub fn parse(text: &[u8]) -> Self {
        Self::read(text).unwrap_or_default()
    }

    fn read(text: &[u8]) -> Option<Self> {
        let o: Map<String, Value> = serde_json::from_slice(text).ok()?;
        // A key of another type spoils the file; one that is missing or `null` does not.
        fn field<T>(
            o: &Map<String, Value>,
            key: &str,
            read: impl Fn(&Value) -> Option<T>,
        ) -> Option<Option<T>> {
            match o.get(key) {
                None | Some(Value::Null) => Some(None),
                Some(value) => read(value).map(Some),
            }
        }
        let text = |v: &Value| v.as_str().map(str::to_owned);
        Some(Self {
            automatic: field(&o, "automatic", Value::as_bool)?.unwrap_or(true),
            last_check: field(&o, "last_check", Value::as_f64)?,
            found: field(&o, "found", |v| {
                Some(AvailableRelease {
                    version: text(&v["version"])?,
                    build_date: text(&v["build_date"])?,
                })
            })?,
            skipped: field(&o, "skipped", text)?,
            later_until: field(&o, "later_until", Value::as_f64)?,
        })
    }

    pub fn to_json(&self) -> String {
        let mut o = Map::new();
        o.insert("automatic".into(), json!(self.automatic));
        if let Some(found) = &self.found {
            o.insert(
                "found".into(),
                json!({"build_date": found.build_date, "version": found.version}),
            );
        }
        if let Some(last) = self.last_check {
            o.insert("last_check".into(), json!(last));
        }
        if let Some(until) = self.later_until {
            o.insert("later_until".into(), json!(until));
        }
        if let Some(skipped) = &self.skipped {
            o.insert("skipped".into(), json!(skipped));
        }
        Value::Object(o).to_string()
    }

    /// The release found, when it is newer than the installed version.
    pub fn available(&self, installed: &str) -> Option<&AvailableRelease> {
        let found = self.found.as_ref()?;
        (ReleaseVersion::parse(&found.version)? > ReleaseVersion::parse(installed)?)
            .then_some(found)
    }

    /// The release the window should announce now: not a skipped one, nor one put off until later.
    pub fn notice(&self, installed: &str, now: f64) -> Option<&AvailableRelease> {
        let release = self.available(installed)?;
        let skipped = self.skipped.as_deref().and_then(ReleaseVersion::parse);
        if skipped.is_some_and(|skipped| ReleaseVersion::parse(&release.version) <= Some(skipped)) {
            return None;
        }
        // A wait longer than the one given comes from a clock that was wrong.
        let waits = self
            .later_until
            .is_some_and(|until| now < until && until - now <= LATER_INTERVAL);
        (!waits).then_some(release)
    }

    /// Whether a day went by since the last check that answered. A check in the future comes from a wrong clock.
    pub fn is_due(&self, now: f64) -> bool {
        self.last_check
            .is_none_or(|last| now < last || now - last >= CHECK_INTERVAL)
    }
}

/// Decides when to ask and when to say it (§3, §4). It never asks by itself nor downloads anything: the app calls its
/// feed between `start_if_due` (or a click of the person) and [`Checker::finish`], in a thread and without a lock.
#[derive(Debug)]
pub struct Checker {
    installed: String,
    file: Option<PathBuf>,
    asks_alone: bool,
    last_attempt: Option<f64>,
    state: State,
}

impl Checker {
    /// `file` keeps the state, in the app's own folder (None: only in memory). With `automatic` false, as in a QA copy,
    /// it only asks when the person does.
    pub fn new(installed: &str, file: Option<PathBuf>, automatic: bool) -> Self {
        let held = file.as_ref().and_then(|file| std::fs::read(file).ok());
        Self {
            installed: installed.to_owned(),
            file,
            asks_alone: automatic,
            last_attempt: None,
            state: held.map(|text| State::parse(&text)).unwrap_or_default(),
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// What the window announces now; None almost always.
    pub fn notice(&self, now: f64) -> Option<&AvailableRelease> {
        self.state.notice(&self.installed, now)
    }

    /// The newer release known, also when it was skipped or put off: for About and the menu.
    pub fn available(&self) -> Option<&AvailableRelease> {
        self.state.available(&self.installed)
    }

    /// At launch and each time the app comes back to the front: true if it is time to ask, and then it counts as an
    /// attempt. A check the person asked for does not go through here.
    pub fn start_if_due(&mut self, now: f64) -> bool {
        let waits = self
            .last_attempt
            .is_some_and(|last| now >= last && now - last < RETRY_INTERVAL);
        let asks = self.asks_alone && self.state.automatic && self.state.is_due(now) && !waits;
        if asks {
            self.last_attempt = Some(now);
        }
        asks
    }

    /// What the feed answered. A failure changes nothing. To the person who asked: [`Checker::available`] says whether
    /// there is one, and `Answer::Failed`, that it could not be known.
    pub fn finish(&mut self, answer: &Answer, now: f64) {
        if let Answer::Newest(release) = answer {
            self.change(|state| {
                if state.found != *release {
                    state.later_until = None;
                }
                state.found.clone_from(release);
                state.last_check = Some(now);
            });
        }
    }

    /// The setting: whether to ask alone. What was found stays.
    pub fn set_automatic(&mut self, automatic: bool) {
        self.change(|state| state.automatic = automatic);
    }

    /// «Después»: the notice comes back in three days.
    pub fn later(&mut self, now: f64) {
        self.change(|state| state.later_until = Some(now + LATER_INTERVAL));
    }

    /// «Omitir esta versión»: no notice until there is a greater one.
    pub fn skip(&mut self) {
        if let Some(version) = self.available().map(|release| release.version.clone()) {
            self.change(|state| state.skipped = Some(version));
        }
    }

    fn change(&mut self, edit: impl FnOnce(&mut State)) {
        let held = self.state.clone();
        edit(&mut self.state);
        if held == self.state {
            return;
        }
        if let Some(file) = &self.file {
            // Losing it only means asking again.
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = nu9ve_fs::atomic_write(file, self.state.to_json().as_bytes());
        }
    }
}
