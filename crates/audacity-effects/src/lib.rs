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
pub mod stage4;

pub use basic::{
    amplify, butterworth_filter, echo, fade_in, fade_out, invert, loudness_normalize, normalize,
    repeat, reverse, truncate_silence,
};
pub use dynamics::{compressor, legacy_limiter_hard_clip, limiter, CompressorParams};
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
    crossfade_clips_vec, delay, filter_curve_eq, generate_pluck, generate_rhythm_track,
    generate_risset_drum, graphic_eq, noise_reduction, paulstretch, vocoder, AutoDuckParams,
    DelayParams, DelayType, NoiseProfile, NoiseReductionParams, GRAPHIC_EQ_BANDS_HZ,
};
pub use stage4::{
    crossfade_tracks, detect_tempo_bpm, legacy_compressor, sample_data_export_text,
    sample_data_import_text, shelf_filter, sliding_stretch, spectral_delete, spectral_edit_multi,
    spectral_edit_parametric_eq, spectral_edit_shelves, LegacyCompressorParams,
    SlidingStretchParams,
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

        // Auto Duck lowers target when control exceeds threshold (duration > outer_fade_down + outer_fade_up)
        let mut bg = vec![0.5_f32; 88_200];
        let mut fg = vec![0.0_f32; 88_200];
        for s in fg.iter_mut().take(65_000).skip(25_000) {
            *s = 0.6;
        }
        auto_duck(&mut bg, &fg, sr, &AutoDuckParams::default());
        assert!(bg[44_100].abs() < 0.3);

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

        // Stage 4: ShelfFilter, LegacyCompressor, SlidingStretch, Spectral Tools, Sample Data, BPM
        let sh = shelf_filter(&tone, sr, false, 1000.0, -6.0, 1.0);
        assert_eq!(sh.len(), tone.len());
        let lc = legacy_compressor(&tone, sr, &LegacyCompressorParams::default());
        assert_eq!(lc.len(), tone.len());
        let ss = sliding_stretch(
            &tone,
            sr,
            &SlidingStretchParams {
                initial_tempo_pct: 0.0,
                final_tempo_pct: 25.0,
                initial_pitch_semitones: 0.0,
                final_pitch_semitones: 2.0,
            },
        );
        assert!(!ss.is_empty());
        let sd = spectral_delete(&tone, sr, 300.0, 600.0);
        assert!(analyze_measure_rms(&sd) < analyze_measure_rms(&tone) - 6.0);
        let sm = spectral_edit_multi(&tone, sr, Some(300.0), Some(600.0));
        assert_eq!(sm.len(), tone.len());
        let sp = spectral_edit_parametric_eq(&tone, sr, 300.0, 600.0, -6.0);
        assert_eq!(sp.len(), tone.len());
        let sv = spectral_edit_shelves(&tone, sr, Some(300.0), Some(2000.0), -3.0);
        assert_eq!(sv.len(), tone.len());
        let mut t1 = tone.clone();
        let mut t2 = tone.clone();
        crossfade_tracks(&mut t1, &mut t2, true);
        let txt = sample_data_export_text(&tone[..16], sr, false, 16);
        let back = sample_data_import_text(&txt);
        assert_eq!(back.len(), 16);
        let bpm_audio = generate_rhythm_track(120.0, 4, 4, sr);
        let est_bpm = detect_tempo_bpm(&bpm_audio, sr).expect("detect 120 bpm");
        assert!((est_bpm - 120.0).abs() <= 5.0, "est_bpm={est_bpm}");
    }
}
