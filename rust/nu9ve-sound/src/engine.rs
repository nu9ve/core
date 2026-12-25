//! The voice of a gesture, from its notes to the finished samples.

use crate::dsp::{Biquad, NoiseColor, SAMPLE_RATE, SeededRandom, Shape, clamp, db_to_gain, hash};
use crate::gestures::perform;
use crate::levels;
use crate::reverb;
use crate::shaper;
use crate::themes::{EchoSpec, Identity, MaterialSpec, identity, kit};
use crate::voice::{Bus, Signal, Voice};

/// The gestures of the source engine, by the names it uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundGesture {
    Hover,
    Focus,
    Select,
    Tab,
    Nav,
    ToggleOn,
    ToggleOff,
    Expand,
    Collapse,
    PopupOpen,
    PopupClose,
    Drop,
    Send,
    Open,
    Close,
    Enter,
    Back,
    Undo,
    Warning,
    Success,
    Error,
    Discovery,
    Shift,
    Portal,
    Achievement,
    Startup,
}

impl SoundGesture {
    pub const ALL: [Self; 26] = [
        Self::Hover,
        Self::Focus,
        Self::Select,
        Self::Tab,
        Self::Nav,
        Self::ToggleOn,
        Self::ToggleOff,
        Self::Expand,
        Self::Collapse,
        Self::PopupOpen,
        Self::PopupClose,
        Self::Drop,
        Self::Send,
        Self::Open,
        Self::Close,
        Self::Enter,
        Self::Back,
        Self::Undo,
        Self::Warning,
        Self::Success,
        Self::Error,
        Self::Discovery,
        Self::Shift,
        Self::Portal,
        Self::Achievement,
        Self::Startup,
    ];

    /// Its name in the contract, the reference and the pack.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Hover => "hover",
            Self::Focus => "focus",
            Self::Select => "select",
            Self::Tab => "tab",
            Self::Nav => "nav",
            Self::ToggleOn => "toggleOn",
            Self::ToggleOff => "toggleOff",
            Self::Expand => "expand",
            Self::Collapse => "collapse",
            Self::PopupOpen => "popupOpen",
            Self::PopupClose => "popupClose",
            Self::Drop => "drop",
            Self::Send => "send",
            Self::Open => "open",
            Self::Close => "close",
            Self::Enter => "enter",
            Self::Back => "back",
            Self::Undo => "undo",
            Self::Warning => "warning",
            Self::Success => "success",
            Self::Error => "error",
            Self::Discovery => "discovery",
            Self::Shift => "shift",
            Self::Portal => "portal",
            Self::Achievement => "achievement",
            Self::Startup => "startup",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|gesture| gesture.code() == code)
    }
}

/// The voices: one per theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundTheme {
    Light,
    Dark,
    Matrix,
    Cyber,
    Sangre,
    Win99,
    Pixel,
    Bitcoin,
    Y2k,
    Nora94,
}

impl SoundTheme {
    pub const ALL: [Self; 10] = [
        Self::Light,
        Self::Dark,
        Self::Matrix,
        Self::Cyber,
        Self::Sangre,
        Self::Win99,
        Self::Pixel,
        Self::Bitcoin,
        Self::Y2k,
        Self::Nora94,
    ];

    /// Its name in the contract, the reference and the pack.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Matrix => "matrix",
            Self::Cyber => "cyber",
            Self::Sangre => "sangre",
            Self::Win99 => "win99",
            Self::Pixel => "pixel",
            Self::Bitcoin => "bitcoin",
            Self::Y2k => "y2k",
            Self::Nora94 => "nora94",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.code() == code)
    }
}

/// How an interaction performs a gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoundHint {
    /// Follows the movement: -1, 0 or +1.
    pub direction: i32,
    /// Places the source, -1 to 1.
    pub pan: Option<f64>,
    /// Lets it last as long as its animation.
    pub duration_ms: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundControls {
    /// 0 to 1: strike force, noise and velocity.
    pub intensity: f64,
    /// 0 to 1: filter openness and upper partials.
    pub brightness: f64,
    /// 0 to 1: decay length and space send.
    pub tail: f64,
    /// Semitones, -12 to 12.
    pub pitch: f64,
}

impl Default for SoundControls {
    fn default() -> Self {
        Self {
            intensity: 0.72,
            brightness: 0.62,
            tail: 0.38,
            pitch: 0.0,
        }
    }
}

/// A finished voice at 48 kHz.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RenderedSound {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl RenderedSound {
    pub fn frames(&self) -> usize {
        self.left.len()
    }

    pub fn seconds(&self) -> f64 {
        self.left.len() as f64 / SAMPLE_RATE
    }
}

/// Seeded micro-detune per variant, in cents: repeats breathe without leaving the tuning.
const VARIANT_DETUNE: [f64; 5] = [0.0, 5.0, -4.0, 3.0, -6.0];

/// One gesture in the voice of a theme. The same arguments give the same samples. `normalized` puts it at its level;
/// without it, it is as loud as its instruments made it.
pub fn render(
    gesture: SoundGesture,
    theme: SoundTheme,
    variant: usize,
    controls: SoundControls,
    hint: SoundHint,
    normalized: bool,
) -> RenderedSound {
    let tail = clamp(controls.tail, 0.0, 1.0);
    // The web has five variants. Native ones go on: past those five each has its own seed and its own detune inside the
    // same range.
    let detune = VARIANT_DETUNE.get(variant).copied().unwrap_or_else(|| {
        SeededRandom::new(hash(&format!("detune:{variant}"))).next() * 12.0 - 6.0
    });
    let seed = hash(&format!("{}:{}:v{variant}", theme.code(), gesture.code()));
    let mut voice = Voice {
        id: identity(theme),
        variant,
        hint,
        vel_k: 0.45 + clamp(controls.intensity, 0.0, 1.0) * 0.76,
        bright_k: 0.55 + clamp(controls.brightness, 0.0, 1.0) * 0.725,
        tail_k: 0.6 + tail * 1.05,
        space_k: (0.55 + tail * 1.2) * space_scale(gesture),
        pitch: clamp(controls.pitch, -12.0, 12.0) + detune / 100.0,
        random: SeededRandom::new(seed),
        main: Bus::default(),
        clean: Bus::default(),
        verb: Bus::default(),
        echo_mono: Bus::default(),
        echo_stereo: Bus::default(),
    };
    perform(gesture, kit(theme), &mut voice);

    let level = if normalized {
        levels::gain(theme, gesture)
    } else {
        0.0
    };
    mix(voice, db_to_gain(level) as f32, drive_scale(gesture))
}

/// Fills what a theme's first sounds would otherwise build while the user waits.
pub fn prepare(theme: SoundTheme) {
    if let Some(spec) = identity(theme).reverb {
        reverb::prepare(&spec, &room_key(theme));
    }
    for color in [NoiseColor::White, NoiseColor::Pink, NoiseColor::Brown] {
        color.samples();
    }
}

fn room_key(theme: SoundTheme) -> String {
    format!("ir:{}", theme.code())
}

// The chain after the instruments

type Stereo = (Vec<f32>, Vec<f32>);

fn mix(voice: Voice, gain: f32, drive_scale: f64) -> RenderedSound {
    let Voice {
        id,
        main,
        clean,
        verb,
        echo_mono,
        echo_stereo,
        ..
    } = voice;
    let (mut left, mut right) = material(&id, main, &clean, drive_scale);
    scale(&mut left, gain);
    scale(&mut right, gain);

    let Bus {
        left: mut verb_left,
        right: mut verb_right,
    } = verb;
    scale(&mut verb_left, gain);
    scale(&mut verb_right, gain);

    if let Some(spec) = &id.echo {
        let (mut echo_left, mut echo_right) = (Vec::new(), Vec::new());
        let mono = [&echo_mono.left];
        let stereo = [&echo_stereo.left, &echo_stereo.right];
        for inputs in [&mono[..], &stereo[..]] {
            if !inputs[0].is_empty() {
                let (wet_left, wet_right) = echo(inputs, spec, gain);
                add(&wet_left, &mut echo_left);
                add(&wet_right, &mut echo_right);
            }
        }
        add(&echo_left, &mut left);
        add(&echo_right, &mut right);
        // A little of the echo feeds the reverb so repeats sit inside the room.
        if id.reverb.is_some() {
            scale(&mut echo_left, 0.25);
            scale(&mut echo_right, 0.25);
            add(&echo_left, &mut verb_left);
            add(&echo_right, &mut verb_right);
        }
    }

    if let Some(spec) = id.reverb.as_ref().filter(|_| !verb_left.is_empty()) {
        Biquad::new(Shape::Highpass, 180.0, 1.0, 0.0).process(&mut verb_left);
        Biquad::new(Shape::Highpass, 180.0, 1.0, 0.0).process(&mut verb_right);
        let (mut wet_left, mut wet_right) =
            reverb::reverb(&verb_left, &verb_right, spec, &room_key(id.theme));
        scale(&mut wet_left, spec.level as f32);
        scale(&mut wet_right, spec.level as f32);
        add(&wet_left, &mut left);
        add(&wet_right, &mut right);
    }

    // The master's subsonic filter. Its limiter acts on overlaps, so it lives in the player.
    Biquad::new(Shape::Highpass, 26.0, 0.6, 0.0).process(&mut left);
    Biquad::new(Shape::Highpass, 26.0, 0.6, 0.0).process(&mut right);
    trimmed(left, right)
}

/// The theme's drive and crush over the main bus, then its tone over everything.
fn material(id: &Identity, main: Bus, clean: &Bus, drive_scale: f64) -> Stereo {
    let spec = id.material;
    let drive = spec.drive * drive_scale;
    let channel = |mut samples: Vec<f32>, clean: &[f32]| {
        if drive > 1.05 {
            samples = shaper::drive(&samples, drive, if drive >= 3.0 { 4 } else { 2 });
        }
        if let Some((bits, mix)) = spec.crush {
            shaper::crush(&mut samples, bits, mix);
        }
        add(clean, &mut samples);
        for mut filter in tone_filters(&spec) {
            filter.process(&mut samples);
        }
        samples
    };
    (
        channel(main.left, &clean.left),
        channel(main.right, &clean.right),
    )
}

fn tone_filters(spec: &MaterialSpec) -> impl Iterator<Item = Biquad> {
    [
        spec.highpass
            .map(|hertz| Biquad::new(Shape::Highpass, hertz, 0.6, 0.0)),
        spec.low_shelf
            .map(|(hertz, gain)| Biquad::new(Shape::Lowshelf, hertz, 0.7, gain)),
        spec.peak
            .map(|(hertz, gain, q)| Biquad::new(Shape::Peaking, hertz, q, gain)),
        spec.high_shelf
            .map(|(hertz, gain)| Biquad::new(Shape::Highshelf, hertz, 0.7, gain)),
        spec.lowpass
            .map(|hertz| Biquad::new(Shape::Lowpass, hertz, spec.lowpass_q.unwrap_or(0.7), 0.0)),
    ]
    .into_iter()
    .flatten()
}

/// One channel of the loop and its two taps. Ping-pong: L → R → L, damped in the loop. Tape: one damped loop, plus a
/// half-time offset tap for width.
fn echo_channel(input: &[f32], spec: &EchoSpec, gain: f32) -> Stereo {
    let second_time = if spec.ping_pong {
        spec.time
    } else {
        spec.time * 0.5
    };
    let first_delay = (spec.time * SAMPLE_RATE).round() as usize;
    let second_delay = (second_time * SAMPLE_RATE).round() as usize;
    let feedback_a = if spec.ping_pong { spec.feedback } else { 0.55 };
    let feedback_b = spec.feedback;
    let loop_gain = if spec.ping_pong {
        feedback_a * feedback_b
    } else {
        feedback_b
    };
    let loop_seconds = if spec.ping_pong {
        spec.time * 2.0
    } else {
        spec.time
    };
    // Until the repeats fall 70 dB under what went in.
    let repeats = (0.0003f64.ln() / loop_gain.max(0.01).ln()).max(1.0);
    let tail = (repeats * loop_seconds * SAMPLE_RATE) as usize;
    let length = input.len() + tail + first_delay + second_delay;

    let mut first = vec![0f32; length];
    let mut second = vec![0f32; length];
    let mut first_line = vec![0f32; first_delay];
    let mut second_line = vec![0f32; second_delay];
    let mut damping = Biquad::new(Shape::Lowpass, spec.lowpass, 1.0, 0.0);

    for index in 0..length {
        let first_slot = &mut first_line[index % first_delay];
        let second_slot = &mut second_line[index % second_delay];
        let (tap_first, tap_second) = (*first_slot, *second_slot);
        first[index] = tap_first;
        second[index] = tap_second;
        let damped = damping.step(f64::from(if spec.ping_pong {
            tap_second
        } else {
            tap_first
        }));
        let dry = input.get(index).map_or(0.0, |x| x * gain);
        *first_slot = dry + (damped * feedback_b) as f32;
        *second_slot = tap_first * feedback_a as f32;
    }
    (first, second)
}

/// The echo of a mono or a stereo send: each channel runs its own loop, and the two taps sit apart.
fn echo(inputs: &[&Vec<f32>], spec: &EchoSpec, gain: f32) -> Stereo {
    let mut channels = inputs.iter().map(|input| echo_channel(input, spec, gain));
    let (first, second) = channels.next().unwrap_or_default();
    let (first_right, second_right) = channels.next().unzip();
    let (left_pan, right_pan) = if spec.ping_pong {
        (-0.7, 0.7)
    } else {
        (-0.2, 0.35)
    };
    let a = Signal {
        start: 0,
        left: first,
        right: first_right,
    }
    .panned(left_pan);
    let b = Signal {
        start: 0,
        left: second,
        right: second_right,
    }
    .panned(right_pan);
    let sum = |a: &[f32], b: &[f32]| -> Vec<f32> {
        a.iter()
            .zip(b)
            .map(|(a, b)| (a + b) * spec.level as f32)
            .collect()
    };
    let sides = a.right.as_ref().zip(b.right.as_ref());
    (
        sum(&a.left, &b.left),
        sides.map_or_else(Vec::new, |(a, b)| sum(a, b)),
    )
}

fn scale(samples: &mut [f32], gain: f32) {
    for sample in samples {
        *sample *= gain;
    }
}

fn add(source: &[f32], target: &mut Vec<f32>) {
    if source.len() > target.len() {
        target.resize(source.len(), 0.0);
    }
    for (out, x) in target.iter_mut().zip(source) {
        *out += x;
    }
}

/// Cuts what nobody can hear: below -90 dBFS the voice is over.
fn trimmed(mut left: Vec<f32>, mut right: Vec<f32>) -> RenderedSound {
    let last = |samples: &[f32]| samples.iter().rposition(|x| x.abs() > 0.00003).unwrap_or(0);
    let count = left.len().max(right.len());
    let end = count.min(last(&left).max(last(&right)) + 480);
    left.resize(end, 0.0);
    right.resize(end, 0.0);
    RenderedSound { left, right }
}

/// Dense rewards keep the material's colour with less drive, so chords stay articulate.
fn drive_scale(gesture: SoundGesture) -> f64 {
    match gesture {
        SoundGesture::Expand
        | SoundGesture::Collapse
        | SoundGesture::Send
        | SoundGesture::Warning => 0.9,
        SoundGesture::Open | SoundGesture::Close | SoundGesture::Undo => 0.85,
        SoundGesture::Enter | SoundGesture::Back | SoundGesture::Startup | SoundGesture::Portal => {
            0.8
        }
        SoundGesture::Shift => 0.75,
        SoundGesture::Discovery => 0.7,
        SoundGesture::Success | SoundGesture::Achievement => 0.55,
        _ => 1.0,
    }
}

/// Frequent gestures stay nearly dry so a pointer moving across a list never builds a wash; milestones open the room.
fn space_scale(gesture: SoundGesture) -> f64 {
    match gesture {
        SoundGesture::Select | SoundGesture::Nav => 0.0,
        SoundGesture::Tab | SoundGesture::ToggleOff => 0.04,
        SoundGesture::ToggleOn | SoundGesture::PopupClose | SoundGesture::Drop => 0.05,
        SoundGesture::Hover => 0.06,
        SoundGesture::PopupOpen => 0.08,
        SoundGesture::Collapse => 0.12,
        SoundGesture::Expand => 0.15,
        SoundGesture::Focus | SoundGesture::Warning | SoundGesture::Error => 0.2,
        SoundGesture::Send => 0.22,
        SoundGesture::Undo => 0.25,
        SoundGesture::Close => 0.3,
        SoundGesture::Open => 0.35,
        SoundGesture::Back => 0.45,
        SoundGesture::Success | SoundGesture::Startup => 0.5,
        SoundGesture::Enter => 0.55,
        SoundGesture::Shift => 0.7,
        SoundGesture::Discovery => 0.75,
        SoundGesture::Portal => 0.9,
        SoundGesture::Achievement => 1.25,
    }
}
