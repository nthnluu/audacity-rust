//! Stage 2 Built-In Audacity 3.7.9 Effects, Stock Effects, Generators & Analyzers:
//! - Bass & Treble (`BassTrebleBase.cpp`)
//! - Phaser (`PhaserBase.cpp`)
//! - Wahwah (`WahWahBase.cpp`)
//! - Distortion (`DistortionBase.cpp`)
//! - Change Speed (`ChangeSpeedBase.cpp`)
//! - Repair (`Repair.cpp` via verified `audacity_math::interpolate_audio`)
//! - Tremolo, Noise Gate, Notch Filter, Studio Fade Out (Audacity bundled stock effects)
//! - DTMF Tones (`DtmfBase.cpp`), Find Clipping (`FindClippingBase.cpp`), Contrast (`ContrastBase.cpp`)

use std::f64::consts::PI;

use audacity_math::{db_to_linear, interpolate_audio};

/// Parameters for Audacity's Bass and Treble effect (`BassTrebleBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BassTrebleParams {
    pub bass_db: f64,
    pub treble_db: f64,
    pub gain_db: f64,
}

impl Default for BassTrebleParams {
    fn default() -> Self {
        Self {
            bass_db: 0.0,
            treble_db: 0.0,
            gain_db: 0.0,
        }
    }
}

fn shelf_coeffs(
    hz: f64,
    slope: f64,
    gain_db: f64,
    sample_rate: f64,
    is_bass: bool,
) -> (f64, f64, f64, f64, f64, f64) {
    let w = 2.0 * PI * hz / sample_rate;
    let a = (10.0_f64.ln() * gain_db / 40.0).exp();
    let b = ((a * a + 1.0) / slope - (a - 1.0).powi(2)).max(0.0).sqrt();
    let cw = w.cos();
    let sw = w.sin();
    if is_bass {
        let b0 = a * ((a + 1.0) - (a - 1.0) * cw + b * sw);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cw - b * sw);
        let a0 = (a + 1.0) + (a - 1.0) * cw + b * sw;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw);
        let a2 = (a + 1.0) + (a - 1.0) * cw - b * sw;
        (a0, a1, a2, b0, b1, b2)
    } else {
        let b0 = a * ((a + 1.0) + (a - 1.0) * cw + b * sw);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cw);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cw - b * sw);
        let a0 = (a + 1.0) - (a - 1.0) * cw + b * sw;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cw);
        let a2 = (a + 1.0) - (a - 1.0) * cw - b * sw;
        (a0, a1, a2, b0, b1, b2)
    }
}

/// Applies Audacity 3.7.9's exact Bass & Treble shelving biquad filter (`BassTrebleBase.cpp`).
pub fn bass_and_treble(samples: &[f32], sample_rate: f64, params: &BassTrebleParams) -> Vec<f32> {
    if params.bass_db == 0.0 && params.treble_db == 0.0 && params.gain_db == 0.0 {
        return samples.to_vec();
    }
    let slope = f64::from(0.4_f32);
    let hz_bass = f64::from(250.0_f32);
    let hz_treble = f64::from(4000.0_f32);
    let gain = db_to_linear(params.gain_db);

    let (a0b, a1b, a2b, b0b, b1b, b2b) =
        shelf_coeffs(hz_bass, slope, params.bass_db, sample_rate, true);
    let (a0t, a1t, a2t, b0t, b1t, b2t) =
        shelf_coeffs(hz_treble, slope, params.treble_db, sample_rate, false);

    let (mut xn1_b, mut xn2_b, mut yn1_b, mut yn2_b) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut xn1_t, mut xn2_t, mut yn1_t, mut yn2_t) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);

    let mut out = Vec::with_capacity(samples.len());
    for &s in samples {
        let inp = f64::from(s);
        let mid =
            ((b0b * inp + b1b * xn1_b + b2b * xn2_b - a1b * yn1_b - a2b * yn2_b) / a0b) as f32;
        xn2_b = xn1_b;
        xn1_b = inp;
        yn2_b = yn1_b;
        yn1_b = f64::from(mid);

        let mid_d = f64::from(mid);
        let y =
            ((b0t * mid_d + b1t * xn1_t + b2t * xn2_t - a1t * yn1_t - a2t * yn2_t) / a0t) as f32;
        xn2_t = xn1_t;
        xn1_t = mid_d;
        yn2_t = yn1_t;
        yn1_t = f64::from(y);

        out.push((f64::from(y) * gain) as f32);
    }
    out
}

/// Parameters for Audacity's Phaser effect (`PhaserBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaserParams {
    pub stages: usize,
    pub dry_wet: i32,
    pub freq_hz: f64,
    pub phase_deg: f64,
    pub depth: i32,
    pub feedback: i32,
    pub out_gain_db: f64,
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            stages: 2,
            dry_wet: 128,
            freq_hz: 0.4,
            phase_deg: 0.0,
            depth: 100,
            feedback: 0,
            out_gain_db: -6.0,
        }
    }
}

/// Applies Audacity 3.7.9's exact all-pass LFO Phaser (`PhaserBase.cpp`).
pub fn phaser(
    samples: &[f32],
    sample_rate: f64,
    params: &PhaserParams,
    is_right_channel: bool,
) -> Vec<f32> {
    const PHASER_LFO_SHAPE: f64 = 4.0;
    const LFO_SKIP_SAMPLES: u64 = 20;

    let stages = params.stages.clamp(2, 24);
    let mut old = vec![0.0_f64; stages];
    let lfoskip = params.freq_hz * 2.0 * PI / sample_rate;
    let mut phase = params.phase_deg * PI / 180.0;
    if is_right_channel {
        phase += PI;
    }
    let outgain = db_to_linear(params.out_gain_db);
    let dry_wet = f64::from(params.dry_wet.clamp(0, 255));
    let depth = f64::from(params.depth.clamp(0, 255));
    let feedback = f64::from(params.feedback.clamp(-100, 100));

    let mut skipcount: u64 = 0;
    let mut gain = 0.0_f64;
    let mut fbout = 0.0_f64;
    let mut out = Vec::with_capacity(samples.len());

    for &s in samples {
        let inp = f64::from(s);
        let mut m = inp + fbout * feedback / 101.0;

        let trigger = skipcount.is_multiple_of(LFO_SKIP_SAMPLES);
        skipcount += 1;
        if trigger {
            gain = (1.0 + ((skipcount as f64) * lfoskip + phase).cos()) / 2.0;
            gain = (gain * PHASER_LFO_SHAPE).exp_m1() / PHASER_LFO_SHAPE.exp_m1();
            gain = 1.0 - gain / 255.0 * depth;
        }

        for slot in &mut old {
            let tmp = *slot;
            *slot = gain * tmp + m;
            m = tmp - gain * (*slot);
        }
        fbout = m;
        out.push((outgain * (m * dry_wet + inp * (255.0 - dry_wet)) / 255.0) as f32);
    }
    out
}

/// Parameters for Audacity's Wahwah effect (`WahWahBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WahwahParams {
    pub freq_hz: f64,
    pub phase_deg: f64,
    pub depth_pct: i32,
    pub resonance: f64,
    pub freq_offset_pct: i32,
    pub out_gain_db: f64,
}

impl Default for WahwahParams {
    fn default() -> Self {
        Self {
            freq_hz: 1.5,
            phase_deg: 0.0,
            depth_pct: 70,
            resonance: 2.5,
            freq_offset_pct: 30,
            out_gain_db: -6.0,
        }
    }
}

/// Applies Audacity 3.7.9's exact LFO resonant Wahwah filter (`WahWahBase.cpp`).
pub fn wahwah(
    samples: &[f32],
    sample_rate: f64,
    params: &WahwahParams,
    is_right_channel: bool,
) -> Vec<f32> {
    const LFO_SKIP_SAMPLES: u64 = 30;

    let lfoskip = params.freq_hz * 2.0 * PI / sample_rate;
    let depth = f64::from(params.depth_pct.clamp(0, 100)) / 100.0;
    let freqofs = f64::from(params.freq_offset_pct.clamp(0, 100)) / 100.0;
    let mut phase = params.phase_deg * PI / 180.0;
    if is_right_channel {
        phase += PI;
    }
    let outgain = db_to_linear(params.out_gain_db);
    let res = params.resonance.max(0.1);

    let (mut xn1, mut xn2, mut yn1, mut yn2) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut b0, mut b1, mut b2, mut a0, mut a1, mut a2) =
        (0.0_f64, 0.0_f64, 0.0_f64, 1.0_f64, 0.0_f64, 0.0_f64);
    let mut skipcount: u64 = 0;

    let mut out = Vec::with_capacity(samples.len());
    for &s in samples {
        let inp = f64::from(s);
        let trigger = skipcount.is_multiple_of(LFO_SKIP_SAMPLES);
        skipcount += 1;
        if trigger {
            let mut freq = (1.0 + ((skipcount as f64) * lfoskip + phase).cos()) / 2.0;
            freq = freq * depth * (1.0 - freqofs) + freqofs;
            freq = ((freq - 1.0) * 6.0).exp();
            let omega = PI * freq;
            let sn = omega.sin();
            let cs = omega.cos();
            let alpha = sn / (2.0 * res);
            b0 = (1.0 - cs) / 2.0;
            b1 = 1.0 - cs;
            b2 = (1.0 - cs) / 2.0;
            a0 = 1.0 + alpha;
            a1 = -2.0 * cs;
            a2 = 1.0 - alpha;
        }
        let y = (b0 * inp + b1 * xn1 + b2 * xn2 - a1 * yn1 - a2 * yn2) / a0;
        xn2 = xn1;
        xn1 = inp;
        yn2 = yn1;
        yn1 = y;
        out.push((y * outgain) as f32);
    }
    out
}

/// Waveshaping curve modes matching Audacity's Distortion effect (`DistortionBase.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistortionType {
    HardClipping,
    SoftClipping,
    SoftOverdrive,
    Cubic,
    EvenHarmonics,
}

/// Parameters for Audacity's Distortion effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistortionParams {
    pub kind: DistortionType,
    pub threshold_db: f64,
    pub drive: f64,
    pub makeup_db: f64,
}

impl Default for DistortionParams {
    fn default() -> Self {
        Self {
            kind: DistortionType::HardClipping,
            threshold_db: -6.0,
            drive: 50.0,
            makeup_db: 0.0,
        }
    }
}

/// Applies Audacity-style waveshaping distortion.
pub fn distortion(samples: &[f32], params: &DistortionParams) -> Vec<f32> {
    let thresh = db_to_linear(params.threshold_db).clamp(1e-4, 1.0);
    let drive_gain = 1.0 + (params.drive.clamp(0.0, 100.0) / 100.0) * 19.0;
    let makeup = db_to_linear(params.makeup_db);

    samples
        .iter()
        .map(|&s| {
            let x = f64::from(s);
            let y = match params.kind {
                DistortionType::HardClipping => x.clamp(-thresh, thresh),
                DistortionType::SoftClipping => (x * drive_gain).tanh() * thresh,
                DistortionType::SoftOverdrive => {
                    let d = x * (1.0 + params.drive / 25.0);
                    d / (1.0 + d.abs())
                }
                DistortionType::Cubic => {
                    let d = (x * (1.0 + params.drive / 50.0)).clamp(-1.0, 1.0);
                    1.5 * d - 0.5 * d * d * d
                }
                DistortionType::EvenHarmonics => {
                    let k = params.drive / 100.0;
                    (x + k * x * x).clamp(-1.0, 1.0)
                }
            };
            (y * makeup) as f32
        })
        .collect()
}

/// Changes playback speed & pitch jointly by `percent_change` (`-99.0..=400.0`), matching
/// `ChangeSpeedBase` using a band-limited Blackman-windowed sinc resampler.
pub fn change_speed(samples: &[f32], percent_change: f64) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let factor = (1.0 + percent_change / 100.0).clamp(0.01, 50.0);
    let new_len = ((samples.len() as f64) / factor).round().max(1.0) as usize;
    let cutoff = (1.0 / factor).min(1.0);
    const HALF_TAPS: isize = 12;
    let half_f = HALF_TAPS as f64;
    let n_isize = samples.len() as isize;
    let mut out = vec![0.0_f32; new_len];

    for (i, dst) in out.iter_mut().enumerate() {
        let pos = (i as f64) * factor;
        let center = pos.floor() as isize;
        let mut acc = 0.0_f64;
        let mut w_sum = 0.0_f64;
        for k in (center - HALF_TAPS + 1)..=(center + HALF_TAPS) {
            let d = pos - (k as f64);
            let u = d / half_f;
            if u.abs() >= 1.0 {
                continue;
            }
            let win = 0.42 + 0.5 * (PI * u).cos() + 0.08 * (2.0 * PI * u).cos();
            let xd = PI * cutoff * d;
            let sinc = if xd.abs() < 1e-12 {
                cutoff
            } else {
                cutoff * xd.sin() / xd
            };
            let w = win * sinc;
            let idx = k.clamp(0, n_isize - 1) as usize;
            acc += f64::from(samples[idx]) * w;
            w_sum += w;
        }
        *dst = if w_sum.abs() > 1e-12 {
            (acc / w_sum) as f32
        } else {
            samples[center.clamp(0, n_isize - 1) as usize]
        };
    }
    out
}

/// Repairs a short damaged audio region (up to 128 samples) using Audacity's verified LSAR
/// `InterpolateAudio` algorithm (`Repair.cpp`).
pub fn repair_selection(full_buffer: &mut [f32], bad_start: usize, bad_len: usize) {
    if bad_len == 0 || bad_len > 128 || bad_start + bad_len > full_buffer.len() {
        return;
    }
    let ctx_before = (bad_len * 3).min(bad_start);
    let ctx_after = (bad_len * 3).min(full_buffer.len() - (bad_start + bad_len));
    let win_start = bad_start - ctx_before;
    let win_end = bad_start + bad_len + ctx_after;
    let mut window = full_buffer[win_start..win_end].to_vec();
    interpolate_audio(&mut window, ctx_before, bad_len);
    full_buffer[bad_start..bad_start + bad_len]
        .copy_from_slice(&window[ctx_before..ctx_before + bad_len]);
}

/// Stock Audacity Tremolo effect (`plug-ins/tremolo.ny` — Sine shifted -90° so 0° starts at trough).
pub fn tremolo(
    samples: &[f32],
    sample_rate: f64,
    freq_hz: f64,
    wetness_pct: f64,
    phase_deg: f64,
) -> Vec<f32> {
    let level = (wetness_pct / 200.0).clamp(0.0, 0.5);
    let phase0 = (phase_deg - 90.0) * PI / 180.0;
    samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let t = (i as f64) / sample_rate;
            let gain = (1.0 - level) + level * (2.0 * PI * freq_hz * t + phase0).sin();
            (f64::from(s) * gain) as f32
        })
        .collect()
}

/// Stock Audacity Noise Gate effect (`plug-ins/noisegate.ny`).
pub fn noise_gate(
    samples: &[f32],
    sample_rate: f64,
    threshold_db: f64,
    level_reduction_db: f64,
    attack_ms: f64,
    hold_ms: f64,
    release_ms: f64,
) -> Vec<f32> {
    let thresh = db_to_linear(threshold_db);
    let floor_gain = db_to_linear(level_reduction_db.min(0.0));
    let att_step = 1.0 / ((attack_ms.max(0.5) * 0.001 * sample_rate).max(1.0));
    let rel_step = 1.0 / ((release_ms.max(0.5) * 0.001 * sample_rate).max(1.0));
    let hold_samples = (hold_ms.max(0.0) * 0.001 * sample_rate).round() as usize;

    let mut gate_gain = floor_gain;
    let mut hold_ctr = 0_usize;
    let mut out = Vec::with_capacity(samples.len());
    for &s in samples {
        let lvl = f64::from(s.abs());
        if lvl >= thresh {
            hold_ctr = hold_samples;
            gate_gain = (gate_gain + att_step).min(1.0);
        } else if hold_ctr > 0 {
            hold_ctr -= 1;
            gate_gain = (gate_gain + att_step).min(1.0);
        } else {
            gate_gain = (gate_gain - rel_step).max(floor_gain);
        }
        out.push((f64::from(s) * gate_gain) as f32);
    }
    out
}

/// Stock Audacity Notch Filter (`plug-ins/notch.ny` + `nyquist/dspprims.lsp`: `alpha = sin(w) * sinh(0.5 / q)`).
pub fn notch_filter(samples: &[f32], sample_rate: f64, freq_hz: f64, q: f64) -> Vec<f32> {
    let w0 = 2.0 * PI * freq_hz.clamp(0.1, sample_rate * 0.499) / sample_rate;
    let cw = w0.cos();
    let alpha = w0.sin() * (0.5 / q.max(0.1)).sinh();
    let a0 = 1.0 + alpha;
    let b0 = 1.0 / a0;
    let b1 = (-2.0 * cw) / a0;
    let b2 = 1.0 / a0;
    let a1 = (-2.0 * cw) / a0;
    let a2 = (1.0 - alpha) / a0;

    let (mut z1, mut z2) = (0.0_f64, 0.0_f64);
    let mut out = Vec::with_capacity(samples.len());
    for &s in samples {
        let x = f64::from(s);
        let w = x - a1 * z1 - a2 * z2;
        let y = b0 * w + b1 * z1 + b2 * z2;
        z2 = z1;
        z1 = w;
        out.push(y as f32);
    }
    out
}

/// Stock Audacity Studio Fade Out (`plug-ins/StudioFadeOut.ny` — musical S-curve raised-cosine fade).
pub fn studio_fade_out(samples: &mut [f32]) {
    let n = samples.len();
    if n == 0 {
        return;
    }
    for (i, s) in samples.iter_mut().enumerate() {
        let frac = (i as f64) / (n as f64);
        let gain = 0.5 * (1.0 + (PI * frac).cos());
        *s = (f64::from(*s) * gain) as f32;
    }
}

/// Generates ITU-T DTMF keypad tone sequence matching `libraries/lib-builtin-effects/DtmfBase.cpp` verbatim.
pub fn generate_dtmf(
    sequence: &str,
    sample_rate: f64,
    duration_sec: f64,
    duty_cycle: f64,
    amplitude: f64,
) -> Vec<f32> {
    const K_FADE_IN_OUT: f64 = 250.0;
    let chars: Vec<char> = sequence
        .chars()
        .filter(|c| matches!(c, '0'..='9' | 'A'..='D' | 'a'..='z' | '*' | '#'))
        .collect();
    let total_samples = (duration_sec.max(0.0) * sample_rate + 0.5).floor() as usize;
    if chars.is_empty() || total_samples == 0 {
        return vec![0.0_f32; total_samples];
    }

    let n_tones = chars.len();
    let duty = duty_cycle.clamp(0.0, 1.0);
    let (tone_sec, sil_sec) = if n_tones == 1 {
        (duration_sec, 0.0)
    } else {
        let slot = duration_sec / ((n_tones as f64) + duty - 1.0);
        (slot * duty, slot * (1.0 - duty))
    };

    let mut num_samples_tone = (tone_sec * sample_rate).floor() as usize;
    let mut num_samples_silence = (sil_sec * sample_rate).floor() as usize;
    let mut diff = total_samples
        .saturating_sub(n_tones * num_samples_tone)
        .saturating_sub((n_tones - 1) * num_samples_silence);
    while n_tones > 1 && diff > 2 * n_tones - 1 {
        num_samples_tone += diff / n_tones;
        num_samples_silence += diff / (n_tones - 1);
        diff = total_samples
            .saturating_sub(n_tones * num_samples_tone)
            .saturating_sub((n_tones - 1) * num_samples_silence);
    }

    let mut out = vec![0.0_f32; total_samples];
    let mut pos = 0_usize;
    let mut is_tone = false;
    let mut seq_idx = 0_usize;
    let mut diff_rem = diff as isize;

    while pos < total_samples {
        is_tone = !is_tone;
        let extra = if diff_rem > 0 { 1 } else { 0 };
        diff_rem -= 1;

        if is_tone {
            let block_len = (num_samples_tone + extra).min(total_samples - pos);
            let ch = chars[seq_idx.min(n_tones - 1)];
            seq_idx += 1;
            let f1: f64 = match ch {
                '1' | '2' | '3' | 'A' | 'a'..='f' => 697.0,
                '4' | '5' | '6' | 'B' | 'g'..='o' => 770.0,
                '7' | '8' | '9' | 'C' | 'p'..='z' => 852.0,
                '*' | '0' | '#' | 'D' => 941.0,
                _ => 0.0,
            };
            let f2: f64 = match ch {
                '1' | '4' | '7' | '*' | 'g'..='i' | 'p'..='s' => 1209.0,
                '2' | '5' | '8' | '0' | 'a'..='c' | 'j'..='l' | 't'..='v' => 1336.0,
                '3' | '6' | '9' | '#' | 'd'..='f' | 'm'..='o' | 'w'..='z' => 1477.0,
                'A' | 'B' | 'C' | 'D' => 1633.0,
                _ => 0.0,
            };
            let a = (2.0 * PI / sample_rate) * f1;
            let b = (2.0 * PI / sample_rate) * f2;
            let slice = &mut out[pos..pos + block_len];
            for (i, slot) in slice.iter_mut().enumerate() {
                *slot =
                    (amplitude * 0.5 * ((a * (i as f64)).sin() + (b * (i as f64)).sin())) as f32;
            }
            // Linear 4ms (1/250 s) fade-in & fade-out matching DtmfBase::MakeDtmfTone
            let fade_a = (block_len as f64).min(sample_rate / K_FADE_IN_OUT);
            let fade_n = fade_a.ceil() as usize;
            for (i, slot) in slice.iter_mut().enumerate().take(fade_n.min(block_len)) {
                if (i as f64) < fade_a {
                    *slot = (f64::from(*slot) * ((i as f64) / fade_a)) as f32;
                }
            }
            let offset = block_len.saturating_sub(fade_a as usize);
            for i in 0..fade_n {
                if (i as f64) < fade_a && offset + i < block_len {
                    slice[offset + i] =
                        (f64::from(slice[offset + i]) * (1.0 - (i as f64) / fade_a)) as f32;
                }
            }
            pos += block_len;
        } else {
            let block_len = (num_samples_silence + extra).min(total_samples - pos);
            pos += block_len;
        }
    }
    out
}

/// Finds clipped sample runs (`|x| >= 1.0`) matching `FindClippingBase.cpp`.
pub fn find_clipping(
    samples: &[f32],
    start_threshold: usize,
    stop_threshold: usize,
) -> Vec<(usize, usize)> {
    let mut regions = Vec::new();
    let mut in_clip = false;
    let mut clip_start = 0_usize;
    let mut clip_count = 0_usize;
    let mut ok_count = 0_usize;
    let mut last_clip = 0_usize;

    for (i, &s) in samples.iter().enumerate() {
        if s.abs() >= 1.0 {
            ok_count = 0;
            if !in_clip {
                if clip_count == 0 {
                    clip_start = i;
                }
                clip_count += 1;
                if clip_count >= start_threshold.max(1) {
                    in_clip = true;
                }
            }
            last_clip = i;
        } else if in_clip {
            ok_count += 1;
            if ok_count >= stop_threshold.max(1) {
                regions.push((clip_start, last_clip + 1));
                in_clip = false;
                clip_count = 0;
                ok_count = 0;
            }
        } else {
            clip_count = 0;
        }
    }
    if in_clip {
        regions.push((clip_start, last_clip + 1));
    }
    regions
}

/// Measures average RMS level in dBFS (`ContrastBase.cpp`).
pub fn measure_contrast_rms_db(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return -120.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum_sq / (samples.len() as f64)).sqrt();
    if rms > 1e-12 {
        20.0 * rms.log10()
    } else {
        -120.0
    }
}
