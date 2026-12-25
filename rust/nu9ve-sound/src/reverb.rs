//! The theme's room: a seeded impulse response and its convolution.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, PoisonError};

use crate::dsp::{SAMPLE_RATE, SeededRandom, hash, round_half_up};
use crate::fft::{Complex, Fft, mirrored};

#[derive(Clone, Copy)]
pub struct ReverbSpec {
    pub seconds: f64,
    pub predelay: f64,
    pub brightness: f64,
    pub early: f64,
    pub level: f64,
}

/// Decorrelated stereo noise whose highs die first, sparse early reflections and a pre-delay, normalized as a
/// `ConvolverNode` does.
fn impulse(spec: &ReverbSpec, seed_key: &str) -> (Vec<f32>, Vec<f32>) {
    let length = (SAMPLE_RATE * (spec.seconds + spec.predelay)) as usize;
    let predelay = (spec.predelay * SAMPLE_RATE) as usize;
    let decay = 1_000f64.ln() / (spec.seconds * SAMPLE_RATE);
    let start_cutoff = 3_500.0 + spec.brightness * 12_500.0;
    let end_cutoff = 500.0 + spec.brightness * 3_500.0;

    let channel = |index: usize| {
        let mut data = vec![0f32; length];
        let random = SeededRandom::new(hash(&format!("{seed_key}:{index}")));
        let mut lowpassed = 0f64;
        for (sample, out) in data[predelay..].iter_mut().enumerate() {
            let sample = sample as f64;
            let progress = sample / (length - predelay).max(1) as f64;
            let cutoff = start_cutoff * (end_cutoff / start_cutoff).powf(progress);
            let coefficient = 1.0 - (-2.0 * PI * cutoff / SAMPLE_RATE).exp();
            lowpassed += coefficient * ((random.next() * 2.0 - 1.0) - lowpassed);
            let onset = (sample / (0.012 * SAMPLE_RATE)).min(1.0);
            *out = (lowpassed * (-decay * sample).exp() * onset) as f32;
        }
        let reflections = round_half_up(2.0 + spec.early * 10.0) as usize;
        for reflection in 0..reflections {
            let time = spec.predelay * 0.4 + random.next() * (0.012 + spec.early * 0.05);
            let position = (time * SAMPLE_RATE) as usize;
            if position < length {
                let sign = if random.next() < 0.5 { -1.0 } else { 1.0 };
                let fade = 1.0 - reflection as f64 / (reflections + 2) as f64;
                data[position] += (sign * (0.5 + spec.early * 0.6) * fade) as f32;
            }
        }
        data
    };

    let mut left = channel(0);
    let mut right = channel(1);
    let scale = normalization(&left, &right);
    for sample in left.iter_mut().chain(&mut right) {
        *sample *= scale;
    }
    (left, right)
}

/// `ConvolverNode.normalize`, from the Web Audio specification.
fn normalization(left: &[f32], right: &[f32]) -> f32 {
    let energy = left
        .iter()
        .chain(right)
        .fold(0f64, |sum, &x| sum + f64::from(x) * f64::from(x));
    let mut power = (energy / (2 * left.len()) as f64).sqrt();
    if !power.is_finite() || power < 0.000125 {
        power = 0.000125;
    }
    ((1.0 / power) * 0.00125 * (44_100.0 / SAMPLE_RATE)) as f32
}

/// The convolution goes in blocks of this many frames, so that each transform fits in the cache and a short sound costs
/// little in a long room.
const BLOCK: usize = 16_384;

/// Bin k and the conjugate of bin −k.
type Bins = Vec<[Complex; 2]>;

/// A block of both channels in one scrambled transform of twice its length: the left one real, the right one imaginary.
fn transform(left: &[f32], right: &[f32]) -> Bins {
    let mut data = vec![Complex::default(); 2 * BLOCK];
    for ((out, &l), &r) in data.iter_mut().zip(left).zip(right) {
        *out = Complex::new(f64::from(l), f64::from(r));
    }
    Fft::shared(2 * BLOCK).forward_scrambled(&mut data);
    data.iter()
        .enumerate()
        .map(|(place, &here)| [here, data[mirrored(place)].conj()])
        .collect()
}

fn transforms(left: &[f32], right: &[f32]) -> Vec<Bins> {
    left.chunks(BLOCK)
        .zip(right.chunks(BLOCK))
        .map(|(left, right)| transform(left, right))
        .collect()
}

struct Room {
    length: usize,
    /// For each block of the impulse and each bin: half the sum and half the difference of the two sides' transforms.
    blocks: Vec<Bins>,
}

impl Room {
    fn new(left: &[f32], right: &[f32]) -> Self {
        let mut blocks = transforms(left, right);
        for bin in blocks.iter_mut().flatten() {
            // G = Hl + iHr, so Hl = (G + G*)/2 and Hr = i(G* − G)/2.
            let [here, there] = *bin;
            let (left, turned) = (here + there, there - here);
            let right = Complex::new(-turned.im, turned.re);
            *bin = [left + right, left - right].map(|x| Complex::new(x.re / 4.0, x.im / 4.0));
        }
        Self {
            length: left.len(),
            blocks,
        }
    }

    fn of(spec: &ReverbSpec, seed_key: &str) -> Arc<Self> {
        static ROOMS: Mutex<Option<HashMap<String, Arc<Room>>>> = Mutex::new(None);
        let mut rooms = ROOMS.lock().unwrap_or_else(PoisonError::into_inner);
        let rooms = rooms.get_or_insert_default();
        if let Some(room) = rooms.get(seed_key) {
            return Arc::clone(room);
        }
        let (left, right) = impulse(spec, seed_key);
        let room = Arc::new(Self::new(&left, &right));
        rooms.insert(seed_key.to_owned(), Arc::clone(&room));
        room
    }

    fn convolve(&self, left: &[f32], right: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let total = left.len() + self.length;
        let input = transforms(left, right);
        let fft = Fft::shared(2 * BLOCK);
        let scale = 1.0 / (2 * BLOCK) as f64;
        let mut output = (vec![0f32; total], vec![0f32; total]);
        // The second half of a block's transform waits for the next one.
        let mut carried = vec![Complex::default(); BLOCK];
        let mut data = vec![Complex::default(); 2 * BLOCK];

        for (block, start) in (0..total).step_by(BLOCK).enumerate() {
            data.fill(Complex::default());
            for (index, sound) in input.iter().enumerate().take(block + 1) {
                let Some(room) = self.blocks.get(block - index) else {
                    continue;
                };
                // Z = L + iR has to become L·Hl + iR·Hr, and that is Z[k]·(Hl + Hr)/2 + Z[−k]*·(Hl − Hr)/2, because
                // the transform of a real signal is conjugate-symmetric.
                for ((out, &[here, there]), &[sum, difference]) in
                    data.iter_mut().zip(sound).zip(room)
                {
                    *out = *out + here * sum + there * difference;
                }
            }
            fft.inverse_scrambled(&mut data);
            let (now, next) = data.split_at(BLOCK);
            let ends = total.min(start + BLOCK);
            let channels = output.0[start..ends]
                .iter_mut()
                .zip(&mut output.1[start..ends]);
            for (((left, right), &x), carried) in channels.zip(now).zip(&carried) {
                let sum = x + *carried;
                (*left, *right) = ((sum.re * scale) as f32, (sum.im * scale) as f32);
            }
            carried.copy_from_slice(next);
        }
        output
    }
}

/// Builds the room, so its first sound with a tail is not late.
pub fn prepare(spec: &ReverbSpec, seed_key: &str) {
    Room::of(spec, seed_key);
}

/// Each channel through its side of the room, tail included. The channels are of one length.
pub fn reverb(
    left: &[f32],
    right: &[f32],
    spec: &ReverbSpec,
    seed_key: &str,
) -> (Vec<f32>, Vec<f32>) {
    Room::of(spec, seed_key).convolve(left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the sum it stands for, with both sides longer than a block.
    #[test]
    fn it_is_a_linear_convolution() {
        let spec = ReverbSpec {
            seconds: 0.4,
            predelay: 0.001,
            brightness: 0.5,
            early: 0.4,
            level: 1.0,
        };
        let sides = impulse(&spec, "test");
        let left: Vec<f32> = (0..18_000).map(|n| (n as f32 * 0.31).sin()).collect();
        let right: Vec<f32> = (0..18_000).map(|n| (n as f32 * 0.07).cos()).collect();
        let wet = reverb(&left, &right, &spec, "test");
        assert_eq!(wet.0.len(), 18_000 + sides.0.len());
        for (dry, side, wet) in [(&left, &sides.0, wet.0), (&right, &sides.1, wet.1)] {
            for (n, &value) in wet.iter().enumerate().step_by(97) {
                let first = (n + 1).saturating_sub(side.len());
                let sum: f64 = (first..dry.len().min(n + 1))
                    .map(|k| f64::from(dry[k]) * f64::from(side[n - k]))
                    .sum();
                assert!((sum - f64::from(value)).abs() < 1e-6, "{n}: {sum} {value}");
            }
        }
    }
}
