//! Locale-independent numeric parsing and formatting matching `FromChars.cpp` / `ToChars.cpp`.

/// Status codes matching `FromCharsResult::ec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseErr {
    Ok,
    InvalidArgument,
    OutOfRange,
}

impl ParseErr {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::InvalidArgument => "invalid_argument",
            Self::OutOfRange => "out_of_range",
        }
    }
}

/// Result of parsing a numeric prefix from a byte slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseResult<T> {
    pub value: T,
    pub consumed: usize,
    pub err: ParseErr,
}

/// Parses a signed 64-bit integer prefix matching Audacity's `FromChars(..., long long&)`.
pub fn from_chars_i64(input: &str) -> ParseResult<i64> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return ParseResult {
            value: 0,
            consumed: 0,
            err: ParseErr::InvalidArgument,
        };
    }

    let is_neg = bytes[0] == b'-';
    let start = usize::from(is_neg);
    if start >= bytes.len() || !bytes[start].is_ascii_digit() {
        return ParseResult {
            value: 0,
            consumed: 0,
            err: ParseErr::InvalidArgument,
        };
    }

    let max_mag: u64 = if is_neg {
        (i64::MAX as u64) + 1
    } else {
        i64::MAX as u64
    };

    let mut acc: u64 = u64::from(bytes[start] - b'0');
    let mut idx = start + 1;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        let d = u64::from(bytes[idx] - b'0');
        let Some(next) = acc.checked_mul(10).and_then(|v| v.checked_add(d)) else {
            return ParseResult {
                value: 0,
                consumed: idx,
                err: ParseErr::OutOfRange,
            };
        };
        if next > max_mag {
            return ParseResult {
                value: 0,
                consumed: idx,
                err: ParseErr::OutOfRange,
            };
        }
        acc = next;
        idx += 1;
    }

    let value = if is_neg {
        0_u64.wrapping_sub(acc) as i64
    } else {
        acc as i64
    };
    ParseResult {
        value,
        consumed: idx,
        err: ParseErr::Ok,
    }
}

/// Parses an unsigned 64-bit integer prefix matching Audacity's `FromChars(..., unsigned long long&)`.
pub fn from_chars_u64(input: &str) -> ParseResult<u64> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() {
        return ParseResult {
            value: 0,
            consumed: 0,
            err: ParseErr::InvalidArgument,
        };
    }

    let mut acc: u64 = u64::from(bytes[0] - b'0');
    let mut idx = 1;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        let d = u64::from(bytes[idx] - b'0');
        let Some(next) = acc.checked_mul(10).and_then(|v| v.checked_add(d)) else {
            return ParseResult {
                value: 0,
                consumed: idx,
                err: ParseErr::OutOfRange,
            };
        };
        acc = next;
        idx += 1;
    }

    ParseResult {
        value: acc,
        consumed: idx,
        err: ParseErr::Ok,
    }
}

/// Parses `"0"` or `"1"` matching Audacity's `FromChars(..., bool&)`.
pub fn from_chars_bool(input: &str) -> ParseResult<bool> {
    match input.as_bytes().first() {
        Some(b'0') => ParseResult {
            value: false,
            consumed: 1,
            err: ParseErr::Ok,
        },
        Some(b'1') => ParseResult {
            value: true,
            consumed: 1,
            err: ParseErr::Ok,
        },
        _ => ParseResult {
            value: false,
            consumed: 0,
            err: ParseErr::InvalidArgument,
        },
    }
}

/// Strictly parses a full string as `f64` (rejecting trailing characters).
pub fn from_chars_f64_exact(input: &str) -> Option<f64> {
    if input.is_empty() || input.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let val = input.parse::<f64>().ok()?;
    if val.is_finite() {
        Some(val)
    } else {
        None
    }
}

/// Formats a signed 64-bit integer to decimal string matching `ToChars`.
pub fn to_chars_i64(val: i64) -> String {
    val.to_string()
}
