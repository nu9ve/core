//! The measurements the reference was taken with: the same ones on the same audio read the same on every engine. Not
//! the integrated loudness of a programme, which `nu9ve-loudness` measures.

use std::f64::consts::PI;

use crate::dsp::{SAMPLE_RATE, windowed_sinc};
use crate::engine::RenderedSound;
use crate::fft::{Complex, Fft};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundMetrics {
    /// The loudest 100 ms, K-weighted (LUFS).
    pub loudness: f64,
    /// dBTP, 4x oversampled.
    pub true_peak: f64,
    pub duration_ms: f64,
    /// Hertz.
    pub centroid: f64,
    /// Between the two channels: 1 is mono.
    pub correlation: f64,
    /// Energy share below 150 Hz, 150–2k, 2k–6k and above 6 kHz.
    pub bands: [f64; 4],
}

impl SoundMetrics {
    /// With `seconds` it pads or cuts first, because the reference measures fixed render windows.
    pub fn measure(sound: &RenderedSound, seconds: Option<f64>) -> Self {
        let mut left = sound.left.clone();
        let mut right = sound.right.clone();
        if let Some(seconds) = seconds {
            let count = (seconds * SAMPLE_RATE).ceil() as usize;
            left.resize(count, 0.0);
            right.resize(count, 0.0);
        }

        let weighted = prefix(weighted_power(&left, &right));
        let power = maximum(&window_powers(
            &weighted,
            (SAMPLE_RATE * 0.1) as usize,
            (SAMPLE_RATE * 0.01) as usize,
        ));
        let loudness = if power > 1e-12 {
            -0.691 + 10.0 * power.log10()
        } else {
            -120.0
        };

        let mono: Vec<f64> = left
            .iter()
            .zip(&right)
            .map(|(&l, &r)| (f64::from(l) + f64::from(r)) / 2.0)
            .collect();
        let (centroid, bands) = spectrum(&mono);

        let (mut cross, mut left_energy, mut right_energy) = (0.0, 0.0, 0.0);
        for (&l, &r) in left.iter().zip(&right) {
            let (l, r) = (f64::from(l), f64::from(r));
            cross += l * r;
            left_energy += l * l;
            right_energy += r * r;
        }
        let audible = left_energy > 0.0 && right_energy > 0.0;

        Self {
            loudness,
            true_peak: true_peak(&[&left, &right]),
            duration_ms: duration_ms(&mono),
            centroid,
            correlation: if audible {
                cross / (left_energy * right_energy).sqrt()
            } else {
                1.0
            },
            bands,
        }
    }
}

fn maximum(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// Running sums, from 0.
fn prefix(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut sum = 0.0;
    std::iter::once(0.0)
        .chain(values.map(|x| {
            sum += x;
            sum
        }))
        .collect()
}

/// The mean power of each window of a running sum.
fn window_powers(prefix: &[f64], window: usize, hop: usize) -> Vec<f64> {
    let length = prefix.len() - 1;
    let size = window.min(length.max(1));
    let powers: Vec<f64> = (0..)
        .step_by(hop)
        .take_while(|start| start + size <= length)
        .map(|start| (prefix[start + size] - prefix[start]) / size as f64)
        .collect();
    if powers.is_empty() { vec![0.0] } else { powers }
}

/// From where the sound is within 40 dB of its top to where it falls 45 dB under it.
fn duration_ms(mono: &[f64]) -> f64 {
    let hop = (SAMPLE_RATE * 0.005) as usize;
    let raw = prefix(mono.iter().map(|x| x * x));
    let envelope: Vec<f64> = window_powers(&raw, (SAMPLE_RATE * 0.01) as usize, hop)
        .iter()
        .map(|power| 10.0 * (power + 1e-14).log10())
        .collect();
    let top = maximum(&envelope);
    let floor = (top - 45.0).max(-70.0);
    let start = envelope.iter().position(|&level| level >= top - 40.0);
    let end = envelope
        .iter()
        .rposition(|&level| level >= floor)
        .unwrap_or(0);
    start.map_or(0.0, |start| {
        (end as f64 - start as f64 + 2.0) * hop as f64 / SAMPLE_RATE * 1_000.0
    })
}

/// The K-weighted power of both channels, sample by sample.
fn weighted_power(left: &[f32], right: &[f32]) -> impl Iterator<Item = f64> {
    let mut k = (PI * 1_681.974450955533 / SAMPLE_RATE).tan();
    let vh = 10f64.powf(3.999843853973347 / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let shelf_q = 0.7071752369554196;
    let mut a0 = 1.0 + k / shelf_q + k * k;
    let shelf = [
        (vh + vb * k / shelf_q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / shelf_q + k * k) / a0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / shelf_q + k * k) / a0,
    ];
    k = (PI * 38.13547087602444 / SAMPLE_RATE).tan();
    let high_q = 0.5003270373238773;
    a0 = 1.0 + k / high_q + k * k;
    let high = [
        1.0,
        -2.0,
        1.0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / high_q + k * k) / a0,
    ];

    let mut power = vec![0f64; left.len()];
    for channel in [left, right] {
        let mut stages = [[0f64; 4]; 2];
        for (out, &x) in power.iter_mut().zip(channel) {
            let mut value = f64::from(x);
            for (c, memory) in [&shelf, &high].into_iter().zip(&mut stages) {
                let [x1, x2, y1, y2] = *memory;
                let y = c[0] * value + c[1] * x1 + c[2] * x2 - c[3] * y1 - c[4] * y2;
                *memory = [value, x1, y, y1];
                value = y;
            }
            *out += value * value;
        }
    }
    power.into_iter()
}

fn true_peak(channels: &[&[f32]]) -> f64 {
    const OVERSAMPLE: usize = 4;
    const PER_PHASE: usize = 12;
    let coefficients = windowed_sinc(OVERSAMPLE * PER_PHASE, OVERSAMPLE);
    let mut peak = 0f64;
    for channel in channels {
        let sample_peak = channel.iter().fold(0f32, |peak, x| peak.max(x.abs()));
        peak = peak.max(f64::from(sample_peak));
        // Between two samples under half the peak the wave cannot reach over it.
        let threshold = (f64::from(sample_peak) * 0.5) as f32;
        for index in PER_PHASE..channel.len() {
            if channel[index].abs() < threshold && channel[index - 1].abs() < threshold {
                continue;
            }
            for phase in 0..OVERSAMPLE {
                let sum: f64 = (0..PER_PHASE)
                    .map(|tap| {
                        f64::from(channel[index - tap]) * coefficients[tap * OVERSAMPLE + phase]
                    })
                    .sum();
                peak = peak.max(sum.abs());
            }
        }
    }
    if peak > 1e-10 {
        20.0 * peak.log10()
    } else {
        -120.0
    }
}

/// The energy's centre in hertz and its share in four bands.
fn spectrum(mono: &[f64]) -> (f64, [f64; 4]) {
    const FRAME: usize = 2_048;
    let fft = Fft::new(FRAME);
    let window: Vec<f64> = (0..FRAME)
        .map(|n| 0.5 - 0.5 * (2.0 * PI * n as f64 / FRAME as f64).cos())
        .collect();
    let mut energy = [0f64; FRAME / 2];
    let mut start = 0;
    while start + FRAME <= mono.len().max(FRAME) {
        let mut data = vec![Complex::default(); FRAME];
        for ((out, x), window) in data
            .iter_mut()
            .zip(&mono[start.min(mono.len())..])
            .zip(&window)
        {
            out.re = x * window;
        }
        fft.forward(&mut data);
        for (sum, x) in energy.iter_mut().zip(&data) {
            *sum += x.re * x.re + x.im * x.im;
        }
        start += FRAME / 2;
    }

    let (mut total, mut weighted, mut bands) = (0f64, 0f64, [0f64; 4]);
    for (bin, energy) in energy.into_iter().enumerate().skip(1) {
        let frequency = bin as f64 * SAMPLE_RATE / FRAME as f64;
        let band = [150.0, 2_000.0, 6_000.0]
            .iter()
            .filter(|&&edge| frequency >= edge)
            .count();
        total += energy;
        weighted += energy * frequency;
        bands[band] += energy;
    }
    if total > 0.0 {
        (weighted / total, bands.map(|band| band / total))
    } else {
        (0.0, [0.0; 4])
    }
}
