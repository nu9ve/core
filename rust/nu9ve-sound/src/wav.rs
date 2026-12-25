//! 16-bit PCM WAV: what every player of the pack reads, and what an app can scale to its volume.

use crate::dsp::SAMPLE_RATE;
use crate::engine::RenderedSound;

const HEADER: usize = 44;
const FULL_SCALE: f32 = 32_768.0;

/// The nearest 16-bit value, without dither: the same sound is always the same bytes.
fn quantized(sample: f32) -> i16 {
    // `as` saturates.
    (sample * FULL_SCALE).round() as i16
}

impl RenderedSound {
    /// The sound with the resolution of its file: what a listener gets, and what the pack's measurements are of.
    pub fn as_16_bit(&self) -> Self {
        let rounded = |samples: &[f32]| {
            samples
                .iter()
                .map(|&x| f32::from(quantized(x)) / FULL_SCALE)
                .collect()
        };
        Self {
            left: rounded(&self.left),
            right: rounded(&self.right),
        }
    }

    /// A RIFF/WAVE file: stereo, 48 kHz, 16-bit PCM.
    pub fn to_wav(&self) -> Vec<u8> {
        let rate = SAMPLE_RATE as u32;
        let size = (self.frames() * 4) as u32;
        let mut file = Vec::with_capacity(HEADER + size as usize);
        file.extend(b"RIFF");
        file.extend((HEADER as u32 - 8 + size).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        // PCM, two channels.
        file.extend(1u16.to_le_bytes());
        file.extend(2u16.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend((rate * 4).to_le_bytes());
        file.extend(4u16.to_le_bytes());
        file.extend(16u16.to_le_bytes());
        file.extend(b"data");
        file.extend(size.to_le_bytes());
        for (&left, &right) in self.left.iter().zip(&self.right) {
            file.extend(quantized(left).to_le_bytes());
            file.extend(quantized(right).to_le_bytes());
        }
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_a_header_and_interleaved_samples() {
        let sound = RenderedSound {
            left: vec![0.5, 1.5],
            right: vec![-1.0, 0.0],
        };
        let file = sound.to_wav();
        assert_eq!(file.len(), 52);
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(file[4..8], 44u32.to_le_bytes());
        assert_eq!(file[24..28], 48_000u32.to_le_bytes());
        assert_eq!(file[40..44], 8u32.to_le_bytes());
        assert_eq!(file[44..], [0x00, 0x40, 0x00, 0x80, 0xFF, 0x7F, 0x00, 0x00]);
        assert_eq!(sound.as_16_bit().right, [-1.0, 0.0]);
    }
}
