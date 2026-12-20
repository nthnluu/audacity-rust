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
pub mod stage2;
pub mod stage3;

pub use basic::{
    amplify, butterworth_filter, echo, fade_in, fade_out, invert, loudness_normalize, normalize,
    repeat, reverse, truncate_silence,
};
pub use dynamics::{compressor, limiter, CompressorParams};
pub use generators::{
    generate_chirp, generate_noise, generate_silence, generate_tone, NoiseKind, Waveform,
};
pub use reverb::{apply_reverb_mono, ReverbParams};
pub use stage2::{
    bass_and_treble, change_speed, distortion, find_clipping, generate_dtmf,
    measure_contrast_rms_db, noise_gate, notch_filter, phaser, repair_selection, studio_fade_out,
    tremolo, wahwah, BassTrebleParams, DistortionParams, DistortionType, PhaserParams,
    WahwahParams,
};
pub use stage3::{
    adjustable_fade, analyze_beat_finder, analyze_label_sounds, analyze_measure_rms, auto_duck,
    capture_noise_profile, change_pitch, change_tempo, click_removal, clip_fix, crossfade_clips,
    delay, filter_curve_eq, generate_pluck, generate_rhythm_track, generate_risset_drum,
    graphic_eq, noise_reduction, paulstretch, vocoder, AutoDuckParams, DelayParams, DelayType,
    NoiseProfile, NoiseReductionParams, GRAPHIC_EQ_BANDS_HZ,
};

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

    #[test]
    fn stage3_effects_and_generators_smoke() {
        let sr = 44_100.0;
        let tone = generate_tone(Waveform::Sine, 440.0, 0.5, sr, 8820);

        // Click Removal removes injected vinyl click above quiet signal
        let mut clicked = generate_tone(Waveform::Sine, 440.0, 0.05, sr, 8820);
        for s in clicked.iter_mut().take(4404).skip(4400) {
            *s = 0.95;
        }
        click_removal(&mut clicked, 150, 20);
        assert!(clicked[4401].abs() < 0.25);

        // Graphic EQ & Filter Curve EQ preserve finite output
        let mut eqed = tone.clone();
        let mut bands = [0.0_f64; 31];
        bands[15] = 6.0;
        graphic_eq(&mut eqed, sr, &bands);
        assert!(eqed.iter().all(|x| x.is_finite()));

        // Noise Reduction reduces noise floor
        let noise = generate_noise(NoiseKind::White, 0.2, 8820, 42);
        let prof = capture_noise_profile(&noise, sr);
        let mut denoised = noise.clone();
        noise_reduction(&mut denoised, &prof, &NoiseReductionParams::default());
        assert!(analyze_measure_rms(&denoised) < analyze_measure_rms(&noise));

        // Paulstretch, ChangeTempo, ChangePitch, Delay
        let ps = paulstretch(&tone, sr, 2.0, 0.05);
        assert!(ps.len() > tone.len());
        let faster = change_tempo(&tone, sr, 50.0);
        assert!(faster.len() < tone.len());
        let pitched = change_pitch(&tone, sr, 4.0);
        assert_eq!(pitched.len(), tone.len());
        let delayed = delay(&tone, sr, &DelayParams::default());
        assert!(delayed.len() > tone.len());

        // Auto Duck lowers target when control exceeds threshold
        let mut bg = vec![0.5_f32; 44_100];
        let mut fg = vec![0.0_f32; 44_100];
        for s in fg.iter_mut().take(30_000).skip(10_000) {
            *s = 0.6;
        }
        auto_duck(&mut bg, &fg, sr, &AutoDuckParams::default());
        assert!(bg[20_000].abs() < 0.3);

        // Generators & Analyzers
        let pluck = generate_pluck(60, true, 0.5, sr);
        assert!(!pluck.is_empty());
        let rhythm = generate_rhythm_track(120.0, 4, 2, sr);
        assert!(!analyze_beat_finder(&rhythm, sr, 50.0).is_empty());
        let drum = generate_risset_drum(100.0, 0.5, 0.2, -3.0, sr);
        assert!(!analyze_label_sounds(&drum, sr, -40.0, 0.1, 0.05).is_empty());

        // Clip Fix, Adjustable Fade, Crossfade, Vocoder
        let mut clipped: Vec<f32> = tone.iter().map(|&x| (x * 2.5).clamp(-0.98, 0.98)).collect();
        clip_fix(&mut clipped, 95.0, -6.0);
        assert!(clipped.iter().all(|x| x.is_finite()));
        adjustable_fade(&mut clipped, 1.0, 0.0, 20.0);
        crossfade_clips(&mut clipped);
        let voc = vocoder(&tone, &noise, sr, 24);
        assert_eq!(voc.len(), tone.len());
    }
}
