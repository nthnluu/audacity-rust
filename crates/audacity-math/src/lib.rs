//! # audacity-math
//!
//! Core audio mathematics, biquad filters, EBU R128 loudness metering, linear algebra,
//! pitch/frequency conversion, dithering, and LSAR audio interpolation—ported from
//! Audacity 3.7.9 (`libraries/lib-math`) and differentially verified against the
//! upstream C++ implementation.

pub mod biquad;
pub mod dither;
pub mod ebur128;
pub mod gain;
pub mod interpolate;
pub mod matrix;
pub mod pitch;
pub mod sample_format;

pub use biquad::{process_cascade, Biquad, FilterSubtype};
pub use dither::{i16_to_f32, i16_to_i24, i24_to_f32, Dither, DitherType};
pub use ebur128::EbuR128;
pub use gain::{db_to_linear, exp_gain, exp_gain_f32, linear_to_db};
pub use interpolate::interpolate_audio;
pub use matrix::{Matrix, Vector};
pub use pitch::{
    freq_to_midi_note, midi_note_to_freq, pitch_index, pitch_name, pitch_name_absolute,
    pitch_octave, pitch_to_freq, pitch_to_midi_note, PitchNameChoice,
};
pub use sample_format::{SampleCount, SampleFormat};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a440_pitch_round_trip() {
        assert!((freq_to_midi_note(440.0) - 69.0).abs() < 1e-12);
        assert!((midi_note_to_freq(69.0) - 440.0).abs() < 1e-12);
        assert_eq!(pitch_name_absolute(69.0, PitchNameChoice::Sharps), "A4");
        assert_eq!(pitch_name_absolute(60.0, PitchNameChoice::Sharps), "C4");
        assert_eq!(
            pitch_name_absolute(61.0, PitchNameChoice::Flats),
            "D\u{266D}4"
        );
    }

    #[test]
    fn sample_format_aup3_codes() {
        assert_eq!(SampleFormat::Int16 as u32, 0x0002_0001);
        assert_eq!(SampleFormat::Int16.byte_size(), 2);
        assert_eq!(SampleFormat::Int24 as u32, 0x0004_0001);
        assert_eq!(SampleFormat::Int24.byte_size(), 4);
        assert_eq!(SampleFormat::Float as u32, 0x0004_000F);
        assert_eq!(SampleFormat::Float.byte_size(), 4);
    }

    #[test]
    fn matrix_invert_identity() {
        let m = Matrix::from_rows(vec![vec![4.0, 7.0], vec![2.0, 6.0]]);
        let inv = m.invert().expect("invertible");
        let prod = m.mul_mat(&inv);
        assert!((prod[0][0] - 1.0).abs() < 1e-12);
        assert!((prod[1][1] - 1.0).abs() < 1e-12);
        assert!(prod[0][1].abs() < 1e-12);
        assert!(prod[1][0].abs() < 1e-12);
    }

    #[test]
    fn butterworth_dc_unity_gain() {
        let mut sections =
            Biquad::calc_butterworth_filter(4, 22050.0, 1000.0, FilterSubtype::LowPass);
        let dc = vec![1.0_f32; 512];
        let out = process_cascade(&mut sections, &dc);
        assert!((out[511] - 1.0).abs() < 1e-4);
    }
}
