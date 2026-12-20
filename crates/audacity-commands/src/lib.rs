//! # audacity-commands
//!
//! Unified typed command bus, Audacity scripting macro parser, multi-track editing session
//! with full Undo/Redo history, and lossless `.aup3` project save/load.

pub mod aup3_io;
pub mod parser;
pub mod realtime;
pub mod session;

pub use aup3_io::{load_session_aup3, save_session_aup3, LoadedAup3};
pub use parser::{parse_macro_line, parse_macro_script, ParsedMacroLine};
pub use realtime::{apply_realtime_chain, RealtimeEffectKind, RealtimeEffectSlot};
pub use session::{Command, ProjectSession, ProjectSnapshot};

#[cfg(test)]
mod tests {
    use super::*;
    use audacity_effects::Waveform;
    use audacity_io::WavFormat;

    #[test]
    fn macro_parser_quotes_and_comments() {
        let c = parse_macro_line(r#"Tone: Frequency=440 Waveform="Sine" Text='a b'"#);
        assert!(c.valid);
        assert_eq!(c.name, "Tone");
        assert_eq!(c.get_f64("Frequency", 0.0), 440.0);
        assert_eq!(c.get_str("Waveform", ""), "Sine");
        assert_eq!(c.get_str("Text", ""), "a b");

        assert!(!parse_macro_line("  # comment").valid);
        assert!(!parse_macro_line("   ").valid);
    }

    #[test]
    fn aup3_full_project_round_trip() {
        let tmp = std::env::temp_dir().join("audacity_rs_commands_roundtrip.aup3");
        let mut session = ProjectSession::new(48_000.0);
        session.tags.set("TITLE", "Audacity-RS Test");
        session
            .execute(Command::NewStereoTrack {
                name: Some("Synth".into()),
            })
            .unwrap();
        session
            .execute(Command::Tone {
                waveform: Waveform::Sine,
                frequency: 440.0,
                amplitude: 0.5,
                duration: 0.05,
            })
            .unwrap();
        session
            .execute(Command::AddLabel {
                start: 0.01,
                end: 0.03,
                text: "Hook".into(),
            })
            .unwrap();
        session.tracks[0].clips[0]
            .envelope
            .insert_or_replace(0.02, 0.5);
        session.execute(Command::AddTimeTrack).unwrap();
        session
            .time_track
            .as_mut()
            .unwrap()
            .envelope
            .insert_or_replace(0.02, 1.25);
        session
            .execute(Command::SaveAup3 { path: tmp.clone() })
            .unwrap();

        let mut loaded = ProjectSession::new(44_100.0);
        loaded
            .execute(Command::LoadAup3 { path: tmp.clone() })
            .unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded.sample_rate, 48_000.0);
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.tracks[0].name, "Synth");
        assert_eq!(loaded.labels.labels.len(), 1);
        assert_eq!(loaded.labels.labels[0].title, "Hook");
        assert_eq!(loaded.tags.get("TITLE"), Some("Audacity-RS Test"));
        assert!(!loaded.tracks[0].clips[0].envelope.points().is_empty());
        assert!((loaded.tracks[0].clips[0].envelope.get_value(0.02) - 0.5).abs() < 1e-6);
        let tt = loaded.time_track.as_ref().expect("TimeTrack restored");
        assert!((tt.speed_at(0.02) - 1.25).abs() < 1e-6);
        assert_eq!(
            session.tracks[0].render_flat(),
            loaded.tracks[0].render_flat()
        );
    }

    #[test]
    fn macro_script_and_wav_export_round_trip() {
        let wav_path = std::env::temp_dir().join("audacity_rs_macro_test.wav");
        let mut session = ProjectSession::new(16_000.0);
        let script = r#"
            NewMonoTrack: Name="Lead"
            Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.05
            SelectTime: Start=0.0 End=0.02
            FadeIn:
            Undo:
            Redo:
        "#;
        session.execute_macro_script(script).unwrap();
        session
            .execute(Command::ExportWav {
                path: wav_path.clone(),
                format: WavFormat::Float32,
            })
            .unwrap();
        assert!(wav_path.exists());
        let _ = std::fs::remove_file(&wav_path);
    }

    #[test]
    fn realtime_effect_rack_is_nondestructive() {
        let mut session = ProjectSession::new(44_100.0);
        session
            .execute(Command::NewMonoTrack {
                name: Some("Vocal".into()),
            })
            .unwrap();
        session
            .execute(Command::Tone {
                waveform: Waveform::Sine,
                frequency: 440.0,
                amplitude: 0.5,
                duration: 0.05,
            })
            .unwrap();
        let raw_before = session.tracks[0].render_flat();
        let (dry_l, _) = session.mix_stereo();

        session.sync_realtime_racks();
        session.track_effects[0].push(RealtimeEffectSlot::new(RealtimeEffectKind::BassAndTreble(
            audacity_effects::BassTrebleParams {
                bass_db: 0.0,
                treble_db: 0.0,
                gain_db: -6.0,
            },
        )));
        let (wet_l, _) = session.mix_stereo();

        // Underlying clip samples are untouched, while live mix reflects the -6 dB realtime rack!
        assert_eq!(session.tracks[0].render_flat(), raw_before);
        let dry_peak = dry_l.iter().fold(0.0_f32, |a, &x| a.max(x.abs()));
        let wet_peak = wet_l.iter().fold(0.0_f32, |a, &x| a.max(x.abs()));
        assert!(wet_peak < dry_peak * 0.6 && wet_peak > dry_peak * 0.4);
    }
}
