//! Core built-in Audacity effects: Amplify, Normalize, Loudness Normalization,
//! Fade In/Out, Invert, Reverse, Repeat, Echo, Biquad High/Low-Pass, Truncate Silence.

use std::f64::consts::PI;

use audacity_math::{db_to_linear, EbuR128};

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
    // LoudnessBase.cpp:72-77: EBUR128::IntegrativeLoudness() already includes the -0.691 dB offset,
    // so target linear power ratio is 10^(LUFSLevel / 10).
    let ratio = 10.0_f64.powf(target_lufs.clamp(-72.5, 0.0) / 10.0);
    let mut mult = ratio / loudness;
    // Audacity default (LoudnessBase.cpp:169): mono tracks are normalized as dual-mono (-3.01 dB)
    if n_ch == 1 {
        mult /= 2.0;
    }
    let scale = mult.sqrt() as f32;
    for ch in channels.iter_mut() {
        for s in ch.iter_mut() {
            *s *= scale;
        }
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

/// Applies Audacity's High-Pass or Low-Pass Filter matching `plug-ins/highpass.ny`,
/// `plug-ins/lowpass.ny`, and `nyquist/dspprims.lsp` (`alpha = sin(w) * sinh(0.5 / q)`, `q = 0.7071`).
pub fn butterworth_filter(
    samples: &[f32],
    sample_rate: f64,
    cutoff_hz: f64,
    order: usize,
    highpass: bool,
) -> Vec<f32> {
    let w = 2.0 * PI * cutoff_hz.clamp(0.1, sample_rate * 0.499) / sample_rate;
    let cw = w.cos();
    let sw = w.sin();
    // Audacity Nyquist highpass2/lowpass2/highpass4/lowpass4/highpass6/highpass8 Q tables
    // from `nyquist/dspprims.lsp` (4/6/8-pole Qs are pre-warped via `0.5 / asinh(0.5 / Q_butter)`
    // to compensate for Nyquist's `alpha = sin(w) * sinh(0.5 / Q)` formula; 2-pole uses literal 0.7071).
    #[allow(clippy::approx_constant)]
    let qs: &[f64] = match order {
        1 | 2 => &[0.7071],
        3 | 4 => &[0.60492333, 1.33722126],
        5 | 6 => &[0.58338080, 0.75932572, 1.95302407],
        _ => &[0.57622191, 0.66045510, 0.94276399, 2.57900101],
    };

    let mut buf = samples.to_vec();
    for &q in qs {
        let alpha = sw * (0.5 / q).sinh();
        let a0 = 1.0 + alpha;
        let a1 = (-2.0 * cw) / a0;
        let a2 = (1.0 - alpha) / a0;
        let (b0, b1, b2) = if highpass {
            let b1r = -1.0 - cw;
            let b0r = -0.5 * b1r;
            (b0r / a0, b1r / a0, b0r / a0)
        } else {
            let b1r = 1.0 - cw;
            let b0r = 0.5 * b1r;
            (b0r / a0, b1r / a0, b0r / a0)
        };
        let (mut z1, mut z2) = (0.0_f64, 0.0_f64);
        for s in &mut buf {
            let x = f64::from(*s);
            let w0 = x - a1 * z1 - a2 * z2;
            let y = b0 * w0 + b1 * z1 + b2 * z2;
            z2 = z1;
            z1 = w0;
            *s = y as f32;
        }
    }
    buf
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
                let keep = keep_frames.min(run);
                let keep_left = keep / 2;
                let keep_right = keep - keep_left;
                out.extend_from_slice(&samples[start..start + keep_left]);
                out.extend_from_slice(&samples[i - keep_right..i]);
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
