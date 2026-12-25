//! The engine against `data/sound/web-reference-v3.json`, the 520 cells measured on the source engine, with the
//! tolerances of the native engine's tests (nu9ve-sound-v1 §10), and against the level table measured with that engine.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use nu9ve_sound::{
    RECIPE_VERSION, RenderedSound, SoundControls, SoundGesture, SoundHint, SoundMetrics,
    SoundTheme, gain, prepare, render, target,
};
use serde_json::Value;

/// Every gesture and variant with optimisations; a sample without them, which is ten times slower.
const EVERYTHING: bool = cfg!(not(debug_assertions));
const SAMPLE: [SoundGesture; 4] = [
    SoundGesture::Hover,
    SoundGesture::Select,
    SoundGesture::Tab,
    SoundGesture::Success,
];

struct Cell {
    theme: SoundTheme,
    gesture: SoundGesture,
    variant: usize,
    expected: SoundMetrics,
}

fn reference() -> (u64, Vec<Cell>) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/sound/web-reference-v3.json"
    );
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let cells = file["cells"].as_array().unwrap().iter().map(|cell| {
        let number = |key: &str| cell[key].as_f64().unwrap();
        Cell {
            theme: SoundTheme::from_code(cell["theme"].as_str().unwrap()).unwrap(),
            gesture: SoundGesture::from_code(cell["action"].as_str().unwrap()).unwrap(),
            variant: cell["variant"].as_u64().unwrap() as usize,
            expected: SoundMetrics {
                loudness: number("loudness"),
                true_peak: number("truePeak"),
                duration_ms: number("duration"),
                centroid: number("centroid"),
                correlation: number("correlation"),
                bands: std::array::from_fn(|band| cell["bands"][band].as_f64().unwrap()),
            },
        }
    });
    (file["recipeVersion"].as_u64().unwrap(), cells.collect())
}

/// The render windows of the source's analysis, in seconds.
fn window(gesture: SoundGesture) -> f64 {
    match gesture {
        SoundGesture::Select | SoundGesture::Tab | SoundGesture::Nav | SoundGesture::PopupClose => {
            1.2
        }
        SoundGesture::Drop => 1.2,
        SoundGesture::ToggleOn | SoundGesture::ToggleOff | SoundGesture::PopupOpen => 1.3,
        SoundGesture::Hover | SoundGesture::Expand | SoundGesture::Collapse => 1.6,
        SoundGesture::Send => 1.8,
        SoundGesture::Focus | SoundGesture::Undo | SoundGesture::Warning | SoundGesture::Error => {
            2.0
        }
        SoundGesture::Open | SoundGesture::Close => 2.2,
        SoundGesture::Back => 2.4,
        SoundGesture::Enter => 2.6,
        SoundGesture::Startup | SoundGesture::Success => 2.8,
        SoundGesture::Discovery | SoundGesture::Shift => 3.4,
        SoundGesture::Portal => 4.4,
        SoundGesture::Achievement => 7.0,
    }
}

/// `work` over every item in a few threads, with the results in order.
fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while let Some((index, item)) = Some(next.fetch_add(1, Ordering::Relaxed))
                    .and_then(|index| items.get(index).map(|item| (index, item)))
                {
                    let result = work(item);
                    done.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((index, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

fn raw(gesture: SoundGesture, theme: SoundTheme, variant: usize) -> RenderedSound {
    render(
        gesture,
        theme,
        variant,
        SoundControls::default(),
        SoundHint::default(),
        false,
    )
}

fn hinted(gesture: SoundGesture, theme: SoundTheme, hint: SoundHint) -> RenderedSound {
    render(gesture, theme, 0, SoundControls::default(), hint, true)
}

fn grid(gestures: &[SoundGesture]) -> Vec<(SoundTheme, SoundGesture)> {
    SoundTheme::ALL
        .into_iter()
        .flat_map(|theme| gestures.iter().map(move |&gesture| (theme, gesture)))
        .collect()
}

#[test]
fn the_reference_matches_the_ported_recipe() {
    let (version, cells) = reference();
    assert_eq!(version, u64::from(RECIPE_VERSION));
    assert_eq!(cells.len(), 520);
}

#[test]
fn every_theme_plays_every_gesture() {
    let cells = grid(if EVERYTHING {
        &SoundGesture::ALL
    } else {
        &SAMPLE
    });
    for ((theme, gesture), sound) in cells
        .iter()
        .zip(parallel(&cells, |&(theme, gesture)| raw(gesture, theme, 0)))
    {
        assert_eq!(sound.left.len(), sound.right.len());
        assert!(
            sound.left.iter().any(|x| *x != 0.0),
            "{theme:?} {gesture:?}"
        );
        assert!(
            sound.left.iter().chain(&sound.right).all(|x| x.is_finite()),
            "{theme:?} {gesture:?}"
        );
    }
}

/// The same seed is the same object: no state leaks between renders.
#[test]
fn a_variant_is_deterministic() {
    prepare(SoundTheme::Bitcoin);
    for gesture in [SoundGesture::Select, SoundGesture::Success] {
        assert_eq!(
            raw(gesture, SoundTheme::Bitcoin, 2),
            raw(gesture, SoundTheme::Bitcoin, 2)
        );
    }
}

#[test]
fn variants_keep_going_past_the_webs_five() {
    let [fifth, sixth] =
        [5, 6].map(|variant| raw(SoundGesture::Select, SoundTheme::Bitcoin, variant));
    assert_ne!(fifth.left, sixth.left);
}

/// What the web cannot get from fixed files: the movement is audible.
#[test]
fn a_tab_moves_toward_its_destination() {
    let balance = |direction: i32| {
        let sound = hinted(
            SoundGesture::Tab,
            SoundTheme::Y2k,
            SoundHint {
                direction,
                ..SoundHint::default()
            },
        );
        let energy = |samples: &[f32]| samples.iter().map(|x| x * x).sum::<f32>();
        energy(&sound.right) - energy(&sound.left)
    };
    assert!(balance(1) > balance(0));
    assert!(balance(-1) < balance(0));
}

#[test]
fn a_panel_lasts_as_long_as_its_animation() {
    let duration = |ms: f64| {
        let hint = SoundHint {
            duration_ms: Some(ms),
            ..SoundHint::default()
        };
        SoundMetrics::measure(&hinted(SoundGesture::Expand, SoundTheme::Dark, hint), None)
            .duration_ms
    };
    assert!(duration(400.0) > duration(120.0));
}

/// Each theme against the source's own analyser, before normalization. The tolerances are the native engine's: 2.5 LU
/// and 0.1 of correlation. The other measurements have none there; with `--nocapture` this prints the worst of each.
#[test]
fn cells_match_the_source_engine() {
    let (_, mut cells) = reference();
    cells.retain(|cell| EVERYTHING || (SAMPLE.contains(&cell.gesture) && cell.variant == 0));
    let measured = parallel(&cells, |cell| {
        SoundMetrics::measure(
            &raw(cell.gesture, cell.theme, cell.variant),
            Some(window(cell.gesture)),
        )
    });

    let mut worst: Vec<(&str, f64, String)> = Vec::new();
    let mut failed = Vec::new();
    for (cell, got) in cells.iter().zip(&measured) {
        let want = &cell.expected;
        let label = format!(
            "{}.{}.{}",
            cell.theme.code(),
            cell.gesture.code(),
            cell.variant
        );
        let band = got
            .bands
            .iter()
            .zip(want.bands)
            .map(|(got, want)| (got - want).abs())
            .fold(0.0, f64::max);
        let deviations = [
            ("loudness LU", (got.loudness - want.loudness).abs()),
            ("true peak dB", (got.true_peak - want.true_peak).abs()),
            ("duration ms", (got.duration_ms - want.duration_ms).abs()),
            (
                "centroid %",
                (got.centroid / want.centroid - 1.0).abs() * 100.0,
            ),
            ("correlation", (got.correlation - want.correlation).abs()),
            ("band share", band),
        ];
        if deviations[0].1 >= 2.5 || deviations[4].1 >= 0.1 {
            failed.push(format!("{label}: {got:?} against {want:?}"));
        }
        for (index, (name, value)) in deviations.into_iter().enumerate() {
            if worst.len() <= index {
                worst.push((name, value, label.clone()));
            } else if value > worst[index].1 {
                worst[index] = (name, value, label.clone());
            }
        }
    }
    println!("{} cells; the worst of each:", cells.len());
    for (name, value, label) in &worst {
        println!("  {name}: {value:.3} ({label})");
    }
    assert!(
        failed.is_empty(),
        "{} of {} cells:\n{}",
        failed.len(),
        cells.len(),
        failed.join("\n")
    );
}

/// The level table was measured with the native Swift engine and rounded to a hundredth. Measured again here by the
/// same method it says whether this port is as loud as that one, cell by cell.
#[test]
fn the_level_table_comes_out_again() {
    let cells = grid(if EVERYTHING {
        &SoundGesture::ALL
    } else {
        &[SoundGesture::Select, SoundGesture::Tab]
    });
    let levels = parallel(&cells, |&(theme, gesture)| {
        let takes = [0, 1, 2, 3, 4]
            .map(|variant| SoundMetrics::measure(&raw(gesture, theme, variant), None));
        let power = takes
            .iter()
            .map(|take| 10f64.powf(take.loudness / 10.0))
            .sum::<f64>()
            / takes.len() as f64;
        let peak = takes
            .iter()
            .map(|take| take.true_peak)
            .fold(f64::NEG_INFINITY, f64::max);
        let target = target(gesture);
        (target.loudness - 10.0 * power.log10()).min(target.true_peak_max - peak)
    });
    let mut rows: Vec<(f64, String)> = cells
        .iter()
        .zip(levels)
        .map(|(&(theme, gesture), level)| {
            let difference = (level - gain(theme, gesture)).abs();
            (
                difference,
                format!(
                    "{}.{} {level:.4}, {}",
                    theme.code(),
                    gesture.code(),
                    gain(theme, gesture)
                ),
            )
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{} levels; the furthest from the table:", rows.len());
    for (difference, row) in rows.iter().take(12) {
        println!("  {difference:.4} dB: {row}");
    }
    // Half of a hundredth is the rounding of the table itself.
    assert!(rows[0].0 < 0.006, "{}", rows[0].1);
}

/// The hierarchy the sound design asks for: each cell lands on its target, or under it when its true-peak ceiling comes
/// first.
#[test]
fn normalized_cells_land_on_their_targets() {
    let cells = grid(if EVERYTHING {
        &SoundGesture::ALL
    } else {
        &SAMPLE
    });
    let measured = parallel(&cells, |&(theme, gesture)| {
        SoundMetrics::measure(&hinted(gesture, theme, SoundHint::default()), None)
    });
    for (&(theme, gesture), got) in cells.iter().zip(measured) {
        let target = target(gesture);
        assert!(
            got.loudness < target.loudness + 1.5,
            "{theme:?} {gesture:?} {}",
            got.loudness
        );
        assert!(
            got.true_peak < target.true_peak_max + 1.5,
            "{theme:?} {gesture:?} {}",
            got.true_peak
        );
    }
}
