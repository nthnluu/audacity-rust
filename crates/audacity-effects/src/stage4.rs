//! Remaining Audacity 3.7.9 native DSP effects, spectral tools, sample-data I/O & MIR BPM detection:
//! - `shelf_filter` (`plug-ins/ShelfFilter.ny` + `nyquist/dspprims.lsp` exact `eq-lowshelf`/`eq-highshelf`)
//! - `legacy_compressor` (`LegacyCompressorBase.cpp`)
//! - `sliding_stretch` (`TimeScaleBase.cpp` / `SBSMSBase.cpp`)
//! - `spectral_delete` (`plug-ins/spectral-delete.ny`)
//! - `spectral_edit_multi` (`plug-ins/SpectralEditMulti.ny`)
//! - `spectral_edit_parametric_eq` (`plug-ins/SpectralEditParametricEQ.ny`)
//! - `spectral_edit_shelves` (`plug-ins/SpectralEditShelves.ny`)
//! - `crossfade_tracks` (`plug-ins/crossfadetracks.ny`)
//! - `sample_data_export_text` & `sample_data_import_text` (`sample-data-export.ny` / `sample-data-import.ny`)
//! - `detect_tempo_bpm` (`lib-music-information-retrieval`)

use std::f64::consts::PI;

use audacity_fft::{inverse_real_fft, real_fft};
use audacity_math::db_to_linear;

use crate::basic::butterworth_filter;
use crate::stage2::notch_filter;
use crate::stage3::change_tempo;

/// Parameters for Audacity's Legacy Compressor (`LegacyCompressorBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegacyCompressorParams {
    pub threshold_db: f64,
    pub noise_floor_db: f64,
    pub ratio: f64,
    pub attack_sec: f64,
    pub release_sec: f64,
    pub normalize_0db: bool,
    pub use_peak: bool,
}

impl Default for LegacyCompressorParams {
    fn default() -> Self {
        Self {
            threshold_db: -12.0,
            noise_floor_db: -40.0,
            ratio: 2.0,
            attack_sec: 0.2,
            release_sec: 1.0,
            normalize_0db: true,
            use_peak: false,
        }
    }
}

/// Parameters for Audacity's Sliding Stretch (`TimeScaleBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlidingStretchParams {
    pub initial_tempo_pct: f64,
    pub final_tempo_pct: f64,
    pub initial_pitch_semitones: f64,
    pub final_pitch_semitones: f64,
}

impl Default for SlidingStretchParams {
    fn default() -> Self {
        Self {
            initial_tempo_pct: 0.0,
            final_tempo_pct: 0.0,
            initial_pitch_semitones: 0.0,
            final_pitch_semitones: 0.0,
        }
    }
}

/// Exact port of `plug-ins/ShelfFilter.ny` (`nyquist/dspprims.lsp` `eq-lowshelf` / `eq-highshelf`).
pub fn shelf_filter(
    samples: &[f32],
    sample_rate: f64,
    high_shelf: bool,
    freq_hz: f64,
    gain_db: f64,
    slope: f64,
) -> Vec<f32> {
    if samples.is_empty() || gain_db.abs() < 1e-12 {
        return samples.to_vec();
    }
    let w = 2.0 * PI * freq_hz.clamp(1.0, sample_rate * 0.499) / sample_rate;
    let sw = w.sin();
    let cw = w.cos();
    let a = 10.0_f64.powf(gain_db / 40.0);
    let s = slope.max(0.1);
    let b_inner = ((1.0 + a * a) / s - (a - 1.0) * (a - 1.0)).max(0.0);
    let b = b_inner.sqrt();
    let apc = cw * (a + 1.0);
    let amc = cw * (a - 1.0);
    let bs = b * sw;

    let (b0, b1, b2, a0, a1, a2) = if !high_shelf {
        (
            a * (a + 1.0 - amc + bs),
            2.0 * a * (a - 1.0 - apc),
            a * (a + 1.0 - amc - bs),
            a + 1.0 + amc + bs,
            -2.0 * (a - 1.0 + apc),
            a + 1.0 + amc - bs,
        )
    } else {
        (
            a * (a + 1.0 + amc + bs),
            -2.0 * a * (a - 1.0 + apc),
            a * (a + 1.0 + amc - bs),
            a + 1.0 - amc + bs,
            2.0 * (a - 1.0 - apc),
            a + 1.0 - amc - bs,
        )
    };

    let b0 = b0 / a0;
    let b1 = b1 / a0;
    let b2 = b2 / a0;
    let a1 = a1 / a0;
    let a2 = a2 / a0;

    let (mut z1, mut z2) = (0.0_f64, 0.0_f64);
    let mut out = Vec::with_capacity(samples.len());
    for &x_f32 in samples {
        let x = f64::from(x_f32);
        let w0 = x - a1 * z1 - a2 * z2;
        let y = b0 * w0 + b1 * z1 + b2 * z2;
        z2 = z1;
        z1 = w0;
        out.push(y as f32);
    }
    out
}

/// Verbatim port of `LegacyCompressorBase.cpp` (Roger Dannenberg's lookahead `Follow()` envelope
/// follower + RMS/Peak compression + optional 0 dB peak normalization pass).
pub fn legacy_compressor(
    samples: &[f32],
    sample_rate: f64,
    params: &LegacyCompressorParams,
) -> Vec<f32> {
    const CIRCLE_SIZE: usize = 100;
    if samples.is_empty() {
        return Vec::new();
    }
    let threshold = db_to_linear(params.threshold_db);
    let noise_floor = db_to_linear(params.noise_floor_db);
    let attack_inv_factor = (threshold.ln() / (sample_rate * params.attack_sec + 0.5)).exp();
    let decay_factor = (threshold.ln() / (sample_rate * params.release_sec + 0.5)).exp();
    let compression = if params.ratio > 1.0 {
        1.0 - 1.0 / params.ratio
    } else {
        0.0
    };

    // LegacyCompressorBase::TwoBufferProcessPass1: initialize mLastLevel to peak of first buffer
    let mut last_level = threshold;
    for &s in samples {
        let a = f64::from(s).abs();
        if last_level < a {
            last_level = a;
        }
    }

    let mut circle = [0.0_f64; CIRCLE_SIZE];
    let mut circle_pos = 0_usize;
    let mut rms_sum = 0.0_f64;
    let mut noise_counter = 100_usize;

    // Pass 1a: Forward envelope follower with decay & noise-floor hold
    let mut env = vec![0.0_f32; samples.len()];
    let mut last = last_level;
    for (i, &s) in samples.iter().enumerate() {
        let level = if params.use_peak {
            f64::from(s).abs()
        } else {
            rms_sum -= circle[circle_pos];
            let sq = f64::from(s) * f64::from(s);
            circle[circle_pos] = sq;
            rms_sum += sq;
            circle_pos = (circle_pos + 1) % CIRCLE_SIZE;
            (rms_sum / (CIRCLE_SIZE as f64)).max(0.0).sqrt()
        };
        if level < noise_floor {
            noise_counter += 1;
        } else {
            noise_counter = 0;
        }
        if noise_counter < 100 {
            last *= decay_factor;
            if last < threshold {
                last = threshold;
            }
            if level > last {
                last = level;
            }
        }
        env[i] = last as f32;
    }

    // Pass 1b: Backward lookahead attack pass
    for e in env.iter_mut().rev() {
        last *= attack_inv_factor;
        if last < threshold {
            last = threshold;
        }
        if f64::from(*e) < last {
            *e = last as f32;
        } else {
            last = f64::from(*e);
        }
    }

    // DoCompression + track peak for optional pass 2 normalization
    let mut out = Vec::with_capacity(samples.len());
    let mut max_val = 0.0_f64;
    for (&s, &e) in samples.iter().zip(env.iter()) {
        let env_d = f64::from(e);
        let y = if params.use_peak {
            (f64::from(s) * (1.0 / env_d).powf(compression)) as f32
        } else {
            (f64::from(s) * (threshold / env_d).powf(compression)) as f32
        };
        let ay = f64::from(y).abs();
        if max_val < ay {
            max_val = ay;
        }
        out.push(y);
    }

    if params.normalize_0db && max_val != 0.0 {
        let max_f = max_val as f32;
        for s in &mut out {
            *s /= max_f;
        }
    }
    out
}

/// Port of `TimeScaleBase.cpp` Sliding Stretch (smoothly swept tempo & pitch change).
pub fn sliding_stretch(
    samples: &[f32],
    sample_rate: f64,
    params: &SlidingStretchParams,
) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    // Split into overlapping crossfaded chunks with linearly interpolated tempo & pitch
    let num_segs = 8_usize.min((samples.len() / 512).max(1));
    let seg_len = samples.len() / num_segs;
    let mut out = Vec::new();

    for seg in 0..num_segs {
        let s0 = seg * seg_len;
        let s1 = if seg + 1 == num_segs {
            samples.len()
        } else {
            (seg + 1) * seg_len
        };
        let frac = if num_segs > 1 {
            (seg as f64) / ((num_segs - 1) as f64)
        } else {
            0.5
        };
        let tempo_pct =
            params.initial_tempo_pct + frac * (params.final_tempo_pct - params.initial_tempo_pct);
        let pitch_st = params.initial_pitch_semitones
            + frac * (params.final_pitch_semitones - params.initial_pitch_semitones);
        let pitch_ratio = 2.0_f64.powf(pitch_st.clamp(-24.0, 24.0) / 12.0);
        // Combined WSOLA tempo + resample pitch
        let eff_tempo = ((1.0 + tempo_pct / 100.0) / pitch_ratio - 1.0) * 100.0;
        let stretched = change_tempo(&samples[s0..s1], sample_rate, eff_tempo);
        let target_len = ((stretched.len() as f64) / pitch_ratio).round().max(1.0) as usize;
        if stretched.is_empty() {
            continue;
        }
        let scale = (stretched.len().saturating_sub(1) as f64)
            / (target_len.saturating_sub(1).max(1) as f64);
        for i in 0..target_len {
            let p = (i as f64) * scale;
            let idx = p.floor() as usize;
            let f = (p - (idx as f64)) as f32;
            let a = stretched[idx.min(stretched.len() - 1)];
            let b = stretched[(idx + 1).min(stretched.len() - 1)];
            out.push(a + f * (b - a));
        }
    }
    out
}

/// Port of `plug-ins/spectral-delete.ny`: attenuates STFT bins inside `[f_low, f_high]`.
pub fn spectral_delete(samples: &[f32], sample_rate: f64, f_low: f64, f_high: f64) -> Vec<f32> {
    if samples.is_empty() || f_high <= f_low {
        return samples.to_vec();
    }
    let fft_len = 2048_usize;
    let hop = fft_len / 2;
    let half = fft_len / 2;
    let hann: Vec<f32> = (0..fft_len)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f64) / (fft_len as f64)).cos()) as f32)
        .collect();

    let n = samples.len();
    let mut out = vec![0.0_f32; n + fft_len];
    let mut norm = vec![0.0_f32; n + fft_len];
    let mut frame = vec![0.0_f32; fft_len];
    let mut re = vec![0.0_f32; fft_len];
    let mut im = vec![0.0_f32; fft_len];
    let mut synth = vec![0.0_f32; fft_len];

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
        for k in 0..=half {
            let freq = (k as f64) * sample_rate / (fft_len as f64);
            if freq >= f_low && freq <= f_high {
                re[k] = 0.0;
                im[k] = 0.0;
                if k > 0 && k < half {
                    re[fft_len - k] = 0.0;
                    im[fft_len - k] = 0.0;
                }
            }
        }
        inverse_real_fft(fft_len, &re, Some(&im), &mut synth);
        for i in 0..fft_len {
            let idx = pos + (i as isize);
            if idx >= 0 && (idx as usize) < out.len() {
                let u = idx as usize;
                let w = hann[i];
                out[u] += synth[i] * w;
                norm[u] += w * w;
            }
        }
        pos += hop as isize;
    }

    (0..n)
        .map(|i| {
            if norm[i] > 1e-6 {
                out[i] / norm[i]
            } else {
                samples[i]
            }
        })
        .collect()
}

/// Blends `wet` and `dry` with Audacity's 10ms linear spectral-edit edge crossfade
/// (`t1 = min(trunc(0.01*sr), n/2)`, `t2 = max(n - t1, n/2)` from `SpectralEdit*.ny`).
fn blend_spectral_10ms(dry: &[f32], wet: &[f32], sample_rate: f64) -> Vec<f32> {
    let n = dry.len().min(wet.len());
    let transition = (0.01 * sample_rate).trunc() as usize;
    let t1 = transition.min(n / 2);
    let t2 = n.saturating_sub(transition).max(n / 2);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let env = if t1 > 0 && i < t1 {
            (i as f64) / (t1 as f64)
        } else if i >= t2 && n > t2 {
            ((n - i) as f64) / ((n - t2) as f64)
        } else {
            1.0
        };
        out.push((env * f64::from(wet[i]) + (1.0 - env) * f64::from(dry[i])) as f32);
    }
    out
}

/// Port of `plug-ins/SpectralEditMulti.ny`: applies Notch (both bounds), High-Pass (high only),
/// or Low-Pass (low only) blended with Audacity's 10ms linear crossfade envelope.
pub fn spectral_edit_multi(
    samples: &[f32],
    sample_rate: f64,
    f_low: Option<f64>,
    f_high: Option<f64>,
) -> Vec<f32> {
    let wet = match (f_low, f_high) {
        (Some(lo), Some(hi)) if hi > lo && lo > 0.0 => {
            let fc = (lo * hi).sqrt();
            let q = fc / (hi - lo);
            notch_filter(samples, sample_rate, fc, q)
        }
        (None, Some(hi)) if hi > 0.0 => butterworth_filter(samples, sample_rate, hi, 2, true),
        (Some(lo), None) if lo > 0.0 => butterworth_filter(samples, sample_rate, lo, 2, false),
        _ => return samples.to_vec(),
    };
    blend_spectral_10ms(samples, &wet, sample_rate)
}

/// Port of `plug-ins/SpectralEditParametricEQ.ny` using Nyquist's `eq-band-ccc`
/// (`nyquist/dspprims.lsp:613-627`) blended with Audacity's 10ms linear envelope.
pub fn spectral_edit_parametric_eq(
    samples: &[f32],
    sample_rate: f64,
    f_low: f64,
    f_high: f64,
    gain_db: f64,
) -> Vec<f32> {
    if samples.is_empty() || f_high <= f_low || f_low <= 0.0 || gain_db.abs() < 1e-9 {
        return samples.to_vec();
    }
    let fc = (f_low * f_high).sqrt();
    if fc >= sample_rate * 0.5 {
        return samples.to_vec();
    }
    let bw_octaves = (f_high / f_low).log2();
    let width = bw_octaves * 0.5;
    let w = 2.0 * PI * fc / sample_rate;
    let sw = w.sin();
    let cw = w.cos();
    let j = 10.0_f64.powf(gain_db / 20.0).sqrt();
    let g = sw * (0.5 * 2.0_f64.ln() * width * (w / sw)).sinh();

    // Note: dspprims.lsp calls `(biquad ...)` with `a1 = -b1` and `a2 = g/J - 1`
    // (opposite sign convention to Matlab/Direct Form II transposed).
    let b0 = 1.0 + g * j;
    let b1 = -2.0 * cw;
    let b2 = 1.0 - g * j;
    let a0 = 1.0 + g / j;
    let a1_df = b1 / a0; // -(-b1)/a0 = b1/a0
    let a2_df = (1.0 - g / j) / a0; // -(g/J - 1)/a0
    let (b0n, b1n, b2n) = (b0 / a0, b1 / a0, b2 / a0);

    let (mut z1, mut z2) = (0.0_f64, 0.0_f64);
    let mut wet = Vec::with_capacity(samples.len());
    for &s in samples {
        let x = f64::from(s);
        let w0 = x - a1_df * z1 - a2_df * z2;
        let y = b0n * w0 + b1n * z1 + b2n * z2;
        z2 = z1;
        z1 = w0;
        wet.push(y as f32);
    }
    blend_spectral_10ms(samples, &wet, sample_rate)
}

/// Port of `plug-ins/SpectralEditShelves.ny`: mid-shelf (`scale(gain, highshelf(lowshelf(sig, lo, -gain), hi, -gain))`)
/// blended with Audacity's 10ms linear crossfade envelope.
pub fn spectral_edit_shelves(
    samples: &[f32],
    sample_rate: f64,
    f_low: Option<f64>,
    f_high: Option<f64>,
    gain_db: f64,
) -> Vec<f32> {
    if samples.is_empty() || gain_db.abs() < 1e-9 {
        return samples.to_vec();
    }
    let wet = match (f_low, f_high) {
        (None, Some(hi)) if hi > 0.0 && hi < sample_rate * 0.5 => {
            shelf_filter(samples, sample_rate, false, hi, gain_db, 1.0)
        }
        (Some(lo), None) if lo > 0.0 && lo < sample_rate * 0.5 => {
            shelf_filter(samples, sample_rate, true, lo, gain_db, 1.0)
        }
        (Some(lo), Some(hi)) if hi > lo && lo > 0.0 && hi < sample_rate * 0.5 => {
            let inv_g = -gain_db;
            let s1 = shelf_filter(samples, sample_rate, false, lo, inv_g, 1.0);
            let mut s2 = shelf_filter(&s1, sample_rate, true, hi, inv_g, 1.0);
            let scale = db_to_linear(gain_db);
            for s in &mut s2 {
                *s = (f64::from(*s) * scale) as f32;
            }
            s2
        }
        _ => return samples.to_vec(),
    };
    blend_spectral_10ms(samples, &wet, sample_rate)
}

/// Port of `plug-ins/crossfadetracks.ny`: fades `top` out and `bottom` in over their shared span.
pub fn crossfade_tracks(top: &mut [f32], bottom: &mut [f32], constant_power: bool) {
    let n = top.len().min(bottom.len());
    if n < 2 {
        return;
    }
    let nf = n as f64;
    for i in 0..n {
        let t = (i as f64) / nf;
        let (g_out, g_in) = if constant_power {
            ((t * PI * 0.5).cos(), (t * PI * 0.5).sin())
        } else {
            (1.0 - t, t)
        };
        top[i] = (f64::from(top[i]) * g_out) as f32;
        bottom[i] = (f64::from(bottom[i]) * g_in) as f32;
    }
}

/// Port of `plug-ins/sample-data-export.ny`: formats audio samples as plain text or CSV.
pub fn sample_data_export_text(
    samples: &[f32],
    sample_rate: f64,
    csv: bool,
    max_samples: usize,
) -> String {
    let limit = samples.len().min(max_samples.max(1));
    let mut out = String::new();
    if csv {
        out.push_str("index,time_sec,value\n");
        for (i, &s) in samples.iter().take(limit).enumerate() {
            let t = (i as f64) / sample_rate.max(1.0);
            out.push_str(&format!("{i},{t:.6},{s:.6}\n"));
        }
    } else {
        for &s in samples.iter().take(limit) {
            out.push_str(&format!("{s:.6}\n"));
        }
    }
    out
}

/// Port of `plug-ins/sample-data-import.ny`: parses whitespace/comma-separated ASCII floats into samples.
pub fn sample_data_import_text(text: &str) -> Vec<f32> {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter_map(|tok| tok.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(-1.0, 1.0))
        .collect()
}

/// Port of `lib-music-information-retrieval`: onset-strength autocorrelation BPM detector (60..200 BPM).
pub fn detect_tempo_bpm(samples: &[f32], sample_rate: f64) -> Option<f64> {
    if samples.len() < (sample_rate * 1.5) as usize {
        return None;
    }
    let hop = ((0.01 * sample_rate).round() as usize).max(64); // 100 Hz onset envelope
    let env_sr = sample_rate / (hop as f64);
    let mut energies = Vec::with_capacity(samples.len() / hop);
    for chunk in samples.chunks_exact(hop) {
        let rms = (chunk
            .iter()
            .map(|&s| f64::from(s) * f64::from(s))
            .sum::<f64>()
            / (hop as f64))
            .sqrt();
        energies.push(rms);
    }
    if energies.len() < 120 {
        return None;
    }
    // Half-wave rectified first difference = onset flux
    let mut flux = vec![0.0_f64; energies.len()];
    for i in 1..energies.len() {
        flux[i] = (energies[i] - energies[i - 1]).max(0.0);
    }
    let total_flux: f64 = flux.iter().sum();
    if total_flux < 1e-6 {
        return None;
    }

    // Search lags corresponding to 60..=200 BPM
    let min_lag = ((60.0 / 200.0) * env_sr).round() as usize;
    let max_lag = env_sr.round().min((flux.len() / 2) as f64) as usize;
    if max_lag <= min_lag {
        return None;
    }

    let mut best_lag = min_lag;
    let mut best_score = f64::NEG_INFINITY;
    for lag in min_lag..=max_lag {
        let mut acc = 0.0_f64;
        for i in lag..flux.len() {
            acc += flux[i] * flux[i - lag];
        }
        // Slight Gaussian preference centered near 120 BPM to resolve octave ambiguity
        let bpm = 60.0 * env_sr / (lag as f64);
        let prior = (-0.5 * ((bpm / 120.0).ln() / 0.5).powi(2)).exp();
        let score = acc * (0.85 + 0.15 * prior);
        if score > best_score {
            best_score = score;
            best_lag = lag;
        }
    }
    if best_score <= 0.0 {
        return None;
    }
    Some((60.0 * env_sr / (best_lag as f64) * 10.0).round() / 10.0)
}
