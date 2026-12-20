//! Core built-in Audacity effects: Amplify, Normalize, Loudness Normalization,
//! Fade In/Out, Invert, Reverse, Repeat, Echo, Biquad High/Low-Pass, Truncate Silence.

use audacity_math::{db_to_linear, process_cascade, Biquad, EbuR128, FilterSubtype};

/// Scales samples by `10^(db / 20)`.
pub fn amplify(samples: &mut [f32], db: f64) {
    let ratio = db_to_linear(db) as f32;
    for s in samples.iter_mut() {
        *s *= ratio;
    }
}

/// Optional DC offset removal followed by peak normalization to `target_db` dBFS.
pub fn normalize(samples: &mut [f32], target_db: f64, remove_dc: bool) {
    if samples.is_empty() {
        return;
    }
    if remove_dc {
        let sum: f64 = samples.iter().map(|&x| f64::from(x)).sum();
        let dc = sum / (samples.len() as f64);
        for s in samples.iter_mut() {
            *s = (f64::from(*s) - dc) as f32;
        }
    }
    let peak = samples.iter().fold(0.0_f32, |acc, &x| acc.max(x.abs()));
    if peak > 0.0 {
        let target = db_to_linear(target_db) as f32;
        let mult = target / peak;
        for s in samples.iter_mut() {
            *s *= mult;
        }
    }
}

/// Normalizes multi-channel audio to a target integrated EBU R128 loudness in LUFS.
pub fn loudness_normalize(channels: &mut [Vec<f32>], sample_rate: f64, target_lufs: f64) {
    let n_ch = channels.len();
    let n_frames = channels.first().map_or(0, Vec::len);
    if n_ch == 0 || n_frames == 0 {
        return;
    }
    let mut meter = EbuR128::new(sample_rate, n_ch);
    for i in 0..n_frames {
        for (ch, data) in channels.iter().enumerate() {
            meter.process_sample_from_channel(data[i], ch);
        }
        meter.next_sample();
    }
    let loudness = meter.integrative_loudness();
    if loudness <= 0.0 {
        return;
    }
    let current_lufs = EbuR128::integrative_loudness_to_lufs(loudness);
    let gain_db = target_lufs - current_lufs;
    for ch in channels.iter_mut() {
        amplify(ch, gain_db);
    }
}

/// Linear fade-in matching `libraries/lib-builtin-effects/Fade.cpp`.
pub fn fade_in(samples: &mut [f32]) {
    let cnt = samples.len() as f32;
    for (i, s) in samples.iter_mut().enumerate() {
        *s = (*s * (i as f32)) / cnt;
    }
}

/// Linear fade-out matching `libraries/lib-builtin-effects/Fade.cpp`.
pub fn fade_out(samples: &mut [f32]) {
    let len = samples.len();
    let cnt = len as f32;
    for (i, s) in samples.iter_mut().enumerate() {
        *s = (*s * ((len - 1 - i) as f32)) / cnt;
    }
}

/// Inverts polarity (`x -> -x`).
pub fn invert(samples: &mut [f32]) {
    for s in samples.iter_mut() {
        *s = -*s;
    }
}

/// Reverses samples in time.
pub fn reverse(samples: &mut [f32]) {
    samples.reverse();
}

/// Repeats `samples` `count` additional times (total copies = `count + 1`).
pub fn repeat(samples: &[f32], count: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(samples.len() * (count + 1));
    for _ in 0..=count {
        out.extend_from_slice(samples);
    }
    out
}

/// Simple feedback echo matching Audacity's Echo effect.
pub fn echo(samples: &[f32], sample_rate: f64, delay_sec: f64, decay: f32) -> Vec<f32> {
    let delay = ((delay_sec * sample_rate).round().max(1.0)) as usize;
    let mut out = samples.to_vec();
    for i in delay..out.len() {
        out[i] += out[i - delay] * decay;
    }
    out
}

/// Applies a Butterworth high-pass or low-pass filter using our verified `audacity-math` `Biquad`.
pub fn butterworth_filter(
    samples: &[f32],
    sample_rate: f64,
    cutoff_hz: f64,
    order: usize,
    highpass: bool,
) -> Vec<f32> {
    let subtype = if highpass {
        FilterSubtype::HighPass
    } else {
        FilterSubtype::LowPass
    };
    let mut sections =
        Biquad::calc_butterworth_filter(order.clamp(1, 10), sample_rate * 0.5, cutoff_hz, subtype);
    process_cascade(&mut sections, samples)
}

/// Truncates contiguous silent runs below `threshold_db` exceeding `min_duration_sec`.
pub fn truncate_silence(
    samples: &[f32],
    sample_rate: f64,
    threshold_db: f64,
    min_duration_sec: f64,
    truncate_to_sec: f64,
) -> Vec<f32> {
    let thresh = db_to_linear(threshold_db) as f32;
    let min_frames = (min_duration_sec * sample_rate).round() as usize;
    let keep_frames = (truncate_to_sec * sample_rate).round() as usize;

    let mut out = Vec::with_capacity(samples.len());
    let mut i = 0;
    while i < samples.len() {
        if samples[i].abs() <= thresh {
            let start = i;
            while i < samples.len() && samples[i].abs() <= thresh {
                i += 1;
            }
            let run = i - start;
            if run > min_frames {
                out.extend_from_slice(&samples[start..start + keep_frames.min(run)]);
            } else {
                out.extend_from_slice(&samples[start..i]);
            }
        } else {
            out.push(samples[i]);
            i += 1;
        }
    }
    out
}
