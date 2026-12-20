//! UTF-8 XML escaping and compact XML writer compatible with Audacity 3.7.9 `.aup3` projects.
//!
//! Ported from `libraries/lib-xml/XMLWriter.cpp` (`XMLUtf8BufferWriter`).

/// Expat-compatible ASCII control-character allow table (only `\t`, `\n`, `\r` allowed <= 0x1F).
const XML_COMPAT_ASCII: [bool; 32] = [
    false, false, false, false, false, false, false, false, false, true, true, false, false, true,
    false, false, false, false, false, false, false, false, false, false, false, false, false,
    false, false, false, false, false,
];

/// Escapes UTF-8 text for XML attributes and content, stripping expat-incompatible control chars.
pub fn xml_escape_utf8(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if (c as u32) <= 0x1F => {
                if XML_COMPAT_ASCII[c as usize] {
                    out.push(c);
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Compact UTF-8 XML buffer writer matching Audacity's `XMLUtf8BufferWriter`.
#[derive(Debug, Default, Clone)]
pub struct XmlUtf8Writer {
    buf: String,
    in_tag: bool,
}

impl XmlUtf8Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start_tag(&mut self, name: &str) {
        if self.in_tag {
            self.buf.push('>');
        }
        self.buf.push('<');
        self.buf.push_str(name);
        self.in_tag = true;
    }

    pub fn end_tag(&mut self, name: &str) {
        if self.in_tag {
            self.buf.push_str("/>");
            self.in_tag = false;
        } else {
            self.buf.push_str("</");
            self.buf.push_str(name);
            self.buf.push('>');
        }
    }

    pub fn write_attr_str(&mut self, name: &str, value: &str) {
        assert!(self.in_tag, "write_attr called outside open tag");
        self.buf.push(' ');
        self.buf.push_str(name);
        self.buf.push_str("=\"");
        self.buf.push_str(&xml_escape_utf8(value));
        self.buf.push('"');
    }

    pub fn write_attr_i64(&mut self, name: &str, value: i64) {
        self.write_attr_str(name, &value.to_string());
    }

    pub fn write_attr_bool(&mut self, name: &str, value: bool) {
        self.write_attr_i64(name, i64::from(value));
    }

    pub fn write_attr_f64(&mut self, name: &str, value: f64) {
        self.write_attr_str(name, &format!("{value}"));
    }

    pub fn write_data(&mut self, value: &str) {
        if self.in_tag {
            self.buf.push('>');
            self.in_tag = false;
        }
        self.buf.push_str(&xml_escape_utf8(value));
    }

    pub fn write_subtree(&mut self, raw_xml: &str) {
        if self.in_tag {
            self.buf.push('>');
            self.in_tag = false;
        }
        self.buf.push_str(raw_xml);
    }

    pub fn into_string(self) -> String {
        self.buf
    }

    pub fn as_str(&self) -> &str {
        &self.buf
    }
}
