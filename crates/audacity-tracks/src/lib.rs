//! # audacity-tracks
//!
//! Audacity 3.7.9 track data model: `Envelope` (linear & exponential automation curves),
//! `WaveClip`, `WaveTrack` (split, join, cut, copy, paste, silence, trim), and `LabelTrack`.

pub mod clip;
pub mod envelope;
pub mod label_track;
pub mod wave_track;

pub use clip::WaveClip;
pub use envelope::{EnvPoint, Envelope};
pub use label_track::{Label, LabelTrack};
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
}
