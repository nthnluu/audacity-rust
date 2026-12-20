//! # audacity-effects
//!
//! Built-in Audacity 3.7.9 DSP effects and generators—including an oracle-verified port
//! of Audacity's `Reverb_libSoX.h`, Amplify, Normalize, Loudness Normalization, Fade In/Out,
//! Invert, Reverse, Repeat, Echo, Compressor, Limiter, Biquad Filters, Truncate Silence,
//! and Tone/Chirp/Noise/Silence Generators.

pub mod basic;
pub mod dynamics;
pub mod generators;
pub mod reverb;

pub use basic::{
    amplify, butterworth_filter, echo, fade_in, fade_out, invert, loudness_normalize, normalize,
    repeat, reverse, truncate_silence,
};
pub use dynamics::{compressor, limiter, CompressorParams};
pub use generators::{
    generate_chirp, generate_noise, generate_silence, generate_tone, NoiseKind, Waveform,
};
pub use reverb::{apply_reverb_mono, ReverbParams};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_hits_target_peak() {
        let mut s = generate_tone(Waveform::Sine, 440.0, 0.25, 44_100.0, 1024);
        normalize(&mut s, -6.0, false);
        let peak = s.iter().fold(0.0_f32, |a, &x| a.max(x.abs()));
        assert!((peak - 0.501_187).abs() < 1e-3);
    }

    #[test]
    fn reverb_produces_decaying_tail() {
        let mut imp = vec![0.0_f32; 4096];
        imp[0] = 1.0;
        let out = apply_reverb_mono(&imp, 44_100.0, &ReverbParams::default());
        let tail_energy: f32 = out[1000..].iter().map(|x| x * x).sum();
        assert!(tail_energy > 1e-4);
    }
}
