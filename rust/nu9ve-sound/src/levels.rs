//! How loud each sound is. The targets are the source engine's. The gains are the native table of the suite, measured by
//! the same method without the compressor that skews the web's (nu9ve-sound-v1 §1): `tests/engine.rs` measures them
//! again.

use crate::engine::{SoundGesture, SoundTheme};

/// The recipe's version, the same as `data/sound/web-reference-v3.json`: a new recipe changes both.
pub const RECIPE_VERSION: u32 = 3;

/// Decibels of each voice, by gesture in the order of `SoundGesture::ALL`.
#[rustfmt::skip]
const TABLE: [[f64; 26]; 10] = [
    // light
    [-0.12, -12.09, -10.4, -8.15, -6.22, -8.18, -7.75, -5.82, -6.89, 2.03, 5.05, -6.47, -1.1, -7.21, -6.84, -4.43, -4.68, -3.22, -2.56, -3.95, -0.17, -1.97, -0.28, 0.93, -3.51, -6.45],
    // dark
    [2.9, -13.41, -7.78, -8.59, -6.05, -9.6, -8.98, -8.16, -9.06, 7.6, 9.98, -6.78, -1.68, -8.67, -8.65, -4.41, -5.45, -5.78, -5.27, -5.11, -3.17, -2.85, -2.02, -0.9, -3.69, -7.78],
    // matrix
    [7.62, -5.17, -3.39, 2.8, 5.35, 3.32, 4.2, 1.68, 0.69, 8.39, 8.8, 5.87, 3.43, -0.6, -0.1, -0.63, -0.75, 5.54, 6.06, 4.98, 5.47, 7.42, 2.84, 3.82, 6.6, 2.27],
    // cyber
    [1.8, -6.67, -5.32, -0.47, 1.3, -0.89, -0.22, -1.48, -2.2, 11.03, 10.67, 0.54, 2.1, -2.9, -2.64, -0.83, -1.41, 2.22, 3.71, 2.72, 1.81, 4.53, 0.99, -0.21, 2.06, 0.95],
    // sangre
    [2.47, -9.1, -6.87, -5.85, -4.27, -5.66, -5.53, -4.75, -5.52, 7.48, 7.9, -4.32, -3.65, -4.94, -5.34, -1.11, -2.04, -2.5, -1.17, 0.33, -1.32, 3.46, 1.58, 2.37, 0.49, -2.3],
    // win99
    [-11.19, -8.77, -14.42, -7.72, -7.09, -6.89, -6.85, -3.05, -4.03, 5.69, 7.38, -7.4, -0.46, -3.7, -3.8, -2.2, -2.14, -0.28, 1.13, 0.47, 0.1, 2.93, 2.73, 3.69, 0.47, -2.04],
    // pixel
    [0.11, -7.05, -15.0, -7.36, -8.45, -6.29, -5.85, -2.05, -2.28, 7.4, 8.59, -6.41, -4.26, -3.25, -3.05, -3.08, -2.94, 0.77, 1.33, 1.51, -2.9, 4.45, -1.43, -0.85, 0.2, -1.31],
    // bitcoin
    [4.34, -9.92, -10.32, -7.3, -5.34, -7.34, -6.94, -4.18, -5.13, 3.96, 7.35, -5.75, -1.59, -6.5, -6.1, -3.44, -3.37, -2.24, -1.92, -3.4, 1.39, -1.35, 0.9, 2.5, -3.35, -5.61],
    // y2k
    [2.48, -2.06, -10.44, -3.77, -2.92, -2.48, -2.32, 4.43, 3.35, 1.4, 3.96, -3.57, -11.63, 1.12, 2.01, -1.9, -1.83, 6.83, 8.21, 5.92, 10.07, 8.3, 0.31, 0.83, 4.27, 4.06],
    // nora94
    [-8.14, -14.19, 0.31, -8.2, -8.28, -8.79, -8.56, -9.59, -11.37, 4.06, 6.11, -2.09, -3.9, -8.92, -9.32, -5.57, -4.1, -6.08, -5.25, -3.36, 15.1, -0.85, -1.0, -1.79, -2.95, -6.31],
];

/// The gain in dB that puts a gesture of a voice at its target: `render` applies it when `normalized`.
pub fn gain(theme: SoundTheme, gesture: SoundGesture) -> f64 {
    TABLE[theme as usize][gesture as usize]
}

/// What a gesture is calibrated to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// LUFS: the loudest 100 ms.
    pub loudness: f64,
    /// dBTP.
    pub true_peak_max: f64,
}

/// The loudness and the true-peak ceiling a gesture is calibrated to.
pub fn target(gesture: SoundGesture) -> Target {
    let (loudness, true_peak_max) = match gesture {
        SoundGesture::Hover => (-37.0, -20.0),
        SoundGesture::Focus => (-33.0, -16.0),
        SoundGesture::Select => (-30.0, -14.0),
        SoundGesture::Tab => (-31.0, -14.0),
        SoundGesture::Nav => (-32.0, -15.0),
        SoundGesture::ToggleOn => (-30.0, -14.0),
        SoundGesture::ToggleOff => (-31.0, -14.0),
        SoundGesture::Expand => (-32.0, -15.0),
        SoundGesture::Collapse => (-34.0, -16.0),
        SoundGesture::PopupOpen => (-31.0, -14.0),
        SoundGesture::PopupClose => (-34.0, -16.0),
        SoundGesture::Drop => (-29.0, -12.0),
        SoundGesture::Send => (-28.0, -11.0),
        SoundGesture::Open => (-25.0, -9.0),
        SoundGesture::Close => (-27.0, -9.0),
        SoundGesture::Enter => (-24.0, -8.0),
        SoundGesture::Back => (-26.0, -9.0),
        SoundGesture::Undo => (-27.0, -10.0),
        SoundGesture::Warning => (-25.0, -9.0),
        SoundGesture::Success => (-18.0, -4.0),
        SoundGesture::Error => (-23.0, -7.0),
        SoundGesture::Discovery => (-16.0, -4.0),
        SoundGesture::Shift => (-20.0, -5.0),
        SoundGesture::Portal => (-17.0, -4.0),
        SoundGesture::Achievement => (-14.0, -3.0),
        SoundGesture::Startup => (-22.0, -6.0),
    };
    Target {
        loudness,
        true_peak_max,
    }
}
