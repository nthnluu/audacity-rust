//! # audacity-io
//!
//! Audio codec import/export (canonical RIFF/WAVE 16/24/32f + Symphonia WAV/FLAC/MP3/OGG/AIFF),
//! real-time `cpal` playback transport, and VU peak/RMS metering.

pub mod meter;
pub mod player;
pub mod recorder;
pub mod wav;

pub use meter::{measure_peak_rms, MeterReading};
pub use player::{list_output_devices, AudioPlayer};
pub use recorder::{list_input_devices, AudioRecorder};
pub use wav::{
    encode_aiff, encode_wav, export_aiff_file, export_raw_file, export_wav_file, import_audio_file,
    WavFormat,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_export_and_symphonia_import_round_trip() {
        let tmp = std::env::temp_dir().join("audacity_rs_io_test.wav");
        let audio: Vec<f32> = (0..512).map(|i| 0.5 * ((i as f32) * 0.1).sin()).collect();
        export_wav_file(
            &tmp,
            std::slice::from_ref(&audio),
            44_100,
            WavFormat::Float32,
        )
        .expect("export wav");
        let track = import_audio_file(&tmp).expect("import wav");
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(track.sample_rate, 44_100.0);
        let loaded = &track.render_flat()[0];
        assert_eq!(loaded.len(), audio.len());
        for (a, b) in audio.iter().zip(loaded.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn aiff_export_and_symphonia_import_round_trip() {
        let tmp = std::env::temp_dir().join("audacity_rs_io_test.aiff");
        let audio: Vec<f32> = (0..512).map(|i| 0.5 * ((i as f32) * 0.1).sin()).collect();
        export_aiff_file(&tmp, std::slice::from_ref(&audio), 44_100).expect("export aiff");
        let track = import_audio_file(&tmp).expect("import aiff");
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(track.sample_rate, 44_100.0);
        let loaded = &track.render_flat()[0];
        assert_eq!(loaded.len(), audio.len());
        for (a, b) in audio.iter().zip(loaded.iter()) {
            assert!((a - b).abs() < 1e-3);
        }
    }
}
