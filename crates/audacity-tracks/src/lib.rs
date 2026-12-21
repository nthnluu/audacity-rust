//! # audacity-tracks
//!
//! Audacity 3.7.9 track data model: `Envelope` (linear & exponential automation curves),
//! `WaveClip`, `WaveTrack` (split, join, cut, copy, paste, silence, trim), and `LabelTrack`.

pub mod clip;
pub mod envelope;
pub mod label_track;
pub mod note_track;
pub mod sequence;
pub mod time_track;
pub mod wave_track;

pub use clip::WaveClip;
pub use envelope::{EnvPoint, Envelope};
pub use label_track::{Label, LabelTrack};
pub use note_track::{MidiNote, NoteTrack};
pub use sequence::{SampleSequence, DEFAULT_BLOCK_SAMPLES};
pub use time_track::TimeTrack;
pub use wave_track::WaveTrack;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_track_split_and_join() {
        let samples: Vec<f32> = (0..100).map(|i| i as f32 / 100.0).collect();
        let mut track = WaveTrack::from_mono("Audio", 100.0, samples.clone());
        track.split_at(0.4);
        assert_eq!(track.clips.len(), 2);
        assert_eq!(track.clips[0].num_frames(), 40);
        assert_eq!(track.clips[1].num_frames(), 60);

        track.join();
        assert_eq!(track.clips.len(), 1);
        assert_eq!(track.clips[0].channels[0], samples);
    }

    #[test]
    fn label_track_delete_range() {
        let mut lt = LabelTrack::new("Labels");
        lt.add_label(Label::new(0.5, 1.0, "Before"));
        lt.add_label(Label::new(2.0, 2.5, "Inside"));
        lt.add_label(Label::new(4.0, 5.0, "After"));
        lt.delete_range(1.5, 3.0);
        assert_eq!(lt.labels.len(), 2);
        assert_eq!(lt.labels[1].title, "After");
        assert!((lt.labels[1].t0 - 2.5).abs() < 1e-12);
    }

    #[test]
    fn clip_stretch_time_track_and_midi_note_track() {
        // Non-destructive clip stretch doubles rendered length without altering raw samples
        let mut tr = WaveTrack::from_mono("Clip", 100.0, vec![0.5; 100]);
        tr.clips[0].stretch_ratio = 2.0;
        assert_eq!(tr.clips[0].num_frames(), 100);
        assert_eq!(tr.render_flat()[0].len(), 200);

        // TimeTrack at 2.0x speed halves warped output duration
        let mut tt = TimeTrack::default();
        tt.envelope.insert_or_replace(0.0, 2.0);
        let warped = tt.warp_channels(&[vec![0.5; 200]], 100.0);
        assert!(warped[0].len() < 110);

        // Minimal valid SMF Type 0 MIDI file with 1 note (C4, vel 100, 1 quarter note at 120 BPM)
        let mut midi = Vec::new();
        midi.extend_from_slice(b"MThd\x00\x00\x00\x06\x00\x00\x00\x01\x01\xe0"); // 480 tpq
        let trk = [
            0x00, 0x90, 60, 100, // delta 0, Note On C4 vel 100
            0x83, 0x60, 0x80, 60, 0, // delta 480 (0.5s), Note Off C4
            0x00, 0xFF, 0x2F, 0x00, // End of track
        ];
        midi.extend_from_slice(b"MTrk");
        midi.extend_from_slice(&(trk.len() as u32).to_be_bytes());
        midi.extend_from_slice(&trk);

        let nt = NoteTrack::from_midi_bytes("Piano", &midi).expect("parse midi");
        assert_eq!(nt.notes.len(), 1);
        assert_eq!(nt.notes[0].pitch, 60);
        assert!((nt.notes[0].end_sec - 0.5).abs() < 1e-3);
        let synth = nt.render_synth(8000.0);
        assert!(!synth.is_empty());
    }
}
