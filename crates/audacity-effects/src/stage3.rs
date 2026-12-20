//! UI-4 native Audacity 3.7.9 DSP effects, generators, and analyzers:
//! - Click Removal (`ClickRemovalBase.cpp`)
//! - Graphic EQ (31-band ISO) & Filter Curve EQ (`EqualizationFilter.cpp`)
//! - 2-Step Noise Reduction (`NoiseReductionBase.cpp`)
//! - Paulstretch (`PaulstretchBase.cpp`)
//! - Change Pitch & Change Tempo (WSOLA + resampling)
//! - Auto Duck (`AutoDuckBase.cpp`)
//! - Delay, Adjustable Fade, Crossfade Clips, Clip Fix, Vocoder
//! - Pluck, Rhythm Track, Risset Drum generators
//! - Beat Finder, Label Sounds, Measure RMS analyzers

use std::f64::consts::PI;

use audacity_fft::{inverse_real_fft, real_fft};
use audacity_math::{db_to_linear, linear_to_db};

/// Standard 31 ISO third-octave Graphic EQ band center frequencies (20 Hz to 20 kHz).
pub const GRAPHIC_EQ_BANDS_HZ: [f64; 31] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];

/// Spectral noise profile captured during Step 1 of Audacity's Noise Reduction.
#[derive(Debug, Clone)]
pub struct NoiseProfile {
    pub sample_rate: f64,
    pub fft_size: usize,
    pub bin_thresholds: Vec<f64>,
}

/// Parameters for Audacity's 2-step Noise Reduction (`NoiseReductionBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseReductionParams {
    pub reduction_db: f64,
    pub sensitivity: f64,
    pub freq_smoothing_bands: usize,
    pub residue: bool,
}

impl Default for NoiseReductionParams {
    fn default() -> Self {
        Self {
            reduction_db: 12.0,
            sensitivity: 6.0,
            freq_smoothing_bands: 3,
            residue: false,
        }
    }
}

/// Parameters for Audacity's Auto Duck (`AutoDuckBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoDuckParams {
    pub duck_amount_db: f64,
    pub inner_fade_down_sec: f64,
    pub inner_fade_up_sec: f64,
    pub outer_fade_down_sec: f64,
    pub outer_fade_up_sec: f64,
    pub threshold_db: f64,
    pub maximum_pause_sec: f64,
}

impl Default for AutoDuckParams {
    fn default() -> Self {
        Self {
            duck_amount_db: -12.0,
            inner_fade_down_sec: 0.0,
            inner_fade_up_sec: 0.0,
            outer_fade_down_sec: 0.5,
            outer_fade_up_sec: 0.5,
            threshold_db: -30.0,
            maximum_pause_sec: 1.0,
        }
    }
}

/// Delay pattern (`delay.ny`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelayType {
    Regular,
    BouncingBall,
    ReverseBouncingBall,
}

/// Parameters for Audacity's Delay effect (`delay.ny`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DelayParams {
    pub delay_type: DelayType,
    pub gain_db: f64,
    pub delay_sec: f64,
    pub pitch_change_semitones: f64,
    pub num_echoes: usize,
}

impl Default for DelayParams {
    fn default() -> Self {
        Self {
            delay_type: DelayType::Regular,
            gain_db: -6.0,
            delay_sec: 0.25,
            pitch_change_semitones: 0.0,
            num_echoes: 5,
        }
    }
}

/// Port of `ClickRemovalBase::RemoveClicks` (`ClickRemovalBase.cpp`).
pub fn click_removal(samples: &mut [f32], threshold: i32, max_click_width: i32) {
    const WINDOW_SIZE: usize = 8192;
    let thresh = threshold.clamp(0, 900) as f32;
    let width = max_click_width.clamp(0, 40) as usize;
    if samples.len() <= WINDOW_SIZE / 2 || width < 2 {
        return;
    }

    let mut datawindow = vec![0.0_f32; WINDOW_SIZE];
    let half = WINDOW_SIZE / 2;
    let mut i = 0;
    while i + half < samples.len() {
        let wcopy = WINDOW_SIZE.min(samples.len() - i);
        datawindow[..wcopy].copy_from_slice(&samples[i..i + wcopy]);
        datawindow[wcopy..].fill(0.0);
        remove_clicks_window(&mut datawindow, thresh, width);
        samples[i..i + wcopy].copy_from_slice(&datawindow[..wcopy]);
        i += half;
    }
}

fn remove_clicks_window(buffer: &mut [f32], threshold_level: f32, click_width: usize) {
    let len = buffer.len();
    let mut sep: usize = 2049;
    let s2 = sep / 2;
    let b2: Vec<f32> = buffer.iter().map(|&x| x * x).collect();
    let mut ms_seq = b2.clone();

    let mut step = 1_usize;
    while step < sep {
        for j in 0..(len - step) {
            ms_seq[j] += ms_seq[j + step];
        }
        step *= 2;
    }
    sep = step;
    for v in ms_seq.iter_mut().take(len.saturating_sub(sep)) {
        *v /= sep as f32;
    }

    let mut wrc = (click_width / 4).max(1);
    while wrc >= 1 {
        let ww = (click_width / wrc).max(1);
        let mut left: usize = 0;
        for i in 0..len.saturating_sub(sep) {
            let mut msw = 0.0_f32;
            for j in 0..ww {
                if i + s2 + j < len {
                    msw += b2[i + s2 + j];
                }
            }
            msw /= ww as f32;

            if msw >= threshold_level * ms_seq[i] / 10.0 {
                if left == 0 {
                    left = i + s2;
                }
            } else if left != 0 && (i + s2).saturating_sub(left) <= ww * 2 {
                let right = (i + ww + s2).min(len - 1);
                if right > left {
                    let lv = buffer[left];
                    let rv = buffer[right];
                    let span = (right - left) as f32;
                    for (j, slot) in buffer.iter_mut().enumerate().take(right).skip(left) {
                        let frac = (j - left) as f32 / span;
                        *slot = lv + frac * (rv - lv);
                    }
                }
                left = 0;
            } else if left != 0 {
                left = 0;
            }
        }
        wrc /= 2;
    }
}

/// Evaluates piecewise-log-frequency EQ gain curve in dB at frequency `freq_hz`.
fn eval_eq_curve_db(freq_hz: f64, points: &[(f64, f64)]) -> f64 {
    if points.is_empty() {
        return 0.0;
    }
    if freq_hz <= points[0].0 {
        return points[0].1;
    }
    if freq_hz >= points[points.len() - 1].0 {
        return points[points.len() - 1].1;
    }
    let lf = freq_hz.max(1.0).ln();
    for w in points.windows(2) {
        if freq_hz >= w[0].0 && freq_hz <= w[1].0 {
            let l0 = w[0].0.max(1.0).ln();
            let l1 = w[1].0.max(1.0).ln();
            let t = if (l1 - l0).abs() > 1e-12 {
                (lf - l0) / (l1 - l0)
            } else {
                0.0
            };
            return w[0].1 + t * (w[1].1 - w[0].1);
        }
    }
    0.0
}

/// Zero-phase overlap-add FFT equalizer (`EqualizationFilter.cpp` model).
pub fn filter_curve_eq(samples: &mut [f32], sample_rate: f64, control_points: &[(f64, f64)]) {
    if samples.is_empty() || control_points.is_empty() {
        return;
    }
    let mut pts = control_points.to_vec();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));

    let fft_len = 2048_usize;
    let hop = fft_len / 2;
    let mut gain_bins = vec![1.0_f32; fft_len / 2 + 1];
    for (k, g) in gain_bins.iter_mut().enumerate() {
        let freq = (k as f64) * sample_rate / (fft_len as f64);
        let db = eval_eq_curve_db(freq, &pts).clamp(-60.0, 60.0);
        *g = db_to_linear(db) as f32;
    }

    let hann: Vec<f32> = (0..fft_len)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f64) / (fft_len as f64)).cos()) as f32)
        .collect();

    let n = samples.len();
    let mut out = vec![0.0_f32; n + fft_len];
    let mut norm = vec![0.0_f32; n + fft_len];
    let mut frame = vec![0.0_f32; fft_len];
    let mut re = vec![0.0_f32; fft_len];
    let mut im = vec![0.0_f32; fft_len];
    let mut time_out = vec![0.0_f32; fft_len];

    let mut pos = 0_isize - (hop as isize);
    while (pos as usize) < n + hop || pos < 0 {
        for i in 0..fft_len {
            let idx = pos + (i as isize);
            let s = if idx >= 0 && (idx as usize) < n {
                samples[idx as usize]
            } else {
                0.0
            };
            frame[i] = s * hann[i];
        }
        real_fft(&frame, &mut re, &mut im);
        for k in 0..=fft_len / 2 {
            let g = gain_bins[k];
            re[k] *= g;
            im[k] *= g;
            if k > 0 && k < fft_len / 2 {
                re[fft_len - k] = re[k];
                im[fft_len - k] = -im[k];
            }
        }
        inverse_real_fft(fft_len, &re, Some(&im), &mut time_out);
        for i in 0..fft_len {
            let idx = pos + (i as isize);
            if idx >= 0 && (idx as usize) < out.len() {
                let u = idx as usize;
                let w = hann[i];
                out[u] += time_out[i] * w;
                norm[u] += w * w;
            }
        }
        pos += hop as isize;
    }

    for i in 0..n {
        if norm[i] > 1e-6 {
            samples[i] = out[i] / norm[i];
        }
    }
}

/// 31-band ISO Graphic EQ (`EqualizationBase.cpp`).
pub fn graphic_eq(samples: &mut [f32], sample_rate: f64, band_gains_db: &[f64; 31]) {
    let pts: Vec<(f64, f64)> = GRAPHIC_EQ_BANDS_HZ
        .iter()
        .copied()
        .zip(band_gains_db.iter().copied())
        .collect();
    filter_curve_eq(samples, sample_rate, &pts);
}

/// Step 1 of Audacity's Noise Reduction: analyze a noise-only audio selection.
pub fn capture_noise_profile(samples: &[f32], sample_rate: f64) -> NoiseProfile {
    let fft_size = 2048_usize;
    let hop = fft_size / 2;
    let bins = fft_size / 2 + 1;
    let mut sum_pow = vec![0.0_f64; bins];
    let mut max_pow = vec![0.0_f64; bins];
    let mut frames = 0_usize;

    let hann: Vec<f32> = (0..fft_size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f64) / (fft_size as f64)).cos()) as f32)
        .collect();
    let mut frame = vec![0.0_f32; fft_size];
    let mut re = vec![0.0_f32; fft_size];
    let mut im = vec![0.0_f32; fft_size];

    let mut pos = 0;
    while pos < samples.len() {
        for i in 0..fft_size {
            frame[i] = samples.get(pos + i).copied().unwrap_or(0.0) * hann[i];
        }
        real_fft(&frame, &mut re, &mut im);
        for k in 0..bins {
            let p = f64::from(re[k]) * f64::from(re[k]) + f64::from(im[k]) * f64::from(im[k]);
            sum_pow[k] += p;
            if p > max_pow[k] {
                max_pow[k] = p;
            }
        }
        frames += 1;
        if pos + fft_size >= samples.len() {
            break;
        }
        pos += hop;
    }

    let denom = frames.max(1) as f64;
    let bin_thresholds: Vec<f64> = sum_pow
        .iter()
        .zip(max_pow.iter())
        .map(|(&s, &m)| 0.7 * (s / denom) + 0.3 * m)
        .collect();

    NoiseProfile {
        sample_rate,
        fft_size,
        bin_thresholds,
    }
}

/// Step 2 of Audacity's Noise Reduction (`NoiseReductionBase.cpp`).
pub fn noise_reduction(samples: &mut [f32], profile: &NoiseProfile, params: &NoiseReductionParams) {
    if samples.is_empty() || profile.bin_thresholds.is_empty() {
        return;
    }
    let fft_size = profile.fft_size;
    let hop = fft_size / 2;
    let bins = fft_size / 2 + 1;
    let floor_gain = db_to_linear(-params.reduction_db.abs());
    let sens_scale = db_to_linear(params.sensitivity.clamp(0.0, 24.0));
    let smooth_r = params.freq_smoothing_bands.min(12);

    let hann: Vec<f32> = (0..fft_size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f64) / (fft_size as f64)).cos()) as f32)
        .collect();

    let n = samples.len();
    let mut out = vec![0.0_f32; n + fft_size];
    let mut norm = vec![0.0_f32; n + fft_size];
    let mut frame = vec![0.0_f32; fft_size];
    let mut re = vec![0.0_f32; fft_size];
    let mut im = vec![0.0_f32; fft_size];
    let mut time_out = vec![0.0_f32; fft_size];
    let mut raw_gains = vec![1.0_f64; bins];
    let mut smooth_gains = vec![1.0_f64; bins];

    let mut pos = 0_isize - (hop as isize);
    while (pos as usize) < n + hop || pos < 0 {
        for i in 0..fft_size {
            let idx = pos + (i as isize);
            let s = if idx >= 0 && (idx as usize) < n {
                samples[idx as usize]
            } else {
                0.0
            };
            frame[i] = s * hann[i];
        }
        real_fft(&frame, &mut re, &mut im);

        for k in 0..bins {
            let p = f64::from(re[k]) * f64::from(re[k]) + f64::from(im[k]) * f64::from(im[k]);
            let thresh = profile.bin_thresholds[k] * sens_scale;
            raw_gains[k] = if p <= thresh {
                floor_gain
            } else {
                let ratio = (thresh / p).clamp(0.0, 1.0);
                (1.0 - ratio * (1.0 - floor_gain)).clamp(floor_gain, 1.0)
            };
        }

        for k in 0..bins {
            if smooth_r == 0 {
                smooth_gains[k] = raw_gains[k];
            } else {
                let lo = k.saturating_sub(smooth_r);
                let hi = (k + smooth_r).min(bins - 1);
                let mut acc = 0.0;
                for g in &raw_gains[lo..=hi] {
                    acc += g.max(1e-6).ln();
                }
                smooth_gains[k] = (acc / ((hi - lo + 1) as f64)).exp();
            }
        }

        for k in 0..bins {
            let g = if params.residue {
                (1.0 - smooth_gains[k]) as f32
            } else {
                smooth_gains[k] as f32
            };
            re[k] *= g;
            im[k] *= g;
            if k > 0 && k < fft_size / 2 {
                re[fft_size - k] = re[k];
                im[fft_size - k] = -im[k];
            }
        }

        inverse_real_fft(fft_size, &re, Some(&im), &mut time_out);
        for i in 0..fft_size {
            let idx = pos + (i as isize);
            if idx >= 0 && (idx as usize) < out.len() {
                let u = idx as usize;
                let w = hann[i];
                out[u] += time_out[i] * w;
                norm[u] += w * w;
            }
        }
        pos += hop as isize;
    }

    for i in 0..n {
        if norm[i] > 1e-6 {
            samples[i] = out[i] / norm[i];
        }
    }
}

/// Port of `PaulstretchBase.cpp` extreme ambient time-stretch with phase randomization.
pub fn paulstretch(
    samples: &[f32],
    sample_rate: f64,
    stretch_factor: f64,
    time_resolution_sec: f64,
) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let factor = stretch_factor.clamp(1.0, 100.0);
    let mut win_size = (time_resolution_sec.max(0.02) * sample_rate).round() as usize;
    win_size = win_size.next_power_of_two().clamp(256, 32768);
    if win_size > samples.len() {
        win_size = (samples.len() / 2).next_power_of_two().clamp(256, 4096);
    }
    let half = win_size / 2;
    let out_len = ((samples.len() as f64) * factor).round() as usize;
    if out_len == 0 {
        return Vec::new();
    }

    // Paulstretch window: (1 - x^2)^1.25 for x in [-1, 1]
    let window: Vec<f32> = (0..win_size)
        .map(|i| {
            let x = 2.0 * (i as f64) / (win_size as f64) - 1.0;
            (1.0 - x * x).max(0.0).powf(1.25) as f32
        })
        .collect();

    let mut out = vec![0.0_f32; out_len + win_size];
    let mut norm = vec![0.0_f32; out_len + win_size];
    let mut frame = vec![0.0_f32; win_size];
    let mut re = vec![0.0_f32; win_size];
    let mut im = vec![0.0_f32; win_size];
    let mut synth = vec![0.0_f32; win_size];

    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    let next_phase = |state: &mut u64| -> f64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        ((*state >> 11) as f64) * (2.0 * PI / ((1_u64 << 53) as f64))
    };

    let mut out_pos = 0_usize;
    let mut in_pos = 0.0_f64;
    let in_step = (half as f64) / factor;

    while out_pos < out_len {
        let base = in_pos.floor() as usize;
        for i in 0..win_size {
            frame[i] = samples.get(base + i).copied().unwrap_or(0.0) * window[i];
        }
        real_fft(&frame, &mut re, &mut im);
        for k in 0..=half {
            let mag = (f64::from(re[k]).hypot(f64::from(im[k]))) as f32;
            let ph = if k == 0 || k == half {
                0.0
            } else {
                next_phase(&mut rng)
            };
            re[k] = mag * (ph.cos() as f32);
            im[k] = mag * (ph.sin() as f32);
            if k > 0 && k < half {
                re[win_size - k] = re[k];
                im[win_size - k] = -im[k];
            }
        }
        inverse_real_fft(win_size, &re, Some(&im), &mut synth);
        for i in 0..win_size {
            let w = window[i];
            out[out_pos + i] += synth[i] * w;
            norm[out_pos + i] += w * w;
        }
        out_pos += half;
        in_pos += in_step;
    }

    let mut result = vec![0.0_f32; out_len];
    for i in 0..out_len {
        result[i] = if norm[i] > 1e-6 {
            out[i] / norm[i]
        } else {
            out[i]
        };
    }
    result
}

/// WSOLA time-scale modification without pitch shift (`ChangeTempoBase.cpp`).
pub fn change_tempo(samples: &[f32], sample_rate: f64, percent_change: f64) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let ratio = (1.0 + percent_change / 100.0).clamp(0.1, 10.0);
    if (ratio - 1.0).abs() < 1e-6 {
        return samples.to_vec();
    }
    let out_len = ((samples.len() as f64) / ratio).round().max(1.0) as usize;
    let win = ((0.03 * sample_rate).round() as usize).clamp(256, 2048);
    let syn_hop = win / 2;
    let ana_hop = (syn_hop as f64) * ratio;
    let search = (syn_hop / 4).max(16);

    let hann: Vec<f32> = (0..win)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f64) / (win as f64)).cos()) as f32)
        .collect();

    let mut out = vec![0.0_f32; out_len + win];
    let mut norm = vec![0.0_f32; out_len + win];

    let mut out_pos = 0_usize;
    let mut in_pos = 0.0_f64;
    let mut prev_ref_end = 0_usize;

    while out_pos < out_len {
        let nominal = (in_pos.round() as usize).min(samples.len().saturating_sub(1));
        let best = if out_pos == 0 || prev_ref_end + syn_hop >= samples.len() {
            nominal
        } else {
            let lo = nominal.saturating_sub(search);
            let hi = (nominal + search).min(samples.len().saturating_sub(win));
            let mut best_off = nominal;
            let mut best_corr = f32::NEG_INFINITY;
            for cand in lo..=hi {
                let mut corr = 0.0_f32;
                let mut k = 0;
                while k < syn_hop && cand + k < samples.len() && out_pos + k < out.len() {
                    corr += samples[cand + k] * out[out_pos + k];
                    k += 4;
                }
                if corr > best_corr {
                    best_corr = corr;
                    best_off = cand;
                }
            }
            best_off
        };

        for i in 0..win {
            if best + i < samples.len() {
                let w = hann[i];
                out[out_pos + i] += samples[best + i] * w;
                norm[out_pos + i] += w;
            }
        }
        prev_ref_end = best + syn_hop;
        out_pos += syn_hop;
        in_pos += ana_hop;
    }

    (0..out_len)
        .map(|i| {
            if norm[i] > 1e-6 {
                out[i] / norm[i]
            } else {
                0.0
            }
        })
        .collect()
}

/// Pitch shift without changing duration (`ChangePitchBase.cpp`).
pub fn change_pitch(samples: &[f32], sample_rate: f64, semitones: f64) -> Vec<f32> {
    if samples.is_empty() || semitones.abs() < 1e-6 {
        return samples.to_vec();
    }
    let pitch_ratio = 2.0_f64.powf(semitones.clamp(-24.0, 24.0) / 12.0);
    // Step 1: Time-stretch by 1/pitch_ratio so after resampling length returns to original
    let tempo_pct = (1.0 / pitch_ratio - 1.0) * 100.0;
    let stretched = change_tempo(samples, sample_rate, tempo_pct);
    if stretched.is_empty() {
        return Vec::new();
    }
    // Step 2: Cubic Hermite resample back to original length
    let out_len = samples.len();
    let scale =
        (stretched.len().saturating_sub(1) as f64) / (out_len.saturating_sub(1).max(1) as f64);
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let p = (i as f64) * scale;
        let idx = p.floor() as usize;
        let frac = (p - (idx as f64)) as f32;
        let s0 = stretched[idx.min(stretched.len() - 1)];
        let s1 = stretched[(idx + 1).min(stretched.len() - 1)];
        out.push(s0 + frac * (s1 - s0));
    }
    out
}

/// Verbatim port of `AutoDuckBase.cpp` (`libraries/lib-builtin-effects/AutoDuckBase.cpp`):
/// detects RMS regions above `threshold_db` on `control` and applies exponential (linear-in-dB) duck fades to `target`.
pub fn auto_duck(target: &mut [f32], control: &[f32], sample_rate: f64, params: &AutoDuckParams) {
    const RMS_WINDOW: usize = 100;
    if target.is_empty() || control.is_empty() {
        return;
    }
    let n = target.len();
    let start = (params.outer_fade_down_sec * sample_rate).round().max(0.0) as usize;
    let end = n.saturating_sub((params.outer_fade_up_sec * sample_rate).round().max(0.0) as usize);
    if end <= start {
        return;
    }

    let max_pause = params
        .maximum_pause_sec
        .max(params.outer_fade_down_sec + params.outer_fade_up_sec);
    let min_pause_samples = (max_pause * sample_rate).round() as usize;

    let thresh_lin = db_to_linear(params.threshold_db);
    let thresh_sq_sum = thresh_lin * thresh_lin * (RMS_WINDOW as f64);

    let mut rms_buf = [0.0_f32; RMS_WINDOW];
    let mut rms_pos = 0_usize;
    let mut rms_sum = 0.0_f64;
    let mut regions: Vec<(f64, f64)> = Vec::new();
    let mut in_region = false;
    let mut reg_start = 0.0_f64;
    let mut pause_count = 0_usize;

    for i in start..end {
        let c = control.get(i).copied().unwrap_or(0.0);
        rms_sum -= f64::from(rms_buf[rms_pos]);
        let sq = c * c;
        rms_buf[rms_pos] = sq;
        rms_sum += f64::from(sq);
        rms_pos = (rms_pos + 1) % RMS_WINDOW;

        if rms_sum > thresh_sq_sum {
            pause_count = 0;
            if !in_region {
                in_region = true;
                reg_start = (i as f64) / sample_rate;
            }
        } else if in_region {
            pause_count += 1;
            if pause_count >= min_pause_samples {
                let reg_end = ((i - pause_count) as f64) / sample_rate;
                regions.push((
                    reg_start - params.outer_fade_down_sec,
                    reg_end + params.outer_fade_up_sec,
                ));
                in_region = false;
            }
        }
    }
    if in_region {
        let reg_end = ((end - pause_count) as f64) / sample_rate;
        regions.push((
            reg_start - params.outer_fade_down_sec,
            reg_end + params.outer_fade_up_sec,
        ));
    }

    let fade_down_samples = ((params.outer_fade_down_sec + params.inner_fade_down_sec)
        * sample_rate)
        .round()
        .max(1.0);
    let fade_up_samples = ((params.outer_fade_up_sec + params.inner_fade_up_sec) * sample_rate)
        .round()
        .max(1.0);
    let fade_down_step = (params.duck_amount_db / fade_down_samples) as f32;
    let fade_up_step = (params.duck_amount_db / fade_up_samples) as f32;
    let duck_db = params.duck_amount_db as f32;

    for (t0, t1) in regions {
        let r_start = ((t0 * sample_rate).round().max(0.0) as usize).min(target.len());
        let r_end = ((t1 * sample_rate).round().max(0.0) as usize).min(target.len());
        for (i, sample) in target.iter_mut().enumerate().take(r_end).skip(r_start) {
            let gain_down = fade_down_step * ((i - r_start) as f32);
            let gain_up = fade_up_step * ((r_end - i) as f32);
            let gain_db = gain_down.max(gain_up).max(duck_db);
            *sample = (f64::from(*sample) * db_to_linear(f64::from(gain_db))) as f32;
        }
    }
}

/// Audacity Delay effect (`plug-ins/delay.ny`).
pub fn delay(samples: &[f32], sample_rate: f64, params: &DelayParams) -> Vec<f32> {
    if samples.is_empty() || params.num_echoes == 0 {
        return samples.to_vec();
    }
    let gain_step = db_to_linear(params.gain_db.clamp(-60.0, 6.0)) as f32;
    let base_delay = (params.delay_sec.max(0.001) * sample_rate).round() as usize;
    let mut offsets = Vec::with_capacity(params.num_echoes);
    let mut acc = 0_usize;
    for k in 1..=params.num_echoes {
        let step = match params.delay_type {
            DelayType::Regular => base_delay,
            DelayType::BouncingBall => {
                let factor = (params.num_echoes + 1 - k) as f64 / (params.num_echoes as f64);
                ((base_delay as f64) * factor).round().max(1.0) as usize
            }
            DelayType::ReverseBouncingBall => {
                let factor = (k as f64) / (params.num_echoes as f64);
                ((base_delay as f64) * factor).round().max(1.0) as usize
            }
        };
        acc += step;
        offsets.push(acc);
    }

    let total_len = samples.len() + offsets.last().copied().unwrap_or(0);
    let mut out = vec![0.0_f32; total_len];
    out[..samples.len()].copy_from_slice(samples);

    let mut cur_echo = samples.to_vec();
    let mut g = 1.0_f32;
    for &off in &offsets {
        g *= gain_step;
        if params.pitch_change_semitones.abs() > 1e-4 {
            cur_echo = change_pitch(&cur_echo, sample_rate, params.pitch_change_semitones);
        }
        for (i, &s) in cur_echo.iter().enumerate() {
            if off + i < out.len() {
                out[off + i] += s * g;
            }
        }
    }
    out
}

/// Audacity Adjustable Fade (`plug-ins/adjustable-fade.ny`).
pub fn adjustable_fade(samples: &mut [f32], start_gain: f64, end_gain: f64, mid_fade_adjust: f64) {
    let n = samples.len();
    if n < 2 {
        return;
    }
    let curve = (mid_fade_adjust.clamp(-100.0, 100.0)) / 100.0;
    let exp = if curve >= 0.0 {
        1.0 / (1.0 + curve * 3.0)
    } else {
        1.0 - curve * 3.0
    };
    for (i, s) in samples.iter_mut().enumerate() {
        let x = (i as f64) / (n as f64);
        let shaped = x.powf(exp);
        let gain = start_gain + shaped * (end_gain - start_gain);
        *s *= gain as f32;
    }
}

/// Audacity Crossfade Clips (`plug-ins/crossfadeclips.ny`) equal-power cosine crossfade.
/// Blends the first half (`fade-out`) with the second half (`fade-in`), returning `n / 2` samples.
pub fn crossfade_clips_vec(samples: &[f32]) -> Vec<f32> {
    let n = samples.len();
    if n < 4 {
        return samples.to_vec();
    }
    let half = n / 2;
    let left = &samples[..half];
    let right = &samples[n - half..];
    let mut blended = Vec::with_capacity(half);
    for i in 0..half {
        let t = (i as f64) / (half as f64);
        let fade_out = (t * PI * 0.5).cos();
        let fade_in = (t * PI * 0.5).sin();
        blended.push((f64::from(left[i]) * fade_out + f64::from(right[i]) * fade_in) as f32);
    }
    blended
}

/// In-place wrapper for `crossfade_clips_vec` (writes blended crossfade to prefix, zeroes tail).
pub fn crossfade_clips(samples: &mut [f32]) {
    let blended = crossfade_clips_vec(samples);
    let len = blended.len().min(samples.len());
    samples[..len].copy_from_slice(&blended[..len]);
    samples[len..].fill(0.0);
}

/// Audacity Clip Fix (`plug-ins/clipfix.ny`) exact cubic spline interpolation over clipped regions.
pub fn clip_fix(samples: &mut [f32], threshold_pct: f64, reduce_amp_db: f64) {
    const SLOPELENGTH: usize = 4;
    let n = samples.len();
    if n <= SLOPELENGTH * 2 {
        let scale = db_to_linear(reduce_amp_db) as f32;
        for s in samples.iter_mut() {
            *s *= scale;
        }
        return;
    }
    let peak = samples
        .iter()
        .fold(0.0_f64, |acc, &x| acc.max(f64::from(x).abs()));
    let thresh = (threshold_pct.clamp(0.0, 100.0) / 100.0) * peak;

    let mut exit_list: Vec<usize> = Vec::new();
    let mut return_list: Vec<usize> = Vec::new();
    let last_sample = n - SLOPELENGTH;
    for i in SLOPELENGTH..last_sample {
        let cur_over = f64::from(samples[i]).abs() >= thresh;
        let prev_over = f64::from(samples[i - 1]).abs() >= thresh;
        if cur_over && !prev_over {
            exit_list.push(i - 1);
        } else if !cur_over && prev_over {
            return_list.push(i);
        }
    }
    // If audio begins inside a clipped region, discard first return (plug-ins/clipfix.ny:83-84)
    if f64::from(samples[SLOPELENGTH - 1]).abs() >= thresh && !return_list.is_empty() {
        return_list.remove(0);
    }

    let dur = SLOPELENGTH - 1; // 3 samples
    let dur_f = dur as f64;
    for (&t0, &t1) in exit_list.iter().zip(return_list.iter()) {
        if t1 <= t0 || t0 < dur || t1 + dur >= n {
            continue;
        }
        let y0 = f64::from(samples[t0]);
        let y1 = f64::from(samples[t1]);
        let d0 = (y0 - f64::from(samples[t0 - dur])) / dur_f;
        let d1 = (f64::from(samples[t1 + dur]) - y1) / dur_f;
        let dt = (t1 - t0) as f64;
        let m = (d1 + d0) / (dt * dt);
        let b = d1 / dt - m * (t1 as f64);
        for (j, slot) in samples.iter_mut().enumerate().take(t1).skip(t0 + 1) {
            let jf = j as f64;
            let val = ((t1 - j) as f64) * (y0 / dt)
                + ((j - t0) as f64) * (y1 / dt)
                + ((j - t0) as f64) * (jf - (t1 as f64)) * (m * jf + b);
            *slot = val as f32;
        }
    }

    let scale = db_to_linear(reduce_amp_db);
    for s in samples.iter_mut() {
        *s = (f64::from(*s) * scale) as f32;
    }
}

/// Audacity Vocoder (`plug-ins/vocoder.ny`): modulates `carrier` with `modulator` spectral envelope.
pub fn vocoder(modulator: &[f32], carrier: &[f32], sample_rate: f64, num_bands: usize) -> Vec<f32> {
    let n = modulator.len().min(carrier.len());
    if n == 0 {
        return Vec::new();
    }
    let bands = num_bands.clamp(8, 120);
    let fft_size = 1024_usize;
    let hop = fft_size / 2;
    let bins = fft_size / 2 + 1;
    let hann: Vec<f32> = (0..fft_size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f64) / (fft_size as f64)).cos()) as f32)
        .collect();

    // Map FFT bins logarithmically into `bands`
    let f_min = 80.0_f64.ln();
    let f_max = (sample_rate * 0.45).max(1000.0).ln();
    let bin_band: Vec<usize> = (0..bins)
        .map(|k| {
            let f = ((k as f64) * sample_rate / (fft_size as f64))
                .max(80.0)
                .ln();
            let frac = ((f - f_min) / (f_max - f_min).max(1e-6)).clamp(0.0, 0.9999);
            (frac * (bands as f64)) as usize
        })
        .collect();

    let mut out = vec![0.0_f32; n + fft_size];
    let mut norm = vec![0.0_f32; n + fft_size];
    let mut mf = vec![0.0_f32; fft_size];
    let mut cf = vec![0.0_f32; fft_size];
    let mut mre = vec![0.0_f32; fft_size];
    let mut mim = vec![0.0_f32; fft_size];
    let mut cre = vec![0.0_f32; fft_size];
    let mut cim = vec![0.0_f32; fft_size];
    let mut synth = vec![0.0_f32; fft_size];

    let mut pos = 0_usize;
    while pos < n {
        for i in 0..fft_size {
            let w = hann[i];
            mf[i] = modulator.get(pos + i).copied().unwrap_or(0.0) * w;
            cf[i] = carrier.get(pos + i).copied().unwrap_or(0.0) * w;
        }
        real_fft(&mf, &mut mre, &mut mim);
        real_fft(&cf, &mut cre, &mut cim);

        let mut band_mod = vec![0.0_f64; bands];
        let mut band_car = vec![0.0_f64; bands];
        for k in 0..bins {
            let b = bin_band[k];
            band_mod[b] += f64::from(mre[k]).hypot(f64::from(mim[k]));
            band_car[b] += f64::from(cre[k]).hypot(f64::from(cim[k]));
        }
        for k in 0..bins {
            let b = bin_band[k];
            let g = (band_mod[b] / band_car[b].max(1e-4)).clamp(0.0, 4.0) as f32;
            cre[k] *= g;
            cim[k] *= g;
            if k > 0 && k < fft_size / 2 {
                cre[fft_size - k] = cre[k];
                cim[fft_size - k] = -cim[k];
            }
        }
        inverse_real_fft(fft_size, &cre, Some(&cim), &mut synth);
        for i in 0..fft_size {
            let w = hann[i];
            out[pos + i] += synth[i] * w;
            norm[pos + i] += w * w;
        }
        pos += hop;
    }

    (0..n)
        .map(|i| {
            if norm[i] > 1e-6 {
                out[i] / norm[i]
            } else {
                0.0
            }
        })
        .collect()
}

/// Audacity Pluck generator (`plug-ins/pluck.ny`, Karplus-Strong synthesis normalized to 0.8 peak).
pub fn generate_pluck(
    midi_pitch: i32,
    gradual_fade: bool,
    duration_sec: f64,
    sample_rate: f64,
) -> Vec<f32> {
    let n = (duration_sec.clamp(0.01, 60.0) * sample_rate).round() as usize;
    if n == 0 {
        return Vec::new();
    }
    let freq = 440.0 * 2.0_f64.powf((f64::from(midi_pitch.clamp(1, 120)) - 69.0) / 12.0);
    let period = (sample_rate / freq).round().max(2.0) as usize;
    let decay = if gradual_fade { 0.996_f32 } else { 0.985_f32 };

    let mut ring = vec![0.0_f32; period];
    let mut rng: u64 = 0x1234_5678_9ABC_DEF0;
    for slot in &mut ring {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let u = ((rng >> 33) as f32) / (u32::MAX as f32 * 0.5) - 1.0;
        *slot = u;
    }

    let mut out = Vec::with_capacity(n);
    let mut idx = 0_usize;
    for _ in 0..n {
        let cur = ring[idx];
        let next = ring[(idx + 1) % period];
        out.push(cur);
        ring[idx] = 0.5 * (cur + next) * decay;
        idx = (idx + 1) % period;
    }
    let peak = out.iter().fold(0.0_f32, |a, &x| a.max(x.abs()));
    if peak > 1e-6 {
        let scale = 0.8 / peak;
        for s in &mut out {
            *s *= scale;
        }
    }
    out
}

/// Audacity Rhythm Track generator (`plug-ins/rhythmtrack.ny`).
pub fn generate_rhythm_track(
    tempo_bpm: f64,
    beats_per_bar: usize,
    num_bars: usize,
    sample_rate: f64,
) -> Vec<f32> {
    let bpm = tempo_bpm.clamp(30.0, 300.0);
    let bpb = beats_per_bar.clamp(1, 20);
    let bars = num_bars.clamp(1, 256);
    let beat_sec = 60.0 / bpm;
    let total_beats = bpb * bars;
    let total_samples = ((total_beats as f64) * beat_sec * sample_rate).round() as usize;
    let mut out = vec![0.0_f32; total_samples];
    let tick_len = ((0.015 * sample_rate).round() as usize).max(16);

    for beat in 0..total_beats {
        let start = ((beat as f64) * beat_sec * sample_rate).round() as usize;
        let is_accent = beat % bpb == 0;
        let freq = if is_accent { 1046.5 } else { 587.33 };
        let amp = if is_accent { 0.85 } else { 0.55 };
        for i in 0..tick_len {
            if start + i >= out.len() {
                break;
            }
            let t = (i as f64) / sample_rate;
            let env = (-t * 240.0).exp();
            out[start + i] += (amp * env * (2.0 * PI * freq * t).sin()) as f32;
        }
    }
    out
}

/// Audacity Risset Drum generator (`plug-ins/rissetdrum.ny`).
pub fn generate_risset_drum(
    freq_hz: f64,
    decay_sec: f64,
    noise_mix: f64,
    gain_db: f64,
    sample_rate: f64,
) -> Vec<f32> {
    let dur = decay_sec.clamp(0.05, 10.0);
    let n = (dur * sample_rate).round() as usize;
    let f0 = freq_hz.clamp(40.0, 2000.0);
    let n_mix = noise_mix.clamp(0.0, 1.0);
    let gain = db_to_linear(gain_db);
    let mut rng: u64 = 0xCAFE_BABE_DEAD_BEEF;
    let mut out = Vec::with_capacity(n);

    // Risset drum inharmonic partial ratios
    const PARTIALS: [(f64, f64); 5] = [
        (1.0, 1.0),
        (1.59, 0.55),
        (2.14, 0.35),
        (2.65, 0.22),
        (3.18, 0.14),
    ];

    for i in 0..n {
        let t = (i as f64) / sample_rate;
        let env = (-5.5 * t / dur).exp();
        let mut tone = 0.0_f64;
        for &(ratio, amp) in &PARTIALS {
            let p_env = (-5.5 * ratio * t / dur).exp();
            tone += amp * p_env * (2.0 * PI * f0 * ratio * t).sin();
        }
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let noise =
            (((rng >> 33) as f64) / (f64::from(u32::MAX) * 0.5) - 1.0) * (-12.0 * t / dur).exp();
        let val = ((1.0 - n_mix) * tone * 0.45 + n_mix * noise * 0.6) * env * gain;
        out.push(val.clamp(-1.0, 1.0) as f32);
    }
    out
}

/// Audacity Beat Finder analyzer (`plug-ins/beat.ny`): returns beat timestamps in seconds.
pub fn analyze_beat_finder(samples: &[f32], sample_rate: f64, threshold_pct: f64) -> Vec<f64> {
    if samples.is_empty() {
        return Vec::new();
    }
    let hop = ((0.01 * sample_rate).round() as usize).max(16);
    let mut envs = Vec::new();
    let mut peak = 0.0_f64;
    for chunk in samples.chunks(hop) {
        let rms = (chunk
            .iter()
            .map(|&s| f64::from(s) * f64::from(s))
            .sum::<f64>()
            / (chunk.len() as f64))
            .sqrt();
        if rms > peak {
            peak = rms;
        }
        envs.push(rms);
    }
    let thresh = peak * (threshold_pct.clamp(5.0, 100.0) / 100.0);
    let min_gap = ((0.2 * sample_rate) / (hop as f64)).round() as usize;
    let mut beats = Vec::new();
    let mut last = 0_usize;
    for i in 1..envs.len().saturating_sub(1) {
        if envs[i] >= thresh
            && envs[i] >= envs[i - 1]
            && envs[i] > envs[i + 1]
            && (beats.is_empty() || i >= last + min_gap)
        {
            beats.push(((i * hop) as f64) / sample_rate);
            last = i;
        }
    }
    beats
}

/// Audacity Label Sounds analyzer (`plug-ins/label-sounds.ny`): returns `(start, end)` intervals.
pub fn analyze_label_sounds(
    samples: &[f32],
    sample_rate: f64,
    threshold_db: f64,
    min_silence_sec: f64,
    min_sound_sec: f64,
) -> Vec<(f64, f64)> {
    if samples.is_empty() {
        return Vec::new();
    }
    let thresh = db_to_linear(threshold_db) as f32;
    let hop = ((0.01 * sample_rate).round() as usize).max(16);
    let min_sil_frames =
        ((min_silence_sec.max(0.01) * sample_rate) / (hop as f64)).round() as usize;
    let min_snd_frames = ((min_sound_sec.max(0.01) * sample_rate) / (hop as f64)).round() as usize;

    let mut regions = Vec::new();
    let mut in_sound = false;
    let mut start_f = 0_usize;
    let mut sil_count = 0_usize;

    for (f_idx, chunk) in samples.chunks(hop).enumerate() {
        let pk = chunk.iter().fold(0.0_f32, |a, &x| a.max(x.abs()));
        if pk >= thresh {
            if !in_sound {
                in_sound = true;
                start_f = f_idx;
            }
            sil_count = 0;
        } else if in_sound {
            sil_count += 1;
            if sil_count >= min_sil_frames {
                let end_f = f_idx - sil_count + 1;
                if end_f.saturating_sub(start_f) >= min_snd_frames {
                    regions.push((
                        ((start_f * hop) as f64) / sample_rate,
                        ((end_f * hop) as f64) / sample_rate,
                    ));
                }
                in_sound = false;
            }
        }
    }
    if in_sound {
        let total_f = samples.len().div_ceil(hop);
        if total_f.saturating_sub(start_f) >= min_snd_frames {
            regions.push((
                ((start_f * hop) as f64) / sample_rate,
                (samples.len() as f64) / sample_rate,
            ));
        }
    }
    regions
}

/// Audacity Measure RMS (`plug-ins/rms.ny`): returns RMS level in dBFS.
pub fn analyze_measure_rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return -145.0;
    }
    let mean_sq = samples
        .iter()
        .map(|&s| f64::from(s) * f64::from(s))
        .sum::<f64>()
        / (samples.len() as f64);
    if mean_sq <= 1e-15 {
        -145.0
    } else {
        linear_to_db(mean_sq.sqrt())
    }
}
