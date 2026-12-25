//! The material, register, harmony and space of each universe.

use crate::dsp::{NoiseColor, Shape, Wave};
use crate::engine::{SoundGesture, SoundTheme};
use crate::gestures::{
    Cloud, Grain, Note, Sparkle, ThemeKit, note, send_burst, send_flight, snap, sparkle, standard,
    variant_note,
};
use crate::reverb::ReverbSpec;
use crate::voice::{
    Envelope, FilterLfo, Flute, Fm, Glide, Modal, Noise, NoiseFilter, Out, Route, Strike, Thump,
    Tone, ToneFilter, Unison, Vibrato, Voice, Wind,
};

/// What every sound of a theme goes through. Shelves are frequency and gain; the peak, frequency, gain and Q.
#[derive(Clone, Copy, Default)]
pub struct MaterialSpec {
    pub highpass: Option<f64>,
    pub lowpass: Option<f64>,
    pub lowpass_q: Option<f64>,
    pub low_shelf: Option<(f64, f64)>,
    pub high_shelf: Option<(f64, f64)>,
    pub peak: Option<(f64, f64, f64)>,
    pub drive: f64,
    /// Bits and mix.
    pub crush: Option<(f64, f64)>,
}

#[derive(Clone, Copy)]
pub struct EchoSpec {
    pub time: f64,
    pub feedback: f64,
    pub lowpass: f64,
    pub ping_pong: bool,
    pub level: f64,
}

#[derive(Clone, Copy)]
pub struct FanfareSpec {
    pub climb: &'static [f64],
    pub chord: &'static [f64],
    pub lift: (f64, f64),
    pub final_hit: bool,
}

#[derive(Clone, Copy)]
pub struct Identity {
    pub theme: SoundTheme,
    pub root: f64,
    pub third: f64,
    pub sixth: f64,
    pub seventh: f64,
    pub error_steps: &'static [f64],
    pub error_register: f64,
    pub sparkle_scale: &'static [f64],
    pub fanfare: Option<FanfareSpec>,
    /// Seconds of the theme's clock.
    pub grid: Option<f64>,
    pub material: MaterialSpec,
    pub reverb: Option<ReverbSpec>,
    pub echo: Option<EchoSpec>,
}

// 432 Hz colours organic, crystal and atmospheric families; digital families stay at concert pitch; Cyber runs slightly
// sharp for tension.
const T432: f64 = 432.0 / 440.0;
const T444: f64 = 444.0 / 440.0;

/// A note by its semitones from A4.
fn note_hz(semitones: i32) -> f64 {
    440.0 * 2f64.powf(f64::from(semitones) / 12.0)
}

const A3: i32 = -12;
const A4: i32 = 0;
const C5: i32 = 3;
const C_SHARP_5: i32 = 4;
const D3: i32 = -19;
const D5: i32 = 5;
const E4: i32 = -5;
const E6: i32 = 19;
const F4: i32 = -4;
const G4: i32 = -2;

const fn room(
    seconds: f64,
    predelay: f64,
    brightness: f64,
    early: f64,
    level: f64,
) -> Option<ReverbSpec> {
    Some(ReverbSpec {
        seconds,
        predelay,
        brightness,
        early,
        level,
    })
}

const fn repeats(
    time: f64,
    feedback: f64,
    lowpass: f64,
    ping_pong: bool,
    level: f64,
) -> Option<EchoSpec> {
    Some(EchoSpec {
        time,
        feedback,
        lowpass,
        ping_pong,
        level,
    })
}

pub fn identity(theme: SoundTheme) -> Identity {
    // A major theme at concert pitch, dry and untouched: each one says what it changes.
    let plain = Identity {
        theme,
        root: note_hz(A4),
        third: 4.0,
        sixth: 9.0,
        seventh: 11.0,
        error_steps: &[],
        error_register: -5.0,
        sparkle_scale: &[],
        fanfare: None,
        grid: None,
        material: MaterialSpec::default(),
        reverb: None,
        echo: None,
    };
    match theme {
        SoundTheme::Light => Identity {
            root: note_hz(D5) * T432,
            error_steps: &[0.0, -2.0],
            sparkle_scale: &[24.0, 26.0, 28.0, 31.0, 33.0, 35.0],
            material: MaterialSpec {
                highpass: Some(150.0),
                high_shelf: Some((9_000.0, 2.5)),
                ..MaterialSpec::default()
            },
            reverb: room(1.9, 0.014, 0.9, 0.35, 0.9),
            ..plain
        },
        SoundTheme::Dark => Identity {
            root: note_hz(A3) * T432,
            third: 3.0,
            sixth: 8.0,
            seventh: 10.0,
            error_steps: &[0.0, -7.0],
            error_register: 5.0,
            sparkle_scale: &[12.0, 15.0, 19.0, 22.0, 24.0, 27.0],
            material: MaterialSpec {
                highpass: Some(45.0),
                lowpass: Some(4_600.0),
                lowpass_q: Some(0.6),
                low_shelf: Some((160.0, 2.0)),
                drive: 1.3,
                ..MaterialSpec::default()
            },
            reverb: room(2.7, 0.028, 0.22, 0.3, 1.0),
            ..plain
        },
        SoundTheme::Matrix => Identity {
            third: 3.0,
            sixth: 8.0,
            seventh: 10.0,
            error_steps: &[0.0, 1.0],
            sparkle_scale: &[12.0, 13.0, 19.0, 24.0, 25.0, 31.0],
            grid: Some(0.03),
            material: MaterialSpec {
                highpass: Some(190.0),
                lowpass: Some(6_200.0),
                drive: 1.5,
                crush: Some((6.0, 0.22)),
                ..MaterialSpec::default()
            },
            reverb: room(0.35, 0.004, 0.5, 0.9, 0.6),
            echo: repeats(0.145, 0.24, 3_800.0, true, 0.7),
            ..plain
        },
        SoundTheme::Cyber => Identity {
            root: note_hz(E4) * T444,
            seventh: 10.0,
            error_steps: &[0.0, -3.0],
            sparkle_scale: &[24.0, 26.0, 30.0, 31.0, 34.0, 36.0],
            // The voicing that gave chills: added sixth and thirteenth.
            fanfare: Some(FanfareSpec {
                climb: &[4.0, 7.0, 9.0, 12.0, 14.0, 16.0, 19.0],
                chord: &[0.0, 12.0, 16.0, 21.0, 24.0, 28.0],
                lift: (21.0, 28.0),
                final_hit: false,
            }),
            material: MaterialSpec {
                highpass: Some(70.0),
                lowpass: Some(11_000.0),
                lowpass_q: Some(1.1),
                drive: 3.2,
                crush: Some((8.0, 0.14)),
                ..MaterialSpec::default()
            },
            reverb: room(1.3, 0.01, 0.85, 0.5, 0.7),
            echo: repeats(0.12, 0.32, 7_000.0, true, 0.75),
            ..plain
        },
        SoundTheme::Sangre => Identity {
            root: note_hz(D3) * T432,
            third: 3.0,
            sixth: 8.0,
            seventh: 10.0,
            error_steps: &[0.0, -6.0, -12.0],
            error_register: 12.0,
            sparkle_scale: &[24.0, 25.0, 28.0, 31.0, 36.0, 37.0],
            // Harmonic-minor climb into a minor bloom, then a second hit: conquest.
            fanfare: Some(FanfareSpec {
                climb: &[7.0, 8.0, 11.0, 12.0, 13.0, 15.0, 17.0, 19.0],
                chord: &[0.0, 7.0, 12.0, 15.0, 19.0, 24.0],
                lift: (19.0, 24.0),
                final_hit: true,
            }),
            material: MaterialSpec {
                highpass: Some(42.0),
                lowpass: Some(6_800.0),
                low_shelf: Some((120.0, 2.5)),
                drive: 4.0,
                ..MaterialSpec::default()
            },
            reverb: room(2.4, 0.036, 0.3, 0.45, 0.9),
            ..plain
        },
        SoundTheme::Win99 => Identity {
            root: note_hz(F4) * T432,
            error_steps: &[0.0, -1.0, -6.0],
            sparkle_scale: &[12.0, 16.0, 19.0, 23.0, 26.0, 28.0],
            material: MaterialSpec {
                highpass: Some(170.0),
                lowpass: Some(4_700.0),
                lowpass_q: Some(1.2),
                drive: 2.0,
                ..MaterialSpec::default()
            },
            reverb: room(1.6, 0.02, 0.45, 0.55, 0.7),
            echo: repeats(0.29, 0.38, 2_400.0, false, 0.8),
            ..plain
        },
        SoundTheme::Pixel => Identity {
            root: note_hz(C5),
            error_steps: &[0.0, -7.0],
            sparkle_scale: &[24.0, 28.0, 31.0, 36.0, 40.0, 43.0],
            grid: Some(0.035),
            material: MaterialSpec {
                highpass: Some(60.0),
                ..MaterialSpec::default()
            },
            echo: repeats(0.095, 0.28, 9_000.0, true, 0.6),
            ..plain
        },
        SoundTheme::Bitcoin => Identity {
            root: note_hz(G4) * T432,
            error_steps: &[0.0, -6.0],
            sparkle_scale: &[24.0, 28.0, 31.0, 35.0, 36.0],
            material: MaterialSpec {
                highpass: Some(90.0),
                peak: Some((3_200.0, 3.0, 0.8)),
                drive: 1.4,
                ..MaterialSpec::default()
            },
            reverb: room(1.1, 0.008, 0.8, 0.7, 0.75),
            ..plain
        },
        SoundTheme::Y2k => Identity {
            root: note_hz(C_SHARP_5) * T432,
            error_steps: &[0.0, -4.0],
            sparkle_scale: &[24.0, 26.0, 28.0, 31.0, 33.0, 35.0],
            material: MaterialSpec {
                highpass: Some(150.0),
                high_shelf: Some((10_000.0, 3.0)),
                ..MaterialSpec::default()
            },
            reverb: room(2.2, 0.018, 0.95, 0.25, 0.85),
            echo: repeats(0.11, 0.34, 8_000.0, true, 0.55),
            ..plain
        },
        SoundTheme::Nora94 => Identity {
            root: note_hz(A4) * T432,
            third: 3.0,
            seventh: 10.0,
            error_steps: &[0.0, -2.0, -7.0],
            sparkle_scale: &[12.0, 14.0, 15.0, 19.0, 21.0, 24.0],
            material: MaterialSpec {
                highpass: Some(75.0),
                lowpass: Some(8_200.0),
                drive: 1.6,
                ..MaterialSpec::default()
            },
            reverb: room(3.0, 0.03, 0.4, 0.05, 0.85),
            echo: repeats(0.36, 0.22, 1_800.0, false, 0.6),
            ..plain
        },
    }
}

pub fn kit(theme: SoundTheme) -> &'static dyn ThemeKit {
    match theme {
        SoundTheme::Light => &LightKit,
        SoundTheme::Dark => &DarkKit,
        SoundTheme::Matrix => &MatrixKit,
        SoundTheme::Cyber => &CyberKit,
        SoundTheme::Sangre => &SangreKit,
        SoundTheme::Win99 => &Win99Kit,
        SoundTheme::Pixel => &PixelKit,
        SoundTheme::Bitcoin => &BitcoinKit,
        SoundTheme::Y2k => &Y2kKit,
        SoundTheme::Nora94 => &Nora94Kit,
    }
}

const GLASS_RATIOS: [f64; 4] = [1.0, 2.32, 4.25, 6.63];
const COIN_RATIOS: [f64; 4] = [1.0, 2.76, 5.4, 8.93];
const BLADE_RATIOS: [f64; 4] = [1.0, 1.59, 2.14, 2.83];
/// A bar's series over an octave below.
const OBSIDIAN_RATIOS: [f64; 4] = [1.0, 3.93, 9.24, 0.5];

const DRY: Route = Route {
    pan: 0.0,
    verb: 0.0,
    echo: 0.0,
    out: Out::Main,
};
const CLEAN: Route = Route {
    out: Out::Clean,
    ..DRY
};

fn semitones(semi: f64) -> f64 {
    2f64.powf(semi / 12.0)
}

/// Where a note that glides starts, as a ratio of its pitch.
fn glide_ratio(n: &Note) -> Option<f64> {
    (n.glide != 0.0).then(|| semitones(n.glide))
}

/// The glide of a note that has one.
fn glide(n: &Note, time: f64) -> Option<Glide> {
    glide_ratio(n).map(|from_ratio| Glide {
        from_ratio,
        time: n.glide_time.unwrap_or(time),
    })
}

/// The glide of a note, or the theme's own scoop.
fn glide_or(n: &Note, from_ratio: f64, time: f64) -> Option<Glide> {
    Some(Glide {
        from_ratio: glide_ratio(n).unwrap_or(from_ratio),
        time: n.glide_time.unwrap_or(time),
    })
}

fn slide(from_ratio: f64, time: f64) -> Option<Glide> {
    Some(Glide { from_ratio, time })
}

/// How long a strike should ring for a musical length.
fn ring_for(n: &Note, low: f64, high: f64) -> f64 {
    crate::dsp::clamp(n.dur / 0.3, low, high)
}

fn pick(condition: bool, yes: f64, no: f64) -> f64 {
    if condition { yes } else { no }
}

/// A sweep between two frequencies, up when the air rises.
fn travel(shape: Shape, rises: bool, low: f64, high: f64, q: f64) -> Option<NoiseFilter> {
    let (from, to) = if rises { (low, high) } else { (high, low) };
    Some(NoiseFilter::sweep(shape, from, to, q))
}

fn still(shape: Shape, from: f64, q: f64) -> Option<NoiseFilter> {
    Some(NoiseFilter::fixed(shape, from, q))
}

/// Light: prism glass.
struct LightKit;

impl ThemeKit for LightKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        let ring = ring_for(&n, 0.45, 2.4) * pick(n.muted, 0.45, 1.0);
        let upper = pick(n.muted, 0.3, 1.0);
        let beat = 0.7 + v.rng() * 0.6;
        let level = if n.muted {
            0.02
        } else {
            0.07 + n.bright * 0.05
        };
        v.modal(Modal {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.3 * n.vel,
            ratios: &GLASS_RATIOS,
            gains: &[1.0, 0.36 * upper, 0.14 * upper, 0.05 * upper],
            decays: &[ring, 0.46 * ring, 0.2 * ring, 0.09 * ring],
            beat,
            bend: glide_ratio(&n),
            bend_time: n.glide_time,
            strike: Some(Strike::new(level, Shape::Highpass, 5_200.0, 0.01)),
            tilt: Some(1.2),
            route: Route {
                pan: n.pan,
                verb: 0.32,
                ..CLEAN
            },
            ..Modal::default()
        });
        if !n.muted {
            // Refraction: a faint FM glint an octave up, mirrored in the stereo field.
            v.fm(Fm {
                at: n.at,
                freq: v.hz(n.semi + 12.0),
                vel: 0.045 * n.vel * (1.0 + n.bright),
                ratio: 3.5,
                index: 0.8,
                t60: 0.22 * ring,
                route: Route {
                    pan: -n.pan,
                    verb: 0.5,
                    ..CLEAN
                },
                ..Fm::default()
            });
        }
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.fm(Fm {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.12 * n.vel,
            ratio: 1.0,
            index: 0.35,
            attack: Some(0.06),
            hold: n.dur * 0.5,
            t60: n.dur,
            index_t60: Some(n.dur),
            route: Route {
                pan: n.pan,
                verb: 0.55,
                ..CLEAN
            },
            ..Fm::default()
        });
        v.modal(Modal {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.11 * n.vel,
            ratios: &GLASS_RATIOS[..3],
            gains: &[1.0, 0.3, 0.1],
            decays: &[n.dur * 1.4, n.dur * 0.6, 0.3],
            beat: 1.1,
            route: Route {
                pan: -n.pan * 0.5,
                verb: 0.5,
                ..CLEAN
            },
            ..Modal::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.modal(Modal {
            at,
            freq: v.hz(24.0),
            vel: 0.34 * vel,
            ratios: &[1.0, 2.76, 5.4],
            gains: &[1.0, 0.32, 0.1],
            decays: &[0.075, 0.04, 0.02],
            strike: Some(Strike::new(0.16, Shape::Highpass, 7_000.0, 0.006)),
            route: CLEAN,
            ..Modal::default()
        });
        v.modal(Modal {
            at,
            freq: v.hz(12.0),
            vel: 0.12 * vel,
            ratios: &GLASS_RATIOS,
            gains: &[1.0, 0.3, 0.1, 0.04],
            decays: &[0.12, 0.06, 0.03, 0.02],
            route: CLEAN,
            ..Modal::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        let (from, to) = if rises {
            (2_400.0, 8_000.0)
        } else {
            (7_000.0, 2_600.0)
        };
        v.noise(Noise {
            at,
            dur,
            vel: 0.1 * vel,
            color: NoiseColor::Pink,
            envelope: Envelope::Swell,
            attack: Some(dur * pick(rises, 0.55, 0.2)),
            filter: Some(NoiseFilter::sweep(Shape::Highpass, from, to, 0.5)),
            route: Route { verb: 0.3, ..CLEAN },
            ..Noise::default()
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.modal(Modal {
            at: g.at,
            freq: v.hz(g.semi),
            vel: 0.13 * g.vel,
            ratios: &GLASS_RATIOS[..3],
            gains: &[1.0, 0.3, 0.1],
            decays: &[0.5 * g.decay, 0.2 * g.decay, 0.08],
            beat: 1.3,
            strike: Some(Strike::new(0.04, Shape::Highpass, 8_000.0, 0.004)),
            route: Route {
                pan: g.pan,
                verb: 0.6,
                echo: 0.15,
                ..CLEAN
            },
            ..Modal::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.thump(Thump {
            at,
            from: v.hz(-24.0) * 1.6,
            to: v.hz(-24.0),
            t60: 0.7,
            vel: 0.22 * vel,
            route: Route { verb: 0.4, ..CLEAN },
        });
        v.noise(Noise {
            at,
            dur: 0.5,
            vel: 0.06 * vel,
            color: NoiseColor::Pink,
            envelope: Envelope::Swell,
            attack: Some(0.08),
            filter: still(Shape::Highpass, 3_000.0, 0.5),
            route: Route { verb: 0.6, ..CLEAN },
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.8),
            vel: 0.2 * vel,
            attack: dur * 0.25,
            dur: dur * 0.4,
            release: dur * 0.5,
            route: Route { verb: 0.3, ..CLEAN },
            ..Tone::default()
        });
    }

    // Keep the prism airy, but with a lower glass partial and a slower attack, so hover cannot read as Select.
    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        if action != SoundGesture::Hover {
            return false;
        }
        self.air(0.0, 0.095, true, 0.42, v);
        let pan = (v.rng() - 0.5) * 0.28;
        v.modal(Modal {
            at: 0.012,
            freq: v.hz(-5.0),
            vel: 0.055,
            ratios: &GLASS_RATIOS[..3],
            gains: &[1.0, 0.24, 0.07],
            decays: &[0.11, 0.05, 0.025],
            attack: Some(0.012),
            tilt: Some(0.8),
            route: Route {
                pan,
                verb: 0.28,
                ..CLEAN
            },
            ..Modal::default()
        });
        true
    }
}

/// Dark: obsidian mallet and a deep room.
struct DarkKit;

impl ThemeKit for DarkKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        let ring = ring_for(&n, 0.5, 2.6) * pick(n.muted, 0.55, 1.0);
        let gains = if n.muted {
            [1.0, 0.08, 0.01, 0.08]
        } else {
            [1.0, 0.22, 0.05, 0.3]
        };
        v.modal(Modal {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.34 * n.vel,
            ratios: &OBSIDIAN_RATIOS,
            gains: &gains,
            decays: &[0.9 * ring, 0.22 * ring, 0.07, 1.1 * ring],
            beat: 0.5,
            bend: glide_ratio(&n),
            bend_time: n.glide_time,
            strike: Some(Strike {
                color: NoiseColor::Brown,
                ..Strike::new(0.05, Shape::Lowpass, 1_400.0, 0.018)
            }),
            tilt: Some(0.8),
            route: Route {
                pan: n.pan,
                verb: 0.35,
                ..DRY
            },
            ..Modal::default()
        });
        v.fm(Fm {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.07 * n.vel,
            ratio: 1.0,
            index: pick(n.muted, 0.5, 1.4),
            t60: 0.35 * ring,
            index_t60: Some(0.12),
            route: Route {
                pan: -n.pan,
                verb: 0.3,
                ..DRY
            },
            ..Fm::default()
        });
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.18 * n.vel,
            wave: Wave::Triangle,
            unison: Some(Unison {
                count: 2,
                cents: 7.0,
                spread: 0.5,
            }),
            attack: 0.14,
            dur: n.dur * 0.7,
            release: n.dur * 0.8,
            filter: Some(ToneFilter {
                from: 380.0,
                to: 1_500.0,
                q: 0.9,
                time: Some(n.dur),
                ..ToneFilter::DEFAULT
            }),
            route: Route {
                pan: n.pan,
                verb: 0.55,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        // Felt "tok": a low body, with the definition in the 400 Hz–2 kHz band so it survives a small speaker.
        v.thump(Thump {
            at,
            from: 260.0,
            to: 170.0,
            t60: 0.05,
            vel: 0.32 * vel,
            ..Thump::default()
        });
        v.noise(Noise {
            at,
            dur: 0.022,
            vel: 0.2 * vel,
            color: NoiseColor::Pink,
            filter: still(Shape::Bandpass, 1_500.0, 0.9),
            ..Noise::default()
        });
        v.modal(Modal {
            at,
            freq: v.hz(12.0),
            vel: 0.22 * vel,
            ratios: &OBSIDIAN_RATIOS[..2],
            gains: &[1.0, 0.2],
            decays: &[0.09, 0.03],
            ..Modal::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur,
            vel: 0.3 * vel,
            color: NoiseColor::Brown,
            envelope: Envelope::Swell,
            attack: Some(dur * pick(rises, 0.5, 0.2)),
            filter: travel(Shape::Bandpass, rises, 240.0, 950.0, 0.9),
            route: Route { verb: 0.35, ..DRY },
            ..Noise::default()
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.fm(Fm {
            at: g.at,
            freq: v.hz(g.semi),
            vel: 0.06 * g.vel,
            ratio: 3.5,
            index: 1.3,
            t60: 0.7 * g.decay,
            index_t60: Some(0.08),
            route: Route {
                pan: g.pan,
                verb: 0.7,
                ..DRY
            },
            ..Fm::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        let route = Route { verb: 0.3, ..DRY };
        v.thump(Thump {
            at,
            from: 95.0,
            to: 46.0,
            t60: 0.6,
            vel: 0.24 * vel,
            route,
        });
        v.noise(Noise {
            at,
            dur: 0.6,
            vel: 0.16 * vel,
            color: NoiseColor::Brown,
            envelope: Envelope::Swell,
            attack: Some(0.1),
            filter: still(Shape::Lowpass, 320.0, 0.6),
            route: Route { verb: 0.4, ..DRY },
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.8),
            vel: 0.16 * vel,
            wave: Wave::Triangle,
            attack: dur * 0.3,
            dur: dur * 0.35,
            release: dur * 0.6,
            filter: Some(ToneFilter {
                from: 260.0,
                to: 520.0,
                ..ToneFilter::DEFAULT
            }),
            route: Route { verb: 0.25, ..DRY },
            ..Tone::default()
        });
    }
}

/// Matrix: covert protocol on a 30 ms clock.
struct MatrixKit;

impl ThemeKit for MatrixKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        let at = snap(v, n.at);
        let freq = v.hz(n.semi);
        let from = (freq * pick(n.muted, 1.4, 2.6)).min(6_000.0);
        v.tone(Tone {
            at,
            freq,
            glide: glide(&n, 0.06),
            vel: 0.2 * n.vel,
            wave: Wave::Pulse25,
            attack: 0.002,
            dur: n.dur.min(0.075),
            release: 0.025,
            gated: true,
            filter: Some(ToneFilter {
                shape: Shape::Bandpass,
                from,
                q: 2.4,
                ..ToneFilter::DEFAULT
            }),
            route: Route {
                pan: n.pan,
                echo: 0.18,
                ..DRY
            },
            ..Tone::default()
        });
        if n.dur > 0.12 && !n.muted {
            // A long protocol note resolves into a pure narrow-band confirmation.
            v.tone(Tone {
                at: at + 0.03,
                freq,
                vel: 0.1 * n.vel,
                wave: Wave::Triangle,
                attack: 0.01,
                dur: n.dur * 0.7,
                release: 0.14,
                filter: Some(ToneFilter {
                    shape: Shape::Bandpass,
                    from: freq * 1.3,
                    q: 2.0,
                    ..ToneFilter::DEFAULT
                }),
                route: Route {
                    pan: -n.pan,
                    echo: 0.3,
                    ..DRY
                },
                ..Tone::default()
            });
        }
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: snap(v, n.at),
            freq: v.hz(n.semi),
            vel: 0.12 * n.vel,
            wave: Wave::Triangle,
            attack: 0.04,
            dur: n.dur * 0.7,
            release: n.dur * 0.4,
            filter: Some(ToneFilter {
                shape: Shape::Bandpass,
                from: v.hz(n.semi) * 1.5,
                q: 1.6,
                ..ToneFilter::DEFAULT
            }),
            vibrato: Some(Vibrato {
                rate: 6.2,
                cents: 3.0,
                delay: 0.1,
            }),
            route: Route {
                pan: n.pan,
                verb: 0.2,
                echo: 0.4,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur: 0.006,
            vel: 0.5 * vel,
            filter: still(Shape::Bandpass, 3_200.0, 7.0),
            ..Noise::default()
        });
        v.noise(Noise {
            at: at + 0.011,
            dur: 0.004,
            vel: 0.2 * vel,
            filter: still(Shape::Bandpass, 2_600.0, 6.0),
            ..Noise::default()
        });
        v.tone(Tone {
            at,
            freq: 1_760.0,
            vel: 0.12 * vel,
            wave: Wave::Square,
            attack: 0.0008,
            dur: 0.01,
            release: 0.004,
            gated: true,
            filter: Some(ToneFilter {
                shape: Shape::Bandpass,
                from: 2_600.0,
                q: 3.0,
                ..ToneFilter::DEFAULT
            }),
            ..Tone::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur,
            vel: 0.2 * vel,
            envelope: Envelope::Swell,
            attack: Some(dur * 0.5),
            filter: travel(Shape::Bandpass, rises, 700.0, 4_300.0, 5.0),
            ..Noise::default()
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.tone(Tone {
            at: snap(v, g.at),
            freq: v.hz(g.semi),
            vel: 0.09 * g.vel,
            wave: Wave::Pulse12,
            attack: 0.001,
            dur: 0.022,
            release: 0.008,
            gated: true,
            route: Route {
                pan: g.pan,
                echo: 0.35,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.thump(Thump {
            at,
            from: 180.0,
            to: 70.0,
            t60: 0.16,
            vel: 0.35 * vel,
            ..Thump::default()
        });
        v.noise(Noise {
            at,
            dur: 0.05,
            vel: 0.12 * vel,
            color: NoiseColor::Lfsr,
            rate: 0.5,
            filter: still(Shape::Lowpass, 1_800.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.5),
            vel: 0.2 * vel,
            wave: Wave::Triangle,
            attack: 0.02,
            dur: dur * 0.6,
            release: dur * 0.35,
            filter: Some(ToneFilter {
                from: 400.0,
                to: 900.0,
                ..ToneFilter::DEFAULT
            }),
            ..Tone::default()
        });
    }

    // A packet leaves on the clock: four data bits climb the grid, then the receiver answers with a two-pulse ACK where
    // the message lands.
    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        if action != SoundGesture::Send {
            return false;
        }
        let flight = send_flight(v);
        let pan = v.hint.pan.unwrap_or(0.2);
        self.click(0.0, 0.3, v);
        self.air(0.0, flight, true, 0.2, v);
        for (i, step) in [(0.0, 0.0), (1.0, 3.0), (2.0, 7.0), (3.0, 10.0)] {
            let (at, vel) = (0.03 + i * 0.03, 0.5 + i * 0.1);
            self.grain(
                Grain {
                    at,
                    semi: 12.0 + step,
                    vel,
                    pan: (pan * i) / 3.0,
                    decay: 0.6,
                },
                v,
            );
        }
        let land = snap(v, flight);
        self.tone(
            Note {
                pan,
                ..note(land, 12.0, 0.03, 0.36)
            },
            v,
        );
        self.tone(
            Note {
                pan,
                ..note(land + 0.06, 19.0, 0.04, 0.3)
            },
            v,
        );
        true
    }
}

/// Cyber: neon supersaw, resonant filter and pulse-locked glitches.
struct CyberKit;

impl ThemeKit for CyberKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        // Held notes become a singing lead: the filter opens and a delayed vibrato arrives.
        let held = n.dur >= 0.45 && !n.muted;
        let (from, to, q, time) = if n.muted {
            (1_300.0, 480.0, 3.0, 0.1)
        } else if held {
            (1_800.0, 7_800.0, 3.2, n.dur * 0.7)
        } else {
            (6_200.0 + n.bright * 2_000.0, 1_700.0, 4.5, 0.14)
        };
        let unison = if held {
            Unison {
                count: 5,
                cents: 18.0,
                spread: 0.7,
            }
        } else {
            Unison {
                count: 3,
                cents: 14.0,
                spread: 0.55,
            }
        };
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            glide: glide(&n, 0.05).or(if held { slide(0.97, 0.06) } else { None }),
            vel: pick(held, 0.2, 0.17) * n.vel,
            wave: Wave::Sawtooth,
            unison: Some(unison),
            attack: pick(held, 0.012, 0.003),
            dur: n.dur * pick(held, 0.8, 0.6),
            release: 0.1 + n.dur * 0.3,
            filter: Some(ToneFilter {
                from,
                to,
                q,
                time: Some(time),
                ..ToneFilter::DEFAULT
            }),
            vibrato: held.then_some(Vibrato {
                rate: 5.6,
                cents: 14.0,
                delay: 0.2,
            }),
            route: Route {
                pan: n.pan,
                verb: pick(held, 0.3, 0.15),
                echo: pick(held, 0.34, 0.22),
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        // Long blooms open wide, like a synthwave pad swelling under the lead.
        let long = n.dur > 1.0;
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.12 * n.vel,
            wave: Wave::Sawtooth,
            unison: Some(Unison {
                count: 5,
                cents: 20.0,
                spread: 0.75,
            }),
            attack: 0.06,
            dur: n.dur * 0.7,
            release: n.dur * 0.6,
            filter: Some(ToneFilter {
                from: 700.0,
                to: pick(long, 5_600.0, 3_600.0),
                q: pick(long, 3.0, 2.2),
                time: Some(n.dur * 0.8),
                steep: true,
                ..ToneFilter::DEFAULT
            }),
            route: Route {
                pan: n.pan,
                verb: 0.35,
                echo: 0.2,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: 1_500.0,
            glide: slide(2.6, 0.025),
            vel: 0.2 * vel,
            wave: Wave::Sawtooth,
            attack: 0.0008,
            dur: 0.02,
            release: 0.02,
            filter: Some(ToneFilter {
                shape: Shape::Bandpass,
                from: 3_600.0,
                q: 5.0,
                ..ToneFilter::DEFAULT
            }),
            ..Tone::default()
        });
        v.noise(Noise {
            at,
            dur: 0.012,
            vel: 0.25 * vel,
            filter: still(Shape::Highpass, 5_500.0, 0.7),
            ..Noise::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur,
            vel: 0.16 * vel,
            envelope: Envelope::Swell,
            attack: Some(dur * 0.45),
            filter: travel(Shape::Bandpass, rises, 2_400.0, 9_500.0, 2.8),
            route: Route { echo: 0.2, ..DRY },
            ..Noise::default()
        });
        if dur > 0.15 {
            v.noise(Noise {
                at: at + dur * 0.55,
                dur: 0.05,
                vel: 0.1 * vel,
                pattern: &[0.0, 0.03],
                pattern_length: 0.012,
                filter: still(Shape::Bandpass, 5_000.0, 3.0),
                ..Noise::default()
            });
        }
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        let from = (v.hz(g.semi) * 2.0).min(9_000.0);
        v.tone(Tone {
            at: g.at,
            freq: v.hz(g.semi),
            vel: 0.07 * g.vel,
            wave: Wave::Square,
            attack: 0.001,
            dur: 0.025,
            release: 0.03 * g.decay,
            filter: Some(ToneFilter {
                shape: Shape::Bandpass,
                from,
                q: 3.0,
                ..ToneFilter::DEFAULT
            }),
            route: Route {
                pan: g.pan,
                verb: 0.2,
                echo: 0.45,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.thump(Thump {
            at,
            from: 150.0,
            to: 44.0,
            t60: 0.38,
            vel: 0.5 * vel,
            ..Thump::default()
        });
        v.noise(Noise {
            at,
            dur: 0.08,
            vel: 0.2 * vel,
            filter: still(Shape::Highpass, 4_000.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.7),
            vel: 0.22 * vel,
            wave: Wave::Sawtooth,
            attack: 0.02,
            dur: dur * 0.6,
            release: dur * 0.4,
            filter: Some(ToneFilter {
                from: 300.0,
                to: 1_400.0,
                q: 6.0,
                time: Some(dur),
                steep: true,
                ..ToneFilter::DEFAULT
            }),
            route: Route { echo: 0.1, ..DRY },
            ..Tone::default()
        });
    }

    // A neon shot: the saw zaps up an octave and the bubble lands as a glitch burst.
    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        if action != SoundGesture::Send {
            return false;
        }
        let flight = send_flight(v);
        let pan = v.hint.pan.unwrap_or(0.2);
        self.click(0.0, 0.3, v);
        self.air(0.0, flight, true, 0.28, v);
        let zap = Note {
            glide: -12.0,
            glide_time: Some(flight * 0.6),
            ..note(0.01, 12.0, flight * 0.5, 0.28)
        };
        self.tone(
            Note {
                pan: pan * 0.4,
                bright: 0.3,
                ..zap
            },
            v,
        );
        send_burst(self, flight, pan, 0.46, v);
        true
    }
}

/// Sangre: gothic organ, blade metal and a wobbling sub.
struct SangreKit;

fn blade_glint(v: &mut Voice, at: f64, freq: f64, vel: f64, decay: f64, pan: f64) {
    v.modal(Modal {
        at,
        freq,
        vel,
        ratios: &BLADE_RATIOS,
        gains: &[1.0, 0.5, 0.35, 0.2],
        decays: &[0.45 * decay, 0.3 * decay, 0.18, 0.1],
        strike: Some(Strike::new(0.05, Shape::Highpass, 5_000.0, 0.004)),
        route: Route {
            pan,
            verb: 0.5,
            ..DRY
        },
        ..Modal::default()
    });
}

impl ThemeKit for SangreKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            glide: glide(&n, 0.06),
            vel: 0.2 * n.vel,
            wave: Wave::Organ,
            unison: Some(Unison {
                count: 2,
                cents: 6.0,
                spread: 0.0,
            }),
            attack: 0.01,
            dur: n.dur * 0.7,
            release: 0.15 + n.dur * 0.35,
            filter: Some(ToneFilter {
                from: if n.muted {
                    900.0
                } else {
                    2_200.0 + n.bright * 1_800.0
                },
                q: 1.1,
                ..ToneFilter::DEFAULT
            }),
            route: Route {
                pan: n.pan,
                verb: 0.28,
                ..DRY
            },
            ..Tone::default()
        });
        if !n.muted {
            let freq = v.hz(n.semi) * 4.02;
            blade_glint(v, n.at, freq, 0.05 * n.vel, 0.8, -n.pan);
        }
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        // Leslie-like pulse on long chords: the distorted organ breathes.
        let filter = if n.dur > 1.0 {
            ToneFilter {
                from: 1_600.0,
                to: 3_200.0,
                time: Some(n.dur),
                lfo: Some(FilterLfo {
                    rate: 6.8,
                    rate_to: 5.2,
                    depth: 700.0,
                }),
                ..ToneFilter::DEFAULT
            }
        } else {
            ToneFilter {
                from: 1_400.0,
                to: 2_600.0,
                time: Some(n.dur),
                ..ToneFilter::DEFAULT
            }
        };
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.15 * n.vel,
            wave: Wave::Organ,
            unison: Some(Unison {
                count: 3,
                cents: 8.0,
                spread: 0.4,
            }),
            attack: 0.05,
            dur: n.dur * 0.7,
            release: n.dur * 0.6,
            filter: Some(filter),
            route: Route {
                pan: n.pan,
                verb: 0.45,
                ..DRY
            },
            ..Tone::default()
        });
        if n.semi <= 0.0 {
            v.tone(Tone {
                at: n.at,
                freq: v.hz(n.semi - 12.0),
                vel: 0.05 * n.vel,
                wave: Wave::Sawtooth,
                attack: 0.04,
                dur: n.dur * 0.6,
                release: n.dur * 0.4,
                filter: Some(ToneFilter {
                    from: 260.0,
                    q: 5.0,
                    lfo: Some(FilterLfo {
                        rate: 5.5,
                        rate_to: 9.0,
                        depth: 180.0,
                    }),
                    ..ToneFilter::DEFAULT
                }),
                ..Tone::default()
            });
        }
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        // The cut reads first; the weight is a short low-mid knock rather than sub.
        v.noise(Noise {
            at,
            dur: 0.035,
            vel: 0.34 * vel,
            filter: Some(NoiseFilter::sweep(Shape::Highpass, 3_200.0, 9_000.0, 0.8)),
            ..Noise::default()
        });
        v.modal(Modal {
            at,
            freq: 1_150.0,
            vel: 0.18 * vel,
            ratios: &[1.0, 2.76, 5.4],
            gains: &[1.0, 0.45, 0.2],
            decays: &[0.14, 0.07, 0.035],
            ..Modal::default()
        });
        v.thump(Thump {
            at,
            from: 190.0,
            to: 95.0,
            t60: 0.06,
            vel: 0.2 * vel,
            ..Thump::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur,
            vel: 0.22 * vel,
            envelope: Envelope::Swell,
            attack: Some(dur * 0.4),
            filter: travel(Shape::Bandpass, rises, 520.0, 2_800.0, 2.2),
            route: Route { verb: 0.2, ..DRY },
            ..Noise::default()
        });
        blade_glint(v, at + dur * 0.35, 1_850.0, 0.03 * vel, 0.7, 0.0);
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        let freq = v.hz(g.semi);
        blade_glint(v, g.at, freq, 0.07 * g.vel, g.decay, g.pan);
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.thump(Thump {
            at,
            from: 88.0,
            to: 38.0,
            t60: 0.5,
            vel: 0.36 * vel,
            ..Thump::default()
        });
        v.noise(Noise {
            at,
            dur: 0.35,
            vel: 0.3 * vel,
            color: NoiseColor::Brown,
            filter: still(Shape::Lowpass, 450.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
        v.noise(Noise {
            at,
            dur: 0.06,
            vel: 0.18 * vel,
            filter: still(Shape::Bandpass, 2_400.0, 1.0),
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.8),
            vel: 0.13 * vel,
            wave: Wave::Sawtooth,
            attack: 0.03,
            dur: dur * 0.6,
            release: dur * 0.4,
            filter: Some(ToneFilter {
                from: 220.0,
                to: 900.0,
                q: 6.0,
                time: Some(dur),
                lfo: Some(FilterLfo {
                    rate: 4.0,
                    rate_to: 13.0,
                    depth: 260.0,
                }),
                steep: true,
                ..ToneFilter::DEFAULT
            }),
            route: Route { verb: 0.15, ..DRY },
            ..Tone::default()
        });
    }

    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        match action {
            // A thrown dagger: the blade cuts the air and sinks into wood with a short knock.
            SoundGesture::Send => {
                let flight = send_flight(v);
                let pan = v.hint.pan.unwrap_or(0.2);
                v.noise(Noise {
                    dur: flight,
                    vel: 0.16,
                    envelope: Envelope::Swell,
                    attack: Some(flight * 0.7),
                    filter: Some(NoiseFilter::sweep(Shape::Bandpass, 600.0, 3_200.0, 2.4)),
                    ..Noise::default()
                });
                let cut = Note {
                    glide: -5.0,
                    glide_time: Some(flight * 0.7),
                    ..note(0.015, 7.0, flight * 0.5, 0.26)
                };
                self.tone(
                    Note {
                        pan: pan * 0.4,
                        ..cut
                    },
                    v,
                );
                v.thump(Thump {
                    at: flight,
                    from: 210.0,
                    to: 110.0,
                    t60: 0.07,
                    vel: 0.26,
                    ..Thump::default()
                });
                let (first, second) = (v.hz(24.0), v.hz(31.0));
                blade_glint(v, flight, first, 0.06, 0.7, pan);
                blade_glint(v, flight + 0.02, second, 0.035, 0.5, -pan * 0.5);
                true
            }
            // A short blade brush: latent threat, never a full hit.
            SoundGesture::Hover => {
                v.noise(Noise {
                    dur: 0.1,
                    vel: 0.12,
                    envelope: Envelope::Swell,
                    attack: Some(0.03),
                    filter: Some(NoiseFilter::sweep(Shape::Bandpass, 700.0, 2_300.0, 2.0)),
                    ..Noise::default()
                });
                let freq = v.hz(variant_note(v));
                blade_glint(v, 0.02, freq, 0.022, 0.3, 0.0);
                true
            }
            // The blade is drawn and the dark centre fixes the target.
            SoundGesture::Focus => {
                self.air(0.0, 0.28, true, 0.42, v);
                self.tone(
                    Note {
                        glide: -3.0,
                        glide_time: Some(0.14),
                        ..note(0.03, 0.0, 0.18, 0.36)
                    },
                    v,
                );
                blade_glint(v, 0.1, 1_700.0, 0.05, 0.9, 0.3);
                true
            }
            _ => false,
        }
    }
}

/// Win99: FM piano with tape wow, old speaker, dub echo.
struct Win99Kit;

fn win99_glitch(v: &mut Voice, at: f64, vel: f64) {
    v.noise(Noise {
        at,
        dur: 0.12,
        vel: 0.13 * vel,
        pattern: &[0.0, 0.028, 0.041, 0.083],
        pattern_length: 0.014,
        filter: still(Shape::Bandpass, 1_500.0, 5.5),
        route: Route { echo: 0.2, ..DRY },
        ..Noise::default()
    });
}

impl ThemeKit for Win99Kit {
    fn tone(&self, n: Note, v: &mut Voice) {
        v.fm(Fm {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.2 * n.vel,
            ratio: 1.0,
            index: pick(n.muted, 0.6, 1.6),
            t60: 0.28 + n.dur * 1.8,
            index_t60: Some(0.3),
            glide: glide_or(&n, 0.985, 0.05),
            wow: true,
            route: Route {
                pan: n.pan,
                verb: 0.15,
                echo: 0.28,
                ..DRY
            },
            ..Fm::default()
        });
        if !n.muted {
            v.fm(Fm {
                at: n.at,
                freq: v.hz(n.semi),
                vel: 0.025 * n.vel,
                ratio: 14.0,
                index: 0.5,
                t60: 0.07,
                wow: true,
                ..Fm::default()
            });
        }
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.1 * n.vel,
            wave: Wave::Sawtooth,
            unison: Some(Unison {
                count: 2,
                cents: 10.0,
                spread: 0.5,
            }),
            attack: 0.16,
            dur: n.dur * 0.6,
            release: n.dur * 0.9,
            filter: Some(ToneFilter {
                from: 800.0,
                to: 1_700.0,
                q: 1.0,
                ..ToneFilter::DEFAULT
            }),
            wow: true,
            route: Route {
                pan: n.pan,
                verb: 0.4,
                echo: 0.25,
                ..DRY
            },
            ..Tone::default()
        });
        v.fm(Fm {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.07 * n.vel,
            ratio: 1.0,
            index: 0.8,
            t60: n.dur * 1.4,
            wow: true,
            route: Route {
                pan: -n.pan,
                echo: 0.2,
                ..DRY
            },
            ..Fm::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: 540.0,
            glide: slide(1.35, 0.014),
            vel: 0.24 * vel,
            wave: Wave::Square,
            attack: 0.001,
            dur: 0.016,
            release: 0.02,
            filter: Some(ToneFilter {
                from: 1_900.0,
                q: 1.2,
                ..ToneFilter::DEFAULT
            }),
            ..Tone::default()
        });
        v.noise(Noise {
            at,
            dur: 0.014,
            vel: 0.14 * vel,
            color: NoiseColor::Pink,
            filter: still(Shape::Bandpass, 1_500.0, 1.8),
            ..Noise::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur: dur * 1.2,
            vel: 0.2 * vel,
            color: NoiseColor::Pink,
            envelope: Envelope::Swell,
            attack: Some(dur * 0.6),
            filter: travel(Shape::Lowpass, rises, 420.0, 2_400.0, 1.6),
            route: Route { echo: 0.2, ..DRY },
            ..Noise::default()
        });
        v.tone(Tone {
            at,
            freq: v.hz(-12.0),
            glide: slide(pick(rises, 0.84, 1.12), dur),
            vel: 0.05 * vel,
            wave: Wave::Triangle,
            attack: dur * 0.4,
            dur: dur * 0.3,
            release: dur * 0.5,
            wow: true,
            ..Tone::default()
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.fm(Fm {
            at: g.at,
            freq: v.hz(g.semi),
            vel: 0.06 * g.vel,
            ratio: 3.5,
            index: 1.1,
            t60: 0.8 * g.decay,
            index_t60: Some(0.12),
            wow: true,
            route: Route {
                pan: g.pan,
                verb: 0.3,
                echo: 0.45,
                ..DRY
            },
            ..Fm::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.thump(Thump {
            at,
            from: 110.0,
            to: 52.0,
            t60: 0.45,
            vel: 0.36 * vel,
            ..Thump::default()
        });
        v.noise(Noise {
            at,
            dur: 0.3,
            vel: 0.1 * vel,
            color: NoiseColor::Pink,
            filter: still(Shape::Lowpass, 700.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.8),
            vel: 0.18 * vel,
            wave: Wave::Triangle,
            attack: dur * 0.3,
            dur: dur * 0.4,
            release: dur * 0.5,
            filter: Some(ToneFilter {
                from: 500.0,
                ..ToneFilter::DEFAULT
            }),
            wow: true,
            ..Tone::default()
        });
    }

    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        match action {
            // Late wake-up: a short, slightly blurred low sweep before the grain.
            SoundGesture::Hover => {
                v.tone(Tone {
                    freq: v.hz(0.0),
                    glide: slide(0.82, 0.07),
                    vel: 0.08,
                    wave: Wave::Triangle,
                    attack: 0.02,
                    dur: 0.04,
                    release: 0.07,
                    filter: Some(ToneFilter {
                        from: 1_300.0,
                        ..ToneFilter::DEFAULT
                    }),
                    wow: true,
                    ..Tone::default()
                });
                self.grain(
                    Grain {
                        at: 0.03,
                        semi: 12.0,
                        vel: 0.2,
                        pan: 0.0,
                        decay: 0.3,
                    },
                    v,
                );
            }
            // A frozen system: chromatic fall plus a data stutter.
            SoundGesture::Error => {
                standard(action, self, v);
                win99_glitch(v, 0.22, 1.0);
            }
            SoundGesture::Discovery => {
                standard(action, self, v);
                win99_glitch(v, 0.1, 0.8);
            }
            SoundGesture::Portal => {
                standard(action, self, v);
                win99_glitch(v, 0.3, 0.9);
                win99_glitch(v, 0.62, 0.7);
            }
            _ => return false,
        }
        true
    }
}

/// Pixel: pulse channels, 4-bit triangle and LFSR noise.
struct PixelKit;

impl ThemeKit for PixelKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: snap(v, n.at),
            freq: v.hz(n.semi),
            glide: glide(&n, 0.03),
            vel: 0.15 * n.vel,
            wave: if n.muted { Wave::Square } else { Wave::Pulse25 },
            attack: 0.001,
            dur: (n.dur * 0.8).max(0.03),
            release: 0.02,
            gated: true,
            route: Route {
                pan: n.pan * 0.4,
                echo: 0.12,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: snap(v, n.at),
            freq: v.hz(n.semi),
            vel: 0.1 * n.vel,
            wave: Wave::Square,
            attack: 0.001,
            dur: n.dur * 0.8,
            release: 0.05,
            gated: true,
            route: Route {
                pan: n.pan * 0.4,
                echo: 0.2,
                ..DRY
            },
            ..Tone::default()
        });
        if n.semi == 0.0 {
            v.tone(Tone {
                at: snap(v, n.at),
                freq: v.hz(-12.0),
                vel: 0.14 * n.vel,
                wave: Wave::NesTriangle,
                attack: 0.001,
                dur: n.dur * 0.8,
                release: 0.04,
                gated: true,
                ..Tone::default()
            });
        }
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: note_hz(E6),
            vel: 0.15 * vel,
            wave: Wave::Square,
            attack: 0.0008,
            dur: 0.028,
            release: 0.006,
            gated: true,
            steps: &[(0.009, 1.335)],
            ..Tone::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur: dur.min(0.06),
            vel: 0.1 * vel,
            color: NoiseColor::Lfsr,
            rate: pick(rises, 1.6, 0.9),
            filter: still(Shape::Highpass, 3_000.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.tone(Tone {
            at: snap(v, g.at),
            freq: v.hz(g.semi),
            vel: 0.07 * g.vel,
            wave: Wave::Pulse12,
            attack: 0.001,
            dur: 0.03,
            release: 0.01,
            gated: true,
            route: Route {
                pan: g.pan * 0.5,
                echo: 0.3,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(-24.0),
            glide: slide(2.0, 0.06),
            vel: 0.35 * vel,
            wave: Wave::NesTriangle,
            attack: 0.001,
            dur: 0.12,
            release: 0.04,
            gated: true,
            ..Tone::default()
        });
        v.noise(Noise {
            at,
            dur: 0.08,
            vel: 0.12 * vel,
            color: NoiseColor::Lfsr,
            rate: 0.4,
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.4),
            vel: 0.28 * vel,
            wave: Wave::NesTriangle,
            attack: 0.002,
            dur: dur * 0.8,
            release: 0.05,
            gated: true,
            ..Tone::default()
        });
    }

    // Jump and collect: the sprite leaps, holds its note while it floats, lands on its slot and scores a two-note coin.
    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        if action != SoundGesture::Send {
            return false;
        }
        let land = snap(v, send_flight(v));
        v.tone(Tone {
            freq: v.hz(0.0),
            glide: slide(0.5, 0.09),
            vel: 0.07,
            wave: Wave::Pulse25,
            attack: 0.004,
            dur: land - 0.01,
            release: 0.01,
            gated: true,
            vibrato: Some(Vibrato {
                rate: 9.0,
                cents: 18.0,
                delay: 0.1,
            }),
            ..Tone::default()
        });
        self.tone(note(land, 19.0, 0.06, 0.4), v);
        self.tone(note(snap(v, land + 0.07), 24.0, 0.16, 0.44), v);
        true
    }
}

/// Bitcoin: minted gold, coin bars, FM bell and a mechanical press.
struct BitcoinKit;

impl ThemeKit for BitcoinKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        let ring = ring_for(&n, 0.45, 2.4) * pick(n.muted, 0.4, 1.0);
        v.modal(Modal {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.24 * n.vel,
            ratios: &COIN_RATIOS,
            gains: &[
                1.0,
                pick(n.muted, 0.15, 0.48),
                pick(n.muted, 0.05, 0.24),
                0.1,
            ],
            decays: &[0.8 * ring, 0.42 * ring, 0.2 * ring, 0.1],
            beat: 1.4,
            bend: glide_ratio(&n),
            bend_time: n.glide_time,
            strike: Some(Strike {
                q: 1.2,
                ..Strike::new(0.09, Shape::Bandpass, 5_200.0, 0.005)
            }),
            route: Route {
                pan: n.pan,
                verb: 0.25,
                ..DRY
            },
            ..Modal::default()
        });
        v.fm(Fm {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.07 * n.vel,
            ratio: 1.4,
            index: pick(n.muted, 0.8, 2.2),
            t60: 0.5 * ring,
            index_t60: Some(0.1),
            route: Route {
                pan: -n.pan,
                verb: 0.2,
                ..DRY
            },
            ..Fm::default()
        });
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.fm(Fm {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.12 * n.vel,
            ratio: 3.5,
            index: 1.2,
            attack: Some(0.004),
            t60: n.dur * 1.6,
            index_t60: Some(0.6),
            route: Route {
                pan: n.pan,
                verb: 0.45,
                ..DRY
            },
            ..Fm::default()
        });
        v.modal(Modal {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.06 * n.vel,
            ratios: &[0.5, 1.0],
            gains: &[0.6, 1.0],
            decays: &[n.dur * 1.8, n.dur * 1.2],
            beat: 0.9,
            route: Route {
                pan: -n.pan,
                verb: 0.4,
                ..DRY
            },
            ..Modal::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.modal(Modal {
            at,
            freq: 2_640.0,
            vel: 0.2 * vel,
            ratios: &[1.0, 1.47, 2.76, 4.1],
            gains: &[1.0, 0.6, 0.35, 0.15],
            decays: &[0.07, 0.05, 0.03, 0.02],
            strike: Some(Strike::new(0.14, Shape::Bandpass, 6_000.0, 0.003)),
            ..Modal::default()
        });
        v.thump(Thump {
            at,
            from: 180.0,
            to: 120.0,
            t60: 0.04,
            vel: 0.2 * vel,
            ..Thump::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        for (level, ratio, q) in [(0.12, 1.0, 9.0), (0.07, 1.38, 12.0)] {
            v.noise(Noise {
                at,
                dur,
                vel: level * vel,
                envelope: Envelope::Swell,
                attack: Some(dur * 0.5),
                filter: travel(Shape::Bandpass, rises, 1_600.0 * ratio, 6_200.0 * ratio, q),
                route: Route { verb: 0.3, ..DRY },
                ..Noise::default()
            });
        }
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.modal(Modal {
            at: g.at,
            freq: v.hz(g.semi),
            vel: 0.075 * g.vel,
            ratios: &COIN_RATIOS,
            gains: &[1.0, 0.5, 0.25, 0.1],
            decays: &[0.55 * g.decay, 0.3 * g.decay, 0.14, 0.07],
            strike: Some(Strike::new(0.06, Shape::Highpass, 6_000.0, 0.003)),
            route: Route {
                pan: g.pan,
                verb: 0.4,
                ..DRY
            },
            ..Modal::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.thump(Thump {
            at,
            from: 150.0,
            to: 72.0,
            t60: 0.25,
            vel: 0.4 * vel,
            ..Thump::default()
        });
        v.modal(Modal {
            at,
            freq: v.hz(-12.0),
            vel: 0.18 * vel,
            ratios: &COIN_RATIOS,
            gains: &[1.0, 0.45, 0.2, 0.08],
            decays: &[1.4, 0.8, 0.4, 0.2],
            strike: Some(Strike::new(0.1, Shape::Lowpass, 2_500.0, 0.01)),
            route: Route { verb: 0.35, ..DRY },
            ..Modal::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.7),
            vel: 0.2 * vel,
            wave: Wave::Triangle,
            attack: dur * 0.2,
            dur: dur * 0.5,
            release: dur * 0.5,
            filter: Some(ToneFilter {
                from: 600.0,
                ..ToneFilter::DEFAULT
            }),
            ..Tone::default()
        });
    }

    // A flicked coin: it spins up, lands on the ledger and bounces twice before it rests.
    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        if action != SoundGesture::Send {
            return false;
        }
        let flight = send_flight(v);
        let pan = v.hint.pan.unwrap_or(0.2);
        let scale = v.id.sparkle_scale;
        self.click(0.0, 0.3, v);
        self.air(0.0, flight, true, 0.2, v);
        for index in 0..3 {
            let i = index as f64;
            let semi = scale[(v.variant + index) % scale.len()];
            let (at, vel) = (0.03 + i * 0.06, 0.3 + i * 0.06);
            self.grain(
                Grain {
                    at,
                    semi,
                    vel,
                    pan: (pan * i) / 2.0,
                    decay: 0.4,
                },
                v,
            );
        }
        self.tone(
            Note {
                pan,
                ..note(flight, 12.0, 0.1, 0.34)
            },
            v,
        );
        v.thump(Thump {
            at: flight,
            from: 180.0,
            to: 110.0,
            t60: 0.04,
            vel: 0.14,
            ..Thump::default()
        });
        self.grain(
            Grain {
                at: flight + 0.07,
                semi: 24.0,
                vel: 0.28,
                pan,
                decay: 0.5,
            },
            v,
        );
        self.grain(
            Grain {
                at: flight + 0.11,
                semi: 24.0,
                vel: 0.16,
                pan,
                decay: 0.35,
            },
            v,
        );
        true
    }
}

/// Y2K: liquid chrome, chorused FM tine, bubbles and reversed swells.
struct Y2kKit;

impl ThemeKit for Y2kKit {
    fn tone(&self, n: Note, v: &mut Voice) {
        let ring = ring_for(&n, 0.45, 2.4) * pick(n.muted, 0.5, 1.0);
        for side in [-1.0, 1.0] {
            v.fm(Fm {
                at: n.at,
                freq: v.hz(n.semi),
                detune: side * 6.0,
                vel: 0.1 * n.vel,
                ratio: 1.0,
                index: pick(n.muted, 0.3, 0.9),
                t60: (0.35 + n.dur) * ring,
                index_t60: Some(0.25 * ring),
                glide: glide_or(&n, 0.93, 0.04),
                route: Route {
                    pan: side * 0.45 + n.pan * 0.5,
                    verb: 0.35,
                    echo: 0.22,
                    ..DRY
                },
                ..Fm::default()
            });
        }
        if !n.muted {
            v.fm(Fm {
                at: n.at,
                freq: v.hz(n.semi),
                vel: 0.03 * n.vel,
                ratio: 7.0,
                index: 0.6,
                t60: 0.07,
                route: Route { verb: 0.3, ..DRY },
                ..Fm::default()
            });
        }
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.tone(Tone {
            at: n.at,
            freq: v.hz(n.semi),
            vel: 0.1 * n.vel,
            unison: Some(Unison {
                count: 3,
                cents: 11.0,
                spread: 0.7,
            }),
            attack: 0.12,
            dur: n.dur * 0.6,
            release: n.dur * 0.9,
            route: Route {
                pan: n.pan,
                verb: 0.5,
                echo: 0.2,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: 1_500.0,
            glide: slide(0.45, 0.02),
            vel: 0.2 * vel,
            attack: 0.001,
            dur: 0.012,
            release: 0.03,
            ..Tone::default()
        });
        v.noise(Noise {
            at,
            dur: 0.006,
            vel: 0.05 * vel,
            filter: still(Shape::Highpass, 8_000.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur,
            vel: 0.15 * vel,
            color: NoiseColor::Pink,
            envelope: if rises {
                Envelope::Reverse
            } else {
                Envelope::Swell
            },
            attack: Some(dur * 0.2),
            filter: travel(Shape::Bandpass, rises, 700.0, 7_600.0, 0.9),
            route: Route { verb: 0.4, ..DRY },
            ..Noise::default()
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        v.tone(Tone {
            at: g.at,
            freq: v.hz(g.semi),
            glide: slide(0.72, 0.025),
            vel: 0.08 * g.vel,
            attack: 0.002,
            dur: 0.03,
            release: 0.16 * g.decay,
            route: Route {
                pan: g.pan,
                verb: 0.4,
                echo: 0.35,
                ..DRY
            },
            ..Tone::default()
        });
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: 55.0,
            vel: 0.3 * vel,
            attack: 0.03,
            dur: 0.2,
            release: 0.6,
            ..Tone::default()
        });
        v.noise(Noise {
            at,
            dur: 0.25,
            vel: 0.08 * vel,
            envelope: Envelope::Reverse,
            filter: still(Shape::Highpass, 5_000.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.8),
            vel: 0.2 * vel,
            attack: dur * 0.3,
            dur: dur * 0.4,
            release: dur * 0.6,
            route: Route { verb: 0.2, ..DRY },
            ..Tone::default()
        });
    }

    // A literal chrome bubble: a sine bloop floats up while the reversed swell builds into it, then it pops and sprays
    // droplets.
    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        if action != SoundGesture::Send {
            return false;
        }
        let flight = send_flight(v);
        let pan = v.hint.pan.unwrap_or(0.2);
        v.tone(Tone {
            freq: v.hz(7.0),
            glide: slide(0.55, flight * 0.8),
            vel: 0.22,
            attack: 0.02,
            dur: flight * 0.8,
            release: flight * 0.4,
            route: Route {
                pan: pan * 0.4,
                verb: 0.3,
                echo: 0.2,
                ..DRY
            },
            ..Tone::default()
        });
        self.air(0.0, flight, true, 0.26, v);
        v.tone(Tone {
            at: flight,
            freq: v.hz(24.0),
            glide: slide(1.6, 0.02),
            vel: 0.05,
            attack: 0.003,
            dur: 0.012,
            release: 0.08,
            route: Route {
                pan,
                verb: 0.3,
                ..DRY
            },
            ..Tone::default()
        });
        v.noise(Noise {
            at: flight,
            dur: 0.008,
            vel: 0.025,
            filter: still(Shape::Highpass, 7_000.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
        send_burst(self, flight + 0.015, pan, 0.3, v);
        true
    }
}

/// Nora94: wind, dust, a recorder voice and distant chimes.
struct Nora94Kit;

fn nora_discharge(v: &mut Voice, at: f64, freq: f64, vel: f64, dur: f64) {
    v.noise(Noise {
        at,
        dur: 0.07,
        vel: 0.25 * vel,
        color: NoiseColor::Brown,
        filter: still(Shape::Bandpass, freq * 2.0, 2.5),
        ..Noise::default()
    });
    v.tone(Tone {
        at,
        freq,
        glide: slide(1.06, 0.05),
        vel: 0.1 * vel,
        wave: Wave::Sawtooth,
        attack: 0.004,
        dur: dur * 0.6,
        release: 0.08,
        filter: Some(ToneFilter {
            shape: Shape::Bandpass,
            from: freq * 2.2,
            q: 3.0,
            ..ToneFilter::DEFAULT
        }),
        ..Tone::default()
    });
}

impl ThemeKit for Nora94Kit {
    fn tone(&self, n: Note, v: &mut Voice) {
        let freq = v.hz(n.semi);
        if n.muted {
            nora_discharge(v, n.at, freq, n.vel, n.dur);
            return;
        }
        v.flute(Flute {
            at: n.at,
            freq,
            dur: n.dur,
            vel: 0.22 * n.vel,
            vibrato: 11.0,
            breath: 0.45,
            chiff: 0.35 + n.bright * 0.3,
            scoop: if n.glide == 0.0 {
                22.0
            } else {
                n.glide.abs() * 100.0
            },
            scoop_time: n.glide_time,
            route: Route {
                pan: n.pan,
                verb: 0.32,
                echo: 0.14,
                ..CLEAN
            },
        });
    }

    fn pad(&self, n: Note, v: &mut Voice) {
        v.flute(Flute {
            at: n.at,
            freq: v.hz(n.semi),
            dur: n.dur * 0.8,
            vel: 0.12 * n.vel,
            vibrato: 9.0,
            breath: 0.55,
            chiff: 0.15,
            scoop: 22.0,
            scoop_time: None,
            route: Route {
                pan: n.pan,
                verb: 0.5,
                echo: 0.2,
                ..CLEAN
            },
        });
        if n.semi == 0.0 {
            v.tone(Tone {
                at: n.at,
                freq: v.hz(-12.0),
                vel: 0.05 * n.vel,
                wave: Wave::Triangle,
                attack: 0.3,
                dur: n.dur * 0.6,
                release: n.dur * 0.6,
                filter: Some(ToneFilter {
                    from: 500.0,
                    ..ToneFilter::DEFAULT
                }),
                route: Route { verb: 0.3, ..DRY },
                ..Tone::default()
            });
        }
    }

    fn click(&self, at: f64, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur: 0.012,
            vel: 0.4 * vel,
            color: NoiseColor::Brown,
            filter: still(Shape::Bandpass, 1_700.0, 1.0),
            ..Noise::default()
        });
        v.noise(Noise {
            at: at + 0.003,
            dur: 0.005,
            vel: 0.2 * vel,
            filter: still(Shape::Highpass, 3_200.0, NoiseFilter::DEFAULT_Q),
            ..Noise::default()
        });
        v.modal(Modal {
            at,
            freq: 1_180.0,
            vel: 0.08 * vel,
            ratios: &[1.0, 2.9, 5.7],
            gains: &[1.0, 0.4, 0.15],
            decays: &[0.06, 0.035, 0.02],
            route: CLEAN,
            ..Modal::default()
        });
    }

    fn air(&self, at: f64, dur: f64, rises: bool, vel: f64, v: &mut Voice) {
        v.wind(Wind {
            at,
            dur: dur.max(0.09),
            vel: 0.34 * vel,
            center: pick(rises, 700.0, 1_300.0),
            sweep: pick(rises, 1.7, 0.6),
            q: 1.3,
            gust: 0.4,
            whistle: if dur > 0.3 { 0.02 * vel } else { 0.0 },
            route: Route { verb: 0.25, ..DRY },
        });
    }

    fn grain(&self, g: Grain, v: &mut Voice) {
        let freq = v.hz(g.semi);
        v.chime(g.at, freq, 0.06 * g.vel, 2.2 * g.decay, g.pan);
    }

    fn impact(&self, at: f64, vel: f64, v: &mut Voice) {
        v.noise(Noise {
            at,
            dur: 0.9,
            vel: 0.35 * vel,
            color: NoiseColor::Brown,
            envelope: Envelope::Swell,
            attack: Some(0.18),
            filter: still(Shape::Lowpass, 190.0, 0.7),
            route: Route { verb: 0.3, ..DRY },
            ..Noise::default()
        });
        v.thump(Thump {
            at,
            from: 80.0,
            to: 42.0,
            t60: 0.6,
            vel: 0.22 * vel,
            ..Thump::default()
        });
    }

    fn bass(&self, at: f64, dur: f64, (from, to): (f64, f64), vel: f64, v: &mut Voice) {
        v.tone(Tone {
            at,
            freq: v.hz(to),
            glide: slide(semitones(from - to), dur * 0.8),
            vel: 0.14 * vel,
            wave: Wave::Triangle,
            attack: dur * 0.35,
            dur: dur * 0.4,
            release: dur * 0.6,
            filter: Some(ToneFilter {
                from: 480.0,
                ..ToneFilter::DEFAULT
            }),
            route: Route { verb: 0.2, ..DRY },
            ..Tone::default()
        });
    }

    fn rewrite(&self, action: SoundGesture, v: &mut Voice) -> bool {
        match action {
            // A short gust lifts sand; a low flute harmonic peeks through.
            SoundGesture::Hover => {
                v.wind(Wind {
                    at: 0.0,
                    dur: 0.11,
                    vel: 0.26,
                    center: 1_100.0,
                    sweep: 1.4,
                    q: 1.1,
                    gust: 0.3,
                    whistle: 0.0,
                    route: DRY,
                });
                v.flute(Flute {
                    at: 0.015,
                    freq: v.hz(-5.0),
                    dur: 0.03,
                    vel: 0.05,
                    vibrato: 0.0,
                    breath: 0.8,
                    chiff: 0.1,
                    scoop: 22.0,
                    scoop_time: None,
                    route: Route { pan: -0.2, ..CLEAN },
                });
                true
            }
            // A storm on the horizon and a long flute call root–second–root.
            SoundGesture::Portal => {
                self.impact(0.0, 0.5, v);
                self.bass(0.0, 1.2, (-24.0, -12.0), 0.5, v);
                v.wind(Wind {
                    at: 0.02,
                    dur: 1.15,
                    vel: 0.46,
                    center: 520.0,
                    sweep: 1.8,
                    q: 1.2,
                    gust: 0.5,
                    whistle: 0.028,
                    route: Route { verb: 0.3, ..DRY },
                });
                for (i, semi) in [(0.0, 0.0), (1.0, 2.0), (2.0, 0.0)] {
                    self.tone(note(0.18 + i * 0.28, semi - 5.0, 0.24 + i * 0.06, 0.6), v);
                }
                sparkle(
                    self,
                    Cloud {
                        at: 0.55,
                        dur: 0.5,
                        count: 2,
                        shape: Sparkle::Fall,
                        vel: 0.32,
                    },
                    v,
                );
                true
            }
            _ => false,
        }
    }
}
