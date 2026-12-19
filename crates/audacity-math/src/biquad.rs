//! Second-order IIR biquad digital filters (Butterworth, Chebyshev Type I, Chebyshev Type II).
//!
//! Ported from `libraries/lib-math/Biquad.cpp`.

use std::f64::consts::PI;

use crate::gain::db_to_linear;

pub const MIN_ORDER: usize = 1;
pub const MAX_ORDER: usize = 10;

/// Filter passband orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterSubtype {
    LowPass,
    HighPass,
}

const CHEBY_COEFFS: [[f64; MAX_ORDER + 1]; MAX_ORDER] = [
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [-1.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, -3.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [1.0, 0.0, -8.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 5.0, 0.0, -20.0, 0.0, 16.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [-1.0, 0.0, 18.0, 0.0, -48.0, 0.0, 32.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, -7.0, 0.0, 56.0, 0.0, -112.0, 0.0, 64.0, 0.0, 0.0, 0.0],
    [
        1.0, 0.0, -32.0, 0.0, 160.0, 0.0, -256.0, 0.0, 128.0, 0.0, 0.0,
    ],
    [
        0.0, 9.0, 0.0, -120.0, 0.0, 432.0, 0.0, -576.0, 0.0, 256.0, 0.0,
    ],
    [
        -1.0, 0.0, 50.0, 0.0, -400.0, 0.0, 1120.0, 0.0, -1280.0, 0.0, 512.0,
    ],
];

/// Direct-Form-I double-precision biquad filter section.
#[derive(Debug, Clone)]
pub struct Biquad {
    /// Numerator coefficients `[b0, b1, b2]`.
    pub numer: [f64; 3],
    /// Denominator coefficients `[a1, a2]` (`a0 == 1.0`).
    pub denom: [f64; 2],
    prev_in: f64,
    prev_prev_in: f64,
    prev_out: f64,
    prev_prev_out: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Self {
            numer: [1.0, 0.0, 0.0],
            denom: [0.0, 0.0],
            prev_in: 0.0,
            prev_prev_in: 0.0,
            prev_out: 0.0,
            prev_prev_out: 0.0,
        }
    }
}

impl Biquad {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.prev_in = 0.0;
        self.prev_prev_in = 0.0;
        self.prev_out = 0.0;
        self.prev_prev_out = 0.0;
    }

    /// Processes a single sample using double-precision state accumulation.
    #[inline]
    pub fn process_one(&mut self, input: f32) -> f32 {
        let x = f64::from(input);
        let out =
            x * self.numer[0] + self.prev_in * self.numer[1] + self.prev_prev_in * self.numer[2]
                - self.prev_out * self.denom[0]
                - self.prev_prev_out * self.denom[1];
        self.prev_prev_in = self.prev_in;
        self.prev_in = x;
        self.prev_prev_out = self.prev_out;
        self.prev_out = out;
        out as f32
    }

    /// Processes an entire audio buffer into `output`.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        assert_eq!(input.len(), output.len());
        for (dst, &src) in output.iter_mut().zip(input.iter()) {
            *dst = self.process_one(src);
        }
    }

    /// Evaluates the Chebyshev polynomial of the first kind of order `1..=10`.
    pub fn cheby_poly(order: usize, norm_freq: f64) -> f64 {
        assert!((MIN_ORDER..=MAX_ORDER).contains(&order));
        let mut x = 1.0;
        let mut sum = 0.0;
        for &coeff in CHEBY_COEFFS[order - 1].iter().take(order + 1) {
            sum += coeff * x;
            x *= norm_freq;
        }
        sum
    }

    /// Designs a cascade of biquad sections for a Butterworth filter.
    pub fn calc_butterworth_filter(
        order: usize,
        fn_nyquist: f64,
        fc: f64,
        subtype: FilterSubtype,
    ) -> Vec<Biquad> {
        let mut sections = vec![Biquad::new(); order.div_ceil(2)];
        let mut f_norm = fc / fn_nyquist;
        if f_norm >= 0.9999 {
            f_norm = f64::from(0.9999_f32);
        }
        let f_c = (PI * f_norm / 2.0).tan();
        let mut f_dc_pole_dist_sqr = 1.0_f64;

        if order.is_multiple_of(2) {
            for (i_pair, sec) in sections.iter_mut().enumerate().take(order / 2) {
                let angle = PI - (i_pair as f64 + 0.5) * PI / (order as f64);
                let (z_x, z_y) = bilin_transform(f_c * angle.cos(), f_c * angle.sin());
                sec.numer[0] = 1.0;
                sec.numer[1] = if subtype == FilterSubtype::LowPass {
                    2.0
                } else {
                    -2.0
                };
                sec.numer[2] = 1.0;
                sec.denom[0] = -2.0 * z_x;
                sec.denom[1] = z_x * z_x + z_y * z_y;
                if subtype == FilterSubtype::LowPass {
                    f_dc_pole_dist_sqr *= f64::from(calc_2d_dist_sqr(1.0, 0.0, z_x, z_y));
                } else {
                    f_dc_pole_dist_sqr *= f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_x, z_y));
                }
            }
        } else {
            let (z_x, _) = bilin_transform(-f_c, 0.0);
            sections[0].numer[0] = 1.0;
            sections[0].numer[1] = if subtype == FilterSubtype::LowPass {
                1.0
            } else {
                -1.0
            };
            sections[0].numer[2] = 0.0;
            sections[0].denom[0] = -z_x;
            sections[0].denom[1] = 0.0;
            f_dc_pole_dist_sqr = if subtype == FilterSubtype::LowPass {
                1.0 - z_x
            } else {
                z_x + 1.0
            };

            for (i_pair, sec) in sections.iter_mut().enumerate().take(order / 2 + 1).skip(1) {
                let angle = PI - (i_pair as f64) * PI / (order as f64);
                let (z_x, z_y) = bilin_transform(f_c * angle.cos(), f_c * angle.sin());
                sec.numer[0] = 1.0;
                sec.numer[1] = if subtype == FilterSubtype::LowPass {
                    2.0
                } else {
                    -2.0
                };
                sec.numer[2] = 1.0;
                sec.denom[0] = -2.0 * z_x;
                sec.denom[1] = z_x * z_x + z_y * z_y;
                if subtype == FilterSubtype::LowPass {
                    f_dc_pole_dist_sqr *= f64::from(calc_2d_dist_sqr(1.0, 0.0, z_x, z_y));
                } else {
                    f_dc_pole_dist_sqr *= f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_x, z_y));
                }
            }
        }

        let gain_scale = f_dc_pole_dist_sqr / f64::from(1_u32 << order);
        sections[0].numer[0] *= gain_scale;
        sections[0].numer[1] *= gain_scale;
        sections[0].numer[2] *= gain_scale;
        sections
    }

    /// Designs a cascade of biquad sections for a Chebyshev Type I filter.
    pub fn calc_chebyshev_type1_filter(
        order: usize,
        fn_nyquist: f64,
        fc: f64,
        ripple: f64,
        subtype: FilterSubtype,
    ) -> Vec<Biquad> {
        let mut sections = vec![Biquad::new(); order.div_ceil(2)];
        let mut f_norm = fc / fn_nyquist;
        if f_norm >= 0.9999 {
            f_norm = f64::from(0.9999_f32);
        }
        let f_c = (PI * f_norm / 2.0).tan();
        let beta = (f_norm * PI).cos();
        let clamped_ripple = ripple.max(0.001);
        let eps = (10.0_f64.powf(clamped_ripple / 10.0) - 1.0).sqrt();
        let a = (1.0 / eps + (1.0 / (eps * eps) + 1.0).sqrt()).ln() / (order as f64);

        for (i_pair, sec) in sections.iter_mut().enumerate().take(order / 2) {
            let theta = ((2 * i_pair + 1) as f64) * PI / ((2 * order) as f64);
            let s_x = -f_c * a.sinh() * theta.sin();
            let s_y = f_c * a.cosh() * theta.cos();
            let (mut z_x, mut z_y) = bilin_transform(s_x, s_y);
            let (z_zero_x, dist_sqr) = if subtype == FilterSubtype::LowPass {
                (-1.0, f64::from(calc_2d_dist_sqr(1.0, 0.0, z_x, z_y)) / 4.0)
            } else {
                let (hx, hy) = complex_div(beta - z_x, -z_y, 1.0 - beta * z_x, -beta * z_y);
                z_x = hx;
                z_y = hy;
                (1.0, f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_x, z_y)) / 4.0)
            };
            sec.numer[0] = dist_sqr;
            sec.numer[1] = -2.0 * z_zero_x * dist_sqr;
            sec.numer[2] = dist_sqr;
            sec.denom[0] = -2.0 * z_x;
            sec.denom[1] = z_x * z_x + z_y * z_y;
        }

        if order.is_multiple_of(2) {
            let f_temp = db_to_linear(-clamped_ripple);
            sections[0].numer[0] *= f_temp;
            sections[0].numer[1] *= f_temp;
            sections[0].numer[2] *= f_temp;
        } else {
            let (mut z_x, mut z_y) = bilin_transform(-f_c * a.sinh(), 0.0);
            let (z_zero_x, dist_sqr) = if subtype == FilterSubtype::LowPass {
                (
                    -1.0,
                    f64::from(calc_2d_dist_sqr(1.0, 0.0, z_x, z_y)).sqrt() / 2.0,
                )
            } else {
                let (hx, hy) = complex_div(beta - z_x, -z_y, 1.0 - beta * z_x, -beta * z_y);
                z_x = hx;
                z_y = hy;
                (
                    1.0,
                    f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_x, z_y)).sqrt() / 2.0,
                )
            };
            let idx = (order - 1) / 2;
            sections[idx].numer[0] = dist_sqr;
            sections[idx].numer[1] = -z_zero_x * dist_sqr;
            sections[idx].numer[2] = 0.0;
            sections[idx].denom[0] = -z_x;
            sections[idx].denom[1] = 0.0;
        }
        sections
    }

    /// Designs a cascade of biquad sections for a Chebyshev Type II filter.
    pub fn calc_chebyshev_type2_filter(
        order: usize,
        fn_nyquist: f64,
        fc: f64,
        ripple: f64,
        subtype: FilterSubtype,
    ) -> Vec<Biquad> {
        let mut sections = vec![Biquad::new(); order.div_ceil(2)];
        let mut f_norm = fc / fn_nyquist;
        if f_norm >= 0.9999 {
            f_norm = f64::from(0.9999_f32);
        }
        let f_c = (PI * f_norm / 2.0).tan();
        let beta = (f_norm * PI).cos();
        let eps = db_to_linear(-ripple.max(0.001));
        let a = (1.0 / eps + (1.0 / (eps * eps) + 1.0).sqrt()).ln() / (order as f64);

        for (i_pair, sec) in sections.iter_mut().enumerate().take(order / 2) {
            let theta = ((2 * i_pair + 1) as f64) * PI / ((2 * order) as f64);
            let (s_px, s_py) =
                complex_div(f_c, 0.0, -a.sinh() * theta.sin(), a.cosh() * theta.cos());
            let (mut z_px, mut z_py) = bilin_transform(s_px, s_py);
            let s_zy = f_c / theta.cos();
            let (mut z_zx, mut z_zy) = bilin_transform(0.0, s_zy);

            let dist_sqr = if subtype == FilterSubtype::LowPass {
                f64::from(calc_2d_dist_sqr(1.0, 0.0, z_px, z_py))
                    / f64::from(calc_2d_dist_sqr(1.0, 0.0, z_zx, z_zy))
            } else {
                (z_px, z_py) = complex_div(beta - z_px, -z_py, 1.0 - beta * z_px, -beta * z_py);
                (z_zx, z_zy) = complex_div(beta - z_zx, -z_zy, 1.0 - beta * z_zx, -beta * z_zy);
                f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_px, z_py))
                    / f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_zx, z_zy))
            };
            sec.numer[0] = dist_sqr;
            sec.numer[1] = -2.0 * z_zx * dist_sqr;
            sec.numer[2] = (z_zx * z_zx + z_zy * z_zy) * dist_sqr;
            sec.denom[0] = -2.0 * z_px;
            sec.denom[1] = z_px * z_px + z_py * z_py;
        }

        if order % 2 == 1 {
            let i_pair = (order - 1) / 2;
            let theta = ((2 * i_pair + 1) as f64) * PI / ((2 * order) as f64);
            let (s_px, s_py) =
                complex_div(f_c, 0.0, -a.sinh() * theta.sin(), a.cosh() * theta.cos());
            let (mut z_px, mut z_py) = bilin_transform(s_px, s_py);
            let (z_zx, dist_sqr) = if subtype == FilterSubtype::LowPass {
                (
                    -1.0,
                    f64::from(calc_2d_dist_sqr(1.0, 0.0, z_px, z_py)).sqrt() / 2.0,
                )
            } else {
                (z_px, z_py) = complex_div(beta - z_px, -z_py, 1.0 - beta * z_px, -z_py);
                let _ = z_py;
                (
                    1.0,
                    f64::from(calc_2d_dist_sqr(-1.0, 0.0, z_px, z_py)).sqrt() / 2.0,
                )
            };
            sections[i_pair].numer[0] = dist_sqr;
            sections[i_pair].numer[1] = -z_zx * dist_sqr;
            sections[i_pair].numer[2] = 0.0;
            sections[i_pair].denom[0] = -z_px;
            sections[i_pair].denom[1] = 0.0;
        }
        sections
    }
}

/// Applies a cascade of biquad sections to `samples`, returning the filtered signal.
pub fn process_cascade(sections: &mut [Biquad], samples: &[f32]) -> Vec<f32> {
    let mut cur = samples.to_vec();
    let mut next = vec![0.0_f32; samples.len()];
    for sec in sections.iter_mut() {
        sec.reset();
        sec.process(&cur, &mut next);
        std::mem::swap(&mut cur, &mut next);
    }
    cur
}

#[inline]
fn complex_div(nr: f64, ni: f64, dr: f64, di: f64) -> (f64, f64) {
    let denom = dr * dr + di * di;
    ((nr * dr + ni * di) / denom, (ni * dr - nr * di) / denom)
}

#[inline]
fn bilin_transform(sx: f64, sy: f64) -> (f64, f64) {
    let denom = (1.0 - sx) * (1.0 - sx) + sy * sy;
    ((1.0 - sx * sx - sy * sy) / denom, 2.0 * sy / denom)
}

#[inline]
fn calc_2d_dist_sqr(x1: f64, y1: f64, x2: f64, y2: f64) -> f32 {
    let dx = x1 - x2;
    let dy = y1 - y2;
    (dx * dx + dy * dy) as f32
}
