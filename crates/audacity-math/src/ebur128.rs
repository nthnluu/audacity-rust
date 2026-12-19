//! EBU R128 integrated loudness (LUFS) measurement.
//!
//! Ported from `libraries/lib-math/EBUR128.cpp`.

use std::f64::consts::PI;

use crate::biquad::Biquad;

const HIST_BIN_COUNT: usize = 65536;
const GAMMA_A: f64 = (-70.0 + 0.691) / 10.0;

/// Streaming EBU R128 integrated loudness meter.
pub struct EbuR128 {
    loudness_hist: Vec<i64>,
    block_ring_buffer: Vec<f64>,
    block_ring_pos: usize,
    block_ring_size: usize,
    sample_count: usize,
    block_size: usize,
    block_overlap: usize,
    weighting_filters: Vec<[Biquad; 2]>,
}

impl EbuR128 {
    pub fn new(sample_rate: f64, channels: usize) -> Self {
        let block_size = (0.4 * sample_rate).ceil() as usize;
        let block_overlap = (0.1 * sample_rate).ceil() as usize;
        let mut weighting_filters = Vec::with_capacity(channels);
        for _ in 0..channels {
            let mut pair = Self::calc_weighting_filter(sample_rate);
            pair[0].reset();
            pair[1].reset();
            weighting_filters.push(pair);
        }
        Self {
            loudness_hist: vec![0; HIST_BIN_COUNT],
            block_ring_buffer: vec![0.0; block_size],
            block_ring_pos: 0,
            block_ring_size: 0,
            sample_count: 0,
            block_size,
            block_overlap,
            weighting_filters,
        }
    }

    /// Computes the two-stage K-weighting biquad pair adapted for `fs`.
    pub fn calc_weighting_filter(fs: f64) -> [Biquad; 2] {
        let mut hsf = Biquad::new();
        let db = 3.999_843_853_973_347_f64;
        let f0 = 1_681.974_450_955_533_f64;
        let q = 0.707_175_236_955_419_6_f64;
        let k = (PI * f0 / fs).tan();

        let vh = 10.0_f64.powf(db / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;

        hsf.numer[0] = (vh + vb * k / q + k * k) / a0;
        hsf.numer[1] = 2.0 * (k * k - vh) / a0;
        hsf.numer[2] = (vh - vb * k / q + k * k) / a0;
        hsf.denom[0] = 2.0 * (k * k - 1.0) / a0;
        hsf.denom[1] = (1.0 - k / q + k * k) / a0;

        let mut hpf = Biquad::new();
        let f0 = 38.135_470_876_024_44_f64;
        let q = 0.500_327_037_323_877_3_f64;
        let k = (PI * f0 / fs).tan();
        let denom = 1.0 + k / q + k * k;

        hpf.numer[0] = 1.0;
        hpf.numer[1] = -2.0;
        hpf.numer[2] = 1.0;
        hpf.denom[0] = 2.0 * (k * k - 1.0) / denom;
        hpf.denom[1] = (1.0 - k / q + k * k) / denom;

        [hsf, hpf]
    }

    #[inline]
    pub fn process_sample_from_channel(&mut self, x_in: f32, channel: usize) {
        let filters = &mut self.weighting_filters[channel];
        let v1 = filters[0].process_one(x_in);
        let value = f64::from(filters[1].process_one(v1));
        if channel == 0 {
            self.block_ring_buffer[self.block_ring_pos] = value * value;
        } else {
            self.block_ring_buffer[self.block_ring_pos] += value * value;
        }
    }

    #[inline]
    pub fn next_sample(&mut self) {
        self.block_ring_pos += 1;
        self.block_ring_size += 1;

        if self.block_ring_pos.is_multiple_of(self.block_overlap)
            && self.block_ring_size >= self.block_size
        {
            self.add_block_to_histogram(self.block_size);
        }
        if self.block_ring_pos == self.block_size {
            self.block_ring_pos = 0;
        }
        self.sample_count += 1;
    }

    pub fn integrative_loudness(&mut self) -> f64 {
        let (mut sum_v, mut sum_c) = self.histogram_sums(0);

        if sum_c == 0 {
            self.add_block_to_histogram(self.block_ring_size);
            (sum_v, sum_c) = self.histogram_sums(0);
        }

        if sum_c == 0 {
            return 0.0;
        }

        let gamma_r = (sum_v / (sum_c as f64)).log10() - 1.0;
        let idx_r_f = ((gamma_r - GAMMA_A) * (HIST_BIN_COUNT as f64) / -GAMMA_A - 1.0).round();
        let start_idx = if idx_r_f < 0.0 {
            1
        } else {
            (idx_r_f as usize).saturating_add(1)
        };

        let (sum_v, sum_c) = self.histogram_sums(start_idx);
        if sum_c == 0 {
            return 0.0;
        }
        0.852_903_703_1 * sum_v / (sum_c as f64)
    }

    #[inline]
    pub fn integrative_loudness_to_lufs(loudness: f64) -> f64 {
        10.0 * loudness.log10()
    }

    fn histogram_sums(&self, start_idx: usize) -> (f64, i64) {
        let mut sum_v = 0.0;
        let mut sum_c = 0_i64;
        if start_idx >= HIST_BIN_COUNT {
            return (sum_v, sum_c);
        }
        let scale = -GAMMA_A / (HIST_BIN_COUNT as f64);
        for (i, &count) in self
            .loudness_hist
            .iter()
            .enumerate()
            .take(HIST_BIN_COUNT)
            .skip(start_idx)
        {
            if count != 0 {
                let val = scale * ((i + 1) as f64) + GAMMA_A;
                sum_v += 10.0_f64.powf(val) * (count as f64);
                sum_c += count;
            }
        }
        (sum_v, sum_c)
    }

    fn add_block_to_histogram(&mut self, valid_len: usize) {
        self.block_ring_size = self.block_size;
        if valid_len == 0 {
            return;
        }
        let block_val: f64 = self.block_ring_buffer.iter().take(valid_len).sum();
        let log_val = (block_val / (valid_len as f64)).log10();
        let idx_f = ((log_val - GAMMA_A) * (HIST_BIN_COUNT as f64) / -GAMMA_A - 1.0).round();
        if idx_f >= 0.0 && idx_f < (HIST_BIN_COUNT as f64) {
            self.loudness_hist[idx_f as usize] += 1;
        }
    }
}
