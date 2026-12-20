//! Audacity macro command line parser (`CommandName: Key="Value" Key2=123`).
//!
//! Mirrors Audacity 3.7.9 `CommandBuilder` / `ShuttleCli` key-value parameter syntax.

use std::collections::BTreeMap;

/// Result of parsing a single Audacity macro/scripting command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMacroLine {
    pub valid: bool,
    pub name: String,
    pub params: BTreeMap<String, String>,
}

impl ParsedMacroLine {
    pub fn get_str<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.params.get(key).map_or(default, String::as_str)
    }

    pub fn get_f64(&self, key: &str, default: f64) -> f64 {
        self.params
            .get(key)
            .filter(|s| !s.is_empty())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(default)
    }

    pub fn get_i32(&self, key: &str, default: i32) -> i32 {
        self.params
            .get(key)
            .filter(|s| !s.is_empty())
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(default)
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.get_i32(key, i32::from(default)) != 0
    }
}

/// Parses one Audacity macro line (`CommandName: Key="Val" Key2='Val2' Key3=1.0`).
///
/// Blank lines and `#` comment lines return `ParsedMacroLine { valid: false, .. }`.
pub fn parse_macro_line(raw: &str) -> ParsedMacroLine {
    let line = raw.trim();
    if line.is_empty() || line.starts_with('#') {
        return ParsedMacroLine {
            valid: false,
            name: String::new(),
            params: BTreeMap::new(),
        };
    }

    let (name, param_str) = if let Some(colon) = line.find(':') {
        (line[..colon].trim(), &line[colon + 1..])
    } else if let Some(sp) = line.find(char::is_whitespace) {
        (&line[..sp], &line[sp..])
    } else {
        (line, "")
    };

    if name.is_empty() {
        return ParsedMacroLine {
            valid: false,
            name: String::new(),
            params: BTreeMap::new(),
        };
    }

    let mut params = BTreeMap::new();
    let bytes = param_str.as_bytes();
    let n = bytes.len();
    let mut i = 0;

    while i < n {
        while i < n && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        let key_start = i;
        while i < n && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = &param_str[key_start..i];
        if i >= n || bytes[i] != b'=' {
            if !key.is_empty() {
                params.insert(key.to_owned(), String::new());
            }
            continue;
        }
        i += 1; // skip '='
        let val = if i < n && (bytes[i] == b'"' || bytes[i] == b'\'') {
            let quote = bytes[i];
            i += 1;
            let val_start = i;
            while i < n && bytes[i] != quote {
                i += 1;
            }
            let v = &param_str[val_start..i];
            if i < n && bytes[i] == quote {
                i += 1;
            }
            v
        } else {
            let val_start = i;
            while i < n && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            &param_str[val_start..i]
        };

        if !key.is_empty() {
            params.insert(key.to_owned(), val.to_owned());
        }
    }

    ParsedMacroLine {
        valid: true,
        name: name.to_owned(),
        params,
    }
}

/// Parses a multi-line Audacity macro script into valid commands.
pub fn parse_macro_script(script: &str) -> Vec<ParsedMacroLine> {
    script
        .lines()
        .map(parse_macro_line)
        .filter(|c| c.valid)
        .collect()
}
