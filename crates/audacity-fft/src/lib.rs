//! # audacity-fft
//!
//! Real and complex FFT, all 10 Audacity window functions (plus derivatives), and
//! power/autocorrelation spectrum analysis—ported from Audacity 3.7.9 (`libraries/lib-fft`)
//! and differentially verified against the upstream C++ implementation.

pub mod fft;
pub mod real_fftf;
pub mod spectrum;

pub use fft::{
    complex_fft, derivative_of_window_func, inverse_real_fft, new_window_func, power_spectrum,
    real_fft, window_func, WindowFunc,
};
pub use real_fftf::{inverse_real_fftf, real_fftf, reorder_to_freq, reorder_to_time, FftParam};
pub use spectrum::compute_spectrum;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_fft_round_trip() {
        let n = 64;
        let input: Vec<f32> = (0..n).map(|i| ((i as f32) * 0.3).sin()).collect();
        let mut re = vec![0.0_f32; n];
        let mut im = vec![0.0_f32; n];
        real_fft(&input, &mut re, &mut im);

        let mut recovered = vec![0.0_f32; n];
        inverse_real_fft(n, &re, Some(&im), &mut recovered);
        // RealFFTf + InverseRealFFTf is an exact unit-scaled round-trip
        for (orig, rec) in input.iter().zip(recovered.iter()) {
            assert!((orig - rec).abs() < 1e-5, "orig={orig} rec={rec}");
        }
    }

    #[test]
    fn impulse_flat_power_spectrum() {
        let mut input = vec![0.0_f32; 32];
        input[0] = 1.0;
        let mut ps = vec![0.0_f32; 17];
        power_spectrum(&input, &mut ps);
        for &bin in &ps {
            assert!((bin - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn complex_fft_round_trip() {
        let n = 32;
        let re_in: Vec<f32> = (0..n).map(|i| (i as f32 * 0.2).cos()).collect();
        let im_in: Vec<f32> = (0..n).map(|i| (i as f32 * 0.5).sin()).collect();
        let mut re_f = vec![0.0_f32; n];
        let mut im_f = vec![0.0_f32; n];
        complex_fft(false, &re_in, Some(&im_in), &mut re_f, &mut im_f);

        let mut re_rec = vec![0.0_f32; n];
        let mut im_rec = vec![0.0_f32; n];
        complex_fft(true, &re_f, Some(&im_f), &mut re_rec, &mut im_rec);

        for i in 0..n {
            assert!((re_in[i] - re_rec[i]).abs() < 1e-5);
            assert!((im_in[i] - im_rec[i]).abs() < 1e-5);
        }
    }
}
