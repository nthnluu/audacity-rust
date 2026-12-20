//! Platform-independent 16-byte UUID parsing and formatting.
//!
//! Ported from `libraries/lib-uuid/Uuid.cpp`.

use std::fmt;

const UUID_LENGTH: usize = 36;
const BRACED_UUID_LENGTH: usize = 38;

/// 128-bit UUID matching Audacity's `audacity::Uuid`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uuid([u8; 16]);

impl Uuid {
    pub const fn nil() -> Self {
        Self([0; 16])
    }

    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    pub fn is_nil(&self) -> bool {
        self.0.iter().all(|&b| b == 0)
    }

    /// Parses canonical (`36`-char) or braced (`38`-char) UUID strings, returning `Uuid::nil()`
    /// on invalid input to match Audacity's `Uuid::FromString`.
    pub fn from_audacity_str(s: &str) -> Self {
        let bytes = s.as_bytes();
        let len = bytes.len();
        if len == 0 {
            return Self::nil();
        }
        let has_braces = bytes[0] == b'{';
        if has_braces && (len != BRACED_UUID_LENGTH || bytes[len - 1] != b'}') {
            return Self::nil();
        }
        if !has_braces && len != UUID_LENGTH {
            return Self::nil();
        }

        let start = usize::from(has_braces);
        let end = len - start;
        let slice = &bytes[start..end];
        let mut idx = 0_usize;
        let mut out = [0_u8; 16];

        for byte in &mut out {
            if idx + 2 > slice.len() {
                return Self::nil();
            }
            let Some(hi) = hex_val(slice[idx]) else {
                return Self::nil();
            };
            let Some(lo) = hex_val(slice[idx + 1]) else {
                return Self::nil();
            };
            *byte = (hi << 4) | lo;
            idx += 2;
            if idx < slice.len() && slice[idx] == b'-' {
                idx += 1;
            }
        }

        Self(out)
    }

    /// Canonical lowercase dashed UUID string (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`).
    pub fn to_canonical_string(&self) -> String {
        let d = &self.0;
        format!(
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7],
            d[8], d[9], d[10], d[11], d[12], d[13], d[14], d[15]
        )
    }

    /// Lowercase 32-char hexadecimal string without dashes.
    pub fn to_hex_string(&self) -> String {
        let mut s = String::with_capacity(32);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for &b in &self.0 {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0F) as usize] as char);
        }
        s
    }
}

impl fmt::Display for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_canonical_string())
    }
}

#[inline]
pub(crate) fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
