//! What each gesture plays. The action is the verb, the kit is the material: a theme only rewrites an action when its
//! identity needs a different gesture.

use crate::dsp::round_half_up;
use crate::engine::SoundGesture;
use crate::voice::Voice;

#[derive(Clone, Copy, Default)]
pub struct Note {
    pub at: f64,
    pub semi: f64,
    pub dur: f64,
    pub vel: f64,
    pub pan: f64,
    /// Start this many semitones away and settle on the note.
    pub glide: f64,
    pub glide_time: Option<f64>,
    pub bright: f64,
    pub muted: bool,
}

/// A plain note, to complete with `..note(…)`.
pub fn note(at: f64, semi: f64, dur: f64, vel: f64) -> Note {
    Note {
        at,
        semi,
        dur,
        vel,
        ..Note::default()
    }
}

#[derive(Clone, Copy)]
pub struct Grain {
    pub at: f64,
    pub semi: f64,
    pub vel: f64,
    pub pan: f64,
    /// Multiplier for the natural ring of the grain.
    pub decay: f64,
}

/// The material of a theme. The voice goes last, so the arguments can still read it.
pub trait ThemeKit: Sync {
    /// Main melodic voice.
    fn tone(&self, n: Note, v: &mut Voice);
    /// Sustained harmonic voice for blooms and portals.
    fn pad(&self, n: Note, v: &mut Voice);
    /// Tactile transient of Select.
    fn click(&self, at: f64, vel: f64, v: &mut Voice);
    /// Breath, wind, scan or blade: it rises or falls.
    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice);
    /// One crystal-family sparkle: glass ping, coin, chime, bubble, data bit…
    fn grain(&self, g: Grain, v: &mut Voice);
    /// Physical weight: bloom, thump, press or thunder.
    fn impact(&self, at: f64, vel: f64, v: &mut Voice);
    /// Low body that travels between two semitones.
    fn bass(&self, at: f64, dur: f64, travel: (f64, f64), vel: f64, v: &mut Voice);
    /// A theme's own version of a whole action. False uses the default grammar.
    fn rewrite(&self, _action: SoundGesture, _v: &mut Voice) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
pub enum Sparkle {
    Rise,
    Fall,
    Arc,
}

/// The source's signature: root → fifth → fourth → octave. It avoids the third, so it fits every theme's mode.
const MOTIF: [f64; 4] = [0.0, 7.0, 5.0, 12.0];

const UP: bool = true;
const DOWN: bool = false;

fn degree(v: &Voice, step: i32) -> f64 {
    let scale = [0.0, 2.0, v.id.third, 5.0, 7.0, v.id.sixth, v.id.seventh];
    let count = scale.len() as i32;
    scale[step.rem_euclid(count) as usize] + f64::from(step.div_euclid(count) * 12)
}

fn clamp_seconds(ms: Option<f64>, fallback: f64, low: f64, high: f64) -> f64 {
    high.min(low.max(ms.unwrap_or(fallback * 1_000.0) / 1_000.0))
}

/// The nearest step of the theme's clock, if it has one.
pub fn snap(v: &Voice, at: f64) -> f64 {
    v.id.grid.map_or(at, |grid| round_half_up(at / grid) * grid)
}

/// The note of the sparkle scale a variant sounds alone.
pub fn variant_note(v: &Voice) -> f64 {
    let scale = v.id.sparkle_scale;
    scale[v.variant % scale.len()]
}

/// When, how long and how many grains a cloud has.
pub struct Cloud {
    pub at: f64,
    pub dur: f64,
    pub count: usize,
    pub shape: Sparkle,
    pub vel: f64,
}

/// A cloud of crystal grains, seeded per variant.
pub fn sparkle(kit: &dyn ThemeKit, cloud: Cloud, v: &mut Voice) {
    let scale = v.id.sparkle_scale;
    let rotation = v.variant % scale.len();
    let count = cloud.count;
    for index in 0..count {
        let progress = if count == 1 {
            0.0
        } else {
            index as f64 / (count - 1) as f64
        };
        let jitter = (v.rng() - 0.5) * (0.6 / count as f64);
        let (timing, step, dynamics) = match cloud.shape {
            Sparkle::Fall => (progress.powf(1.5), count - 1 - index, 1.0 - progress * 0.55),
            Sparkle::Rise => (progress.powf(0.75), index, 0.55 + progress * 0.45),
            Sparkle::Arc => {
                let step = if index * 2 <= count {
                    index * 2
                } else {
                    (count - index) * 2 - 1
                };
                (progress, step, 1.0 - (progress - 0.5).abs())
            }
        };
        let vel = cloud.vel * dynamics * (0.7 + v.rng() * 0.3);
        let pan = (v.rng() * 2.0 - 1.0) * 0.7;
        let at = snap(v, cloud.at + (timing + jitter).max(0.0) * cloud.dur);
        kit.grain(
            Grain {
                at,
                semi: scale[(step + rotation) % scale.len()],
                vel,
                pan,
                decay: 1.0,
            },
            v,
        );
    }
}

/// Seconds the sent bubble travels before it settles: follows the layout animation.
pub fn send_flight(v: &Voice) -> f64 {
    clamp_seconds(v.hint.duration_ms, 0.28, 0.16, 0.5)
}

/// The settle of Send: a tight cluster of grains that bursts where the bubble stops.
pub fn send_burst(kit: &dyn ThemeKit, at: f64, pan: f64, vel: f64, v: &mut Voice) {
    let scale = v.id.sparkle_scale;
    for (index, offset) in [0, 2, 4].into_iter().enumerate() {
        let i = index as f64;
        let grain = Grain {
            at: snap(v, at + i * 0.022),
            semi: scale[(v.variant + offset) % scale.len()],
            vel: vel * (1.0 - i * 0.28),
            pan: pan + (i - 1.0) * 0.3,
            decay: 0.45 - i * 0.08,
        };
        kit.grain(grain, v);
    }
}

pub fn perform(action: SoundGesture, kit: &dyn ThemeKit, v: &mut Voice) {
    if !kit.rewrite(action, v) {
        standard(action, kit, v);
    }
}

pub fn standard(action: SoundGesture, kit: &dyn ThemeKit, v: &mut Voice) {
    match action {
        SoundGesture::Hover => {
            kit.air(0.0, 0.085, UP, 0.5, v);
            let semi = variant_note(v);
            let pan = (v.rng() - 0.5) * 0.4;
            kit.grain(
                Grain {
                    at: 0.004,
                    semi,
                    vel: 0.22,
                    pan,
                    decay: 0.28,
                },
                v,
            );
        }

        // The note settles upward while a quiet unison twin converges on it: the beating slows down and the signal
        // "locks".
        SoundGesture::Focus => {
            kit.air(0.0, 0.2, UP, 0.36, v);
            kit.tone(
                Note {
                    glide: -2.0,
                    glide_time: Some(0.12),
                    ..note(0.02, 0.0, 0.2, 0.44)
                },
                v,
            );
            let twin = note(0.03, 0.0, 0.16, 0.16);
            kit.tone(
                Note {
                    pan: 0.3,
                    glide: 0.45,
                    glide_time: Some(0.16),
                    ..twin
                },
                v,
            );
        }

        SoundGesture::Select => kit.click(0.0, 1.0, v),

        SoundGesture::Open => {
            kit.air(0.0, 0.26, UP, 0.46, v);
            for (i, semi) in [(0.0, 0.0), (1.0, 7.0), (2.0, 12.0)] {
                let n = note(
                    snap(v, 0.02 + i * 0.055),
                    semi,
                    0.1 + i * 0.06,
                    0.42 + i * 0.12,
                );
                kit.tone(
                    Note {
                        pan: (i - 1.0) * 0.25,
                        bright: i / 2.0,
                        ..n
                    },
                    v,
                );
            }
        }

        // Mirror of Open that lands on the root: it resolves instead of failing.
        SoundGesture::Close => {
            kit.air(0.0, 0.2, DOWN, 0.4, v);
            for (i, semi) in [(0.0, 12.0), (1.0, 7.0), (2.0, 0.0)] {
                let n = note(
                    snap(v, 0.012 + i * 0.05),
                    semi,
                    0.08 + i * 0.05,
                    0.54 - i * 0.07,
                );
                kit.tone(
                    Note {
                        pan: (1.0 - i) * 0.25,
                        bright: 1.0 - i / 2.0,
                        ..n
                    },
                    v,
                );
            }
        }

        // The tail of the motif: fourth → octave, coloured by the theme's third.
        SoundGesture::Success => {
            kit.tone(note(0.0, 5.0, 0.07, 0.52), v);
            kit.tone(
                Note {
                    bright: 0.6,
                    ..note(snap(v, 0.09), 12.0, 0.32, 0.8)
                },
                v,
            );
            kit.tone(
                Note {
                    pan: 0.3,
                    ..note(snap(v, 0.1), 12.0 + v.id.third, 0.26, 0.26)
                },
                v,
            );
            sparkle(
                kit,
                Cloud {
                    at: 0.12,
                    dur: 0.28,
                    count: 3,
                    shape: Sparkle::Fall,
                    vel: 0.42,
                },
                v,
            );
        }

        SoundGesture::Error => {
            let steps = v.id.error_steps;
            for (index, semi) in steps.iter().enumerate() {
                let dur = if index == steps.len() - 1 {
                    0.12
                } else {
                    0.055
                };
                let at = snap(v, index as f64 * 0.1);
                let n = note(
                    at,
                    semi + v.id.error_register,
                    dur,
                    0.62 - index as f64 * 0.05,
                );
                kit.tone(Note { muted: true, ..n }, v);
            }
        }

        // The head of the motif opens on a suspended ninth; the found thing answers back an octave up in crystal.
        SoundGesture::Discovery => {
            kit.air(0.0, 0.2, UP, 0.34, v);
            kit.tone(note(snap(v, 0.14), 0.0, 0.08, 0.46), v);
            kit.tone(note(snap(v, 0.24), 7.0, 0.1, 0.56), v);
            kit.tone(
                Note {
                    bright: 0.7,
                    ..note(snap(v, 0.35), 14.0, 0.46, 0.72)
                },
                v,
            );
            sparkle(
                kit,
                Cloud {
                    at: 0.33,
                    dur: 0.5,
                    count: 5,
                    shape: Sparkle::Arc,
                    vel: 0.5,
                },
                v,
            );
            for (i, semi, pan) in [(0.0, 19.0, -0.45), (1.0, 26.0, 0.45)] {
                let at = snap(v, 0.78 + i * 0.075);
                kit.grain(
                    Grain {
                        at,
                        semi,
                        vel: 0.5 - i * 0.08,
                        pan,
                        decay: 1.3,
                    },
                    v,
                );
            }
        }

        // Long portal: a change of space or world.
        SoundGesture::Portal => {
            kit.impact(0.0, 0.45, v);
            kit.bass(0.0, 1.1, (-24.0, -12.0), 0.45, v);
            kit.air(0.02, 0.95, UP, 0.56, v);
            for (i, semi) in [(0.0, 0.0), (1.0, 5.0), (2.0, 7.0), (3.0, 12.0)] {
                let n = note(0.1 + i * 0.09, semi, 0.78 - i * 0.08, 0.44);
                kit.pad(
                    Note {
                        pan: (i - 1.5) * 0.3,
                        ..n
                    },
                    v,
                );
            }
            sparkle(
                kit,
                Cloud {
                    at: 0.5,
                    dur: 0.4,
                    count: 2,
                    shape: Sparkle::Fall,
                    vel: 0.34,
                },
                v,
            );
            kit.tone(note(snap(v, 0.86), 12.0, 0.5, 0.34), v);
        }

        // Medium portal: another dashboard space.
        SoundGesture::Shift => {
            kit.impact(0.0, 0.28, v);
            kit.bass(0.0, 0.7, (-19.0, -12.0), 0.36, v);
            kit.air(0.01, 0.55, UP, 0.48, v);
            for (i, semi) in [(0.0, 0.0), (1.0, 7.0), (2.0, 12.0)] {
                let n = note(0.07 + i * 0.07, semi, 0.5 - i * 0.06, 0.36);
                kit.pad(
                    Note {
                        pan: (i - 1.0) * 0.3,
                        ..n
                    },
                    v,
                );
            }
            kit.tone(
                Note {
                    bright: 0.3,
                    ..note(snap(v, 0.5), 12.0, 0.3, 0.36)
                },
                v,
            );
            let (at, semi) = (snap(v, 0.56), variant_note(v));
            kit.grain(
                Grain {
                    at,
                    semi,
                    vel: 0.3,
                    pan: 0.25,
                    decay: 1.0,
                },
                v,
            );
        }

        // Short portal: entering a detail from a card or a map preview.
        SoundGesture::Enter => {
            kit.bass(0.0, 0.5, (-12.0, -7.0), 0.32, v);
            kit.air(0.0, 0.34, UP, 0.42, v);
            kit.pad(
                Note {
                    pan: -0.2,
                    ..note(0.05, 0.0, 0.32, 0.3)
                },
                v,
            );
            kit.pad(
                Note {
                    pan: 0.2,
                    ..note(0.11, 7.0, 0.28, 0.26)
                },
                v,
            );
            kit.tone(
                Note {
                    bright: 0.4,
                    ..note(snap(v, 0.27), 12.0, 0.22, 0.4)
                },
                v,
            );
        }

        // Return portal: the mirror of Enter.
        SoundGesture::Back => {
            kit.bass(0.0, 0.42, (-7.0, -12.0), 0.26, v);
            kit.air(0.0, 0.3, DOWN, 0.38, v);
            kit.pad(
                Note {
                    pan: 0.2,
                    ..note(0.03, 7.0, 0.24, 0.22)
                },
                v,
            );
            kit.tone(note(snap(v, 0.04), 7.0, 0.07, 0.28), v);
            kit.tone(
                Note {
                    bright: 0.1,
                    ..note(snap(v, 0.15), 0.0, 0.2, 0.34)
                },
                v,
            );
        }

        // Lateral step: the destination tab sits to the right (rises and pans right) or to the left (falls and pans
        // left).
        SoundGesture::Tab => {
            let direction = f64::from(v.hint.direction);
            kit.click(0.0, 0.5, v);
            let n = Note {
                pan: direction * 0.25,
                glide: -direction * 1.5,
                glide_time: Some(0.035),
                bright: 0.25,
                ..note(0.008, degree(v, 4 + v.hint.direction), 0.05, 0.3)
            };
            kit.tone(n, v);
        }

        // The most frequent gesture of the app: a soft tick with a dark body and no tail.
        SoundGesture::Nav => {
            kit.click(0.0, 0.42, v);
            kit.tone(note(0.006, 0.0, 0.04, 0.16), v);
        }

        // The direction of the change is audible: on rises, off falls and darkens.
        SoundGesture::ToggleOn => {
            kit.click(0.0, 0.45, v);
            kit.tone(note(0.004, 0.0, 0.035, 0.24), v);
            kit.tone(
                Note {
                    bright: 0.5,
                    ..note(snap(v, 0.05), 7.0, 0.06, 0.34)
                },
                v,
            );
        }
        SoundGesture::ToggleOff => {
            kit.click(0.0, 0.4, v);
            kit.tone(note(0.004, 7.0, 0.035, 0.22), v);
            kit.tone(note(snap(v, 0.045), 0.0, 0.05, 0.26), v);
        }

        // A panel unfolds: the air follows the animation upward and a two-note glow bends up. Collapse is the mirror,
        // quieter and a little shorter.
        SoundGesture::Expand => {
            let seconds = clamp_seconds(v.hint.duration_ms, 0.22, 0.12, 0.4);
            let pan = v.hint.pan.unwrap_or(0.0);
            let bend = Note {
                glide: -1.0,
                glide_time: Some(seconds * 0.6),
                ..Note::default()
            };
            kit.air(0.0, seconds, UP, 0.4, v);
            kit.tone(
                Note {
                    at: 0.01,
                    semi: 0.0,
                    dur: seconds * 0.45,
                    vel: 0.22,
                    pan,
                    ..bend
                },
                v,
            );
            let fifth = Note {
                at: 0.03,
                semi: 7.0,
                dur: seconds * 0.55,
                vel: 0.2,
                ..bend
            };
            kit.tone(
                Note {
                    pan: pan * 0.6,
                    bright: 0.3,
                    ..fifth
                },
                v,
            );
        }
        SoundGesture::Collapse => {
            let seconds = clamp_seconds(v.hint.duration_ms, 0.2, 0.1, 0.35) * 0.85;
            let pan = v.hint.pan.unwrap_or(0.0);
            let bend = Note {
                glide: 1.0,
                glide_time: Some(seconds * 0.6),
                ..Note::default()
            };
            kit.air(0.0, seconds, DOWN, 0.34, v);
            kit.tone(
                Note {
                    at: 0.008,
                    semi: 7.0,
                    dur: seconds * 0.4,
                    vel: 0.2,
                    pan,
                    ..bend
                },
                v,
            );
            let root = Note {
                at: 0.03,
                semi: 0.0,
                dur: seconds * 0.5,
                vel: 0.18,
                ..bend
            };
            kit.tone(
                Note {
                    pan: pan * 0.6,
                    ..root
                },
                v,
            );
        }

        // Menus, popovers and map previews: shorter than a modal and without a tail.
        SoundGesture::PopupOpen => {
            kit.air(0.0, 0.09, UP, 0.28, v);
            let (semi, pan) = (variant_note(v), v.hint.pan.unwrap_or(0.0));
            kit.grain(
                Grain {
                    at: 0.006,
                    semi,
                    vel: 0.36,
                    pan,
                    decay: 0.4,
                },
                v,
            );
        }
        SoundGesture::PopupClose => {
            kit.air(0.0, 0.07, DOWN, 0.2, v);
            let (semi, pan) = (variant_note(v) - 12.0, v.hint.pan.unwrap_or(0.0));
            kit.grain(
                Grain {
                    at: 0.004,
                    semi,
                    vel: 0.24,
                    pan,
                    decay: 0.3,
                },
                v,
            );
        }

        // Settle: a double latch over a short muted body.
        SoundGesture::Drop => {
            kit.click(0.0, 0.55, v);
            kit.click(0.011, 0.32, v);
            kit.tone(note(0.004, -12.0, 0.05, 0.22), v);
        }

        // The composed bubble lets go, floats to its place and settles with a small burst. The flight follows the
        // layout animation.
        SoundGesture::Send => {
            let flight = send_flight(v);
            let pan = v.hint.pan.unwrap_or(0.2);
            kit.click(0.0, 0.26, v);
            kit.air(0.0, flight, UP, 0.32, v);
            let float = Note {
                glide: -5.0,
                glide_time: Some(flight * 0.7),
                ..note(0.012, 7.0, flight * 0.55, 0.3)
            };
            kit.tone(
                Note {
                    pan: pan * 0.4,
                    bright: 0.2,
                    ..float
                },
                v,
            );
            let land = snap(v, flight);
            kit.tone(
                Note {
                    pan,
                    bright: 0.4,
                    ..note(land, 12.0, 0.07, 0.24)
                },
                v,
            );
            send_burst(kit, land, pan, 0.4, v);
        }

        // Attention, not failure: two equal pulses on a neutral fourth.
        SoundGesture::Warning => {
            kit.tone(
                Note {
                    bright: 0.2,
                    ..note(0.0, 5.0, 0.07, 0.46)
                },
                v,
            );
            kit.tone(
                Note {
                    bright: 0.1,
                    ..note(snap(v, 0.15), 5.0, 0.11, 0.42)
                },
                v,
            );
        }

        // Rewind: the line bends down like tape and steps back to the root.
        SoundGesture::Undo => {
            kit.air(0.0, 0.22, DOWN, 0.28, v);
            kit.tone(
                Note {
                    glide: 3.0,
                    glide_time: Some(0.06),
                    ..note(0.0, 7.0, 0.05, 0.28)
                },
                v,
            );
            kit.tone(note(snap(v, 0.09), 5.0, 0.05, 0.28), v);
            kit.tone(
                Note {
                    bright: 0.2,
                    ..note(snap(v, 0.18), 0.0, 0.16, 0.36)
                },
                v,
            );
        }

        SoundGesture::Achievement => achievement(kit, v),

        SoundGesture::Startup => {
            kit.air(0.0, 0.3, UP, 0.34, v);
            for (index, semi) in MOTIF.into_iter().enumerate() {
                let i = index as f64;
                let dur = if index == 3 { 0.28 } else { 0.06 };
                kit.tone(
                    Note {
                        bright: i / 3.0,
                        ..note(snap(v, 0.04 + i * 0.085), semi, dur, 0.48 + i * 0.08)
                    },
                    v,
                );
            }
        }
    }
}

/// The fractal fanfare: call, answer at double speed, an accelerating climb, the summit, and a lift that ends the
/// phrase rising in crystal.
fn achievement(kit: &dyn ThemeKit, v: &mut Voice) {
    let third = v.id.third;
    let common_climb = [
        7.0,
        v.id.sixth,
        v.id.seventh,
        12.0,
        14.0,
        12.0 + third,
        17.0,
        19.0,
    ];
    let common_chord = [0.0, 7.0, 12.0, 12.0 + third, 19.0, 24.0];
    let fanfare = v.id.fanfare;
    let climb = fanfare.map_or(&common_climb[..], |own| own.climb);
    let chord = fanfare.map_or(&common_chord[..], |own| own.chord);
    let lift = fanfare.map_or((19.0, 24.0), |own| own.lift);

    let call = [0.0, 0.14, 0.27, 0.42];
    for (index, semi) in MOTIF.into_iter().enumerate() {
        let i = index as f64;
        let dur = if index == 3 { 0.26 } else { 0.1 };
        kit.tone(
            Note {
                bright: i / 3.0,
                ..note(snap(v, call[index]), semi, dur, 0.5 + i * 0.08)
            },
            v,
        );
    }

    kit.air(0.6, 0.8, UP, 0.42, v);
    for (index, semi) in MOTIF.into_iter().enumerate() {
        let i = index as f64;
        let dur = if index == 3 { 0.14 } else { 0.055 };
        let n = note(snap(v, 0.66 + i * 0.07), semi + 12.0, dur, 0.4 + i * 0.06);
        kit.tone(
            Note {
                pan: (i - 1.5) * 0.2,
                bright: 0.8,
                ..n
            },
            v,
        );
    }

    for (index, &semi) in climb.iter().enumerate() {
        let progress = index as f64 / climb.len() as f64;
        let at = snap(v, 0.97 + 0.4 * (1.0 - (1.0 - progress).powf(0.7)));
        let n = note(at, semi, 0.05, 0.36 + progress * 0.3);
        kit.tone(
            Note {
                pan: (progress - 0.5) * 0.5,
                bright: progress,
                ..n
            },
            v,
        );
    }

    let summit = 1.42;
    kit.impact(summit, 0.5, v);
    kit.air(summit - 0.01, 1.0, DOWN, 0.46, v);
    for (index, &semi) in chord.iter().enumerate() {
        let i = index as f64;
        let pan = (i / (chord.len() - 1) as f64 - 0.5) * 0.8;
        kit.pad(
            Note {
                pan,
                ..note(summit + i * 0.012, semi, 1.7, 0.3)
            },
            v,
        );
    }
    for (index, semi) in MOTIF.into_iter().enumerate() {
        let i = index as f64;
        let at = snap(v, summit + 0.03 + i * 0.035);
        kit.grain(
            Grain {
                at,
                semi: semi + 24.0,
                vel: 0.6,
                pan: (i - 1.5) * 0.4,
                decay: 1.2,
            },
            v,
        );
    }

    kit.tone(
        Note {
            bright: 1.0,
            ..note(summit, lift.0, 0.34, 0.72)
        },
        v,
    );
    let lift_at = summit + 0.38;
    kit.tone(
        Note {
            bright: 1.0,
            ..note(snap(v, lift_at), lift.1, 1.05, 0.82)
        },
        v,
    );
    if fanfare.is_some_and(|own| own.final_hit) {
        kit.impact(lift_at, 0.55, v);
    }
    sparkle(
        kit,
        Cloud {
            at: lift_at + 0.1,
            dur: 0.75,
            count: 7,
            shape: Sparkle::Rise,
            vel: 0.44,
        },
        v,
    );
    for (i, semi, pan) in [(0.0, lift.1 + 7.0, -0.35), (1.0, lift.1 + 12.0, 0.35)] {
        let at = snap(v, lift_at + 0.92 + i * 0.12);
        kit.grain(
            Grain {
                at,
                semi,
                vel: 0.52 + i * 0.1,
                pan,
                decay: 1.6,
            },
            v,
        );
    }
}
