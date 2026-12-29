//! §2: the catalog. What the suite may download, each with its revision, sizes, hashes and license, what it asks of a
//! machine and where it was tried; the cloud models it uses; and the candidates, known but not adopted.

use crate::{Failure, Result};
use serde_json::Value;

pub const CONTRACT: &str = "nu9ve-models-catalog/1";
/// The one that comes with this crate.
pub const BUILT_IN: &str = include_str!("../../../data/models-catalog-v1.json");

/// One file to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Something the store keeps in a folder of its own: a model, or a runner for this system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub revision: String,
    pub files: Vec<File>,
    /// The single file is an archive, kept unpacked.
    pub archive: bool,
}

impl Item {
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub item: Item,
    pub task: String,
    pub title: String,
    pub runner: String,
    pub license: String,
    pub commercial: bool,
    /// BCP 47 languages, or `*` for many.
    pub languages: Vec<String>,
    pub memory_bytes: u64,
    /// What it asks of a machine: any of these is enough. Empty: any machine.
    pub fits: Vec<Need>,
    pub tried: Vec<Tried>,
}

impl Model {
    /// Whether it understands a BCP 47 language: its own region does not matter.
    pub fn speaks(&self, language: &str) -> bool {
        let first = |l: &str| l.split('-').next().unwrap_or("").to_ascii_lowercase();
        self.languages
            .iter()
            .any(|l| l == "*" || first(l) == first(language))
    }
}

/// One machine a model is comfortable in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    /// Of the whole machine, not free.
    pub memory_bytes: u64,
    /// `metal`, for one.
    pub gpu: Option<String>,
    /// `avx2`, for one: all of them.
    pub cpu: Vec<String>,
}

/// Where somebody saw it work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    pub what: String,
    /// `None`: it does not depend on the system.
    pub os: Option<String>,
    pub arch: Option<String>,
    /// `YYYY-MM-DD`.
    pub at: Option<String>,
}

/// A model that somebody else runs, by its exact name there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cloud {
    pub id: String,
    pub task: String,
    pub title: String,
    pub provider: String,
    pub tried: Vec<Tried>,
}

/// Known and not adopted: it is said, never installed nor chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub task: String,
    pub title: String,
    pub runs: String,
    pub license: String,
    pub commercial: bool,
    pub languages: Vec<String>,
    pub source: String,
    pub why: String,
    pub checked_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runner {
    pub id: String,
    pub title: String,
    pub license: String,
    /// The name of its program, without the ending of the system.
    pub program: String,
    /// Its build for this system. `None`: the person installs it, if they want it.
    pub item: Option<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<Model>,
    pub runners: Vec<Runner>,
    pub cloud: Vec<Cloud>,
    pub candidates: Vec<Candidate>,
    defaults: Vec<(String, String)>,
    order: Vec<(String, Vec<String>)>,
}

fn bad(what: &str) -> Failure {
    Failure::new("bad_catalog", what)
}

fn text(v: &Value, key: &str) -> Result<String> {
    v[key]
        .as_str()
        .filter(|t| !t.is_empty() && t.len() <= 512 && !t.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| bad(key))
}

/// A name that is one folder or file on every system.
fn name(v: &Value, key: &str) -> Result<String> {
    let text = text(v, key)?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    (text.len() <= 128
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text.chars().all(plain))
    .then_some(text)
    .ok_or_else(|| bad(key))
}

fn number(v: &Value, key: &str) -> Result<u64> {
    v[key].as_u64().filter(|n| *n > 0).ok_or_else(|| bad(key))
}

/// Only `https`, or this same machine, which is where a test serves from.
fn url(v: &Value) -> Result<String> {
    text(v, "url").and_then(|url| {
        (url.starts_with("https://") || url.starts_with("http://127.0.0.1:"))
            .then_some(url)
            .ok_or_else(|| bad("url"))
    })
}

fn file(v: &Value) -> Result<File> {
    let sha256 = text(v, "sha256")?;
    if sha256.len() != 64
        || !sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(bad("sha256"));
    }
    Ok(File {
        path: name(v, "path")?,
        url: url(v)?,
        bytes: number(v, "bytes")?,
        sha256,
    })
}

fn rows<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    v[key].as_array().ok_or_else(|| bad(key))
}

/// The rows of a field that may not be there.
fn some_rows<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    match &v[key] {
        Value::Null => Ok(&[]),
        Value::Array(rows) => Ok(rows),
        _ => Err(bad(key)),
    }
}

fn some_text(v: &Value, key: &str) -> Result<Option<String>> {
    if v[key].is_null() {
        return Ok(None);
    }
    text(v, key).map(Some)
}

fn languages(v: &Value) -> Result<Vec<String>> {
    Ok(rows(v, "languages")?
        .iter()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect())
}

fn flag(v: &Value, key: &str) -> Result<bool> {
    v[key].as_bool().ok_or_else(|| bad(key))
}

fn need(v: &Value) -> Result<Need> {
    Ok(Need {
        memory_bytes: number(v, "memory_bytes").map_err(|_| bad("fits"))?,
        gpu: some_text(v, "gpu")?,
        cpu: some_rows(v, "cpu")?
            .iter()
            .map(|f| f.as_str().map(str::to_owned).ok_or_else(|| bad("cpu")))
            .collect::<Result<_>>()?,
    })
}

fn tried(v: &Value) -> Result<Vec<Tried>> {
    some_rows(v, "tried")?
        .iter()
        .map(|t| {
            Ok(Tried {
                what: text(t, "what").map_err(|_| bad("tried"))?,
                os: some_text(t, "os")?,
                arch: some_text(t, "arch")?,
                at: some_text(t, "at")?,
            })
        })
        .collect()
}

impl Catalog {
    pub fn built_in() -> Self {
        Self::parse(BUILT_IN.as_bytes()).expect("the catalog of this crate is checked by its tests")
    }

    /// `bad_catalog`, with the field, when it does not hold.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let v: Value = serde_json::from_slice(bytes).map_err(|_| bad("json"))?;
        if v["contract"] != CONTRACT {
            return Err(bad("contract"));
        }
        let runners = rows(&v, "runners")?
            .iter()
            .map(|r| {
                let (id, revision) = (name(r, "id")?, name(r, "revision")?);
                let mut item = None;
                for build in rows(r, "builds")? {
                    let file = file(build)?;
                    if build["os"] == std::env::consts::OS
                        && build["arch"] == std::env::consts::ARCH
                    {
                        item = Some(Item {
                            id: id.clone(),
                            revision: revision.clone(),
                            files: vec![file],
                            archive: true,
                        });
                    }
                }
                Ok(Runner {
                    title: text(r, "title")?,
                    license: text(r, "license")?,
                    program: name(r, "program")?,
                    id,
                    item,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let models = rows(&v, "models")?
            .iter()
            .filter(|m| m["runs"] == "local")
            .map(|m| {
                let files = rows(m, "files")?
                    .iter()
                    .map(file)
                    .collect::<Result<Vec<_>>>()?;
                if files.is_empty() {
                    return Err(bad("files"));
                }
                Ok(Model {
                    item: Item {
                        id: name(m, "id")?,
                        revision: name(m, "revision")?,
                        files,
                        archive: false,
                    },
                    task: name(m, "task")?,
                    title: text(m, "title")?,
                    runner: name(m, "runner")?,
                    license: text(m, "license")?,
                    commercial: flag(m, "commercial")?,
                    languages: languages(m)?,
                    memory_bytes: number(m, "memory_bytes")?,
                    fits: some_rows(m, "fits")?
                        .iter()
                        .map(need)
                        .collect::<Result<_>>()?,
                    tried: tried(m)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let cloud = rows(&v, "models")?
            .iter()
            .filter(|m| m["runs"] == "cloud")
            .map(|m| {
                Ok(Cloud {
                    id: text(m, "id")?,
                    task: name(m, "task")?,
                    title: text(m, "title")?,
                    provider: name(m, "provider")?,
                    tried: tried(m)?,
                })
            })
            .collect::<Result<_>>()?;
        let candidates = some_rows(&v, "candidates")?
            .iter()
            .map(|m| {
                Ok(Candidate {
                    id: text(m, "id")?,
                    task: name(m, "task")?,
                    title: text(m, "title")?,
                    runs: name(m, "runs")?,
                    license: text(m, "license")?,
                    commercial: flag(m, "commercial")?,
                    languages: languages(m)?,
                    source: text(m, "source")?,
                    why: text(m, "why")?,
                    checked_at: text(m, "checked_at")?,
                })
            })
            .collect::<Result<_>>()?;
        let order = v["order"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(task, ids)| {
                let ids = ids.as_array().ok_or_else(|| bad("order"))?;
                let ids = ids
                    .iter()
                    .map(|id| id.as_str().map(str::to_owned).ok_or_else(|| bad("order")))
                    .collect::<Result<_>>()?;
                Ok((task.clone(), ids))
            })
            .collect::<Result<_>>()?;
        let defaults = v["defaults"]
            .as_object()
            .ok_or_else(|| bad("defaults"))?
            .iter()
            .filter_map(|(task, id)| Some((task.clone(), id.as_str()?.to_owned())))
            .collect();
        let catalog = Self {
            models,
            runners,
            cloud,
            candidates,
            defaults,
            order,
        };
        for (task, ids) in &catalog.order {
            let mut seen = std::collections::HashSet::new();
            for id in ids {
                if !seen.insert(id) || catalog.model(id).is_none_or(|m| m.task != *task) {
                    return Err(bad("order"));
                }
            }
        }
        for (task, id) in &catalog.defaults {
            // A model that may not be sold with is never the default.
            if !catalog
                .model(id)
                .is_some_and(|m| m.task == *task && m.commercial)
            {
                return Err(bad("defaults"));
            }
        }
        if catalog
            .models
            .iter()
            .any(|m| catalog.runner(&m.runner).is_none())
        {
            return Err(bad("runner"));
        }
        Ok(catalog)
    }

    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.item.id == id)
    }

    pub fn runner(&self, id: &str) -> Option<&Runner> {
        self.runners.iter().find(|r| r.id == id)
    }

    /// The models of a task, best first: as `order` says, or the default one and then as they come.
    pub fn best_first(&self, task: &str) -> Vec<&Model> {
        let order = self.order.iter().find(|(t, _)| t == task);
        let first: Vec<&str> = match order {
            Some((_, ids)) => ids.iter().map(String::as_str).collect(),
            None => self
                .default_for(task)
                .map(|m| m.item.id.as_str())
                .into_iter()
                .collect(),
        };
        let mut models: Vec<&Model> = self.models.iter().filter(|m| m.task == task).collect();
        models.sort_by_key(|m| {
            first
                .iter()
                .position(|id| *id == m.item.id)
                .unwrap_or(first.len())
        });
        models
    }

    pub fn default_for(&self, task: &str) -> Option<&Model> {
        let (_, id) = self.defaults.iter().find(|(t, _)| t == task)?;
        self.model(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_catalog_holds() {
        let catalog = Catalog::built_in();
        let model = catalog.default_for("asr").unwrap();
        assert!(model.commercial && model.item.bytes() > 1_000_000);
        let runner = catalog.runner(&model.runner).unwrap();
        // Every model has its place, says what it asks for, and no candidate is one of them.
        assert_eq!(catalog.best_first("asr").len(), catalog.order[0].1.len());
        assert!(catalog.models.iter().all(|m| !m.fits.is_empty()));
        assert!(!catalog.cloud.is_empty() && !catalog.candidates.is_empty());
        assert!(
            catalog
                .candidates
                .iter()
                .all(|c| catalog.model(&c.id).is_none())
        );
        assert_eq!(
            runner.item.is_some(),
            cfg!(any(windows, target_os = "linux"))
        );
    }

    #[test]
    fn what_does_not_hold_says_which_field() {
        let of = |change: fn(&mut Value)| {
            let mut v: Value = serde_json::from_str(BUILT_IN).unwrap();
            change(&mut v);
            Catalog::parse(v.to_string().as_bytes())
                .map(drop)
                .map_err(|e| e.message)
        };
        assert_eq!(of(|_| ()), Ok(()));
        type Case = (&'static str, fn(&mut Value));
        let cases: [Case; 11] = [
            ("contract", |v| v["contract"] = "other/1".into()),
            ("url", |v| {
                v["models"][0]["files"][0]["url"] = "http://example.com/a".into()
            }),
            ("path", |v| {
                v["models"][0]["files"][0]["path"] = "../a".into()
            }),
            ("sha256", |v| {
                v["models"][0]["files"][0]["sha256"] = "ABC".into()
            }),
            ("defaults", |v| v["models"][0]["commercial"] = false.into()),
            ("defaults", |v| v["defaults"]["asr"] = "gone".into()),
            ("runner", |v| v["models"][0]["runner"] = "gone".into()),
            ("order", |v| v["order"]["asr"][0] = "gone".into()),
            ("order", |v| {
                v["order"]["asr"][0] = v["order"]["asr"][1].clone()
            }),
            ("fits", |v| {
                v["models"][0]["fits"][0]["memory_bytes"] = 0.into()
            }),
            ("tried", |v| v["models"][1]["tried"][0]["what"] = "".into()),
        ];
        for (field, change) in cases {
            assert_eq!(of(change), Err(field.to_owned()));
        }
        // One of before these fields still reads: its default goes first.
        assert_eq!(
            of(|v| {
                for key in ["order", "candidates"] {
                    v.as_object_mut().unwrap().remove(key);
                }
                for model in v["models"].as_array_mut().unwrap() {
                    model.as_object_mut().unwrap().remove("fits");
                    model.as_object_mut().unwrap().remove("tried");
                }
            }),
            Ok(())
        );
        assert_eq!(Catalog::parse(b"{").unwrap_err().code, "bad_catalog");
    }
}
