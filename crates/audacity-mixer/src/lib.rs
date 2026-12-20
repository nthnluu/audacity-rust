//! # audacity-mixer
//!
//! Multi-track audio mixing, Audacity 3.7.9's linear balance pan law, mute/solo routing,
//! and sample-rate conversion.

use audacity_tracks::WaveTrack;

/// Computes `(left_gain, right_gain)` using Audacity's 0 dB center linear balance law
/// (`libraries/lib-wave-track/WaveTrack.cpp:895-899`).
#[inline]
pub fn audacity_pan_gains(gain: f32, pan: f32) -> (f32, f32) {
    let mut left = 1.0_f32;
    let mut right = 1.0_f32;
    if pan < 0.0 {
        right = pan + 1.0;
    } else if pan > 0.0 {
        left = 1.0 - pan;
    }
    (left * gain, right * gain)
}

/// Linearly resamples a mono f32 buffer from `src_rate` to `dst_rate`.
pub fn resample_linear(src: &[f32], src_rate: f64, dst_rate: f64) -> Vec<f32> {
    if src.is_empty() || src_rate <= 0.0 || dst_rate <= 0.0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return src.to_vec();
    }
    let ratio = dst_rate / src_rate;
    let out_len = ((src.len() as f64) * ratio).round() as usize;
    let mut out = vec![0.0_f32; out_len];
    let last = src.len() - 1;
    for (i, dst) in out.iter_mut().enumerate() {
        let pos = (i as f64) / ratio;
        let i0 = pos.floor() as usize;
        let frac = pos - (i0 as f64);
        if i0 >= last {
            *dst = src[last];
        } else {
            *dst = (f64::from(src[i0]) * (1.0 - frac) + f64::from(src[i0 + 1]) * frac) as f32;
        }
    }
    out
}

/// Mixes a slice of `WaveTrack`s into a stereo `(left, right)` buffer at `out_rate`,
/// applying Audacity's mute/solo rules, linear pan law, envelopes, and resampling.
pub fn mix_tracks_stereo(tracks: &[WaveTrack], out_rate: f64) -> (Vec<f32>, Vec<f32>) {
    let any_solo = tracks.iter().any(|t| t.solo);
    let mut prepared: Vec<(Vec<f32>, Vec<f32>, f32, f32)> = Vec::new();
    let mut max_len = 0_usize;

    for track in tracks {
        if track.muted || (any_solo && !track.solo) {
            continue;
        }
        let flat = track.render_flat();
        if flat.is_empty() {
            continue;
        }
        let (lg, rg) = audacity_pan_gains(track.gain, track.pan);
        let ch0 = resample_linear(&flat[0], track.sample_rate, out_rate);
        let ch1 = if flat.len() >= 2 {
            resample_linear(&flat[1], track.sample_rate, out_rate)
        } else {
            ch0.clone()
        };
        max_len = max_len.max(ch0.len()).max(ch1.len());
        prepared.push((ch0, ch1, lg, rg));
    }

    let mut out_l = vec![0.0_f32; max_len];
    let mut out_r = vec![0.0_f32; max_len];
    for (ch0, ch1, lg, rg) in prepared {
        for (dst, &src) in out_l.iter_mut().zip(ch0.iter()) {
            *dst += src * lg;
        }
        for (dst, &src) in out_r.iter_mut().zip(ch1.iter()) {
            *dst += src * rg;
        }
    }
    (out_l, out_r)
}

/// Mixes tracks into a single rendered stereo `WaveTrack`.
pub fn mix_and_render(tracks: &[WaveTrack], out_rate: f64, name: impl Into<String>) -> WaveTrack {
    let (l, r) = mix_tracks_stereo(tracks, out_rate);
    WaveTrack::from_channels(name, out_rate, vec![l, r])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_law_center_and_hard_pan() {
        assert_eq!(audacity_pan_gains(1.0, 0.0), (1.0, 1.0));
        assert_eq!(audacity_pan_gains(1.0, -1.0), (1.0, 0.0));
        assert_eq!(audacity_pan_gains(1.0, 1.0), (0.0, 1.0));
    }

    #[test]
    fn solo_overrides_unsoloed_tracks() {
        let mut t1 = WaveTrack::from_mono("A", 48_000.0, vec![0.5; 8]);
        let mut t2 = WaveTrack::from_mono("B", 48_000.0, vec![0.25; 8]);
        t1.solo = false;
        t2.solo = true;
        let (l, r) = mix_tracks_stereo(&[t1, t2], 48_000.0);
        assert_eq!(l, vec![0.25; 8]);
        assert_eq!(r, vec![0.25; 8]);
    }
}
