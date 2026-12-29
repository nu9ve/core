//! nu9ve-speech-v1: speech to text on this machine, without an agent or an app in it.
//!
//! * [`audio`]: any recording as the 16 kHz mono WAV a model listens to.
//! * [`whisper`]: one transcription, with whisper.cpp as a process apart, as a nu9ve-transcript-v1 document.
//! * [`catalog`], [`machine`], [`choice`] and [`store`]: which models there are, which one suits this machine and
//!   where their files live. They come from `nu9ve-model-store`, which is not only for speech.
//!
//! Everything here blocks: run it on a thread of its own, one transcription at a time (§5).

pub mod audio;
pub mod whisper;

pub use nu9ve_model_store::{Cancel, Failure, Result, catalog, choice, machine, store};
use nu9ve_model_store::{quiet, wait};
