//! Which model suits a machine, and which one is used when nobody names one (nu9ve-speech-v1 §2.2 and §2.3). Pure:
//! what is installed, what the machine is and what the person prefers come from outside.

use crate::catalog::{Catalog, Model};
use crate::machine::Machine;

/// Whether a model is for a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Yes,
    /// There is no program that runs it on this system.
    System,
    /// It works, but too slowly to be offered: neither the processor nor the graphics are the ones it asks for.
    Processor,
    Memory,
    /// Its files do not fit.
    Disk,
}

impl Fit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::System => "system",
            Self::Processor => "processor",
            Self::Memory => "memory",
            Self::Disk => "disk",
        }
    }
}

/// How a model is on this machine now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    /// The system has the program that runs it, or can download it.
    pub supported: bool,
    pub installed: bool,
    /// Still to download, with its program.
    pub download_bytes: u64,
    /// `None` when the system does not say.
    pub disk_free: Option<u64>,
}

/// What is left free after a download: a disk that fills up breaks more than a transcription.
const DISK_SPARE: u64 = 2_000_000_000;

pub fn fit(model: &Model, machine: &Machine, here: Here) -> Fit {
    if !here.supported {
        return Fit::System;
    }
    // A machine that does not say its memory is not held back by it.
    let memory = machine.memory_bytes.unwrap_or(u64::MAX);
    let mut enough = model.fits.is_empty();
    let mut only_memory = false;
    for need in &model.fits {
        let cpu = need.cpu.iter().all(|f| machine.cpu_features.contains(f));
        let gpu = need
            .gpu
            .as_ref()
            .is_none_or(|api| machine.gpus.iter().any(|g| g.api.as_ref() == Some(api)));
        if cpu && gpu {
            enough |= memory >= need.memory_bytes;
            only_memory = true;
        }
    }
    if !enough {
        return if only_memory {
            Fit::Memory
        } else {
            Fit::Processor
        };
    }
    if !here.installed
        && here
            .disk_free
            .is_some_and(|free| free < here.download_bytes.saturating_add(DISK_SPARE))
    {
        return Fit::Disk;
    }
    Fit::Yes
}

/// Why it is that one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The person said so.
    Preference,
    /// The best one for this machine.
    Machine,
    /// Another that is already here, while the best one is not.
    Installed,
    /// None suits this machine: the lightest one.
    Lightest,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preference => "preference",
            Self::Machine => "machine",
            Self::Installed => "installed",
            Self::Lightest => "lightest",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice<'a> {
    /// The one used when nobody names one.
    pub chosen: Option<(&'a Model, Source)>,
    /// The best one for this machine, installed or not.
    pub recommended: Option<&'a Model>,
    /// The preference does not count, and why: `model_unknown`, `other_task` or `system`.
    pub preference_problem: Option<&'static str>,
}

/// `language` is BCP 47; without it, any model will do. `here` is asked about each model of the task.
pub fn choose<'a>(
    catalog: &'a Catalog,
    task: &str,
    language: Option<&str>,
    machine: &Machine,
    preference: Option<&str>,
    here: impl Fn(&Model) -> Here,
) -> Choice<'a> {
    let mut preference_problem = None;
    let mut chosen = None;
    if let Some(id) = preference {
        // What the person asks for wins over what suits the machine; only what cannot work does not count.
        match catalog.model(id) {
            None => preference_problem = Some("model_unknown"),
            Some(m) if m.task != task => preference_problem = Some("other_task"),
            Some(m) if !here(m).supported => preference_problem = Some("system"),
            Some(m) => chosen = Some((m, Source::Preference)),
        }
    }
    // Best first. One that may not be sold with is only used when the person names it.
    let known: Vec<(&Model, Fit, bool)> = catalog
        .best_first(task)
        .into_iter()
        .filter(|m| m.commercial && language.is_none_or(|l| m.speaks(l)))
        .map(|m| {
            let here = here(m);
            (m, fit(m, machine, here), here.installed)
        })
        .collect();
    let recommended = known.iter().find(|k| k.1 == Fit::Yes).map(|k| k.0);
    let ready = |k: &&(&'a Model, Fit, bool)| k.2 && k.1 != Fit::System;
    let chosen = chosen
        .or_else(|| {
            known
                .iter()
                .filter(ready)
                .find(|k| k.1 == Fit::Yes)
                .or_else(|| known.iter().find(ready))
                .map(|k| match recommended {
                    Some(best) if best.item.id == k.0.item.id => (k.0, Source::Machine),
                    _ => (k.0, Source::Installed),
                })
        })
        .or_else(|| recommended.map(|m| (m, Source::Machine)))
        .or_else(|| {
            let last = known.iter().rev().find(|k| k.1 != Fit::System)?;
            Some((last.0, Source::Lightest))
        });
    Choice {
        chosen,
        recommended,
        preference_problem,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Gpu;

    fn machine(os: &str, features: &[&str], gib: u64, metal: bool) -> Machine {
        Machine {
            os: os.into(),
            arch: "any".into(),
            cpu: None,
            cpu_features: features.iter().map(|f| (*f).to_owned()).collect(),
            cores: 8,
            // What a PC says of its memory is a little less than what it was sold with.
            memory_bytes: Some((gib << 30) - (200 << 20)),
            gpus: if metal {
                vec![Gpu {
                    name: "Apple".into(),
                    memory_bytes: None,
                    api: Some("metal".into()),
                }]
            } else {
                vec![]
            },
        }
    }

    fn here(installed: &'static [&'static str]) -> impl Fn(&Model) -> Here {
        move |m| Here {
            supported: true,
            installed: installed.contains(&m.item.id.as_str()),
            download_bytes: m.item.bytes(),
            disk_free: Some(100_000_000_000),
        }
    }

    const TURBO: &str = "whisper-large-v3-turbo-q5";
    const SMALL: &str = "whisper-small-q5";
    const BASE: &str = "whisper-base-q5";

    #[test]
    fn each_machine_gets_the_best_it_can_hold() {
        let catalog = Catalog::built_in();
        for (what, machine, best) in [
            ("Mac, 8 GB", machine("macos", &["neon"], 8, true), TURBO),
            ("PC, 16 GB", machine("windows", &["avx2"], 16, false), TURBO),
            ("PC, 8 GB", machine("windows", &["avx2"], 8, false), SMALL),
            ("old PC, 8 GB", machine("windows", &[], 8, false), SMALL),
            ("old PC, 32 GB", machine("windows", &[], 32, false), SMALL),
            ("old PC, 4 GB", machine("windows", &[], 4, false), BASE),
        ] {
            let choice = choose(&catalog, "asr", Some("es-MX"), &machine, None, here(&[]));
            assert_eq!(choice.recommended.unwrap().item.id, best, "{what}");
            assert_eq!(
                choice.chosen.map(|(m, s)| (m.item.id.as_str(), s)),
                Some((best, Source::Machine)),
                "{what}"
            );
        }
    }

    #[test]
    fn what_is_here_is_used_while_the_best_one_is_not() {
        let catalog = Catalog::built_in();
        let mac = machine("macos", &["neon"], 16, true);
        let old = machine("windows", &[], 8, false);
        let of = |machine: &Machine, preference: Option<&str>, ids: &'static [&'static str]| {
            let c = choose(&catalog, "asr", None, machine, preference, here(ids));
            let (model, source) = c.chosen.unwrap();
            (
                model.item.id.clone(),
                source,
                c.recommended.unwrap().item.id.clone(),
                c.preference_problem,
            )
        };
        let is = |a: &str, s: Source, b: &str, p| (a.to_owned(), s, b.to_owned(), p);
        assert_eq!(
            of(&mac, None, &[SMALL]),
            is(SMALL, Source::Installed, TURBO, None)
        );
        assert_eq!(
            of(&mac, None, &[SMALL, TURBO]),
            is(TURBO, Source::Machine, TURBO, None)
        );
        // Too much for it, but the only one there is: slow is better than mute.
        assert_eq!(
            of(&old, None, &[TURBO]),
            is(TURBO, Source::Installed, SMALL, None)
        );
        assert_eq!(
            of(&old, None, &[TURBO, BASE]),
            is(BASE, Source::Installed, SMALL, None)
        );
        // The person decides, also against the machine and before it is installed.
        assert_eq!(
            of(&old, Some(TURBO), &[SMALL]),
            is(TURBO, Source::Preference, SMALL, None)
        );
        assert_eq!(
            of(&old, Some("gone"), &[SMALL]),
            is(SMALL, Source::Machine, SMALL, Some("model_unknown"))
        );
    }

    #[test]
    fn what_does_not_fit_says_why() {
        let catalog = Catalog::built_in();
        let turbo = catalog.model(TURBO).unwrap();
        let base = Here {
            supported: true,
            installed: false,
            download_bytes: 600_000_000,
            disk_free: Some(50_000_000_000),
        };
        let pc = machine("windows", &["avx2"], 32, false);
        assert_eq!(fit(turbo, &pc, base), Fit::Yes);
        let no = Here {
            supported: false,
            ..base
        };
        assert_eq!(fit(turbo, &pc, no), Fit::System);
        let full = Here {
            disk_free: Some(1_000_000_000),
            ..base
        };
        assert_eq!(fit(turbo, &pc, full), Fit::Disk);
        // Installed already, a full disk is no reason.
        let full = Here {
            installed: true,
            download_bytes: 0,
            ..full
        };
        assert_eq!(fit(turbo, &pc, full), Fit::Yes);
        let small = machine("windows", &["avx2"], 8, false);
        assert_eq!(fit(turbo, &small, base), Fit::Memory);
        let old = machine("windows", &[], 32, false);
        assert_eq!(fit(turbo, &old, base), Fit::Processor);
    }

    #[test]
    fn a_machine_too_small_for_all_gets_the_lightest_and_no_recommendation() {
        let catalog = Catalog::built_in();
        let tiny = machine("windows", &[], 1, false);
        let choice = choose(&catalog, "asr", None, &tiny, None, here(&[]));
        assert_eq!(choice.recommended, None);
        assert_eq!(
            choice.chosen.map(|(m, s)| (m.item.id.as_str(), s)),
            Some((BASE, Source::Lightest))
        );
        let none = choose(&catalog, "ocr", None, &tiny, Some(SMALL), here(&[]));
        assert_eq!(
            (none.chosen, none.preference_problem),
            (None, Some("other_task"))
        );
    }
}
