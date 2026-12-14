//! Settings in cascade (nu9ve-settings-v1): a key can say something in a clip, a project, a profile, an app or
//! the machine; the most specific layer that says it wins, and the answer says which one.
//!
//! The pure rules (§1 files, §2 a layer and resolving, §3 keys, §4 the catalog) follow
//! `scripts/settings-examples.py`, the reference, case by case. [`read_layers`] and [`write`] do the file work.

mod files;

pub use files::{WriteError, read_layers, write};

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub const CONTRACT: &str = "nu9ve-settings/1";
/// §2.1: a layer file is read up to this size.
pub const MAX_FILE: usize = 256 * 1024;
/// §2.1: entries in one layer.
pub const MAX_VALUES: usize = 1024;
/// §3: a key with its qualifier, in bytes.
pub const MAX_KEY: usize = 128;

/// §2: the layers, most specific first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Layer {
    Clip,
    Project,
    ProfileApp,
    Profile,
    App,
    Machine,
    Default,
}

impl Layer {
    pub const ALL: [Layer; 7] = [
        Layer::Clip,
        Layer::Project,
        Layer::ProfileApp,
        Layer::Profile,
        Layer::App,
        Layer::Machine,
        Layer::Default,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Layer::Clip => "clip",
            Layer::Project => "project",
            Layer::ProfileApp => "profile_app",
            Layer::Profile => "profile",
            Layer::App => "app",
            Layer::Machine => "machine",
            Layer::Default => "default",
        }
    }

    pub fn parse(name: &str) -> Option<Layer> {
        Layer::ALL.into_iter().find(|l| l.as_str() == name)
    }
}

/// §4: the type of a catalog key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A BCP 47 tag or `auto`.
    Language,
    /// 1 to `max` code points without control characters.
    Text { max: usize },
}

/// §4: one key of the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogKey {
    pub key: &'static str,
    pub kind: Kind,
    pub default: Option<&'static str>,
}

/// §4, in key order.
pub const CATALOG: [CatalogKey; 3] = [
    CatalogKey {
        key: "models.asr",
        kind: Kind::Text { max: 256 },
        default: None,
    },
    CatalogKey {
        key: "models.llm",
        kind: Kind::Text { max: 256 },
        default: None,
    },
    CatalogKey {
        key: "speech.language",
        kind: Kind::Language,
        default: Some("es"),
    },
];

pub fn catalog(key: &str) -> Option<&'static CatalogKey> {
    CATALOG.iter().find(|c| c.key == key)
}

// --- §1 the folder ---------------------------------------------------------------------------------------

/// §1, for a platform: `NU9VE_SETTINGS_DIR` (absolute) or the folder under the user's (or the QA root's)
/// application data. `None` means there is no folder: a relative override disables it.
pub fn directory_for(
    windows: bool,
    env: &dyn Fn(&str) -> Option<String>,
    qa_root: Option<&str>,
) -> Option<PathBuf> {
    if let Some(over) = env("NU9VE_SETTINGS_DIR") {
        let absolute = if windows {
            let b = over.as_bytes();
            b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
        } else {
            over.starts_with('/')
        };
        return absolute.then(|| PathBuf::from(over));
    }
    if windows {
        let base = match qa_root {
            Some(root) => format!("{root}\\AppData\\Local"),
            None => env("LOCALAPPDATA")?,
        };
        Some(PathBuf::from(format!("{base}\\nu9ve\\settings")))
    } else {
        let home = qa_root.map(str::to_owned).or_else(|| env("HOME"))?;
        Some(PathBuf::from(format!(
            "{home}/Library/Application Support/nu9ve/settings"
        )))
    }
}

/// §1 on this system, from the process environment.
pub fn directory(qa_root: Option<&std::path::Path>) -> Option<PathBuf> {
    let root = qa_root.map(|p| p.to_string_lossy().into_owned());
    directory_for(cfg!(windows), &|k| std::env::var(k).ok(), root.as_deref())
}

fn name_ok(name: &str, first_digit: bool) -> bool {
    let b = name.as_bytes();
    (1..=32).contains(&b.len())
        && (b[0].is_ascii_lowercase() || (first_digit && b[0].is_ascii_digit()))
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// §1: an app name, `^[a-z][a-z0-9-]{0,31}$`.
pub fn is_app(name: &str) -> bool {
    name_ok(name, false)
}

/// §1: a profile id, `^[a-z0-9][a-z0-9-]{0,31}$`.
pub fn is_profile_id(id: &str) -> bool {
    name_ok(id, true)
}

/// §1: the file of a layer of the folder, relative to it, with `/`; `None` for `clip`, `project`, `default`,
/// and for a profile layer without a profile.
pub fn layer_file(layer: Layer, app: &str, profile_id: Option<&str>) -> Option<String> {
    debug_assert!(is_app(app));
    match (layer, profile_id) {
        (Layer::ProfileApp, Some(p)) => Some(format!("profiles/{p}/{app}.json")),
        (Layer::Profile, Some(p)) => Some(format!("profiles/{p}.json")),
        (Layer::App, _) => Some(format!("apps/{app}.json")),
        (Layer::Machine, _) => Some("machine.json".into()),
        _ => None,
    }
}

/// §1: the layer files of an app (and a profile), most specific first.
pub fn layer_files(app: &str, profile_id: Option<&str>) -> Vec<(Layer, String)> {
    Layer::ALL
        .into_iter()
        .filter_map(|l| layer_file(l, app, profile_id).map(|f| (l, f)))
        .collect()
}

// --- §3 keys and values ----------------------------------------------------------------------------------

fn segment_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// §3: `^[A-Za-z0-9]{1,8}(-[A-Za-z0-9]{1,8})*$`.
pub fn is_qualifier(q: &str) -> bool {
    q.split('-')
        .all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric()))
}

/// §3: the base key and its qualifier, or `None` when `key` is not a key.
pub fn split_key(key: &str) -> Option<(&str, Option<&str>)> {
    if key.is_empty() || key.len() > MAX_KEY {
        return None;
    }
    let (base, qualifier) = match key.split_once('@') {
        Some((base, q)) => (base, Some(q)),
        None => (key, None),
    };
    let mut segments = base.split('.');
    let ok = segments.clone().count() >= 2 && segments.all(segment_ok);
    (ok && qualifier.is_none_or(is_qualifier)).then_some((base, qualifier))
}

fn language(value: &str) -> bool {
    let mut parts = value.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.bytes().all(|c| c.is_ascii_lowercase())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric()))
}

fn control(c: char) -> bool {
    let code = c as u32;
    code < 0x20 || (0x7f..=0x9f).contains(&code)
}

/// §4: `value` fits the type of a catalog key.
pub fn value_ok(kind: Kind, value: &Value) -> bool {
    let Some(s) = value.as_str() else {
        return false;
    };
    match kind {
        Kind::Language => s == "auto" || language(s),
        Kind::Text { max } => (1..=max).contains(&s.chars().count()) && !s.chars().any(control),
    }
}

/// §2.2: why one entry does not count (`bad_key`, `bad_value`), or `None`. A null value is absent, not a problem.
pub fn entry_problem(key: &str, value: &Value) -> Option<&'static str> {
    let Some((base, _)) = split_key(key) else {
        return Some("bad_key");
    };
    match catalog(base) {
        Some(spec) if !value.is_null() && !value_ok(spec.kind, value) => Some("bad_value"),
        _ => None,
    }
}

// --- §2 one layer ----------------------------------------------------------------------------------------

/// An entry that does not count, with its problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryProblem {
    pub key: String,
    pub problem: &'static str,
}

/// The entries of a layer that count, by key.
pub type Entries = BTreeMap<String, Value>;

/// §2.2: the entries of a values object that count, and the problems of the others, in key order.
pub fn layer(values: &Map<String, Value>) -> (Entries, Vec<EntryProblem>) {
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort();
    let mut entries = Entries::new();
    let mut problems = Vec::new();
    for key in keys {
        let value = &values[key];
        if let Some(problem) = entry_problem(key, value) {
            problems.push(EntryProblem {
                key: key.clone(),
                problem,
            });
        } else if !value.is_null() {
            entries.insert(key.clone(), value.clone());
        }
    }
    (entries, problems)
}

/// §2.1: the problem of a parsed file, or `None`.
pub fn document_problem(doc: &Value) -> Option<&'static str> {
    let Some(doc) = doc.as_object() else {
        return Some("not_object");
    };
    let Some(contract) = doc.get("contract") else {
        return Some("missing_contract");
    };
    if contract != CONTRACT {
        return Some("unknown_contract");
    }
    let Some(values) = doc.get("values") else {
        return Some("missing_values");
    };
    let Some(values) = values.as_object() else {
        return Some("bad_values");
    };
    (values.len() > MAX_VALUES).then_some("too_many_values")
}

/// A layer file as read: the entries that count, the problems of the others, and the problem of the whole
/// file (with which it counts as absent).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerRead {
    pub entries: Entries,
    pub problems: Vec<EntryProblem>,
    pub problem: Option<&'static str>,
}

/// §2.1 and §2.2 on a file's bytes.
pub fn read_layer(bytes: &[u8]) -> LayerRead {
    let fail = |problem| LayerRead {
        problem: Some(problem),
        ..LayerRead::default()
    };
    if bytes.len() > MAX_FILE {
        return fail("too_large");
    }
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        return fail("bom");
    }
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return fail("not_json");
    };
    if let Some(problem) = document_problem(&doc) {
        return fail(problem);
    }
    let (entries, problems) = layer(doc["values"].as_object().expect("checked"));
    LayerRead {
        entries,
        problems,
        problem: None,
    }
}

// --- §2.3 resolving ----------------------------------------------------------------------------------------

/// §2.3: the value of a key, the layer it came from and the key that won (with its qualifier).
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub layer: Layer,
    pub key: String,
    pub value: Value,
}

/// §2.3: `key` (without qualifier) through `layers` (most specific first) and the catalog default. In each layer,
/// `key@q` for each qualifier in order, then `key`.
pub fn resolve(layers: &[(Layer, &Entries)], key: &str, qualifiers: &[&str]) -> Option<Resolved> {
    debug_assert!(matches!(split_key(key), Some((_, None))), "{key}");
    let names: Vec<String> = qualifiers
        .iter()
        .map(|q| format!("{key}@{q}"))
        .chain([key.to_owned()])
        .collect();
    for (layer, entries) in layers {
        for name in &names {
            if let Some(value) = entries.get(name) {
                return Some(Resolved {
                    layer: *layer,
                    key: name.clone(),
                    value: value.clone(),
                });
            }
        }
    }
    let default = catalog(key)?.default?;
    Some(Resolved {
        layer: Layer::Default,
        key: key.to_owned(),
        value: Value::String(default.to_owned()),
    })
}

/// §2.3: the plain keys under `prefix` in any layer or with a default, in code point order.
pub fn keys_under(layers: &[(Layer, &Entries)], prefix: &str) -> Vec<String> {
    let start = format!("{prefix}.");
    let mut found = BTreeSet::new();
    for (_, entries) in layers {
        for key in entries.keys() {
            if let Some((base, _)) = split_key(key)
                && base.starts_with(&start)
            {
                found.insert(base.to_owned());
            }
        }
    }
    for spec in &CATALOG {
        if spec.default.is_some() && spec.key.starts_with(&start) {
            found.insert(spec.key.to_owned());
        }
    }
    found.into_iter().collect()
}
