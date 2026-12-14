//! Color math the engine needs before any color management: sRGB hex, WCAG 2 contrast and OKLab/OKLCH.
//!
//! ICC conversion (CMYK proofing, profiles) arrives later behind its own module; see docs/ARCHITECTURE.md §5.
//! These functions are pure and candidates for a shared `nu9ve-color` crate (docs/SUITE.md §3, A2).

use std::fmt;

/// An 8-bit sRGB color, as written in the DNA (`#RRGGBB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Srgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Srgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parses `#RRGGBB` (case-insensitive). Short forms and alpha are rejected: the DNA stores one spelling.
    pub fn parse_hex(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self::new(byte(0)?, byte(2)?, byte(4)?))
    }

    /// WCAG 2 relative luminance, 0 (black) to 1 (white).
    pub fn relative_luminance(self) -> f64 {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Linear-light components in 0..=1.
    pub fn linear(self) -> [f64; 3] {
        [to_linear(self.r), to_linear(self.g), to_linear(self.b)]
    }

    /// OKLab (Björn Ottosson, 2020) from sRGB.
    pub fn to_oklab(self) -> Oklab {
        let [r, g, b] = self.linear();
        let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
        let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
        let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
        let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
        Oklab {
            l: 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
            a: 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
            b: 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
        }
    }

    pub fn to_oklch(self) -> Oklch {
        self.to_oklab().to_oklch()
    }

    /// A garment or substrate counts as dark when white ink would be needed under the colors (luminance < 0.18,
    /// roughly the middle grey). Used for the white underbase warning.
    pub fn is_dark(self) -> bool {
        self.relative_luminance() < 0.18
    }
}

impl fmt::Display for Srgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

fn to_linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2 contrast ratio between two colors, 1 to 21.
pub fn contrast_ratio(a: Srgb, b: Srgb) -> f64 {
    let (la, lb) = (a.relative_luminance(), b.relative_luminance());
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

impl Oklab {
    pub fn to_oklch(self) -> Oklch {
        let c = self.a.hypot(self.b);
        let mut h = self.b.atan2(self.a).to_degrees();
        if h < 0.0 {
            h += 360.0;
        }
        Oklch { l: self.l, c, h }
    }
}

/// OKLCH: lightness 0..1, chroma, hue in degrees. The DNA generates scales here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_hex() {
        let c = Srgb::parse_hex("#2f5bd3").unwrap();
        assert_eq!(c, Srgb::new(0x2F, 0x5B, 0xD3));
        assert_eq!(c.to_string(), "#2F5BD3");
        for bad in ["2F5BD3", "#2F5BD", "#2F5BD3FF", "#GG0000", "#fff"] {
            assert_eq!(Srgb::parse_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn wcag_contrast_matches_reference_values() {
        let black = Srgb::new(0, 0, 0);
        let white = Srgb::new(255, 255, 255);
        assert!((contrast_ratio(black, white) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 1e-9);
        // #777777 on white is the classic 4.48:1 that fails AA for body text.
        let grey = Srgb::parse_hex("#777777").unwrap();
        assert!((contrast_ratio(grey, white) - 4.478).abs() < 0.005);
    }

    #[test]
    fn oklab_of_white_and_black() {
        let w = Srgb::new(255, 255, 255).to_oklab();
        assert!((w.l - 1.0).abs() < 1e-4 && w.a.abs() < 1e-4 && w.b.abs() < 1e-4);
        let k = Srgb::new(0, 0, 0).to_oklab();
        assert!(k.l.abs() < 1e-9);
    }

    #[test]
    fn oklch_of_pure_red_is_near_reference() {
        // Reference (Ottosson): sRGB red ≈ oklch(0.628 0.258 29.2).
        let red = Srgb::new(255, 0, 0).to_oklch();
        assert!((red.l - 0.628).abs() < 0.002, "{red:?}");
        assert!((red.c - 0.258).abs() < 0.002, "{red:?}");
        assert!((red.h - 29.23).abs() < 0.1, "{red:?}");
    }

    #[test]
    fn dark_substrates() {
        assert!(Srgb::new(0x11, 0x11, 0x11).is_dark());
        assert!(Srgb::parse_hex("#1F3A93").unwrap().is_dark());
        assert!(!Srgb::new(255, 255, 255).is_dark());
        assert!(!Srgb::parse_hex("#F4F1EA").unwrap().is_dark());
    }
}
