//! Frequency and vertical axis scales (Linear, Logarithmic, Mel, Bark, ERB, Period).
//!
//! Ported from `libraries/lib-screen-geometry/NumberScale.h`.

/// Scale transform kind matching Audacity's `NumberScaleType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberScaleType {
    Linear,
    Logarithmic,
    Mel,
    Bark,
    Erb,
    Period,
    None,
}

/// Maps normalized vertical positions `[0.0, 1.0]` to/from frequency or amplitude values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberScale {
    scale_type: NumberScaleType,
    value0: f32,
    value1: f32,
}

impl Default for NumberScale {
    fn default() -> Self {
        Self {
            scale_type: NumberScaleType::None,
            value0: 0.0,
            value1: 1.0,
        }
    }
}

impl NumberScale {
    pub fn new(scale_type: NumberScaleType, value0: f32, value1: f32) -> Self {
        let (v0, v1) = match scale_type {
            NumberScaleType::Linear | NumberScaleType::None => (value0, value1),
            NumberScaleType::Logarithmic => (value0.ln(), value1.ln()),
            NumberScaleType::Mel => (Self::hz_to_mel(value0), Self::hz_to_mel(value1)),
            NumberScaleType::Bark => (Self::hz_to_bark(value0), Self::hz_to_bark(value1)),
            NumberScaleType::Erb => (Self::hz_to_erb(value0), Self::hz_to_erb(value1)),
            NumberScaleType::Period => (Self::hz_to_period(value0), Self::hz_to_period(value1)),
        };
        Self {
            scale_type,
            value0: v0,
            value1: v1,
        }
    }

    pub fn reversal(&self) -> Self {
        Self {
            scale_type: self.scale_type,
            value0: self.value1,
            value1: self.value0,
        }
    }

    #[inline]
    pub fn hz_to_mel(hz: f32) -> f32 {
        1127.0_f32 * (1.0_f32 + hz / 700.0_f32).ln()
    }

    #[inline]
    pub fn mel_to_hz(mel: f32) -> f32 {
        700.0_f32 * ((mel / 1127.0_f32).exp() - 1.0_f32)
    }

    /// Traunmueller's piecewise Hz-to-Bark formula.
    #[inline]
    pub fn hz_to_bark(hz: f32) -> f32 {
        let z1 = (26.81 * f64::from(hz) / f64::from(1960.0_f32 + hz) - 0.53) as f32;
        if z1 < 2.0 {
            (f64::from(z1) + 0.15 * (2.0 - f64::from(z1))) as f32
        } else if z1 > 20.1 {
            (f64::from(z1) + 0.22 * (f64::from(z1) - 20.1)) as f32
        } else {
            z1
        }
    }

    #[inline]
    pub fn bark_to_hz(mut z1: f32) -> f32 {
        if z1 < 2.0 {
            z1 = (2.0 + (f64::from(z1) - 2.0) / 0.85) as f32;
        } else if z1 > 20.1 {
            z1 = (20.1 + (f64::from(z1) - 20.1) / 1.22) as f32;
        }
        (1960.0 * (f64::from(z1) + 0.53) / (26.28 - f64::from(z1))) as f32
    }

    #[inline]
    pub fn hz_to_erb(hz: f32) -> f32 {
        let h = f64::from(hz);
        (11.17268 * (1.0 + (46.06538 * h) / (h + 14_678.49)).ln()) as f32
    }

    #[inline]
    pub fn erb_to_hz(erb: f32) -> f32 {
        (676_170.4 / (47.06538 - (0.089_504_04 * f64::from(erb)).exp()) - 14_678.49) as f32
    }

    #[inline]
    pub fn hz_to_period(hz: f32) -> f32 {
        (-1.0 / f64::from(hz.max(1.0))) as f32
    }

    #[inline]
    pub fn period_to_hz(u: f32) -> f32 {
        (-1.0 / f64::from(u)) as f32
    }

    /// Maps normalized position `pp` (`0.0..=1.0`) to a value on this scale.
    pub fn position_to_value(&self, pp: f32) -> f32 {
        let interp = self.value0 + pp * (self.value1 - self.value0);
        match self.scale_type {
            NumberScaleType::Linear | NumberScaleType::None => interp,
            NumberScaleType::Logarithmic => interp.exp(),
            NumberScaleType::Mel => Self::mel_to_hz(interp),
            NumberScaleType::Bark => Self::bark_to_hz(interp),
            NumberScaleType::Erb => Self::erb_to_hz(interp),
            NumberScaleType::Period => Self::period_to_hz(interp),
        }
    }

    /// Inverse mapping from value back to normalized position.
    pub fn value_to_position(&self, val: f32) -> f32 {
        let denom = self.value1 - self.value0;
        let transformed = match self.scale_type {
            NumberScaleType::Linear | NumberScaleType::None => val,
            NumberScaleType::Logarithmic => val.ln(),
            NumberScaleType::Mel => Self::hz_to_mel(val),
            NumberScaleType::Bark => Self::hz_to_bark(val),
            NumberScaleType::Erb => Self::hz_to_erb(val),
            NumberScaleType::Period => Self::hz_to_period(val),
        };
        (transformed - self.value0) / denom
    }

    /// Produces `count` evenly spaced scale samples matching `NumberScale::begin(count)`.
    pub fn sample_positions(&self, count: usize) -> Vec<f32> {
        let n_pos = count as f32;
        let (step, mut cur) = match self.scale_type {
            NumberScaleType::Logarithmic => {
                let st = if count == 1 {
                    1.0_f32
                } else {
                    ((self.value1 - self.value0) / (n_pos - 1.0)).exp()
                };
                (st, self.value0.exp())
            }
            _ => {
                let st = if count == 1 {
                    0.0_f32
                } else {
                    (self.value1 - self.value0) / (n_pos - 1.0)
                };
                (st, self.value0)
            }
        };

        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let val = match self.scale_type {
                NumberScaleType::Linear | NumberScaleType::None | NumberScaleType::Logarithmic => {
                    cur
                }
                NumberScaleType::Mel => Self::mel_to_hz(cur),
                NumberScaleType::Bark => Self::bark_to_hz(cur),
                NumberScaleType::Erb => Self::erb_to_hz(cur),
                NumberScaleType::Period => Self::period_to_hz(cur),
            };
            out.push(val);
            if self.scale_type == NumberScaleType::Logarithmic {
                cur *= step;
            } else {
                cur += step;
            }
        }
        out
    }
}
