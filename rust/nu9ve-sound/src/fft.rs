//! A complex FFT in f64 (radix 4, with a last radix-2 stage when the size asks for it): enough for the wavetables, the
//! reverb and the spectrum of the measurements.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::ops::{Add, Mul, Sub};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Times i.
    const fn quarter_turn(self) -> Self {
        Self::new(-self.im, self.re)
    }

    pub const fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.re - other.re, self.im - other.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self::new(
            self.re * other.re - self.im * other.im,
            self.re * other.im + self.im * other.re,
        )
    }
}

pub struct Fft {
    size: usize,
    /// For each radix-4 stage, from the whole size down: e^(−2πik/n) to the powers 1, 2 and 3, for k under n/4.
    stages: Vec<Vec<[Complex; 3]>>,
}

/// Blocks up to this size run stage by stage; larger ones split first, so that their parts fit in the cache.
const CACHED: usize = 4_096;

impl Fft {
    pub fn new(size: usize) -> Self {
        assert!(size.is_power_of_two(), "an FFT size is a power of two");
        let turn = |k: usize, n: usize| {
            let angle = -2.0 * PI * k as f64 / n as f64;
            Complex::new(angle.cos(), angle.sin())
        };
        let mut stages = Vec::new();
        let mut n = size;
        while n >= 4 {
            stages.push(
                (0..n / 4)
                    .map(|k| [turn(k, n), turn(2 * k, n), turn(3 * k, n)])
                    .collect(),
            );
            n /= 4;
        }
        Self { size, stages }
    }

    /// The plan of a size, kept: a voice's reverb asks for the same few.
    pub fn shared(size: usize) -> Arc<Self> {
        static PLANS: Mutex<Option<HashMap<usize, Arc<Fft>>>> = Mutex::new(None);
        let mut plans = PLANS.lock().unwrap_or_else(PoisonError::into_inner);
        let plans = plans.get_or_insert_default();
        Arc::clone(
            plans
                .entry(size)
                .or_insert_with(|| Arc::new(Self::new(size))),
        )
    }

    /// X[k] = Σ x[n]·e^(−2πikn/N), in place, with bin k at the place of k's reversed bits.
    pub fn forward_scrambled(&self, data: &mut [Complex]) {
        assert_eq!(data.len(), self.size);
        split_all(data, &self.stages, self.size.trailing_zeros() % 2 == 1);
    }

    /// x[n] = Σ X[k]·e^(+2πikn/N) from the bins as `forward_scrambled` leaves them, in place and without the 1/N.
    pub fn inverse_scrambled(&self, data: &mut [Complex]) {
        assert_eq!(data.len(), self.size);
        join_all(data, &self.stages, self.size.trailing_zeros() % 2 == 1);
    }

    /// Swaps between the order of the bins and the scrambled one.
    fn reorder(&self, data: &mut [Complex]) {
        if self.size < 2 {
            return;
        }
        let shift = usize::BITS - self.size.trailing_zeros();
        for index in 0..self.size {
            let other = index.reverse_bits() >> shift;
            if index < other {
                data.swap(index, other);
            }
        }
    }

    /// The same transform with the bins in order.
    pub fn forward(&self, data: &mut [Complex]) {
        self.forward_scrambled(data);
        self.reorder(data);
    }

    /// The inverse of bins in order, without the 1/N.
    pub fn inverse(&self, data: &mut [Complex]) {
        self.reorder(data);
        self.inverse_scrambled(data);
    }
}

/// The two bins of a pair, either way.
fn halve(pair: &mut [Complex; 2]) {
    (pair[0], pair[1]) = (pair[0] + pair[1], pair[0] - pair[1]);
}

/// A block in its four quarters.
fn quarters(block: &mut [Complex]) -> [&mut [Complex]; 4] {
    let (low, high) = block.split_at_mut(block.len() / 2);
    let (a, b) = low.split_at_mut(low.len() / 2);
    let (c, d) = high.split_at_mut(high.len() / 2);
    [a, b, c, d]
}

/// One radix-4 stage of the forward transform.
fn split(block: &mut [Complex], twiddles: &[[Complex; 3]]) {
    let [a, b, c, d] = quarters(block);
    for ((((a, b), c), d), [one, two, three]) in a.iter_mut().zip(b).zip(c).zip(d).zip(twiddles) {
        let (even, odd) = (*a + *c, *b + *d);
        let (left, right) = (*a - *c, (*b - *d).quarter_turn());
        *a = even + odd;
        *b = (even - odd) * *two;
        *c = (left - right) * *one;
        *d = (left + right) * *three;
    }
}

/// `split` undone, four times larger.
fn join(block: &mut [Complex], twiddles: &[[Complex; 3]]) {
    let [a, b, c, d] = quarters(block);
    for ((((a, b), c), d), [one, two, three]) in a.iter_mut().zip(b).zip(c).zip(d).zip(twiddles) {
        let (tb, tc, td) = (*b * two.conj(), *c * one.conj(), *d * three.conj());
        let (even, odd) = (*a + tb, *a - tb);
        let (left, right) = (tc + td, (tc - td).quarter_turn());
        *a = even + left;
        *b = odd + right;
        *c = even - left;
        *d = odd - right;
    }
}

/// Every stage of the forward transform.
fn split_all(data: &mut [Complex], stages: &[Vec<[Complex; 3]>], odd: bool) {
    match stages {
        [first, rest @ ..] if data.len() > CACHED => {
            split(data, first);
            quarters(data)
                .into_iter()
                .for_each(|part| split_all(part, rest, odd));
        }
        _ => {
            for twiddles in stages {
                data.chunks_exact_mut(4 * twiddles.len())
                    .for_each(|block| split(block, twiddles));
            }
            if odd {
                data.as_chunks_mut().0.iter_mut().for_each(halve);
            }
        }
    }
}

/// Every stage of the inverse, in the opposite order.
fn join_all(data: &mut [Complex], stages: &[Vec<[Complex; 3]>], odd: bool) {
    match stages {
        [first, rest @ ..] if data.len() > CACHED => {
            quarters(data)
                .into_iter()
                .for_each(|part| join_all(part, rest, odd));
            join(data, first);
        }
        _ => {
            if odd {
                data.as_chunks_mut().0.iter_mut().for_each(halve);
            }
            for twiddles in stages.iter().rev() {
                data.chunks_exact_mut(4 * twiddles.len())
                    .for_each(|block| join(block, twiddles));
            }
        }
    }
}

/// Where bin −k is when bin k is at `place` of a scrambled transform: the highest set bit stays and those under it flip.
pub fn mirrored(place: usize) -> usize {
    match place.checked_ilog2() {
        Some(top) => place ^ ((1 << top) - 1),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_discrete_fourier_transform() {
        for size in [1usize, 2, 4, 8, 64, 8_192, 16_384] {
            let input: Vec<Complex> = (0..size)
                .map(|n| Complex::new((n as f64 * 1.7).sin(), (n as f64 * 0.3).cos()))
                .collect();
            let fft = Fft::new(size);
            let mut fast = input.clone();
            fft.forward(&mut fast);
            for (k, value) in fast.iter().enumerate().step_by(size.div_ceil(64)) {
                let slow = input
                    .iter()
                    .enumerate()
                    .fold(Complex::default(), |sum, (n, &x)| {
                        let angle = -2.0 * PI * (k * n) as f64 / size as f64;
                        sum + x * Complex::new(angle.cos(), angle.sin())
                    });
                assert!((slow.re - value.re).abs() < 1e-9 && (slow.im - value.im).abs() < 1e-9);
            }
            fft.inverse(&mut fast);
            for (back, x) in fast.iter().zip(&input) {
                assert!((back.re / size as f64 - x.re).abs() < 1e-13);
                assert!((back.im / size as f64 - x.im).abs() < 1e-13);
            }
        }
    }

    #[test]
    fn the_mirror_finds_the_opposite_bin() {
        let size = 64usize;
        let scrambled = |k: usize| k.reverse_bits() >> (usize::BITS - size.trailing_zeros());
        for k in 0..size {
            assert_eq!(mirrored(scrambled(k)), scrambled((size - k) % size));
        }
    }
}
