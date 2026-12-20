//! Real-valued in-place FFT and inverse FFT (Philip Van Baren's `RealFFTf`).
//!
//! Ported from `libraries/lib-fft/RealFFTf.cpp`.

use std::f64::consts::PI;

/// Precomputed bit-reversal and twiddle-factor tables for a real FFT of length `2 * points`.
#[derive(Debug, Clone)]
pub struct FftParam {
    pub bit_reversed: Vec<usize>,
    pub sin_table: Vec<f32>,
    pub points: usize,
}

impl FftParam {
    /// Initializes twiddle and bit-reversal tables for an FFT of power-of-two length `fft_len`.
    pub fn new(fft_len: usize) -> Self {
        assert!(fft_len >= 2 && fft_len.is_power_of_two());
        let points = fft_len / 2;
        let mut bit_reversed = vec![0_usize; points];
        let mut sin_table = vec![0.0_f32; 2 * points];

        for (i, slot) in bit_reversed.iter_mut().enumerate() {
            let mut temp = 0_usize;
            let mut mask = points / 2;
            while mask > 0 {
                temp = (temp >> 1) + if (i & mask) != 0 { points } else { 0 };
                mask >>= 1;
            }
            *slot = temp;
        }

        for (i, &br) in bit_reversed.iter().enumerate() {
            let angle = 2.0 * PI * (i as f64) / ((2 * points) as f64);
            sin_table[br] = (-angle.sin()) as f32;
            sin_table[br + 1] = (-angle.cos()) as f32;
        }

        Self {
            bit_reversed,
            sin_table,
            points,
        }
    }
}

/// Forward real-input FFT in place (output is bit-reversed; `buffer[0]` = DC, `buffer[1]` = Fs/2).
pub fn real_fftf(buffer: &mut [f32], h: &FftParam) {
    let total = h.points * 2;
    assert_eq!(buffer.len(), total);

    let mut butterflies_per_group = h.points / 2;

    while butterflies_per_group > 0 {
        let mut a = 0_usize;
        let mut b = butterflies_per_group * 2;
        let mut s_idx = 0_usize;

        while a < total {
            let sin = h.sin_table[s_idx];
            let cos = h.sin_table[s_idx + 1];
            let end2 = b;
            while a < end2 {
                let v1 = buffer[b] * cos + buffer[b + 1] * sin;
                let v2 = buffer[b] * sin - buffer[b + 1] * cos;
                let b0 = buffer[a] + v1;
                buffer[b] = b0;
                buffer[a] = b0 - 2.0 * v1;
                a += 1;
                b += 1;
                let b1 = buffer[a] - v2;
                buffer[b] = b1;
                buffer[a] = b1 + 2.0 * v2;
                a += 1;
                b += 1;
            }
            a = b;
            b += butterflies_per_group * 2;
            s_idx += 2;
        }
        butterflies_per_group >>= 1;
    }

    // Massage output for a real input sequence.
    let mut br1_idx = 1_usize;
    let mut br2_idx = h.points - 1;
    while br1_idx < br2_idx {
        let br1 = h.bit_reversed[br1_idx];
        let br2 = h.bit_reversed[br2_idx];
        let sin = h.sin_table[br1];
        let cos = h.sin_table[br1 + 1];

        let hr_minus = buffer[br1] - buffer[br2];
        let hr_plus = hr_minus + buffer[br2] * 2.0;
        let hi_minus = buffer[br1 + 1] - buffer[br2 + 1];
        let hi_plus = hi_minus + buffer[br2 + 1] * 2.0;

        let v1 = sin * hr_minus - cos * hi_plus;
        let v2 = cos * hr_minus + sin * hi_plus;

        let a0 = (hr_plus + v1) * 0.5;
        buffer[br1] = a0;
        buffer[br2] = a0 - v1;
        let a1 = (hi_minus + v2) * 0.5;
        buffer[br1 + 1] = a1;
        buffer[br2 + 1] = a1 - hi_minus;

        br1_idx += 1;
        br2_idx -= 1;
    }

    // Center bin: conjugate
    let center = h.bit_reversed[br1_idx] + 1;
    buffer[center] = -buffer[center];

    // DC and Fs/2 bins
    let v1 = buffer[0] - buffer[1];
    buffer[0] += buffer[1];
    buffer[1] = v1;
}

/// Inverse real-output FFT in place (output is bit-reversed; call `reorder_to_time`).
pub fn inverse_real_fftf(buffer: &mut [f32], h: &FftParam) {
    let total = h.points * 2;
    assert_eq!(buffer.len(), total);

    let mut a = 2_usize;
    let mut b = total - 2;
    let mut br1_idx = 1_usize;

    while a < b {
        let br1 = h.bit_reversed[br1_idx];
        let sin = h.sin_table[br1];
        let cos = h.sin_table[br1 + 1];

        let hr_minus = buffer[a] - buffer[b];
        let hr_plus = hr_minus + buffer[b] * 2.0;
        let hi_minus = buffer[a + 1] - buffer[b + 1];
        let hi_plus = hi_minus + buffer[b + 1] * 2.0;

        let v1 = sin * hr_minus + cos * hi_plus;
        let v2 = cos * hr_minus - sin * hi_plus;

        let a0 = (hr_plus + v1) * 0.5;
        buffer[a] = a0;
        buffer[b] = a0 - v1;
        let a1 = (hi_minus - v2) * 0.5;
        buffer[a + 1] = a1;
        buffer[b + 1] = a1 - hi_minus;

        a += 2;
        b -= 2;
        br1_idx += 1;
    }

    // Center bin: conjugate
    buffer[a + 1] = -buffer[a + 1];

    // DC and Fs/2 bins
    let v1 = 0.5 * (buffer[0] + buffer[1]);
    let v2 = 0.5 * (buffer[0] - buffer[1]);
    buffer[0] = v1;
    buffer[1] = v2;

    let mut butterflies_per_group = h.points / 2;
    while butterflies_per_group > 0 {
        let mut a = 0_usize;
        let mut b = butterflies_per_group * 2;
        let mut s_idx = 0_usize;

        while a < total {
            let sin = h.sin_table[s_idx];
            let cos = h.sin_table[s_idx + 1];
            s_idx += 2;
            let end2 = b;
            while a < end2 {
                let v1 = buffer[b] * cos - buffer[b + 1] * sin;
                let v2 = buffer[b] * sin + buffer[b + 1] * cos;
                let b0 = (buffer[a] + v1) * 0.5;
                buffer[b] = b0;
                buffer[a] = b0 - v1;
                a += 1;
                b += 1;
                let b1 = (buffer[a] + v2) * 0.5;
                buffer[b] = b1;
                buffer[a] = b1 - v2;
                a += 1;
                b += 1;
            }
            a = b;
            b += butterflies_per_group * 2;
        }
        butterflies_per_group >>= 1;
    }
}

/// Unpacks bit-reversed output of `real_fftf` into ordered `(real_out, imag_out)` of length `points + 1`.
pub fn reorder_to_freq(h: &FftParam, buffer: &[f32], real_out: &mut [f32], imag_out: &mut [f32]) {
    for i in 1..h.points {
        let br = h.bit_reversed[i];
        real_out[i] = buffer[br];
        imag_out[i] = buffer[br + 1];
    }
    real_out[0] = buffer[0];
    imag_out[0] = 0.0;
    real_out[h.points] = buffer[1];
    imag_out[h.points] = 0.0;
}

/// Unpacks bit-reversed output of `inverse_real_fftf` into ordered time-domain samples of length `2 * points`.
pub fn reorder_to_time(h: &FftParam, buffer: &[f32], time_out: &mut [f32]) {
    for (i, &br) in h.bit_reversed.iter().enumerate() {
        time_out[i * 2] = buffer[br];
        time_out[i * 2 + 1] = buffer[br + 1];
    }
}
