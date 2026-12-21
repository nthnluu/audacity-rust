//! Multi-channel audio clip (`WaveClip`) with timeline offset, gain envelope, and splitting.

use crate::envelope::Envelope;
use crate::sequence::SampleSequence;

/// A contiguous audio clip placed on a `WaveTrack` timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveClip {
    pub name: String,
    pub sample_rate: f64,
    /// Timeline start offset in seconds.
    pub offset: f64,
    /// Non-destructive time-stretch multiplier (`1.0` = original speed, `2.0` = 2x longer).
    pub stretch_ratio: f64,
    /// Non-destructive pitch shift in cents (`0` = original pitch).
    pub pitch_cents: i32,
    /// Copy-on-write channel-planar sample sequences (`channels[ch]`).
    pub channels: Vec<SampleSequence>,
    pub envelope: Envelope,
}

impl WaveClip {
    pub fn new(name: impl Into<String>, sample_rate: f64, channels: Vec<Vec<f32>>) -> Self {
        Self::from_sequences(
            name,
            sample_rate,
            channels.into_iter().map(SampleSequence::from_vec).collect(),
        )
    }

    pub fn from_sequences(
        name: impl Into<String>,
        sample_rate: f64,
        channels: Vec<SampleSequence>,
    ) -> Self {
        Self {
            name: name.into(),
            sample_rate,
            offset: 0.0,
            stretch_ratio: 1.0,
            pitch_cents: 0,
            channels,
            envelope: Envelope::default(),
        }
    }

    pub fn from_mono(name: impl Into<String>, sample_rate: f64, samples: Vec<f32>) -> Self {
        Self::new(name, sample_rate, vec![samples])
    }

    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    pub fn num_frames(&self) -> usize {
        self.channels.first().map_or(0, SampleSequence::len)
    }

    pub fn duration(&self) -> f64 {
        (self.num_frames() as f64) * self.stretch_ratio.clamp(0.25, 4.0) / self.sample_rate
    }

    pub fn start_time(&self) -> f64 {
        self.offset
    }

    pub fn end_time(&self) -> f64 {
        self.offset + self.duration()
    }

    /// Splits this clip at absolute timeline time `split_time`, returning the right-hand clip.
    pub fn split_at(&mut self, split_time: f64) -> Option<WaveClip> {
        if split_time <= self.start_time() || split_time >= self.end_time() {
            return None;
        }
        let split_frame = ((split_time - self.offset) * self.sample_rate).round() as usize;
        if split_frame == 0 || split_frame >= self.num_frames() {
            return None;
        }

        let mut right_channels = Vec::with_capacity(self.channels.len());
        for ch in &mut self.channels {
            right_channels.push(ch.split_off(split_frame));
        }

        let mut right = WaveClip {
            name: self.name.clone(),
            sample_rate: self.sample_rate,
            offset: self.offset + (split_frame as f64) / self.sample_rate,
            stretch_ratio: self.stretch_ratio,
            pitch_cents: self.pitch_cents,
            channels: right_channels,
            envelope: self.envelope.clone(),
        };
        right.envelope.set_offset(right.offset);
        Some(right)
    }
}
