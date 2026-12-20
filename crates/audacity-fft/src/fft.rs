//! Complex/Real FFT, PowerSpectrum, and all 10 Audacity window functions & derivatives.
//!
//! Ported from `libraries/lib-fft/FFT.cpp`.

use std::f64::consts::PI;

use crate::real_fftf::{inverse_real_fftf, real_fftf, reorder_to_time, FftParam};

/// Window functions matching Audacity's `eWindowFunctions`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowFunc {
    Rectangular = 0,
    Bartlett = 1,
    Hamming = 2,
    Hann = 3,
    Blackman = 4,
    BlackmanHarris = 5,
    Welch = 6,
    Gaussian25 = 7,
    Gaussian35 = 8,
    Gaussian45 = 9,
}

impl WindowFunc {
    pub const COUNT: usize = 10;

    pub const fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Rectangular),
            1 => Some(Self::Bartlett),
            2 => Some(Self::Hamming),
            3 => Some(Self::Hann),
            4 => Some(Self::Blackman),
            5 => Some(Self::BlackmanHarris),
            6 => Some(Self::Welch),
            7 => Some(Self::Gaussian25),
            8 => Some(Self::Gaussian35),
            9 => Some(Self::Gaussian45),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Rectangular => "Rectangular",
            Self::Bartlett => "Bartlett",
            Self::Hamming => "Hamming",
            Self::Hann => "Hann",
            Self::Blackman => "Blackman",
            Self::BlackmanHarris => "Blackman-Harris",
            Self::Welch => "Welch",
            Self::Gaussian25 => "Gaussian(a=2.5)",
            Self::Gaussian35 => "Gaussian(a=3.5)",
            Self::Gaussian45 => "Gaussian(a=4.5)",
        }
    }
}

fn reverse_bits(mut index: usize, num_bits: u32) -> usize {
    let mut rev = 0_usize;
    for _ in 0..num_bits {
        rev = (rev << 1) | (index & 1);
        index >>= 1;
    }
    rev
}

/// Complex radix-2 FFT / IFFT matching Audacity's `FFT(...)`.
pub fn complex_fft(
    inverse: bool,
    real_in: &[f32],
    imag_in: Option<&[f32]>,
    real_out: &mut [f32],
    imag_out: &mut [f32],
) {
    let n = real_in.len();
    assert!(n >= 2 && n.is_power_of_two(), "{n} is not a power of two");
    assert_eq!(real_out.len(), n);
    assert_eq!(imag_out.len(), n);
    if let Some(im) = imag_in {
        assert_eq!(im.len(), n);
    }

    let angle_numerator = if inverse { 2.0 * PI } else { -2.0 * PI };
    let num_bits = n.trailing_zeros();

    for i in 0..n {
        let j = reverse_bits(i, num_bits);
        real_out[j] = real_in[i];
        imag_out[j] = imag_in.map_or(0.0, |im| im[i]);
    }

    let mut block_end = 1_usize;
    let mut block_size = 2_usize;
    while block_size <= n {
        let delta_angle = angle_numerator / (block_size as f64);
        let sm2 = (-2.0 * delta_angle).sin();
        let sm1 = (-delta_angle).sin();
        let cm2 = (-2.0 * delta_angle).cos();
        let cm1 = (-delta_angle).cos();
        let w = 2.0 * cm1;

        let mut i = 0;
        while i < n {
            let mut ar2 = cm2;
            let mut ar1 = cm1;
            let mut ai2 = sm2;
            let mut ai1 = sm1;

            for offset in 0..block_end {
                let j = i + offset;
                let ar0 = w * ar1 - ar2;
                ar2 = ar1;
                ar1 = ar0;

                let ai0 = w * ai1 - ai2;
                ai2 = ai1;
                ai1 = ai0;

                let k = j + block_end;
                let rk = f64::from(real_out[k]);
                let ik = f64::from(imag_out[k]);
                let tr = ar0 * rk - ai0 * ik;
                let ti = ar0 * ik + ai0 * rk;

                let rj = f64::from(real_out[j]);
                let ij = f64::from(imag_out[j]);
                real_out[k] = (rj - tr) as f32;
                imag_out[k] = (ij - ti) as f32;
                real_out[j] = (rj + tr) as f32;
                imag_out[j] = (ij + ti) as f32;
            }
            i += block_size;
        }
        block_end = block_size;
        block_size <<= 1;
    }

    if inverse {
        let denom = n as f32;
        for (r, im) in real_out.iter_mut().zip(imag_out.iter_mut()) {
            *r /= denom;
            *im /= denom;
        }
    }
}

/// Computes the conjugate-symmetric full FFT of a real signal (length `n`, power of two).
pub fn real_fft(real_in: &[f32], real_out: &mut [f32], imag_out: &mut [f32]) {
    let n = real_in.len();
    assert!(n >= 2 && n.is_power_of_two());
    assert_eq!(real_out.len(), n);
    assert_eq!(imag_out.len(), n);

    let h = FftParam::new(n);
    let mut buf = real_in.to_vec();
    real_fftf(&mut buf, &h);

    for i in 1..(n / 2) {
        let br = h.bit_reversed[i];
        real_out[i] = buf[br];
        imag_out[i] = buf[br + 1];
    }
    real_out[0] = buf[0];
    real_out[n / 2] = buf[1];
    imag_out[0] = 0.0;
    imag_out[n / 2] = 0.0;

    for i in (n / 2 + 1)..n {
        real_out[i] = real_out[n - i];
        imag_out[i] = -imag_out[n - i];
    }
}

/// Computes the inverse real FFT from conjugate-symmetric half-spectrum `(real_in[0..=n/2], imag_in)`.
pub fn inverse_real_fft(n: usize, real_in: &[f32], imag_in: Option<&[f32]>, real_out: &mut [f32]) {
    assert!(n >= 2 && n.is_power_of_two());
    assert!(real_in.len() > n / 2);
    assert_eq!(real_out.len(), n);

    let h = FftParam::new(n);
    let mut buf = vec![0.0_f32; n];
    for i in 0..(n / 2) {
        buf[2 * i] = real_in[i];
        buf[2 * i + 1] = imag_in.map_or(0.0, |im| im[i]);
    }
    buf[1] = real_in[n / 2];

    inverse_real_fftf(&mut buf, &h);
    reorder_to_time(&h, &buf, real_out);
}

/// Computes the unnormalized power spectrum (`re^2 + im^2`) of length `n / 2 + 1`.
pub fn power_spectrum(input: &[f32], output: &mut [f32]) {
    let n = input.len();
    assert!(n >= 2 && n.is_power_of_two());
    assert!(output.len() > n / 2);

    let h = FftParam::new(n);
    let mut buf = input.to_vec();
    real_fftf(&mut buf, &h);

    for i in 1..(n / 2) {
        let br = h.bit_reversed[i];
        let re = buf[br];
        let im = buf[br + 1];
        output[i] = re * re + im * im;
    }
    output[0] = buf[0] * buf[0];
    output[n / 2] = buf[1] * buf[1];
}

/// Applies `NewWindowFunc` in place.
pub fn new_window_func(func: WindowFunc, extra_sample: bool, data: &mut [f32]) {
    let mut n = data.len();
    if extra_sample {
        assert!(n > 0);
        n -= 1;
    }
    assert!(n > 0);

    match func {
        WindowFunc::Rectangular => {}
        WindowFunc::Bartlett => {
            let n_pairs = (n - 1) / 2;
            let denom = (n as f32) / 2.0;
            data[0] = 0.0;
            for ii in 1..=n_pairs {
                let value = (ii as f32) / denom;
                data[ii] *= value;
                data[n - ii] *= value;
            }
        }
        WindowFunc::Hamming => {
            let mult = 2.0 * PI / (n as f64);
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let w = 0.54 - 0.46 * ((ii as f64) * mult).cos();
                *sample = (f64::from(*sample) * w) as f32;
            }
        }
        WindowFunc::Hann => {
            let mult = 2.0 * PI / (n as f64);
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let w = 0.5 - 0.5 * ((ii as f64) * mult).cos();
                *sample = (f64::from(*sample) * w) as f32;
            }
        }
        WindowFunc::Blackman => {
            let mult = 2.0 * PI / (n as f64);
            let mult2 = 2.0 * mult;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let x = ii as f64;
                let w = 0.42 - 0.5 * (x * mult).cos() + 0.08 * (x * mult2).cos();
                *sample = (f64::from(*sample) * w) as f32;
            }
        }
        WindowFunc::BlackmanHarris => {
            let mult = 2.0 * PI / (n as f64);
            let mult2 = 2.0 * mult;
            let mult3 = 3.0 * mult;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let x = ii as f64;
                let w = 0.35875 - 0.48829 * (x * mult).cos() + 0.14128 * (x * mult2).cos()
                    - 0.01168 * (x * mult3).cos();
                *sample = (f64::from(*sample) * w) as f32;
            }
        }
        WindowFunc::Welch => {
            let nf = n as f32;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let i_over_n = (ii as f32) / nf;
                *sample *= 4.0 * i_over_n * (1.0 - i_over_n);
            }
        }
        WindowFunc::Gaussian25 | WindowFunc::Gaussian35 | WindowFunc::Gaussian45 => {
            let a = match func {
                WindowFunc::Gaussian25 => -2.0 * 2.5 * 2.5,
                WindowFunc::Gaussian35 => -2.0 * 3.5 * 3.5,
                WindowFunc::Gaussian45 => -2.0 * 4.5 * 4.5,
                _ => unreachable!(),
            };
            let nf = n as f32;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let i_over_n = (ii as f32) / nf;
                let arg = f64::from(i_over_n * i_over_n) - f64::from(i_over_n);
                let w = (a * (0.25 + arg)).exp();
                *sample = (f64::from(*sample) * w) as f32;
            }
        }
    }

    if extra_sample && func != WindowFunc::Rectangular {
        let value = match func {
            WindowFunc::Hamming => 0.08,
            WindowFunc::Gaussian25 => (-2.0 * 2.5 * 2.5 * 0.25_f64).exp(),
            WindowFunc::Gaussian35 => (-2.0 * 3.5 * 3.5 * 0.25_f64).exp(),
            WindowFunc::Gaussian45 => (-2.0 * 4.5 * 4.5 * 0.25_f64).exp(),
            _ => 0.0,
        };
        data[n] = (f64::from(data[n]) * value) as f32;
    }
}

/// Legacy `WindowFunc` compatibility wrapper matching Audacity's `WindowFunc(...)`.
pub fn window_func(func: WindowFunc, data: &mut [f32]) {
    let extra_sample = matches!(
        func,
        WindowFunc::Hamming | WindowFunc::Hann | WindowFunc::Blackman | WindowFunc::BlackmanHarris
    );
    new_window_func(func, extra_sample, data);
}

/// Applies `DerivativeOfWindowFunc` in place.
pub fn derivative_of_window_func(func: WindowFunc, extra_sample: bool, data: &mut [f32]) {
    let mut n = data.len();
    if func == WindowFunc::Rectangular {
        assert!(n > 0);
        n -= 1;
        for sample in data.iter_mut().take(n).skip(1) {
            *sample = 0.0;
        }
        data[n] *= -1.0;
        return;
    }

    if extra_sample {
        assert!(n > 0);
        n -= 1;
    }
    assert!(n > 0);

    match func {
        WindowFunc::Rectangular => unreachable!(),
        WindowFunc::Bartlett => {
            let n_pairs = (n - 1) / 2;
            let value = 2.0 / (n as f32);
            data[0] *= value / 2.0;
            for ii in 1..=n_pairs {
                data[ii] *= value;
                data[n - ii] *= -value;
            }
            if n.is_multiple_of(2) {
                data[n / 2] = 0.0;
            }
            if extra_sample {
                data[n] *= -value / 2.0;
            } else {
                data[n - 1] *= 0.5;
            }
        }
        WindowFunc::Hamming => {
            let mult = 2.0 * PI / (n as f64);
            let coeff0 = 0.54;
            let coeff1 = -0.46 * mult;
            data[0] = (f64::from(data[0]) * coeff0) as f32;
            if !extra_sample {
                n -= 1;
            }
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let w = -coeff1 * ((ii as f64) * mult).sin();
                *sample = (f64::from(*sample) * w) as f32;
            }
            if extra_sample {
                data[n] = (f64::from(data[n]) * -coeff0) as f32;
            } else {
                let w = -coeff0 - coeff1 * ((n as f64) * mult).sin();
                data[n] = (f64::from(data[n]) * w) as f32;
            }
        }
        WindowFunc::Hann => {
            let mult = 2.0 * PI / (n as f64);
            let coeff1 = -0.5 * mult;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let w = -coeff1 * ((ii as f64) * mult).sin();
                *sample = (f64::from(*sample) * w) as f32;
            }
            if extra_sample {
                data[n] = 0.0;
            }
        }
        WindowFunc::Blackman => {
            let mult = 2.0 * PI / (n as f64);
            let mult2 = 2.0 * mult;
            let coeff1 = -0.5 * mult;
            let coeff2 = 0.08 * mult2;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let x = ii as f64;
                let w = -coeff1 * (x * mult).sin() - coeff2 * (x * mult2).sin();
                *sample = (f64::from(*sample) * w) as f32;
            }
            if extra_sample {
                data[n] = 0.0;
            }
        }
        WindowFunc::BlackmanHarris => {
            let mult = 2.0 * PI / (n as f64);
            let mult2 = 2.0 * mult;
            let mult3 = 3.0 * mult;
            let coeff1 = -0.48829 * mult;
            let coeff2 = 0.14128 * mult2;
            let coeff3 = -0.01168 * mult3;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let x = ii as f64;
                let w = -coeff1 * (x * mult).sin()
                    - coeff2 * (x * mult2).sin()
                    - coeff3 * (x * mult3).sin();
                *sample = (f64::from(*sample) * w) as f32;
            }
            if extra_sample {
                data[n] = 0.0;
            }
        }
        WindowFunc::Welch => {
            let nf = n as f32;
            let nn = (n * n) as f32;
            for (ii, sample) in data.iter_mut().enumerate().take(n) {
                let iif = ii as f32;
                *sample *= 4.0 * (nf - iif - iif) / nn;
            }
            if extra_sample {
                data[n] = 0.0;
            }
            data[0] /= 2.0;
            data[n - 1] /= 2.0;
        }
        WindowFunc::Gaussian25 | WindowFunc::Gaussian35 | WindowFunc::Gaussian45 => {
            let a: f64 = match func {
                WindowFunc::Gaussian25 => -2.0 * 2.5 * 2.5,
                WindowFunc::Gaussian35 => -2.0 * 3.5 * 3.5,
                WindowFunc::Gaussian45 => -2.0 * 4.5 * 4.5,
                _ => unreachable!(),
            };
            let inv_n = 1.0_f32 / (n as f32);
            let inv_nn = inv_n * inv_n;
            data[0] = (f64::from(data[0]) * (a * 0.25).exp() * f64::from(1.0 - inv_n)) as f32;
            if !extra_sample {
                n -= 1;
            }
            for (ii, sample) in data.iter_mut().enumerate().take(n).skip(1) {
                let i_over_n = (ii as f32) * inv_n;
                let arg = f64::from(i_over_n * i_over_n) - f64::from(i_over_n);
                let deriv = 2.0_f32 * (ii as f32) * inv_nn - inv_n;
                let w = (a * (0.25 + arg)).exp() * f64::from(deriv);
                *sample = (f64::from(*sample) * w) as f32;
            }
            if extra_sample {
                data[n] = (f64::from(data[n]) * (a * 0.25).exp() * f64::from(inv_n - 1.0)) as f32;
            } else {
                let i_over_n = (n as f32) * inv_n;
                let arg = f64::from(i_over_n * i_over_n) - f64::from(i_over_n);
                let deriv = 2.0_f32 * (n as f32) * inv_nn - inv_n - 1.0;
                let w = (a * (0.25 + arg)).exp() * f64::from(deriv);
                data[n] = (f64::from(data[n]) * w) as f32;
            }
        }
    }
}
