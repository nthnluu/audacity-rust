//! Gain, volume curve, and decibel conversion utilities.
//!
//! Ported from `libraries/lib-math/Gain.h` and `libraries/lib-utility/MemoryX.h`.

/// Converts decibels to linear amplitude (`10^(db / 20)`).
#[inline]
pub fn db_to_linear(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

/// Converts linear amplitude to decibels (`20 * log10(linear)`).
#[inline]
pub fn linear_to_db(linear: f64) -> f64 {
    20.0 * linear.log10()
}

/// Exponential volume-slider transfer curve (`dr-lex.be` approximation).
///
/// Matches Audacity's `ExpGain<double>`.
#[inline]
pub fn exp_gain(gain: f64) -> f64 {
    const A: f64 = 1e-3;
    const B: f64 = 6.908;

    if gain < f64::EPSILON {
        return 0.0;
    }

    let exp_gain = A * (B * gain).exp();
    exp_gain.min(1.0)
}

/// Single-precision variant matching Audacity's `ExpGain<float>`.
#[inline]
pub fn exp_gain_f32(gain: f32) -> f32 {
    const A: f32 = 1e-3;
    const B: f32 = 6.908;

    if gain < f32::EPSILON {
        return 0.0;
    }

    let exp_gain = A * (B * gain).exp();
    exp_gain.min(1.0)
}
