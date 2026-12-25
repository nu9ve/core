//! One gesture being written, and the instruments it is written with. On the web each instrument is a small Web Audio
//! graph; here it is the same signal path computed in order, over only the samples it sounds in. The seeded random
//! draws happen in the same order, so a variant is the same object in every engine.

use std::f64::consts::{LN_2, PI};

use crate::dsp::{
    Automation, Biquad, NOISE_SECONDS, NoiseColor, SAMPLE_RATE, SeededRandom, Shape, Wave, clamp,
    frame_at, oscillate,
};
use crate::engine::SoundHint;
use crate::themes::Identity;

/// A stereo bus that grows as voices write into it.
#[derive(Default)]
pub struct Bus {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Bus {
    fn add(&mut self, signal: &Signal, gain: f32) {
        let end = signal.start + signal.left.len();
        if end > self.left.len() {
            self.left.resize(end, 0.0);
            self.right.resize(end, 0.0);
        }
        let right = signal.right.as_ref().unwrap_or(&signal.left);
        for (out, input) in [(&mut self.left, &signal.left), (&mut self.right, right)] {
            for (out, x) in out[signal.start..end].iter_mut().zip(input) {
                *out += x * gain;
            }
        }
    }
}

/// Mono until something pans it, like a Web Audio connection.
pub struct Signal {
    pub start: usize,
    pub left: Vec<f32>,
    pub right: Option<Vec<f32>>,
}

impl Signal {
    pub fn new(start: usize, left: Vec<f32>) -> Self {
        Self {
            start,
            left,
            right: None,
        }
    }

    /// The law of a `StereoPannerNode`, which differs for mono and stereo input.
    pub fn panned(&self, pan: f64) -> Self {
        let pan = clamp(pan, -1.0, 1.0);
        let scaled =
            |samples: &[f32], gain: f32| samples.iter().map(|x| x * gain).collect::<Vec<f32>>();
        let folded = |near: &[f32], far: &[f32], gain: f32| {
            near.iter()
                .zip(far)
                .map(|(near, far)| near + far * gain)
                .collect::<Vec<f32>>()
        };
        let (left, right) = match &self.right {
            Some(right) => {
                let x = (if pan <= 0.0 { pan + 1.0 } else { pan }) * PI / 2.0;
                let (cosine, sine) = (x.cos() as f32, x.sin() as f32);
                if pan <= 0.0 {
                    (folded(&self.left, right, cosine), scaled(right, sine))
                } else {
                    (scaled(&self.left, cosine), folded(right, &self.left, sine))
                }
            }
            None => {
                let x = (pan + 1.0) / 2.0 * PI / 2.0;
                (
                    scaled(&self.left, x.cos() as f32),
                    scaled(&self.left, x.sin() as f32),
                )
            }
        };
        Self {
            start: self.start,
            left,
            right: Some(right),
        }
    }
}

/// Which chain a sound takes: through the theme's drive and crush, or around them.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Out {
    #[default]
    Main,
    Clean,
}

/// Where an instrument goes: its place and its sends. 0 is none.
#[derive(Clone, Copy, Default)]
pub struct Route {
    pub pan: f64,
    pub verb: f64,
    pub echo: f64,
    pub out: Out,
}

pub struct Voice {
    pub id: Identity,
    pub variant: usize,
    pub hint: SoundHint,
    pub vel_k: f64,
    pub bright_k: f64,
    pub tail_k: f64,
    pub space_k: f64,
    pub pitch: f64,
    pub random: SeededRandom,
    pub main: Bus,
    pub clean: Bus,
    pub verb: Bus,
    pub echo_mono: Bus,
    pub echo_stereo: Bus,
}

// Shared pieces

/// The frames an instrument sounds in: its first one and how many.
fn frames(start: f64, end: f64) -> (usize, usize) {
    let first = frame_at(start);
    (first, frame_at(end).saturating_sub(first).max(1))
}

/// A frequency a filter or an oscillator can take.
fn safe(frequency: f64) -> f64 {
    clamp(frequency, 16.0, SAMPLE_RATE * 0.45)
}

fn multiply(samples: &mut [f32], by: &[f32]) {
    for (sample, factor) in samples.iter_mut().zip(by) {
        *sample *= factor;
    }
}

fn add_scaled(target: &mut [f32], source: &[f32], gain: f32) {
    for (out, x) in target.iter_mut().zip(source) {
        *out += x * gain;
    }
}

/// Linear attack, natural exponential decay. `t60` is the time to -60 dB. Returns the audible end.
fn percussive(param: &mut Automation, at: f64, peak: f64, attack: f64, t60: f64) -> f64 {
    param.set(0.0, at);
    param.linear(peak, at + attack);
    param.target(0.0, at + attack, (t60 / 6.91).max(0.001));
    at + attack + t60
}

/// Attack, hold, then a natural release. Returns the audible end.
fn sustained(
    param: &mut Automation,
    at: f64,
    peak: f64,
    attack: f64,
    hold: f64,
    release: f64,
) -> f64 {
    let held = hold.max(0.0);
    param.set(0.0, at);
    param.linear(peak, at + attack);
    param.set(peak, at + attack + held);
    param.target(0.0, at + attack + held, (release / 6.91).max(0.001));
    at + attack + held + release
}

fn gate(param: &mut Automation, at: f64, peak: f64, attack: f64, hold: f64, release: f64) -> f64 {
    param.set(0.0, at);
    param.linear(peak, at + attack);
    param.set(peak, at + attack + hold);
    param.linear(0.0, at + attack + hold + release);
    at + attack + hold + release
}

/// A sine LFO added to a parameter, starting at phase 0 when the node starts.
fn sine_wave(frequency: f64, count: usize) -> Vec<f32> {
    oscillate(Wave::Sine, &vec![frequency as f32; count])
}

/// 2^(cents / 1200). Through `exp` in f64, six times faster than `powf` and at least as exact.
fn cents_ratio(cents: f32) -> f32 {
    (f64::from(cents / 1_200.0) * LN_2).exp() as f32
}

/// Noise through a band-pass whose centre slides from `from` to `from · sweep` over the instrument's length while an
/// LFO moves it by `depth`.
struct Wandering<'a> {
    at: f64,
    end: f64,
    from: f64,
    sweep: f64,
    lfo: &'a [f32],
    depth: f64,
    q: f64,
}

impl Wandering<'_> {
    fn process(&self, samples: &mut [f32]) {
        let mut cutoff = Automation::default();
        cutoff.set(safe(self.from), self.at);
        cutoff.exponential(safe(self.from * self.sweep), self.end);
        let mut frequency = cutoff.render(frame_at(self.at), samples.len());
        add_scaled(&mut frequency, self.lfo, self.depth as f32);
        Biquad::new(Shape::Bandpass, f64::from(frequency[0]), self.q, 0.0)
            .process_moving(samples, &frequency);
    }
}

// What each instrument takes

/// The noise burst at the start of a struck object.
#[derive(Clone, Copy)]
pub struct Strike {
    pub level: f64,
    pub shape: Shape,
    pub cutoff: f64,
    pub q: f64,
    pub t60: f64,
    pub color: NoiseColor,
}

impl Strike {
    pub const fn new(level: f64, shape: Shape, cutoff: f64, t60: f64) -> Self {
        Self {
            level,
            shape,
            cutoff,
            q: 0.9,
            t60,
            color: NoiseColor::White,
        }
    }
}

#[derive(Default)]
pub struct Modal<'a> {
    pub at: f64,
    pub freq: f64,
    pub vel: f64,
    pub ratios: &'a [f64],
    pub gains: &'a [f64],
    pub decays: &'a [f64],
    pub attack: Option<f64>,
    /// Hertz between the two halves of the fundamental; 0 is one partial.
    pub beat: f64,
    pub bend: Option<f64>,
    pub bend_time: Option<f64>,
    pub strike: Option<Strike>,
    pub tilt: Option<f64>,
    pub route: Route,
}

#[derive(Clone, Copy)]
pub struct Glide {
    pub from_ratio: f64,
    pub time: f64,
}

#[derive(Default)]
pub struct Fm {
    pub at: f64,
    pub freq: f64,
    pub detune: f64,
    pub vel: f64,
    pub ratio: f64,
    pub index: f64,
    pub attack: Option<f64>,
    /// 0 is a percussive note.
    pub hold: f64,
    pub t60: f64,
    pub index_t60: Option<f64>,
    pub glide: Option<Glide>,
    pub wow: bool,
    pub route: Route,
}

#[derive(Clone, Copy)]
pub struct Unison {
    pub count: usize,
    pub cents: f64,
    pub spread: f64,
}

#[derive(Clone, Copy)]
pub struct FilterLfo {
    pub rate: f64,
    pub rate_to: f64,
    pub depth: f64,
}

#[derive(Clone, Copy)]
pub struct ToneFilter {
    pub shape: Shape,
    pub from: f64,
    /// 0 stays at `from`.
    pub to: f64,
    pub q: f64,
    pub time: Option<f64>,
    pub lfo: Option<FilterLfo>,
    /// 24 dB/oct: two cascaded biquads, with resonance only on the first.
    pub steep: bool,
}

impl ToneFilter {
    pub const DEFAULT: Self = Self {
        shape: Shape::Lowpass,
        from: 0.0,
        to: 0.0,
        q: 0.7,
        time: None,
        lfo: None,
        steep: false,
    };
}

#[derive(Clone, Copy)]
pub struct Vibrato {
    pub rate: f64,
    pub cents: f64,
    pub delay: f64,
}

#[derive(Default)]
pub struct Tone<'a> {
    pub at: f64,
    pub freq: f64,
    pub glide: Option<Glide>,
    pub vel: f64,
    pub wave: Wave,
    pub unison: Option<Unison>,
    pub attack: f64,
    pub dur: f64,
    pub release: f64,
    pub gated: bool,
    pub filter: Option<ToneFilter>,
    pub vibrato: Option<Vibrato>,
    pub wow: bool,
    /// Chip-style pitch steps: seconds from the start and ratio.
    pub steps: &'a [(f64, f64)],
    pub route: Route,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Envelope {
    #[default]
    Percussive,
    Swell,
    /// Rises exponentially and cuts.
    Reverse,
}

#[derive(Clone, Copy)]
pub struct NoiseFilter {
    pub shape: Shape,
    pub from: f64,
    /// 0 stays at `from`.
    pub to: f64,
    pub q: f64,
}

impl NoiseFilter {
    pub const DEFAULT_Q: f64 = 0.8;

    pub const fn fixed(shape: Shape, from: f64, q: f64) -> Self {
        Self::sweep(shape, from, 0.0, q)
    }

    pub const fn sweep(shape: Shape, from: f64, to: f64, q: f64) -> Self {
        Self { shape, from, to, q }
    }
}

pub struct Noise<'a> {
    pub at: f64,
    pub dur: f64,
    pub vel: f64,
    pub color: NoiseColor,
    pub envelope: Envelope,
    pub attack: Option<f64>,
    pub rate: f64,
    /// Bursts at these seconds from the start, instead of an envelope.
    pub pattern: &'a [f64],
    pub pattern_length: f64,
    pub filter: Option<NoiseFilter>,
    pub route: Route,
}

impl Default for Noise<'_> {
    fn default() -> Self {
        Self {
            at: 0.0,
            dur: 0.0,
            vel: 0.0,
            color: NoiseColor::White,
            envelope: Envelope::Percussive,
            attack: None,
            rate: 1.0,
            pattern: &[],
            pattern_length: 0.02,
            filter: None,
            route: Route::default(),
        }
    }
}

pub struct Wind {
    pub at: f64,
    pub dur: f64,
    pub vel: f64,
    pub center: f64,
    pub sweep: f64,
    pub q: f64,
    pub gust: f64,
    /// 0 is none.
    pub whistle: f64,
    pub route: Route,
}

pub struct Flute {
    pub at: f64,
    pub freq: f64,
    pub dur: f64,
    pub vel: f64,
    /// Cents; 0 is none.
    pub vibrato: f64,
    pub breath: f64,
    pub chiff: f64,
    pub scoop: f64,
    pub scoop_time: Option<f64>,
    pub route: Route,
}

#[derive(Default)]
pub struct Thump {
    pub at: f64,
    pub from: f64,
    pub to: f64,
    pub t60: f64,
    pub vel: f64,
    pub route: Route,
}

pub const TUBE_RATIOS: [f64; 4] = [1.0, 2.756, 5.404, 8.933];

impl Voice {
    pub fn rng(&self) -> f64 {
        self.random.next()
    }

    pub fn hz(&self, semi: f64) -> f64 {
        self.id.root * 2f64.powf((semi + self.pitch) / 12.0)
    }

    /// Tape wow (slow) and flutter (fast), in cents.
    fn tape(&self, start: usize, count: usize) -> Vec<f32> {
        let mut output = vec![0f32; count];
        for (rate, cents) in [(0.55, 9.0), (6.3, 2.5)] {
            let step = 2.0 * PI * rate / SAMPLE_RATE;
            for (index, out) in output.iter_mut().enumerate() {
                *out += (cents * (step * (start + index) as f64).sin()) as f32;
            }
        }
        output
    }

    fn noise_from(&self, color: NoiseColor, count: usize, rate: f64) -> Vec<f32> {
        color.read(self.rng() * NOISE_SECONDS * 0.9, rate, count)
    }

    fn send(&mut self, signal: Signal, route: Route) {
        let source = if route.pan == 0.0 {
            signal
        } else {
            signal.panned(route.pan)
        };
        match route.out {
            Out::Main => self.main.add(&source, 1.0),
            Out::Clean => self.clean.add(&source, 1.0),
        }
        if self.space_k == 0.0 {
            return;
        }
        if route.verb != 0.0 {
            self.verb.add(&source, (route.verb * self.space_k) as f32);
        }
        if route.echo != 0.0 {
            let bus = if source.right.is_none() {
                &mut self.echo_mono
            } else {
                &mut self.echo_stereo
            };
            bus.add(&source, (route.echo * self.space_k) as f32);
        }
    }

    /// Inharmonic partials with independent decays: this is what makes glass, chimes, coins and blades read as
    /// physical objects.
    pub fn modal(&mut self, p: Modal) {
        let start = frame_at(p.at);
        let mut parts: Vec<Vec<f32>> = Vec::new();
        let tilt = p.tilt.unwrap_or(1.0);

        // Small objects ring shorter: the fundamental sets a pitch-dependent decay.
        let pitch_decay = clamp((500.0 / p.freq.max(20.0)).powf(0.25), 0.7, 1.35);
        for (index, ratio) in p.ratios.iter().enumerate() {
            let drift = if index == 0 {
                1.0
            } else {
                1.0 + (self.rng() - 0.5) * 0.004
            };
            let frequency = p.freq * ratio * drift;
            if frequency > SAMPLE_RATE * 0.45 {
                continue;
            }
            let bright = if index == 0 {
                1.0
            } else {
                self.bright_k.powf(tilt * index.min(3) as f64)
            };
            let gain = p.gains.get(index).copied().unwrap_or(0.0) * bright;
            if gain < 0.003 {
                continue;
            }
            let decay = p
                .decays
                .get(index)
                .or(p.decays.last())
                .copied()
                .unwrap_or(0.3);
            let t60 = decay * self.tail_k * pitch_decay;
            let partials = if p.beat != 0.0 && index == 0 {
                vec![(frequency, gain * 0.62), (frequency + p.beat, gain * 0.38)]
            } else {
                vec![(frequency, gain)]
            };

            for (frequency, gain) in partials {
                let mut pitch = Automation::default();
                pitch.set(safe(frequency * p.bend.unwrap_or(1.0)), p.at);
                if p.bend.is_some_and(|bend| bend != 1.0) {
                    pitch.target(safe(frequency), p.at, p.bend_time.unwrap_or(0.03) / 3.0);
                }
                let mut amplitude = Automation::default();
                let end = percussive(&mut amplitude, p.at, gain, p.attack.unwrap_or(0.0012), t60);
                let (start, count) = frames(p.at, end + 0.05);
                let mut samples = oscillate(Wave::Sine, &pitch.render(start, count));
                multiply(&mut samples, &amplitude.render(start, count));
                parts.push(samples);
            }
        }

        if let Some(strike) = p.strike {
            let (start, count) = frames(p.at, p.at + strike.t60 + 0.05);
            let mut samples = self.noise_from(strike.color, count, 1.0);
            let cutoff = safe(strike.cutoff * (0.8 + self.bright_k * 0.2));
            Biquad::new(strike.shape, cutoff, strike.q, 0.0).process(&mut samples);
            let mut amplitude = Automation::default();
            percussive(&mut amplitude, p.at, strike.level, 0.0006, strike.t60);
            multiply(&mut samples, &amplitude.render(start, count));
            parts.push(samples);
        }

        let Some(length) = parts.iter().map(Vec::len).max() else {
            return;
        };
        let mut bus = vec![0f32; length];
        for part in &parts {
            add_scaled(&mut bus, part, (p.vel * self.vel_k) as f32);
        }
        self.send(Signal::new(start, bus), p.route);
    }

    /// Two-operator FM: the index decays faster than the carrier, so the attack is bright and the body mellows.
    pub fn fm(&mut self, p: Fm) {
        let t60 = p.t60 * self.tail_k;
        let depth_index = p.index * (0.65 + 0.35 * self.bright_k) * (0.8 + 0.2 * self.vel_k);

        let mut carrier_pitch = Automation::default();
        carrier_pitch.set(
            safe(p.freq * p.glide.map_or(1.0, |glide| glide.from_ratio)),
            p.at,
        );
        let mut modulator_pitch = Automation::default();
        modulator_pitch.set(safe(p.freq * p.ratio), p.at);
        if let Some(glide) = p.glide {
            carrier_pitch.target(safe(p.freq), p.at, glide.time / 3.0);
            modulator_pitch.set(safe(p.freq * p.ratio * glide.from_ratio), p.at);
            modulator_pitch.target(safe(p.freq * p.ratio), p.at, glide.time / 3.0);
        }

        let mut amplitude = Automation::default();
        let peak = p.vel * self.vel_k;
        let end = if p.hold != 0.0 {
            sustained(
                &mut amplitude,
                p.at,
                peak,
                p.attack.unwrap_or(0.002),
                p.hold,
                t60,
            )
        } else {
            percussive(&mut amplitude, p.at, peak, p.attack.unwrap_or(0.0015), t60)
        };
        let mut depth = Automation::default();
        percussive(
            &mut depth,
            p.at,
            depth_index * p.freq * p.ratio,
            p.attack.unwrap_or(0.0015),
            p.index_t60.unwrap_or(p.t60 * 0.4) * self.tail_k,
        );

        let (start, count) = frames(p.at, end + 0.05);
        let mut modulator_frequency = modulator_pitch.render(start, count);
        let mut carrier_frequency = carrier_pitch.render(start, count);
        let wow = p.wow.then(|| self.tape(start, count));
        if let Some(wow) = &wow {
            for (hertz, &cents) in modulator_frequency.iter_mut().zip(wow) {
                *hertz *= cents_ratio(cents);
            }
        }
        let mut modulation = oscillate(Wave::Sine, &modulator_frequency);
        multiply(&mut modulation, &depth.render(start, count));
        for (sample, (hertz, &shift)) in carrier_frequency.iter_mut().zip(&modulation).enumerate() {
            let cents = p.detune as f32 + wow.as_ref().map_or(0.0, |wow| wow[sample]);
            let scale = if cents == 0.0 {
                1.0
            } else {
                cents_ratio(cents)
            };
            *hertz = (*hertz + shift) * scale;
        }
        let mut samples = oscillate(Wave::Sine, &carrier_frequency);
        multiply(&mut samples, &amplitude.render(start, count));
        self.send(Signal::new(start, samples), p.route);
    }

    /// A subtractive note with optional unison, glide, vibrato, filter envelope, filter LFO, tape wow and chip-style
    /// pitch steps.
    pub fn tone(&mut self, p: Tone) {
        let mut amplitude = Automation::default();
        let shape = if p.gated { gate } else { sustained };
        let end = shape(
            &mut amplitude,
            p.at,
            p.vel * self.vel_k,
            p.attack,
            p.dur,
            p.release,
        );
        let (start, count) = frames(p.at, end + 0.05);

        // Filter cutoff, with its LFO, shared by every stage.
        let cutoff = p.filter.map(|filter| {
            let mut automation = Automation::default();
            automation.set(safe(filter.from * self.bright_k), p.at);
            if filter.to != 0.0 {
                let time = filter.time.unwrap_or(p.dur + p.attack);
                automation.target(safe(filter.to * self.bright_k), p.at, time / 3.0);
            }
            let mut values = automation.render(start, count);
            if let Some(lfo) = filter.lfo {
                let mut rate = Automation::default();
                rate.set(lfo.rate, p.at);
                rate.linear(lfo.rate_to, end);
                let wave = oscillate(Wave::Sine, &rate.render(start, count));
                add_scaled(&mut values, &wave, (lfo.depth * self.bright_k) as f32);
            }
            values
        });

        let vibrato = p.vibrato.map(|vibrato| {
            let begins = p.at + vibrato.delay;
            let mut wave = sine_wave(vibrato.rate * (0.96 + self.rng() * 0.08), count);
            let mut depth = Automation::default();
            depth.set(0.0, p.at);
            depth.set(0.0, begins);
            depth.linear(vibrato.cents, begins + 0.18);
            multiply(&mut wave, &depth.render(start, count));
            wave
        });
        let wow = p.wow.then(|| self.tape(start, count));

        let mut pitch = Automation::default();
        pitch.set(
            safe(p.freq * p.glide.map_or(1.0, |glide| glide.from_ratio)),
            p.at,
        );
        if let Some(glide) = p.glide {
            pitch.target(safe(p.freq), p.at, glide.time / 3.0);
        }
        for (after, ratio) in p.steps {
            pitch.set(safe(p.freq * ratio), p.at + after);
        }
        let base_pitch = pitch.render(start, count);

        let unison = p.unison.unwrap_or(Unison {
            count: 1,
            cents: 0.0,
            spread: 0.0,
        });
        let is_spread = unison.count > 1 && unison.spread > 0.0;
        let voice_gain = (1.0 / (unison.count as f64).sqrt()) as f32;
        let mut left = vec![0f32; count];
        let mut right = is_spread.then(|| vec![0f32; count]);

        // Panned unison voices keep their sides; `StereoPannerNode` gives mono its own law.
        let side = (unison.spread + 1.0) / 2.0 * PI / 2.0;
        let (far_gain, near_gain) = (side.cos() as f32, side.sin() as f32);

        for index in 0..unison.count {
            let offset = match unison.count {
                1 => 0.0,
                count => (index as f64 / (count - 1) as f64) * 2.0 - 1.0,
            };
            let base_cents = (offset * unison.cents) as f32;
            let mut frequency = base_pitch.clone();
            if base_cents != 0.0 || vibrato.is_some() || wow.is_some() {
                for (sample, hertz) in frequency.iter_mut().enumerate() {
                    let cents = base_cents
                        + vibrato.as_ref().map_or(0.0, |vibrato| vibrato[sample])
                        + wow.as_ref().map_or(0.0, |wow| wow[sample]);
                    if cents != 0.0 {
                        *hertz *= cents_ratio(cents);
                    }
                }
            }
            let samples = oscillate(p.wave, &frequency);
            if let Some(right) = &mut right {
                let (to_left, to_right) = if index % 2 == 0 {
                    (near_gain, far_gain)
                } else {
                    (far_gain, near_gain)
                };
                add_scaled(&mut left, &samples, to_left * voice_gain);
                add_scaled(right, &samples, to_right * voice_gain);
            } else {
                add_scaled(&mut left, &samples, voice_gain);
            }
        }

        if let (Some(filter), Some(cutoff)) = (p.filter, &cutoff) {
            // The web builds the chain from the amplifier back: the resonant stage comes first.
            let stages: &[f64] = if filter.steep {
                &[filter.q, 0.6]
            } else {
                &[filter.q]
            };
            for &q in stages {
                for channel in std::iter::once(&mut left).chain(right.as_mut()) {
                    Biquad::new(filter.shape, f64::from(cutoff[0]), q, 0.0)
                        .process_moving(channel, cutoff);
                }
            }
        }

        let envelope = amplitude.render(start, count);
        for channel in std::iter::once(&mut left).chain(right.as_mut()) {
            multiply(channel, &envelope);
        }
        self.send(Signal { start, left, right }, p.route);
    }

    /// Filtered noise with a few envelope shapes.
    pub fn noise(&mut self, p: Noise) {
        let mut amplitude = Automation::default();
        let peak = p.vel * self.vel_k;
        let end = if !p.pattern.is_empty() {
            amplitude.set(0.0, p.at);
            for (index, offset) in p.pattern.iter().enumerate() {
                let start = p.at + offset;
                amplitude.set(0.0, start);
                amplitude.linear(peak / (1.0 + index as f64 * 0.3).sqrt(), start + 0.0015);
                amplitude.target(0.0, start + 0.0015, p.pattern_length / 4.0);
            }
            p.at + p.pattern.iter().copied().fold(0.0, f64::max) + p.pattern_length * 1.6
        } else {
            match p.envelope {
                Envelope::Reverse => {
                    amplitude.set(0.0001, p.at);
                    amplitude.exponential(peak.max(0.0002), p.at + p.dur);
                    amplitude.linear(0.0, p.at + p.dur + 0.014);
                    p.at + p.dur + 0.014
                }
                Envelope::Swell => {
                    let rise = p.attack.unwrap_or(p.dur * 0.4);
                    sustained(
                        &mut amplitude,
                        p.at,
                        peak,
                        rise,
                        0.0,
                        (p.dur - rise).max(0.02) * 1.4,
                    )
                }
                Envelope::Percussive => percussive(
                    &mut amplitude,
                    p.at,
                    peak,
                    p.attack.unwrap_or(0.0008),
                    p.dur,
                ),
            }
        };

        let (start, count) = frames(p.at, end + 0.05);
        let mut samples = self.noise_from(p.color, count, p.rate);
        if let Some(filter) = p.filter {
            let from = safe(filter.from * self.bright_k);
            let mut biquad = Biquad::new(filter.shape, from, filter.q, 0.0);
            if filter.to != 0.0 {
                let cut = if p.envelope == Envelope::Reverse {
                    0.014
                } else {
                    0.0
                };
                let mut cutoff = Automation::default();
                cutoff.set(from, p.at);
                cutoff.exponential(
                    safe(filter.to * self.bright_k),
                    (p.at + 0.005).max(end - cut),
                );
                biquad.process_moving(&mut samples, &cutoff.render(start, count));
            } else {
                biquad.process(&mut samples);
            }
        }
        multiply(&mut samples, &amplitude.render(start, count));
        self.send(Signal::new(start, samples), p.route);
    }

    /// Pink noise through two slowly wandering band-passes plus gusts. A narrow whistle band can ride on top for desert
    /// or high-altitude air.
    pub fn wind(&mut self, p: Wind) {
        let end = p.at + p.dur;
        let bands = [(0.78, -0.45), (1.28, 0.45)];

        for (index, (ratio, pan)) in bands.into_iter().enumerate() {
            let (start, count) = frames(p.at, end + p.dur * 0.6 + 0.05);
            let mut samples = self.noise_from(NoiseColor::Pink, count, 1.0);
            let lfo_rate = 0.35 + self.rng() * 0.9 + index as f64 * 0.23;
            let gust_rate = 1.1 + self.rng() * 1.6;
            let center = p.center * ratio;
            let lfo = sine_wave(lfo_rate, count);
            let (at, sweep, q) = (p.at, p.sweep, p.q);
            Wandering {
                at,
                end,
                from: center,
                sweep,
                lfo: &lfo,
                depth: center * 0.22,
                q,
            }
            .process(&mut samples);

            let mut amplitude = Automation::default();
            let peak = p.vel * self.vel_k / (bands.len() as f64).sqrt();
            sustained(
                &mut amplitude,
                p.at,
                peak,
                p.dur * 0.38,
                p.dur * 0.12,
                p.dur * 0.9,
            );
            multiply(&mut samples, &amplitude.render(start, count));

            // Gusts multiply the envelope (1 ± depth) so they never outlive it.
            for (sample, gust) in samples.iter_mut().zip(sine_wave(gust_rate, count)) {
                *sample *= 1.0 + gust * p.gust as f32;
            }
            self.send(
                Signal::new(start, samples),
                Route {
                    pan: p.route.pan + pan,
                    ..p.route
                },
            );
        }

        if p.whistle != 0.0 {
            let mut amplitude = Automation::default();
            let whistle_end = sustained(
                &mut amplitude,
                p.at,
                p.whistle * self.vel_k,
                p.dur * 0.5,
                0.0,
                p.dur * 0.7,
            );
            let (start, count) = frames(p.at, whistle_end.max(end + 0.05));
            let mut samples = self.noise_from(NoiseColor::White, count, 1.0);
            let lfo = sine_wave(0.6 + self.rng() * 0.5, count);
            let (at, sweep, from) = (p.at, p.sweep, p.center * 2.6);
            Wandering {
                at,
                end,
                from,
                sweep,
                lfo: &lfo,
                depth: p.center * 0.18,
                q: 22.0,
            }
            .process(&mut samples);
            multiply(&mut samples, &amplitude.render(start, count));
            self.send(Signal::new(start, samples), p.route);
        }
    }

    /// Recorder-like: soft periodic core, pitch scoop, delayed human vibrato, breath through a band-pass that tracks
    /// the note and a short chiff.
    pub fn flute(&mut self, p: Flute) {
        let attack = 0.045 + self.rng() * 0.02;
        let mut amplitude = Automation::default();
        let release = 0.14 + self.tail_k * 0.06;
        let end = sustained(
            &mut amplitude,
            p.at,
            p.vel * self.vel_k,
            attack,
            p.dur,
            release,
        );
        let (start, count) = frames(p.at, end + 0.05);

        let mut detune = Automation::default();
        detune.set(-p.scoop, p.at);
        detune.target(0.0, p.at, p.scoop_time.unwrap_or(0.075) / 3.0);
        let mut cents = detune.render(start, count);
        if p.vibrato != 0.0 {
            let mut wave = sine_wave(4.9 + self.rng() * 0.6, count);
            let mut depth = Automation::default();
            let begins = p.at + (p.dur * 0.45).min(0.16);
            depth.set(0.0, p.at);
            depth.set(0.0, begins);
            depth.linear(p.vibrato, begins + 0.22);
            multiply(&mut wave, &depth.render(start, count));
            add_scaled(&mut cents, &wave, 1.0);
        }
        let base = safe(p.freq) as f32;
        let frequency: Vec<f32> = cents
            .into_iter()
            .map(|cents| base * cents_ratio(cents))
            .collect();
        let mut bus = oscillate(Wave::Flute, &frequency);
        multiply(&mut bus, &amplitude.render(start, count));

        let breath = p.breath * p.vel;
        if breath > 0.001 {
            let mut samples = self.noise_from(NoiseColor::Pink, count, 1.0);
            Biquad::new(Shape::Bandpass, safe(p.freq * 2.0), 1.6, 0.0).process(&mut samples);
            let mut envelope = Automation::default();
            sustained(
                &mut envelope,
                p.at,
                breath * self.vel_k,
                attack * 0.7,
                p.dur * 0.6,
                0.18,
            );
            multiply(&mut samples, &envelope.render(start, count));
            add_scaled(&mut bus, &samples, 1.0);
        }

        let chiff = p.chiff * p.vel;
        if chiff > 0.001 {
            let (start, count) = frames(p.at, p.at + 0.06 + 0.05);
            let mut samples = self.noise_from(NoiseColor::White, count, 1.0);
            Biquad::new(Shape::Bandpass, safe(p.freq * 3.1), 2.2, 0.0).process(&mut samples);
            // Starts at 1, a `GainNode`'s default: the noise passes untouched until the envelope begins 4 ms later.
            // That burst is the web's chiff, so it stays.
            let mut envelope = Automation::starting_at(1.0);
            percussive(&mut envelope, p.at + 0.004, chiff * self.vel_k, 0.003, 0.05);
            multiply(&mut samples, &envelope.render(start, count));
            add_scaled(&mut bus, &samples, 1.0);
        }
        self.send(
            Signal::new(start, bus),
            Route {
                out: Out::Clean,
                ..p.route
            },
        );
    }

    /// Aluminium tubes follow the free-free bar series: seeded strikes with a soft clapper, long tails and wide
    /// placement.
    pub fn chime(&mut self, at: f64, freq: f64, vel: f64, decay: f64, pan: f64) {
        let beat = 0.6 + self.rng() * 0.8;
        self.modal(Modal {
            at,
            freq,
            vel,
            ratios: &TUBE_RATIOS,
            gains: &[1.0, 0.46, 0.2, 0.08],
            decays: &[decay, decay * 0.52, decay * 0.26, decay * 0.13],
            beat,
            strike: Some(Strike::new(0.22, Shape::Lowpass, 2_600.0, 0.006)),
            route: Route {
                pan,
                verb: 0.7,
                out: Out::Clean,
                ..Route::default()
            },
            ..Modal::default()
        });
    }

    /// A kick-like pitch drop for weight and impacts.
    pub fn thump(&mut self, p: Thump) {
        let mut pitch = Automation::default();
        pitch.set(safe(p.from), p.at);
        pitch.target(safe(p.to), p.at, (p.t60 * 0.12).max(0.006));
        let mut amplitude = Automation::default();
        let end = percussive(
            &mut amplitude,
            p.at,
            p.vel * self.vel_k,
            0.0015,
            p.t60 * self.tail_k,
        );
        let (start, count) = frames(p.at, end + 0.05);
        let mut samples = oscillate(Wave::Sine, &pitch.render(start, count));
        multiply(&mut samples, &amplitude.render(start, count));
        self.send(Signal::new(start, samples), p.route);
    }
}
