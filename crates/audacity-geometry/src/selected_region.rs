//! Time and spectral frequency selection range with ordering invariants.
//!
//! Ported from `libraries/lib-time-frequency-selection/SelectedRegion.h`.

/// Sentinel value matching `SelectedRegion::UndefinedFrequency`.
pub const UNDEFINED_FREQUENCY: f64 = -1.0;

/// Selected time span `[t0, t1]` and optional spectral frequency span `[f0, f1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedRegion {
    t0: f64,
    t1: f64,
    f0: f64,
    f1: f64,
}

impl Default for SelectedRegion {
    fn default() -> Self {
        Self {
            t0: 0.0,
            t1: 0.0,
            f0: UNDEFINED_FREQUENCY,
            f1: UNDEFINED_FREQUENCY,
        }
    }
}

impl SelectedRegion {
    pub fn new(t0: f64, t1: f64) -> Self {
        let mut r = Self {
            t0,
            t1,
            f0: UNDEFINED_FREQUENCY,
            f1: UNDEFINED_FREQUENCY,
        };
        r.ensure_ordering();
        r
    }

    #[inline]
    pub fn t0(&self) -> f64 {
        self.t0
    }

    #[inline]
    pub fn t1(&self) -> f64 {
        self.t1
    }

    #[inline]
    pub fn duration(&self) -> f64 {
        self.t1 - self.t0
    }

    #[inline]
    pub fn is_point(&self) -> bool {
        self.t1 <= self.t0
    }

    #[inline]
    pub fn f0(&self) -> f64 {
        self.f0
    }

    #[inline]
    pub fn f1(&self) -> f64 {
        self.f1
    }

    /// Geometric mean center frequency (`sqrt(f0 * f1)`), or `UNDEFINED_FREQUENCY`.
    #[inline]
    pub fn fc(&self) -> f64 {
        if self.f0 == UNDEFINED_FREQUENCY || self.f1 == UNDEFINED_FREQUENCY {
            UNDEFINED_FREQUENCY
        } else {
            (self.f0 * self.f1).sqrt()
        }
    }

    /// Updates `t0`, swapping bounds if `may_swap` or clamping `t1` otherwise.
    pub fn set_t0(&mut self, t: f64, may_swap: bool) -> bool {
        self.t0 = t;
        if may_swap {
            self.ensure_ordering()
        } else {
            if self.t1 < self.t0 {
                self.t1 = self.t0;
            }
            false
        }
    }

    /// Updates `t1`, swapping bounds if `may_swap` or clamping `t0` otherwise.
    pub fn set_t1(&mut self, t: f64, may_swap: bool) -> bool {
        self.t1 = t;
        if may_swap {
            self.ensure_ordering()
        } else {
            if self.t1 < self.t0 {
                self.t0 = self.t1;
            }
            false
        }
    }

    pub fn set_times(&mut self, t0: f64, t1: f64) -> bool {
        self.t0 = t0;
        self.t1 = t1;
        self.ensure_ordering()
    }

    pub fn move_by(&mut self, delta: f64) {
        self.t0 += delta;
        self.t1 += delta;
    }

    pub fn collapse_to_t0(&mut self) {
        self.t1 = self.t0;
    }

    pub fn collapse_to_t1(&mut self) {
        self.t0 = self.t1;
    }

    pub fn set_frequencies(&mut self, f0: f64, f1: f64) -> bool {
        self.f0 = f0;
        self.f1 = f1;
        self.ensure_frequency_ordering()
    }

    pub fn ensure_ordering(&mut self) -> bool {
        if self.t1 < self.t0 {
            std::mem::swap(&mut self.t0, &mut self.t1);
            true
        } else {
            false
        }
    }

    fn ensure_frequency_ordering(&mut self) -> bool {
        if self.f1 < 0.0 {
            self.f1 = UNDEFINED_FREQUENCY;
        }
        if self.f0 < 0.0 {
            self.f0 = UNDEFINED_FREQUENCY;
        }
        if self.f0 != UNDEFINED_FREQUENCY && self.f1 != UNDEFINED_FREQUENCY && self.f1 < self.f0 {
            std::mem::swap(&mut self.f0, &mut self.f1);
            true
        } else {
            false
        }
    }
}
