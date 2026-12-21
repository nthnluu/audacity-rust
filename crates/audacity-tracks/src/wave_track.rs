//! Multi-clip `WaveTrack` with Audacity editing operations (split, join, silence, delete,
//! trim, copy, paste, duplicate).

use crate::clip::WaveClip;

/// An audio track holding one or more non-overlapping `WaveClip`s plus mixer controls.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveTrack {
    pub name: String,
    pub sample_rate: f64,
    pub num_channels: usize,
    /// Linear gain multiplier (`1.0` = 0 dB).
    pub gain: f32,
    /// Stereo pan in `[-1.0, 1.0]` (`-1.0` = left, `0.0` = center, `1.0` = right).
    pub pan: f32,
    pub muted: bool,
    pub solo: bool,
    pub clips: Vec<WaveClip>,
}

impl WaveTrack {
    pub fn new(name: impl Into<String>, sample_rate: f64, num_channels: usize) -> Self {
        Self {
            name: name.into(),
            sample_rate,
            num_channels,
            gain: 1.0,
            pan: 0.0,
            muted: false,
            solo: false,
            clips: Vec::new(),
        }
    }

    pub fn from_mono(name: impl Into<String>, sample_rate: f64, samples: Vec<f32>) -> Self {
        let mut t = Self::new(name, sample_rate, 1);
        t.clips
            .push(WaveClip::from_mono("Clip 1", sample_rate, samples));
        t
    }

    pub fn from_channels(
        name: impl Into<String>,
        sample_rate: f64,
        channels: Vec<Vec<f32>>,
    ) -> Self {
        let n_ch = channels.len().max(1);
        let mut t = Self::new(name, sample_rate, n_ch);
        t.clips.push(WaveClip::new("Clip 1", sample_rate, channels));
        t
    }

    pub fn total_duration(&self) -> f64 {
        self.clips
            .iter()
            .map(WaveClip::end_time)
            .fold(0.0_f64, f64::max)
    }

    pub fn add_clip(&mut self, clip: WaveClip) {
        self.clips.push(clip);
        self.clips.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    }

    /// Returns `true` when this track consists of a single unstretched clip starting at `t = 0`
    /// with an empty (unity-gain) envelope and matching channel count, enabling zero-flatten CoW edits.
    pub fn is_single_plain_clip(&self) -> bool {
        if self.clips.len() != 1 {
            return false;
        }
        let c = &self.clips[0];
        c.offset.abs() < 1e-9
            && (c.stretch_ratio - 1.0).abs() < 1e-9
            && c.envelope.points().is_empty()
            && c.channels.len() == self.num_channels
    }

    /// Renders the track's clips into a flat channel-planar buffer `[0..duration]` (without gain/pan),
    /// applying clip gain envelopes and non-destructive clip `stretch_ratio`.
    pub fn render_flat(&self) -> Vec<Vec<f32>> {
        let total_frames = (self.total_duration() * self.sample_rate).round() as usize;
        if self.is_single_plain_clip() {
            let clip = &self.clips[0];
            if clip.num_frames() == total_frames {
                return clip.channels.iter().map(|s| s.to_vec()).collect();
            }
        }
        let mut out = vec![vec![0.0_f32; total_frames]; self.num_channels];
        for clip in &self.clips {
            let start = (clip.offset * self.sample_rate).round().max(0.0) as usize;
            let raw_frames = clip.num_frames();
            if raw_frames == 0 {
                continue;
            }
            let ratio = clip.stretch_ratio.clamp(0.25, 4.0);
            let unstretched = (ratio - 1.0).abs() < 1e-9;
            let out_frames = if unstretched {
                raw_frames
            } else {
                ((raw_frames as f64) * ratio).round().max(1.0) as usize
            };
            let has_env = !clip.envelope.points().is_empty();
            let env_buf = if has_env {
                let mut buf = vec![1.0_f64; out_frames];
                clip.envelope
                    .get_values(&mut buf, clip.offset, 1.0 / self.sample_rate);
                Some(buf)
            } else {
                None
            };
            for ch in 0..self.num_channels.min(clip.channels.len()) {
                if unstretched {
                    let max_n = raw_frames.min(total_frames.saturating_sub(start));
                    let dst = &mut out[ch][start..start + max_n];
                    if let Some(ref env) = env_buf {
                        clip.channels[ch].for_each_range_slice(0, max_n, |blk, rel| {
                            for (j, &s) in blk.iter().enumerate() {
                                dst[rel + j] += s * (env[rel + j] as f32);
                            }
                        });
                    } else {
                        clip.channels[ch].for_each_range_slice(0, max_n, |blk, rel| {
                            for (j, &s) in blk.iter().enumerate() {
                                dst[rel + j] += s;
                            }
                        });
                    }
                } else {
                    let src = clip.channels[ch].to_vec();
                    let scale = (raw_frames.saturating_sub(1) as f64)
                        / (out_frames.saturating_sub(1).max(1) as f64);
                    for i in 0..out_frames {
                        if start + i < total_frames {
                            let p = (i as f64) * scale;
                            let idx = p.floor() as usize;
                            let f = (p - (idx as f64)) as f32;
                            let s0 = src[idx.min(raw_frames - 1)];
                            let s1 = src[(idx + 1).min(raw_frames - 1)];
                            let gain = env_buf.as_ref().map_or(1.0_f32, |e| e[i] as f32);
                            out[ch][start + i] += (s0 + f * (s1 - s0)) * gain;
                        }
                    }
                }
            }
        }
        out
    }

    /// Flattens all clips into a single contiguous clip starting at `t = 0`.
    pub fn flatten(&mut self) {
        if self.is_single_plain_clip() {
            return;
        }
        let flat = self.render_flat();
        self.clips.clear();
        if flat.first().map_or(0, Vec::len) > 0 {
            self.clips
                .push(WaveClip::new(self.name.clone(), self.sample_rate, flat));
        }
    }

    /// Splits any clip straddling `time`.
    pub fn split_at(&mut self, time: f64) {
        let mut new_clips = Vec::new();
        for clip in &mut self.clips {
            if let Some(right) = clip.split_at(time) {
                new_clips.push(right);
            }
        }
        for c in new_clips {
            self.add_clip(c);
        }
    }

    /// Joins all clips into one contiguous clip (filling gaps with silence).
    pub fn join(&mut self) {
        self.flatten();
    }

    fn time_range_to_frames(&self, t0: f64, t1: f64, total_frames: usize) -> (usize, usize) {
        let mut s0 = (t0 * self.sample_rate).round().max(0.0) as usize;
        let mut s1 = (t1 * self.sample_rate).round().max(0.0) as usize;
        s0 = s0.min(total_frames);
        s1 = s1.min(total_frames);
        if s1 < s0 {
            std::mem::swap(&mut s0, &mut s1);
        }
        (s0, s1)
    }

    /// Zeroes samples in `[t0, t1]`.
    pub fn silence_range(&mut self, t0: f64, t1: f64) {
        if self.is_single_plain_clip() {
            let total = self.clips[0].num_frames();
            let (s0, s1) = self.time_range_to_frames(t0, t1, total);
            for ch in &mut self.clips[0].channels {
                ch.mutate_range_blocks(s0, s1, |blk, _| {
                    blk.fill(0.0);
                });
            }
            return;
        }
        let mut flat = self.render_flat();
        let total = flat.first().map_or(0, Vec::len);
        let (s0, s1) = self.time_range_to_frames(t0, t1, total);
        for ch in &mut flat {
            for s in &mut ch[s0..s1] {
                *s = 0.0;
            }
        }
        self.clips = vec![WaveClip::new(self.name.clone(), self.sample_rate, flat)];
    }

    /// Deletes samples in `[t0, t1]` and closes the gap.
    pub fn delete_range(&mut self, t0: f64, t1: f64) {
        if self.is_single_plain_clip() {
            let total = self.clips[0].num_frames();
            let (s0, s1) = self.time_range_to_frames(t0, t1, total);
            for ch in &mut self.clips[0].channels {
                ch.splice_range(s0, s1, &[]);
            }
            return;
        }
        let mut flat = self.render_flat();
        let total = flat.first().map_or(0, Vec::len);
        let (s0, s1) = self.time_range_to_frames(t0, t1, total);
        for ch in &mut flat {
            ch.drain(s0..s1);
        }
        self.clips = vec![WaveClip::new(self.name.clone(), self.sample_rate, flat)];
    }

    /// Keeps only `[t0, t1]`, discarding audio outside that range.
    pub fn trim_to(&mut self, t0: f64, t1: f64) {
        if self.is_single_plain_clip() {
            let total = self.clips[0].num_frames();
            let (s0, s1) = self.time_range_to_frames(t0, t1, total);
            for ch in &mut self.clips[0].channels {
                let mut right = ch.split_off(s0);
                let _tail = right.split_off(s1 - s0);
                *ch = right;
            }
            return;
        }
        let flat = self.render_flat();
        let total = flat.first().map_or(0, Vec::len);
        let (s0, s1) = self.time_range_to_frames(t0, t1, total);
        let trimmed: Vec<Vec<f32>> = flat.into_iter().map(|ch| ch[s0..s1].to_vec()).collect();
        self.clips = vec![WaveClip::new(self.name.clone(), self.sample_rate, trimmed)];
    }

    /// Copies samples in `[t0, t1]` into a channel-planar clipboard buffer.
    pub fn copy_range(&self, t0: f64, t1: f64) -> Vec<Vec<f32>> {
        if self.is_single_plain_clip() {
            let total = self.clips[0].num_frames();
            let (s0, s1) = self.time_range_to_frames(t0, t1, total);
            return self.clips[0]
                .channels
                .iter()
                .map(|ch| ch.copy_range(s0, s1))
                .collect();
        }
        let flat = self.render_flat();
        let total = flat.first().map_or(0, Vec::len);
        let (s0, s1) = self.time_range_to_frames(t0, t1, total);
        flat.into_iter().map(|ch| ch[s0..s1].to_vec()).collect()
    }

    /// Replaces `[t0, t1]` with `paste_channels`.
    pub fn paste_range(&mut self, t0: f64, t1: f64, paste_channels: &[Vec<f32>]) {
        if self.is_single_plain_clip() {
            let total = self.clips[0].num_frames();
            let (s0, s1) = self.time_range_to_frames(t0, t1, total);
            for (idx, ch) in self.clips[0].channels.iter_mut().enumerate() {
                let src = paste_channels
                    .get(idx)
                    .or_else(|| paste_channels.first())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                ch.splice_range(s0, s1, src);
            }
            return;
        }
        let mut flat = self.render_flat();
        let total = flat.first().map_or(0, Vec::len);
        let (s0, s1) = self.time_range_to_frames(t0, t1, total);
        for (idx, ch) in flat.iter_mut().enumerate() {
            let src = paste_channels
                .get(idx)
                .or_else(|| paste_channels.first())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            ch.splice(s0..s1, src.iter().copied());
        }
        self.clips = vec![WaveClip::new(self.name.clone(), self.sample_rate, flat)];
    }
}
