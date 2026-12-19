//! Audio sample format identifiers and sample-count positions.
//!
//! Numeric discriminants match Audacity 3.7.9's persistent `.aup3` SQLite values.

/// Supported sample formats, preserving Audacity's exact `.aup3` integer codes.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SampleFormat {
    Undefined = 0,
    Int16 = 0x0002_0001,
    Int24 = 0x0004_0001,
    Float = 0x0004_000F,
}

impl SampleFormat {
    /// Returns the storage size in bytes per sample (matching `SAMPLE_SIZE`).
    #[inline]
    pub const fn byte_size(self) -> usize {
        ((self as u32) >> 16) as usize
    }

    /// Parses a persisted `.aup3` integer code into a `SampleFormat`.
    pub const fn from_aup3_code(code: u32) -> Option<Self> {
        match code {
            0x0002_0001 => Some(Self::Int16),
            0x0004_0001 => Some(Self::Int24),
            0x0004_000F => Some(Self::Float),
            0 => Some(Self::Undefined),
            _ => None,
        }
    }
}

/// Wide 64-bit sample position / offset type matching Audacity's `sampleCount`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SampleCount(pub i64);

impl SampleCount {
    #[inline]
    pub const fn new(v: i64) -> Self {
        Self(v)
    }

    #[inline]
    pub const fn as_i64(self) -> i64 {
        self.0
    }

    #[inline]
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}
