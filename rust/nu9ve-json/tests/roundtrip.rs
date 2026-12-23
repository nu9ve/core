//! What serde_json's reader does to decimals this crate wrote (nu9ve-json-v1 §8), over doubles from a fixed
//! generator: write with `canonical`, read with `serde_json::from_slice`, compare the bits.

use serde_json::Value;

/// SplitMix64 with a fixed seed: the same doubles on every machine.
struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1), 53 bits.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn read_back(x: f64) -> (String, f64) {
    let bytes = nu9ve_json::canonical(&Value::from(x));
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    (String::from_utf8(bytes).unwrap(), value.as_f64().unwrap())
}

/// How many of `count` doubles come back with other bits, and the farthest in units in the last place.
fn changed(count: usize, mut make: impl FnMut() -> f64) -> (usize, u64) {
    let (mut changed, mut farthest) = (0, 0);
    for _ in 0..count {
        let x = make();
        let (_, back) = read_back(x);
        if x.to_bits() != back.to_bits() {
            changed += 1;
            farthest = farthest.max(x.to_bits().abs_diff(back.to_bits()));
        }
    }
    (changed, farthest)
}

#[test]
fn full_precision_doubles_still_read_back_changed() {
    // A known limit of the reader without `float_roundtrip`: about one in ten decimals of 16 or 17 digits. The day
    // this fails because none changed, assert that none does.
    let (text, back) = read_back(10.478027277614267);
    assert_eq!(text, "10.478027277614267");
    assert_eq!(back, 10.478027277614268);

    let n = 20_000;
    let mut g = Generator(9);
    let report = [
        ("[0, 1)", changed(n, || g.unit())),
        ("[-50, 50)", changed(n, || g.unit() * 100.0 - 50.0)),
        ("Unix seconds", changed(n, || 1.7e9 + g.unit() * 1e8)),
        ("dBFS", changed(n, || 20.0 * (0.01 + g.unit()).log10())),
    ];
    for (range, (count, farthest)) in report {
        println!("{range}: {count} of {n} changed, at most {farthest} ulp");
        assert!((n / 20..n / 5).contains(&count), "{range}: {count} of {n}");
        assert_eq!(farthest, 1, "{range}");
    }
}

#[test]
fn decimals_of_fifteen_digits_read_back() {
    // An integer below 2^53 divided by a power of ten up to 10^22 is one correctly rounded operation.
    let mut g = Generator(15);
    for decimals in 0..=15 {
        let (count, _) = changed(20_000, || {
            let digits = (g.next() % 1_000_000_000_000_000) as f64;
            digits / 10f64.powi(decimals)
        });
        assert_eq!(count, 0, "{decimals} decimals");
    }
}
