//! Variable-speed `TimeTrack` (`libraries/lib-time-track`).
//!
//! Stores a piecewise-linear speed envelope (default `0.5x..2.0x` = `50%..200%`) that warps
//! project playback speed non-destructively during mixing.

use crate::envelope::Envelope;

/// Audacity variable-speed Time Track.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeTrack {
    pub name: String,
    pub range_lower: f64,
    pub range_upper: f64,
    pub envelope: Envelope,
}

impl Default for TimeTrack {
    fn default() -> Self {
        Self::new("Time Track")
    }
}

impl TimeTrack {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            range_lower: 0.5,
            range_upper: 2.0,
            envelope: Envelope::new(false, 0.25, 4.0, 1.0),
        }
    }

    pub fn speed_at(&self, t: f64) -> f64 {
        self.envelope
            .get_value(t)
            .clamp(self.range_lower, self.range_upper)
    }

    /// Returns `true` if the time track deviates from unity `1.0x` speed.
    pub fn is_active(&self) -> bool {
        self.envelope
            .points()
            .iter()
            .any(|p| (p.val - 1.0).abs() > 1e-4)
    }

    /// Non-destructively resamples stereo/multi-channel audio through the variable-speed curve.
    pub fn warp_channels(&self, channels: &[Vec<f32>], sample_rate: f64) -> Vec<Vec<f32>> {
        let in_len = channels.first().map_or(0, Vec::len);
        if in_len < 2 || !self.is_active() {
            return channels.to_vec();
        }
        let max_out = (in_len as f64 / self.range_lower.max(0.25)).ceil() as usize;
        let mut out = vec![Vec::with_capacity(in_len); channels.len()];
        let mut src_pos = 0.0_f64;
        let mut step_count = 0_usize;

        while src_pos + 1.0 < (in_len as f64) && step_count < max_out {
            let idx = src_pos.floor() as usize;
            let frac = (src_pos - (idx as f64)) as f32;
            for (c, ch) in channels.iter().enumerate() {
                let s0 = ch[idx];
                let s1 = ch[idx + 1];
                out[c].push(s0 + frac * (s1 - s0));
            }
            let t = src_pos / sample_rate;
            src_pos += self.speed_at(t);
            step_count += 1;
        }
        out
    }
}
