//! The suite's interface sounds, synthesised (`contracts/nu9ve-sound-v1.md`): 26 gestures in the voices of 10 themes,
//! stereo at 48 kHz, and the measurements they are held to. A port of the native engine `Nu9veSound` (Swift), held to
//! the same measured reference of the source.
//!
//! On the web a voice is a Web Audio graph feeding a reverb and an echo shared by the theme. Both spaces are linear, so
//! giving each voice its own tail sums to the same result; rendering ahead of time is what lets a click start with no
//! perceptible delay.
//!
//! ```
//! use nu9ve_sound::{SoundControls, SoundGesture, SoundHint, SoundMetrics, SoundTheme, render, target};
//!
//! let hint = SoundHint { direction: 1, ..SoundHint::default() };
//! let sound = render(SoundGesture::Tab, SoundTheme::Win99, 0, SoundControls::default(), hint, true);
//! let measured = SoundMetrics::measure(&sound, None);
//! assert!(measured.true_peak < target(SoundGesture::Tab).true_peak_max + 1.5);
//! ```

mod dsp;
mod engine;
mod fft;
mod gestures;
mod levels;
mod metrics;
mod reverb;
mod shaper;
mod themes;
mod voice;
mod wav;

pub use engine::{
    RenderedSound, SoundControls, SoundGesture, SoundHint, SoundTheme, prepare, render,
};
pub use levels::{RECIPE_VERSION, Target, gain, target};
pub use metrics::SoundMetrics;

/// Frames per second of every sound.
pub const SAMPLE_RATE: u32 = dsp::SAMPLE_RATE as u32;
