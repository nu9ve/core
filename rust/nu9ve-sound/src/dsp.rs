//! Noise, wavetables, parameter curves and filters. Noise and curves come from the same seeded generators as the
//! source engine, so they match it sample by sample.

use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::OnceLock;

use crate::fft::{Complex, Fft};

pub const SAMPLE_RATE: f64 = 48_000.0;
const TABLE_SIZE: usize = 4_096;

pub fn clamp(value: f64, low: f64, high: f64) -> f64 {
    high.min(low.max(value))
}

pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// JavaScript's `Math.round`: halves go up, also for negatives.
pub fn round_half_up(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// FNV-1a over UTF-16 units.
pub fn hash(value: &str) -> u32 {
    value.encode_utf16().fold(2_166_136_261, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(16_777_619)
    })
}

/// The seconds an event starts at, as the first frame at or after it.
pub fn frame_at(seconds: f64) -> usize {
    (seconds * SAMPLE_RATE).ceil() as usize
}

/// A sinc of `taps` points under a Blackman window, for an oversampling of `factor`.
pub fn windowed_sinc(taps: usize, factor: usize) -> Vec<f64> {
    let last = (taps - 1) as f64;
    (0..taps)
        .map(|index| {
            let index = index as f64;
            let x = (index - last / 2.0) / factor as f64;
            let sinc = if x == 0.0 {
                1.0
            } else {
                (PI * x).sin() / (PI * x)
            };
            let turn = 2.0 * PI * index / last;
            sinc * (0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos())
        })
        .collect()
}

/// mulberry32. A `Cell`, so a draw can sit among the arguments of a call that borrows the voice.
pub struct SeededRandom(Cell<u32>);

impl SeededRandom {
    pub fn new(seed: u32) -> Self {
        Self(Cell::new(seed))
    }

    pub fn next(&self) -> f64 {
        let state = self.0.get().wrapping_add(0x6D2B_79F5);
        self.0.set(state);
        let mut result = (state ^ (state >> 15)).wrapping_mul(state | 1);
        result ^= result.wrapping_add((result ^ (result >> 7)).wrapping_mul(result | 61));
        f64::from(result ^ (result >> 14)) / 4_294_967_296.0
    }
}

// Noise

#[derive(Clone, Copy, Default, PartialEq)]
pub enum NoiseColor {
    #[default]
    White,
    Pink,
    Brown,
    Lfsr,
}

pub const NOISE_SECONDS: f64 = 2.0;

impl NoiseColor {
    fn code(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Pink => "pink",
            Self::Brown => "brown",
            Self::Lfsr => "lfsr",
        }
    }

    pub fn samples(self) -> &'static [f32] {
        static CACHE: [OnceLock<Vec<f32>>; 4] = [const { OnceLock::new() }; 4];
        CACHE[self as usize].get_or_init(|| self.build())
    }

    fn build(self) -> Vec<f32> {
        let mut data = vec![0f32; (SAMPLE_RATE * NOISE_SECONDS) as usize];
        let random = SeededRandom::new(hash(&format!("noise:{}", self.code())));
        match self {
            Self::White => data
                .iter_mut()
                .for_each(|out| *out = (random.next() * 2.0 - 1.0) as f32),
            Self::Pink => {
                // Paul Kellet's refined filter: -3 dB/oct, the colour of real air.
                let [mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6] = [0f64; 7];
                for out in &mut data {
                    let white = random.next() * 2.0 - 1.0;
                    b0 = 0.99886 * b0 + white * 0.0555179;
                    b1 = 0.99332 * b1 + white * 0.0750759;
                    b2 = 0.969 * b2 + white * 0.153852;
                    b3 = 0.8665 * b3 + white * 0.3104856;
                    b4 = 0.55 * b4 + white * 0.5329522;
                    b5 = -0.7616 * b5 - white * 0.016898;
                    let sum = b0 + b1 + b2 + b3 + b4 + b5 + b6;
                    *out = ((sum + white * 0.5362) * 0.11) as f32;
                    b6 = white * 0.115926;
                }
            }
            Self::Brown => {
                let mut last = 0.0;
                for out in &mut data {
                    last = (last + 0.02 * (random.next() * 2.0 - 1.0)) / 1.02;
                    *out = (last * 3.5) as f32;
                }
            }
            Self::Lfsr => {
                // 2A03-style short-mode LFSR: a 93-step metallic loop.
                let mut register = 1u32;
                let hold = (round_half_up(SAMPLE_RATE / 8_000.0) as usize).max(1);
                for chunk in data.chunks_mut(hold) {
                    let feedback = (register ^ (register >> 6)) & 1;
                    register = (register >> 1) | (feedback << 14);
                    chunk.fill(if register & 1 == 1 { 0.8 } else { -0.8 });
                }
            }
        }
        data
    }

    /// A looping read that starts at a seeded offset, so repeats do not phase-lock.
    pub fn read(self, offset_seconds: f64, rate: f64, count: usize) -> Vec<f32> {
        let source = self.samples();
        let length = source.len();
        let mut position = offset_seconds * SAMPLE_RATE;
        (0..count)
            .map(|_| {
                let whole = position as usize;
                let fraction = (position - whole as f64) as f32;
                let first = source[whole % length];
                let second = source[(whole + 1) % length];
                position += rate;
                if position >= length as f64 {
                    position -= length as f64;
                }
                first + (second - first) * fraction
            })
            .collect()
    }
}

// Waves

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Wave {
    #[default]
    Sine,
    Square,
    Sawtooth,
    Triangle,
    Pulse12,
    Pulse25,
    NesTriangle,
    Organ,
    Flute,
}

/// Band-limited wavetables, three per octave, normalized to a peak of 1 like a `PeriodicWave`: an oscillator picks the
/// table with the partials that fit its pitch.
struct Wavetable {
    partials: Vec<usize>,
    tables: Vec<Vec<f32>>,
}

impl Wavetable {
    fn of(wave: Wave) -> &'static Self {
        static CACHE: [OnceLock<Wavetable>; 9] = [const { OnceLock::new() }; 9];
        CACHE[wave as usize].get_or_init(|| Self::build(wave))
    }

    fn table(&self, frequency: f32) -> &[f32] {
        let allowed = SAMPLE_RATE / 2.0 / f64::from(frequency.abs().max(1.0));
        let index = self.partials.iter().position(|&c| c as f64 <= allowed);
        &self.tables[index.unwrap_or(self.tables.len() - 1)]
    }

    fn build(wave: Wave) -> Self {
        let (real, imag) = coefficients(wave);
        let mut partials: Vec<usize> = Vec::new();
        let mut exact = (real.len() - 1) as f64;
        while exact >= 1.0 {
            let count = exact.round() as usize;
            if partials.last() != Some(&count) {
                partials.push(count);
            }
            exact /= 2f64.powf(1.0 / 3.0);
        }
        if partials.last() != Some(&1) {
            partials.push(1);
        }

        let fft = Fft::new(TABLE_SIZE);
        let mut scale = 1.0;
        let mut tables = Vec::with_capacity(partials.len());
        for (position, &count) in partials.iter().enumerate() {
            let samples = synthesize(&fft, &real, &imag, count);
            if position == 0 {
                let peak = samples.iter().fold(0f64, |peak, x| peak.max(x.abs()));
                scale = if peak > 0.0 { 1.0 / peak } else { 1.0 };
            }
            tables.push(samples.iter().map(|x| (x * scale) as f32).collect());
        }
        Self { partials, tables }
    }
}

/// The Fourier series of a wave: cosine and sine amplitudes by harmonic.
fn coefficients(wave: Wave) -> (Vec<f64>, Vec<f64>) {
    let half = TABLE_SIZE / 2;
    let sines = |list: Vec<f64>| (vec![0.0; list.len()], list);
    match wave {
        Wave::Sine => sines(vec![0.0, 1.0]),
        Wave::Square => {
            let mut imag = vec![0.0; half];
            for harmonic in (1..half).step_by(2) {
                imag[harmonic] = 4.0 / (harmonic as f64 * PI);
            }
            sines(imag)
        }
        Wave::Sawtooth => {
            let mut imag = vec![0.0; half];
            for (harmonic, out) in imag.iter_mut().enumerate().skip(1) {
                let sign = if harmonic % 2 == 1 { 1.0 } else { -1.0 };
                *out = sign * 2.0 / (harmonic as f64 * PI);
            }
            sines(imag)
        }
        Wave::Triangle => {
            let mut imag = vec![0.0; half];
            for harmonic in (1..half).step_by(2) {
                let sign = if (harmonic - 1) / 2 % 2 == 0 {
                    1.0
                } else {
                    -1.0
                };
                imag[harmonic] = sign * 8.0 / (harmonic as f64 * PI).powi(2);
            }
            sines(imag)
        }
        Wave::Pulse12 | Wave::Pulse25 => {
            let duty = if wave == Wave::Pulse12 { 0.125 } else { 0.25 };
            let mut real = vec![0.0; 65];
            for (harmonic, out) in real.iter_mut().enumerate().skip(1) {
                let turn = harmonic as f64 * PI;
                *out = (2.0 / turn) * (turn * duty).sin();
            }
            (real, vec![0.0; 65])
        }
        Wave::NesTriangle => {
            // 32 quantised steps: the triangle channel's gritty staircase.
            let size = 512;
            let samples: Vec<f64> = (0..size)
                .map(|index| {
                    let phase = index as f64 / size as f64;
                    let triangle = if phase < 0.5 {
                        phase * 4.0 - 1.0
                    } else {
                        3.0 - phase * 4.0
                    };
                    round_half_up(((triangle + 1.0) / 2.0) * 15.0) / 7.5 - 1.0
                })
                .collect();
            let mut real = vec![0.0; 49];
            let mut imag = vec![0.0; 49];
            for harmonic in 1..=48 {
                let (mut cosine, mut sine) = (0.0, 0.0);
                for (index, sample) in samples.iter().enumerate() {
                    let phase = 2.0 * PI * (harmonic * index) as f64 / size as f64;
                    cosine += sample * phase.cos();
                    sine += sample * phase.sin();
                }
                real[harmonic] = 2.0 * cosine / size as f64;
                imag[harmonic] = 2.0 * sine / size as f64;
            }
            (real, imag)
        }
        // Fundamental = 16'. Drawbars 16' 8' 5⅓' 4' 2⅔' 2'.
        Wave::Organ => sines(vec![0.0, 0.72, 1.0, 0.46, 0.58, 0.0, 0.26, 0.0, 0.3]),
        Wave::Flute => sines(vec![0.0, 1.0, 0.21, 0.075, 0.028, 0.012]),
    }
}

/// x[n] = Σ real·cos + imag·sin, through an inverse FFT.
fn synthesize(fft: &Fft, real: &[f64], imag: &[f64], partials: usize) -> Vec<f64> {
    let mut spectrum = vec![Complex::default(); TABLE_SIZE];
    for harmonic in 1..=partials {
        spectrum[harmonic] = Complex::new(real[harmonic], -imag[harmonic]);
    }
    fft.inverse(&mut spectrum);
    spectrum.iter().map(|x| x.re).collect()
}

/// Renders a wave from a per-sample frequency, starting at phase 0 like an `OscillatorNode`.
pub fn oscillate(wave: Wave, frequency: &[f32]) -> Vec<f32> {
    let Some(&first) = frequency.first() else {
        return Vec::new();
    };
    let set = Wavetable::of(wave);
    let mask = TABLE_SIZE - 1;
    let mut phase = 0f64;
    let mut table = set.table(first);
    frequency
        .iter()
        .enumerate()
        .map(|(index, &hertz)| {
            if index & 31 == 0 {
                table = set.table(hertz);
            }
            let position = phase * TABLE_SIZE as f64;
            let whole = position as usize;
            let fraction = (position - whole as f64) as f32;
            let first = table[whole & mask];
            let second = table[(whole + 1) & mask];
            phase += f64::from(hertz) / SAMPLE_RATE;
            phase -= phase.floor();
            first + (second - first) * fraction
        })
        .collect()
}

// Automation

#[derive(Clone, Copy)]
enum Kind {
    Set,
    Linear,
    Exponential,
    Target { constant: f64 },
}

#[derive(Clone, Copy)]
struct Event {
    time: f64,
    value: f64,
    kind: Kind,
}

/// An `AudioParam` timeline: the same events and the same curves, rendered to samples.
#[derive(Default)]
pub struct Automation {
    events: Vec<Event>,
    initial: f64,
}

impl Automation {
    /// The value before the first event.
    pub fn starting_at(initial: f64) -> Self {
        Self {
            events: Vec::new(),
            initial,
        }
    }

    /// Later events at the same time win, as on the web.
    fn insert(&mut self, time: f64, value: f64, kind: Kind) {
        let index = self.events.partition_point(|event| event.time <= time);
        self.events.insert(index, Event { time, value, kind });
    }

    pub fn set(&mut self, value: f64, time: f64) {
        self.insert(time, value, Kind::Set);
    }

    pub fn linear(&mut self, value: f64, time: f64) {
        self.insert(time, value, Kind::Linear);
    }

    pub fn exponential(&mut self, value: f64, time: f64) {
        self.insert(time, value, Kind::Exponential);
    }

    pub fn target(&mut self, value: f64, time: f64, constant: f64) {
        self.insert(time, value, Kind::Target { constant });
    }

    pub fn render(&self, start: usize, count: usize) -> Vec<f32> {
        let mut output = vec![self.initial as f32; count];
        let end = start + count;
        let mut current = self.initial;

        for (position, event) in self.events.iter().enumerate() {
            let next = self.events.get(position + 1);
            let first = frame_at(event.time).max(start);
            let last = next.map_or(end, |next| frame_at(next.time).min(end));
            let frames = first..last.max(first);
            let progress = |frame: usize, next: &Event| {
                (frame as f64 / SAMPLE_RATE - event.time) / (next.time - event.time).max(1e-9)
            };

            if !matches!(event.kind, Kind::Target { .. }) {
                current = event.value;
            }
            let origin = current;

            match (event.kind, next) {
                (Kind::Target { constant }, _) => {
                    let step = (-1.0 / (constant * SAMPLE_RATE)).exp();
                    let mut distance = (origin - event.value)
                        * (-(first as f64 / SAMPLE_RATE - event.time) / constant).exp();
                    for frame in frames {
                        output[frame - start] = (event.value + distance) as f32;
                        distance *= step;
                    }
                    if let Some(next) = next {
                        current = event.value
                            + (origin - event.value) * (-(next.time - event.time) / constant).exp();
                    }
                }
                (
                    _,
                    Some(
                        next @ Event {
                            kind: Kind::Linear, ..
                        },
                    ),
                ) => {
                    for frame in frames {
                        let value = origin + (next.value - origin) * progress(frame, next);
                        output[frame - start] = value as f32;
                    }
                }
                (
                    _,
                    Some(
                        next @ Event {
                            kind: Kind::Exponential,
                            ..
                        },
                    ),
                ) => {
                    let ratio = next.value / origin;
                    for frame in frames {
                        output[frame - start] = (origin * ratio.powf(progress(frame, next))) as f32;
                    }
                }
                _ => {
                    for frame in frames {
                        output[frame - start] = origin as f32;
                    }
                }
            }
        }
        output
    }
}

// Biquads

#[derive(Clone, Copy, Default)]
pub enum Shape {
    #[default]
    Lowpass,
    Highpass,
    Bandpass,
    Lowshelf,
    Highshelf,
    Peaking,
}

/// The Web Audio formulas. Q is in dB for low and high pass, linear for the rest.
pub struct Biquad {
    shape: Shape,
    q: f64,
    gain: f64,
    /// b0, b1, b2, a1, a2.
    coefficients: [f64; 5],
    /// x1, x2, y1, y2.
    memory: [f64; 4],
}

impl Biquad {
    /// `gain` in dB: only shelves and peaks use it.
    pub fn new(shape: Shape, frequency: f64, q: f64, gain: f64) -> Self {
        let mut filter = Self {
            shape,
            q,
            gain,
            coefficients: [0.0; 5],
            memory: [0.0; 4],
        };
        filter.update(frequency);
        filter
    }

    fn update(&mut self, frequency: f64) {
        let omega = 2.0 * PI * clamp(frequency, 1.0, 23_900.0) / SAMPLE_RATE;
        let (sine, cosine) = (omega.sin(), omega.cos());
        let a = 10f64.powf(self.gain / 40.0);
        let decibel_alpha = || sine / (2.0 * 10f64.powf(self.q / 20.0));
        let linear_alpha = || sine / (2.0 * self.q);
        let shelf = || 2.0 * a.sqrt() * sine / 2.0 * 2f64.sqrt();

        let (n, d) = match self.shape {
            Shape::Lowpass => {
                let alpha = decibel_alpha();
                let edge = (1.0 - cosine) / 2.0;
                (
                    [edge, 1.0 - cosine, edge],
                    [1.0 + alpha, -2.0 * cosine, 1.0 - alpha],
                )
            }
            Shape::Highpass => {
                let alpha = decibel_alpha();
                let edge = (1.0 + cosine) / 2.0;
                (
                    [edge, -(1.0 + cosine), edge],
                    [1.0 + alpha, -2.0 * cosine, 1.0 - alpha],
                )
            }
            Shape::Bandpass => {
                let alpha = linear_alpha();
                (
                    [alpha, 0.0, -alpha],
                    [1.0 + alpha, -2.0 * cosine, 1.0 - alpha],
                )
            }
            Shape::Peaking => {
                let alpha = linear_alpha();
                (
                    [1.0 + alpha * a, -2.0 * cosine, 1.0 - alpha * a],
                    [1.0 + alpha / a, -2.0 * cosine, 1.0 - alpha / a],
                )
            }
            Shape::Lowshelf => {
                let shelf = shelf();
                (
                    [
                        a * ((a + 1.0) - (a - 1.0) * cosine + shelf),
                        2.0 * a * ((a - 1.0) - (a + 1.0) * cosine),
                        a * ((a + 1.0) - (a - 1.0) * cosine - shelf),
                    ],
                    [
                        (a + 1.0) + (a - 1.0) * cosine + shelf,
                        -2.0 * ((a - 1.0) + (a + 1.0) * cosine),
                        (a + 1.0) + (a - 1.0) * cosine - shelf,
                    ],
                )
            }
            Shape::Highshelf => {
                let shelf = shelf();
                (
                    [
                        a * ((a + 1.0) + (a - 1.0) * cosine + shelf),
                        -2.0 * a * ((a - 1.0) + (a + 1.0) * cosine),
                        a * ((a + 1.0) + (a - 1.0) * cosine - shelf),
                    ],
                    [
                        (a + 1.0) - (a - 1.0) * cosine + shelf,
                        2.0 * ((a - 1.0) - (a + 1.0) * cosine),
                        (a + 1.0) - (a - 1.0) * cosine - shelf,
                    ],
                )
            }
        };
        self.coefficients = [
            n[0] / d[0],
            n[1] / d[0],
            n[2] / d[0],
            d[1] / d[0],
            d[2] / d[0],
        ];
    }

    #[inline]
    pub fn step(&mut self, input: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.coefficients;
        let [x1, x2, y1, y2] = self.memory;
        let mut output = b0 * input + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        // Far under what an f32 can hold: a filter that rings on in silence would reach the denormals, which are slow.
        if output.abs() < 1e-60 {
            output = 0.0;
        }
        self.memory = [input, x1, output, y1];
        output
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        for sample in samples {
            *sample = self.step(f64::from(*sample)) as f32;
        }
    }

    /// With a moving cutoff the coefficients follow it every few samples.
    pub fn process_moving(&mut self, samples: &mut [f32], frequency: &[f32]) {
        for (index, (sample, &hertz)) in samples.iter_mut().zip(frequency).enumerate() {
            if index & 7 == 0 {
                self.update(f64::from(hertz));
            }
            *sample = self.step(f64::from(*sample)) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published first outputs of mulberry32 with seed 0, as JavaScript gives them.
    #[test]
    fn the_generator_is_mulberry32() {
        let random = SeededRandom::new(0);
        let drawn = [random.next(), random.next(), random.next()];
        assert_eq!(
            drawn,
            [
                0.26642920868471265,
                0.0003297457005828619,
                0.2232720274478197
            ]
        );
    }

    #[test]
    fn the_hash_is_fnv1a() {
        assert_eq!(hash(""), 2_166_136_261);
        assert_eq!(hash("a"), 0xE40C_292C);
        assert_eq!(hash("foobar"), 0xBF9C_F968);
    }

    #[test]
    fn a_later_event_at_the_same_time_wins() {
        let mut curve = Automation::starting_at(0.25);
        curve.set(1.0, 0.001);
        curve.set(0.5, 0.001);
        curve.linear(1.5, 0.002);
        let rendered = curve.render(0, 97);
        assert_eq!((rendered[47], rendered[48], rendered[96]), (0.25, 0.5, 1.5));
        assert!((rendered[72] - 1.0).abs() < 1e-6);
    }
}
