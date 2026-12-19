//! Audio sample format conversion and dithering (None, Rectangle, Triangle, Shaped).
//!
//! Ported from `libraries/lib-math/Dither.cpp`.

const BUF_SIZE: usize = 8;
const BUF_MASK: usize = 7;

/// Lipshitz's minimally audible noise-shaping FIR coefficients.
const SHAPED_BS: [f32; 5] = [2.033, -2.165, 1.959, -1.590, 0.6149];

const CONVERT_DIV16: f32 = 32768.0; // (1 << 15)
const CONVERT_DIV24: f32 = 8_388_608.0; // (1 << 23)

/// Supported dithering algorithms matching Audacity's `DitherType`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DitherType {
    None = 0,
    Rectangle = 1,
    Triangle = 2,
    Shaped = 3,
}

/// Stateful audio ditherer.
#[derive(Debug, Clone)]
pub struct Dither {
    phase: usize,
    triangle_state: f32,
    buffer: [f32; BUF_SIZE],
    rng_state: u64,
}

impl Default for Dither {
    fn default() -> Self {
        Self::new()
    }
}

impl Dither {
    pub fn new() -> Self {
        Self {
            phase: 0,
            triangle_state: 0.0,
            buffer: [0.0; BUF_SIZE],
            rng_state: 1,
        }
    }

    pub fn with_seed(seed: u64) -> Self {
        let mut d = Self::new();
        let s = seed % 2_147_483_647;
        d.rng_state = if s == 0 { 1 } else { s };
        d
    }

    pub fn reset(&mut self) {
        self.phase = 0;
        self.triangle_state = 0.0;
        self.buffer = [0.0; BUF_SIZE];
    }

    /// Generates zero-mean white noise in `[-0.5, 0.5]` using the Park-Miller LCG
    /// matching BSD/macOS `rand() / (float)RAND_MAX - 0.5f`.
    #[inline]
    fn noise(&mut self) -> f32 {
        const MOD: u64 = 2_147_483_647; // 2^31 - 1 == RAND_MAX
        self.rng_state = (self.rng_state * 16_807) % MOD;
        (self.rng_state as f32) / (MOD as f32) - 0.5
    }

    #[inline]
    fn apply_one(&mut self, mode: DitherType, sample: f32) -> f32 {
        match mode {
            DitherType::None => sample,
            DitherType::Rectangle => sample - self.noise(),
            DitherType::Triangle => {
                let r = self.noise();
                let result = sample + r - self.triangle_state;
                self.triangle_state = r;
                result
            }
            DitherType::Shaped => {
                let r = self.noise() + self.noise();
                let s = if sample.is_nan() { 0.0 } else { sample };
                let xe = s
                    + self.buffer[self.phase] * SHAPED_BS[0]
                    + self.buffer[self.phase.wrapping_sub(1) & BUF_MASK] * SHAPED_BS[1]
                    + self.buffer[self.phase.wrapping_sub(2) & BUF_MASK] * SHAPED_BS[2]
                    + self.buffer[self.phase.wrapping_sub(3) & BUF_MASK] * SHAPED_BS[3]
                    + self.buffer[self.phase.wrapping_sub(4) & BUF_MASK] * SHAPED_BS[4];
                let result = xe + r;
                self.phase = (self.phase + 1) & BUF_MASK;
                self.buffer[self.phase] = xe - result.round_ties_even();
                result
            }
        }
    }

    /// Converts 32-bit float samples (`[-1.0, 1.0]`, clipped) to 16-bit signed PCM.
    pub fn f32_to_i16(&mut self, mode: DitherType, src: &[f32], dst: &mut [i16]) {
        assert_eq!(src.len(), dst.len());
        if matches!(mode, DitherType::Triangle | DitherType::Shaped) {
            self.reset();
        }
        for (&s, d) in src.iter().zip(dst.iter_mut()) {
            let clipped = clip_float(s);
            let dithered = self.apply_one(mode, clipped * CONVERT_DIV16);
            *d = store_clamped_i16(dithered);
        }
    }

    /// Converts 32-bit float samples to 24-bit signed PCM (stored in `i32`).
    pub fn f32_to_i24(&mut self, mode: DitherType, src: &[f32], dst: &mut [i32]) {
        assert_eq!(src.len(), dst.len());
        if matches!(mode, DitherType::Triangle | DitherType::Shaped) {
            self.reset();
        }
        for (&s, d) in src.iter().zip(dst.iter_mut()) {
            let clipped = clip_float(s);
            let dithered = self.apply_one(mode, clipped * CONVERT_DIV24);
            *d = store_clamped_i24(dithered);
        }
    }

    /// Converts 24-bit signed PCM (stored in `i32`) to 16-bit signed PCM with dithering.
    pub fn i24_to_i16(&mut self, mode: DitherType, src: &[i32], dst: &mut [i16]) {
        assert_eq!(src.len(), dst.len());
        if matches!(mode, DitherType::Triangle | DitherType::Shaped) {
            self.reset();
        }
        for (&s, d) in src.iter().zip(dst.iter_mut()) {
            let f = (s as f32) / CONVERT_DIV24;
            let dithered = self.apply_one(mode, f * CONVERT_DIV16);
            *d = store_clamped_i16(dithered);
        }
    }
}

/// Lossless promotion of 16-bit signed PCM to 32-bit float.
#[inline]
pub fn i16_to_f32(src: &[i16], dst: &mut [f32]) {
    assert_eq!(src.len(), dst.len());
    for (&s, d) in src.iter().zip(dst.iter_mut()) {
        *d = f32::from(s) / CONVERT_DIV16;
    }
}

/// Lossless promotion of 24-bit signed PCM (in `i32`) to 32-bit float.
#[inline]
pub fn i24_to_f32(src: &[i32], dst: &mut [f32]) {
    assert_eq!(src.len(), dst.len());
    for (&s, d) in src.iter().zip(dst.iter_mut()) {
        *d = (s as f32) / CONVERT_DIV24;
    }
}

/// Lossless promotion of 16-bit signed PCM to 24-bit signed PCM (stored in `i32`).
#[inline]
pub fn i16_to_i24(src: &[i16], dst: &mut [i32]) {
    assert_eq!(src.len(), dst.len());
    for (&s, d) in src.iter().zip(dst.iter_mut()) {
        *d = i32::from(s) << 8;
    }
}

#[inline]
fn clip_float(x: f32) -> f32 {
    x.clamp(-1.0, 1.0)
}

#[inline]
fn store_clamped_i16(sample: f32) -> i16 {
    let x = sample.round_ties_even() as i32;
    x.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

#[inline]
fn store_clamped_i24(sample: f32) -> i32 {
    let x = sample.round_ties_even() as i32;
    x.clamp(-8_388_608, 8_388_607)
}
