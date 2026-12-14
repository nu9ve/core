//! `random.Random`: CPython's MT19937 with its seeding and the draws built on it.

/// `random.Random(n)` for a non-negative integer below 2**64: MT19937 seeded
/// with `init_by_array` over the 32-bit words of `n`, low word first.
pub struct Random {
    state: [u32; 624],
    index: usize,
}

impl Random {
    pub fn from_u64(seed: u64) -> Self {
        let key = [seed as u32, (seed >> 32) as u32];
        let len = if key[1] == 0 { 1 } else { 2 };
        Self::from_words(&key[..len])
    }

    /// CPython random.Random(str) expands UTF-8 bytes with a SHA-512 suffix.
    pub fn from_text(seed: &str) -> Self {
        use sha2::{Digest, Sha512};

        let mut bytes = seed.as_bytes().to_vec();
        bytes.extend_from_slice(&Sha512::digest(seed.as_bytes()));
        let words: Vec<_> = bytes
            .rchunks(4)
            .map(|chunk| {
                let mut word = [0; 4];
                word[4 - chunk.len()..].copy_from_slice(chunk);
                u32::from_be_bytes(word)
            })
            .collect();
        Self::from_words(&words)
    }

    fn from_words(key: &[u32]) -> Self {
        let len = key.len();
        let mut state = [0_u32; 624];
        state[0] = 19_650_218;
        for i in 1..624 {
            state[i] = (state[i - 1] ^ (state[i - 1] >> 30))
                .wrapping_mul(1_812_433_253)
                .wrapping_add(i as u32);
        }
        let (mut i, mut j) = (1, 0);
        for _ in 0..624 {
            state[i] = (state[i] ^ (state[i - 1] ^ (state[i - 1] >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            if i == 624 {
                state[0] = state[623];
                i = 1;
            }
            j = (j + 1) % len;
        }
        for _ in 0..623 {
            state[i] = (state[i]
                ^ (state[i - 1] ^ (state[i - 1] >> 30)).wrapping_mul(1_566_083_941))
            .wrapping_sub(i as u32);
            i += 1;
            if i == 624 {
                state[0] = state[623];
                i = 1;
            }
        }
        state[0] = 0x8000_0000;
        Self { state, index: 624 }
    }

    /// `getrandbits(32)`.
    pub fn next_u32(&mut self) -> u32 {
        if self.index == 624 {
            for i in 0..624 {
                let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % 624] & 0x7fff_ffff);
                self.state[i] = self.state[(i + 397) % 624] ^ (y >> 1) ^ (0x9908_b0df * (y & 1));
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    pub fn random(&mut self) -> f64 {
        let a = self.next_u32() >> 5;
        let b = self.next_u32() >> 6;
        (f64::from(a) * 67_108_864.0 + f64::from(b)) / 9_007_199_254_740_992.0
    }

    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }

    /// `_randbelow(n)`: `getrandbits(n.bit_length())` until it falls below `n`.
    pub fn randbelow(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        loop {
            let i = self.next_u32() >> n.leading_zeros();
            if i < n {
                return i;
            }
        }
    }

    /// `shuffle(values)` (Fisher–Yates from the end, CPython 3.11+).
    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            let j = self.randbelow(u32::try_from(i + 1).unwrap_or(u32::MAX)) as usize;
            values.swap(i, j);
        }
    }

    /// `choice(values)`: draws `bit_length(n)` bits and rejects values out of
    /// range, including when `n` is an exact power of two. `None` when empty.
    pub fn choice<T: Copy>(&mut self, values: &[T]) -> Option<T> {
        let size = u32::try_from(values.len()).ok().filter(|n| *n > 0)?;
        loop {
            let i = self.next_u32() >> size.leading_zeros();
            if i < size {
                return Some(values[i as usize]);
            }
        }
    }

    /// `sample(population, k)` for a small population (CPython's pool branch:
    /// `n <= setsize`, which holds for every `n <= 21`). `None` when `k > n`
    /// or the population is too large for that branch.
    pub fn sample<T: Copy>(&mut self, population: &[T], k: usize) -> Option<Vec<T>> {
        let n = population.len();
        if k > n || n > 21 || k > 5 {
            return None;
        }
        let mut pool = population.to_vec();
        let mut result = Vec::with_capacity(k);
        for i in 0..k {
            let j = self.randbelow((n - i) as u32) as usize;
            result.push(pool[j]);
            pool[j] = pool[n - i - 1];
        }
        Some(result)
    }
}
