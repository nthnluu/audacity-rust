//! Built-in Audacity audio generators: Silence, Tone, Chirp, and White/Pink/Brownian Noise.

use std::f64::consts::PI;

/// Tone oscillator waveforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform {
    Sine,
    Square,
    Sawtooth,
    Triangle,
}

/// Noise generator spectral colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseKind {
    White,
    Pink,
    Brownian,
}

/// Generates `num_samples` of digital silence.
pub fn generate_silence(num_samples: usize) -> Vec<f32> {
    vec![0.0_f32; num_samples]
}

/// Generates a periodic waveform matching Audacity 3.7.9 `ToneGenBase.cpp` (`Sine`, `Square`, `Sawtooth`, `Triangle`).
pub fn generate_tone(
    waveform: Waveform,
    freq_hz: f64,
    amplitude: f64,
    sample_rate: f64,
    num_samples: usize,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; num_samples];
    for (i, dst) in out.iter_mut().enumerate() {
        let cycles = freq_hz * (i as f64) / sample_rate;
        let phase = cycles.fract();
        let v = match waveform {
            Waveform::Sine => (2.0 * PI * cycles).sin(),
            Waveform::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Sawtooth => 2.0 * (cycles + 0.5).fract() - 1.0,
            Waveform::Triangle => {
                if phase < 0.25 {
                    phase * 4.0
                } else if phase > 0.75 {
                    (phase - 1.0) * 4.0
                } else {
                    (0.5 - phase) * 4.0
                }
            }
        };
        *dst = (amplitude * v) as f32;
    }
    out
}

/// Generates a linear frequency sweep (Chirp) from `f_start` to `f_end`.
pub fn generate_chirp(
    f_start: f64,
    f_end: f64,
    amp_start: f64,
    amp_end: f64,
    sample_rate: f64,
    num_samples: usize,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; num_samples];
    if num_samples == 0 {
        return out;
    }
    let dur = (num_samples as f64) / sample_rate;
    let mut phase = 0.0_f64;
    for (i, dst) in out.iter_mut().enumerate() {
        let frac = (i as f64) / (num_samples as f64);
        let f = f_start + (f_end - f_start) * frac;
        let amp = amp_start + (amp_end - amp_start) * frac;
        *dst = (amp * phase.sin()) as f32;
        let _ = dur;
        phase += 2.0 * PI * f / sample_rate;
    }
    out
}

/// Generates deterministic White, Pink (Paul Kellet filter), or Brownian noise.
pub fn generate_noise(kind: NoiseKind, amplitude: f32, num_samples: usize, seed: u64) -> Vec<f32> {
    let mut out = vec![0.0_f32; num_samples];
    let mut state = seed.wrapping_add(1);
    let mut next_white = || -> f32 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let u = ((state >> 40) as f32) / ((1_u32 << 24) as f32);
        u * 2.0 - 1.0
    };

    match kind {
        NoiseKind::White => {
            for dst in &mut out {
                *dst = next_white() * amplitude;
            }
        }
        NoiseKind::Pink => {
            let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) =
                (0.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            for dst in &mut out {
                let w = next_white();
                b0 = 0.99886 * b0 + w * 0.055_517_9;
                b1 = 0.99332 * b1 + w * 0.075_075_9;
                b2 = 0.96900 * b2 + w * 0.153_852;
                b3 = 0.86650 * b3 + w * 0.310_485_6;
                b4 = 0.55000 * b4 + w * 0.532_952_2;
                b5 = -0.7616 * b5 - w * 0.016_898_0;
                let pink = b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362;
                b6 = w * 0.115_926;
                *dst = (pink * 0.11 * amplitude).clamp(-1.0, 1.0);
            }
        }
        NoiseKind::Brownian => {
            let mut last = 0.0_f32;
            for dst in &mut out {
                let w = next_white();
                last = (last + 0.02 * w) / 1.02;
                *dst = (last * 3.5 * amplitude).clamp(-1.0, 1.0);
            }
        }
    }
    out
}
