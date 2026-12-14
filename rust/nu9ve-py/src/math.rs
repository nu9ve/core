//! `math` and the float operators as CPython computes them, and `hashlib.sha1`.

/// CPython's `vector_norm` (`math.hypot`, `math.dist`): `values` are already
/// absolute, `max` is their maximum (finite, non-NaN inputs).
fn vector_norm(values: &[f64], max: f64) -> f64 {
    if max.is_infinite() {
        return max;
    }
    if values.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    if max == 0.0 || values.len() <= 1 {
        return max;
    }
    let (_, max_e) = frexp(max);
    if max_e < -1023 {
        let scaled: Vec<f64> = values.iter().map(|v| v / f64::MIN_POSITIVE).collect();
        return f64::MIN_POSITIVE * vector_norm(&scaled, max / f64::MIN_POSITIVE);
    }
    let scale = ldexp(1.0, -max_e);
    let (mut csum, mut frac1, mut frac2) = (1.0_f64, 0.0_f64, 0.0_f64);
    for &v in values {
        let x = v * scale;
        let (hi, lo) = dl_mul(x, x);
        let (s_hi, s_lo) = dl_fast_sum(csum, hi);
        csum = s_hi;
        frac1 += lo;
        frac2 += s_lo;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let (hi, lo) = dl_mul(-h, h);
    let (s_hi, s_lo) = dl_fast_sum(csum, hi);
    csum = s_hi;
    frac1 += lo;
    frac2 += s_lo;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

fn dl_mul(x: f64, y: f64) -> (f64, f64) {
    let z = x * y;
    (z, x.mul_add(y, -z))
}

fn dl_fast_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let z = x - a;
    (x, b - z)
}

fn frexp(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        // Subnormal: normalize first.
        let (m, e) = frexp(x * 2f64.powi(54));
        return (m, e - 54);
    }
    let e = exp - 1022;
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1022 << 52));
    (m, e)
}

fn ldexp(x: f64, e: i32) -> f64 {
    // Exact for the powers of two vector_norm builds (|e| <= 1074 + 53).
    if e > 1023 {
        x * 2f64.powi(1023) * 2f64.powi(e - 1023)
    } else if e < -1022 {
        x * 2f64.powi(-1022) * 2f64.powi(e + 1022)
    } else {
        x * 2f64.powi(e)
    }
}

/// `math.hypot(*values)`.
pub fn hypot(values: &[f64]) -> f64 {
    let abs: Vec<f64> = values.iter().map(|v| v.abs()).collect();
    let max = abs.iter().fold(0.0_f64, |m, &v| if v > m { v } else { m });
    vector_norm(&abs, max)
}

/// `math.dist(p, q)` for two points.
pub fn dist(p: [f64; 2], q: [f64; 2]) -> f64 {
    hypot(&[p[0] - q[0], p[1] - q[1]])
}

/// `math.sin` / `math.cos`: one libm call each. LLVM may fuse a sine and a
/// cosine of the same angle into Apple's `__sincos_stret`, whose last digit
/// can differ from the two calls CPython makes; `black_box` keeps them apart.
pub trait Trig {
    fn psin(self) -> f64;
    fn pcos(self) -> f64;
}

impl Trig for f64 {
    fn psin(self) -> f64 {
        std::hint::black_box(std::hint::black_box(self).sin())
    }

    fn pcos(self) -> f64 {
        std::hint::black_box(std::hint::black_box(self).cos())
    }
}

unsafe extern "C" {
    #[link_name = "pow"]
    fn libm_pow(x: f64, y: f64) -> f64;
}

/// `x ** y` for floats: the platform's libm, as CPython.
pub fn pow(x: f64, y: f64) -> f64 {
    // SAFETY: `pow` from the C math library is a pure function of two doubles.
    unsafe { libm_pow(x, y) }
}

/// `hashlib.sha1(bytes).digest()`, as the five big-endian state words.
pub fn sha1_words(bytes: &[u8]) -> [u32; 5] {
    let mut input = bytes.to_vec();
    input.push(0x80);
    while input.len() % 64 != 56 {
        input.push(0);
    }
    input.extend_from_slice(&(bytes.len() as u64 * 8).to_be_bytes());
    let mut state: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    for block in input.as_chunks::<64>().0 {
        let mut w = [0_u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes(std::array::from_fn(|j| block[4 * i + j]));
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, word) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            (a, b, c, d, e) = (temp, a, b.rotate_left(30), c, d);
        }
        for (slot, x) in state.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(x);
        }
    }
    state
}
