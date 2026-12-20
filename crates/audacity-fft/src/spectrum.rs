//! Power spectrum (dB) and Tolonen-Karjalainen enhanced autocorrelation computation.
//!
//! Ported from `libraries/lib-fft/Spectrum.cpp`.

use crate::fft::{power_spectrum, real_fft, window_func, WindowFunc};

/// Computes an averaged power spectrum (dB) or enhanced autocorrelation of `data`.
///
/// Writes `window_size / 2` bins into `output` and returns `false` if `data.len() < window_size`.
pub fn compute_spectrum(
    data: &[f32],
    window_size: usize,
    output: &mut [f32],
    autocorrelation: bool,
    wf: WindowFunc,
) -> bool {
    let width = data.len();
    if width < window_size {
        return false;
    }

    let half = window_size / 2;
    assert!(output.len() >= half);

    let mut processed = vec![0.0_f32; window_size];
    let mut input = vec![0.0_f32; window_size];
    let mut out = vec![0.0_f32; window_size];
    let mut out2 = vec![0.0_f32; window_size];

    let mut start = 0_usize;
    let mut windows = 0_u32;
    while start + window_size <= width {
        input.copy_from_slice(&data[start..start + window_size]);
        window_func(wf, &mut input);

        if autocorrelation {
            real_fft(&input, &mut out, &mut out2);
            for i in 0..window_size {
                input[i] = out[i] * out[i] + out2[i] * out2[i];
            }
            for x in &mut input {
                *x = x.powf(1.0_f32 / 3.0_f32);
            }
            real_fft(&input, &mut out, &mut out2);
        } else {
            power_spectrum(&input, &mut out);
        }

        for i in 0..half {
            processed[i] += out[i];
        }

        start += half;
        windows += 1;
    }

    if autocorrelation {
        for i in 0..half {
            if processed[i] < 0.0 {
                processed[i] = 0.0;
            }
            out[i] = processed[i];
            if i.is_multiple_of(2) {
                processed[i] -= out[i / 2];
            } else {
                processed[i] -= (out[i / 2] + out[i / 2 + 1]) / 2.0;
            }
            if processed[i] < 0.0 {
                processed[i] = 0.0;
            }
        }

        let scale = (window_size / 4) as f32;
        for i in 0..half {
            input[i] = processed[i] / scale;
        }
        for i in 0..half {
            processed[half - 1 - i] = input[i];
        }
    } else {
        let ws = window_size as f32;
        let win_f = windows as f32;
        for p in processed.iter_mut().take(half) {
            let temp = *p / ws / win_f;
            if temp > 0.0 {
                *p = (10.0 * f64::from(temp).log10()) as f32;
            } else {
                *p = 0.0;
            }
        }
    }

    output[..half].copy_from_slice(&processed[..half]);
    true
}
