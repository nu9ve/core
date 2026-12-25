//! The two waveshapers of the material chain.

use crate::dsp::{clamp, round_half_up, windowed_sinc};

/// Σ a·b in eight running sums, which the compiler turns into vector instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0f32; 8];
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    for (a, b) in a.iter().zip(b) {
        for ((lane, a), b) in lanes.iter_mut().zip(a).zip(b) {
            *lane += a * b;
        }
    }
    lanes.iter().sum::<f32>() + rest
}

/// `samples` with silence around, so that a filter can read past both ends.
fn padded(samples: impl Iterator<Item = f32>, count: usize, margin: usize) -> Vec<f32> {
    let mut data = Vec::with_capacity(count + 2 * margin);
    data.resize(margin, 0.0);
    data.extend(samples);
    data.resize(count + 2 * margin, 0.0);
    data
}

/// tanh drive with 6 dB of input headroom and unity small-signal gain: it adds harmonics to the loud parts only.
/// Oversampled so they do not alias back.
pub fn drive(input: &[f32], amount: f64, factor: usize) -> Vec<f32> {
    let key = round_half_up(clamp(amount, 1.0, 24.0) * 10.0) / 10.0;
    let post = amount.tanh() / amount;
    let gain = (post / key.tanh()) as f32;
    let key = key as f32;
    let filter: Vec<f32> = windowed_sinc(16 * factor - 1, factor)
        .iter()
        .map(|x| *x as f32)
        .collect();
    let half = filter.len() / 2;

    // Upsampled with zeros between the samples, filtered and shaped. The zeros add nothing, so each phase between two
    // samples reads only the taps that fall on one: the first tap, and how far ahead its sample is.
    let phases: Vec<(usize, Vec<f32>)> = (0..factor)
        .map(|phase| {
            let first = (half + factor - phase) % factor;
            (
                (phase + first + 16 * factor - half) / factor,
                filter[first..].iter().copied().step_by(factor).collect(),
            )
        })
        .collect();
    let margin = 16;
    let source = padded(input.iter().copied(), input.len(), margin);
    let shaped = (0..input.len()).flat_map(|index| {
        let source = &source[index..];
        phases.iter().map(move |(ahead, taps)| {
            let up = dot(&source[*ahead..ahead + taps.len()], taps);
            // The curve covers ±2 of input (after its 0.5 pre-gain) and clamps beyond.
            (up.clamp(-2.0, 2.0) * key).tanh() * gain
        })
    });
    let shaped = padded(shaped, input.len() * factor, half);

    // Filtered again, only where a sample is kept.
    let normal = 1.0 / factor as f32;
    shaped
        .windows(filter.len())
        .step_by(factor)
        .take(input.len())
        .map(|around| dot(around, &filter) * normal)
        .collect()
}

/// Amplitude quantiser: the audible part of a bit-crusher.
pub fn crush(samples: &mut [f32], bits: f64, mix: f64) {
    let levels = 2f64.powf(round_half_up(clamp(bits, 2.0, 12.0)) - 1.0);
    let wet = mix as f32;
    let dry = 1.0 - wet;
    for sample in samples {
        let clamped = clamp(f64::from(*sample), -1.0, 1.0);
        *sample = *sample * dry + (round_half_up(clamped * levels) / levels) as f32 * wet;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small signals come out as they went in, on the same sample.
    #[test]
    fn a_quiet_signal_keeps_its_level_and_its_place() {
        let input: Vec<f32> = (0..2_000)
            .map(|n| (n as f32 * 0.05).sin() * 0.001)
            .collect();
        for (amount, factor) in [(1.3, 2), (4.0, 4)] {
            let output = drive(&input, amount, factor);
            assert_eq!(output.len(), input.len());
            let small_signal = (amount.tanh() / amount / amount.tanh() * amount) as f32;
            for (out, x) in output.iter().zip(&input).skip(50).take(1_900) {
                assert!((out - x * small_signal).abs() < 0.000_02, "{out} {x}");
            }
        }
    }
}
