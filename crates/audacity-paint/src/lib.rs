//! # audacity-paint
//!
//! Oracle-verified waveform min/max/RMS pixel-column summaries and STFT spectrogram
//! dB normalization + RGBA colormaps powering the native Rust GUI.

use audacity_fft::{new_window_func, power_spectrum, WindowFunc};

/// One vertical pixel column of a rendered audio waveform.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WaveformColumn {
    pub min: f32,
    pub max: f32,
    pub rms: f32,
    pub clipped: bool,
}

/// Computes `width` pixel columns of `(min, max, rms, clipped)` for `samples` at `(hpos, zoom)`.
pub fn compute_waveform_columns(
    samples: &[f32],
    sample_rate: f64,
    hpos: f64,
    zoom: f64,
    width: usize,
) -> Vec<WaveformColumn> {
    let mut cols = Vec::with_capacity(width);
    let len = samples.len() as i64;

    for x in 0..width {
        let t0 = hpos + (x as f64) / zoom;
        let t1 = hpos + ((x + 1) as f64) / zoom;
        let i0 = (t0 * sample_rate).floor() as i64;
        let i1 = (t1 * sample_rate).ceil() as i64;

        if i1 <= 0 || i0 >= len || samples.is_empty() {
            cols.push(WaveformColumn::default());
            continue;
        }
        let s0 = i0.max(0) as usize;
        let s1 = (i0 + 1).max(i1).min(len) as usize;
        let mut mn = samples[s0];
        let mut mx = samples[s0];
        let mut sumsq = 0.0_f64;
        for &v in &samples[s0..s1] {
            if v < mn {
                mn = v;
            }
            if v > mx {
                mx = v;
            }
            let vf = f64::from(v);
            sumsq += vf * vf;
        }
        let rms = (sumsq / ((s1 - s0) as f64)).sqrt() as f32;
        let clipped = mn <= -1.0 || mx >= 1.0;
        cols.push(WaveformColumn {
            min: mn,
            max: mx,
            rms,
            clipped,
        });
    }
    cols
}

/// Maps raw power-spectrum bins to normalized `[0.0, 1.0]` dB intensities.
pub fn normalize_spectrogram_db(power: &[f32], gain_db: f64, range_db: f64) -> Vec<f64> {
    power
        .iter()
        .map(|&p| {
            let db = if p > 1e-20 {
                10.0 * f64::from(p).log10() + gain_db
            } else {
                -200.0
            };
            ((db + range_db) / range_db).clamp(0.0, 1.0)
        })
        .collect()
}

/// Audacity-style Roseus spectrogram RGBA colormap (`t in 0.0..=1.0`).
pub fn roseus_color(t: f32) -> [u8; 4] {
    let x = t.clamp(0.0, 1.0);
    let (r, g, b) = if x < 0.25 {
        let u = x / 0.25;
        (20.0 + 40.0 * u, 12.0 + 18.0 * u, 40.0 + 110.0 * u)
    } else if x < 0.55 {
        let u = (x - 0.25) / 0.30;
        (60.0 + 150.0 * u, 30.0 + 25.0 * u, 150.0 - 20.0 * u)
    } else if x < 0.85 {
        let u = (x - 0.55) / 0.30;
        (210.0 + 45.0 * u, 55.0 + 140.0 * u, 130.0 - 80.0 * u)
    } else {
        let u = (x - 0.85) / 0.15;
        (255.0, 195.0 + 60.0 * u, 50.0 + 205.0 * u)
    };
    [r as u8, g as u8, b as u8, 255]
}

/// Renders an RGBA spectrogram image (`width x height`) using STFT (`audacity-fft`).
pub fn render_spectrogram_rgba(
    samples: &[f32],
    sample_rate: f64,
    hpos: f64,
    zoom: f64,
    width: usize,
    height: usize,
    fft_size: usize,
) -> Vec<u8> {
    let mut pixels = vec![0_u8; width * height * 4];
    if samples.is_empty() || width == 0 || height == 0 {
        return pixels;
    }
    let fft_len = fft_size.next_power_of_two().max(64);
    let half = fft_len / 2;
    let mut frame = vec![0.0_f32; fft_len];
    let mut ps = vec![0.0_f32; half + 1];

    for x in 0..width {
        let t = hpos + (x as f64) / zoom;
        let center = (t * sample_rate).round() as isize;
        let start = center - (half as isize);
        for (i, slot) in frame.iter_mut().enumerate() {
            let idx = start + (i as isize);
            *slot = if idx >= 0 && (idx as usize) < samples.len() {
                samples[idx as usize]
            } else {
                0.0
            };
        }
        new_window_func(WindowFunc::Hann, false, &mut frame);
        power_spectrum(&frame, &mut ps);
        let normed = normalize_spectrogram_db(&ps[..half], 20.0, 80.0);

        for y in 0..height {
            let frac = 1.0 - (y as f64) / (height.max(1) as f64);
            let bin = ((frac * (half as f64)) as usize).min(half - 1);
            let rgba = roseus_color(normed[bin] as f32);
            let p = (y * width + x) * 4;
            pixels[p..p + 4].copy_from_slice(&rgba);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrogram_tile_renders_valid_rgba() {
        let sig: Vec<f32> = (0..4096).map(|i| (i as f32 * 0.2).sin()).collect();
        let rgba = render_spectrogram_rgba(&sig, 44_100.0, 0.0, 500.0, 32, 24, 256);
        assert_eq!(rgba.len(), 32 * 24 * 4);
        assert!(rgba.iter().any(|&b| b > 50));
    }
}
