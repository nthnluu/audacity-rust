//! Piecewise-linear and piecewise-exponential gain envelopes.
//!
//! Ported from `libraries/lib-mixer/Envelope.cpp`.

/// A single `(time, value)` control point on an `Envelope` (clip-relative time in seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvPoint {
    pub t: f64,
    pub val: f64,
}

/// Time-varying automation/gain curve matching Audacity's `Envelope`.
#[derive(Debug, Clone, PartialEq)]
pub struct Envelope {
    exponential: bool,
    min_val: f64,
    max_val: f64,
    default_val: f64,
    offset: f64,
    points: Vec<EnvPoint>,
}

impl Default for Envelope {
    fn default() -> Self {
        Self::new(true, 1e-7, 2.0, 1.0)
    }
}

impl Envelope {
    pub fn new(exponential: bool, min_val: f64, max_val: f64, default_val: f64) -> Self {
        Self {
            exponential,
            min_val,
            max_val,
            default_val,
            offset: 0.0,
            points: Vec::new(),
        }
    }

    pub fn is_exponential(&self) -> bool {
        self.exponential
    }

    pub fn offset(&self) -> f64 {
        self.offset
    }

    pub fn set_offset(&mut self, offset: f64) {
        self.offset = offset;
    }

    pub fn points(&self) -> &[EnvPoint] {
        &self.points
    }

    pub fn clamp(&self, v: f64) -> f64 {
        v.clamp(self.min_val, self.max_val)
    }

    pub fn flatten(&mut self, val: f64) {
        self.points.clear();
        self.default_val = self.clamp(val);
    }

    /// Inserts or replaces a control point at absolute time `when` (seconds).
    pub fn insert_or_replace(&mut self, when: f64, val: f64) -> usize {
        let t = when - self.offset;
        let v = self.clamp(val);
        let idx = self.points.partition_point(|p| p.t < t);
        if idx < self.points.len() && self.points[idx].t == t {
            self.points[idx].val = v;
        } else {
            self.points.insert(idx, EnvPoint { t, val: v });
        }
        idx
    }

    /// Inserts or updates the nearest control point within `tol_sec` of `when`.
    pub fn insert_or_update(&mut self, when: f64, val: f64, tol_sec: f64) -> usize {
        let t = when - self.offset;
        let v = self.clamp(val);
        if let Some((idx, _)) = self
            .points
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.t - t).abs().total_cmp(&(b.t - t).abs()))
        {
            if (self.points[idx].t - t).abs() <= tol_sec {
                self.points[idx].val = v;
                return idx;
            }
        }
        self.insert_or_replace(when, v)
    }

    pub fn delete_point(&mut self, idx: usize) {
        if idx < self.points.len() {
            self.points.remove(idx);
        }
    }

    fn interp_val(&self, idx: usize) -> f64 {
        let v = self.points[idx].val;
        if self.exponential {
            v.log10()
        } else {
            v
        }
    }

    fn binary_search(&self, t: f64) -> (isize, usize) {
        let mut lo: isize = -1;
        let mut hi: isize = self.points.len() as isize;
        while hi > lo + 1 {
            let mid = (lo + hi) / 2;
            if t < self.points[mid as usize].t {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        (lo, hi as usize)
    }

    /// Evaluates the envelope at a single absolute time `t`.
    pub fn get_value(&self, t: f64) -> f64 {
        let mut out = [0.0_f64; 1];
        self.get_values(&mut out, t, 0.0);
        out[0]
    }

    /// Evaluates `buffer.len()` evenly spaced samples starting at absolute time `t0` with step `tstep`.
    pub fn get_values(&self, buffer: &mut [f64], t0: f64, tstep: f64) {
        let n = self.points.len();
        let epsilon = tstep / 2.0;
        let mut t = t0 - self.offset;
        let mut increment = 0.0;
        if n > 1 && t <= self.points[0].t && self.points[0].t == self.points[1].t {
            increment = epsilon;
        }

        let mut tnext = 0.0;
        let mut vstep = 0.0;

        for b in 0..buffer.len() {
            if n == 0 {
                buffer[b] = self.default_val;
                t += tstep;
                continue;
            }

            let tplus = t + increment;
            if tplus < self.points[0].t {
                buffer[b] = self.points[0].val;
                t += tstep;
                continue;
            }
            if tplus >= self.points[n - 1].t {
                buffer[b] = self.points[n - 1].val;
                t += tstep;
                continue;
            }

            if b == 0 || tplus >= tnext {
                let (lo_i, hi) = self.binary_search(tplus);
                let lo = lo_i as usize;
                let tprev = self.points[lo].t;
                tnext = self.points[hi].t;
                if hi + 1 < n && tnext == self.points[hi + 1].t {
                    increment = epsilon;
                } else {
                    increment = 0.0;
                }

                let vprev = self.interp_val(lo);
                let vnext = self.interp_val(hi);
                let dt = tnext - tprev;
                let to = t - tprev;
                let mut v = if dt > 0.0 {
                    vstep = (vnext - vprev) * tstep / dt;
                    (vprev * (dt - to) + vnext * to) / dt
                } else {
                    vstep = 0.0;
                    vnext
                };
                if self.exponential {
                    v = 10.0_f64.powf(v);
                    vstep = 10.0_f64.powf(vstep);
                }
                buffer[b] = v;
            } else if self.exponential {
                buffer[b] = buffer[b - 1] * vstep;
            } else {
                buffer[b] = buffer[b - 1] + vstep;
            }
            t += tstep;
        }
    }
}
