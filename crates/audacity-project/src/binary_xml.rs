//! Audacity 3.7.9 binary XML serializer & deserializer (`ProjectSerializer.cpp`).
//!
//! Encodes and decodes the `(dict, doc)` BLOB pair stored in `.aup3` `project` and `autosave` tables,
//! supporting UTF-8 (charSize=1), UTF-16 (charSize=2), and UTF-32 (charSize=4) on decode.

use std::collections::HashMap;

pub const FT_CHAR_SIZE: u8 = 0;
pub const FT_START_TAG: u8 = 1;
pub const FT_END_TAG: u8 = 2;
pub const FT_STRING: u8 = 3;
pub const FT_INT: u8 = 4;
pub const FT_BOOL: u8 = 5;
pub const FT_LONG: u8 = 6;
pub const FT_LONG_LONG: u8 = 7;
pub const FT_SIZE_T: u8 = 8;
pub const FT_FLOAT: u8 = 9;
pub const FT_DOUBLE: u8 = 10;
pub const FT_DATA: u8 = 11;
pub const FT_RAW: u8 = 12;
pub const FT_PUSH: u8 = 13;
pub const FT_POP: u8 = 14;
pub const FT_NAME: u8 = 15;

/// Structured event in Audacity's binary XML stream.
#[derive(Debug, Clone, PartialEq)]
pub enum BinaryXmlEvent {
    StartTag(String),
    EndTag(String),
    AttrStr(String, String),
    AttrI32(String, i32),
    AttrBool(String, bool),
    AttrI64(String, i64),
    AttrU32(String, u32),
    AttrF32(String, f32, i32),
    AttrF64(String, f64, i32),
    Data(String),
    Raw(String),
}

/// Encodes XML events into Audacity's `(dict, doc)` binary blobs using UTF-8 (`charSize = 1`).
#[derive(Debug, Clone)]
pub struct BinaryXmlEncoder {
    dict: Vec<u8>,
    doc: Vec<u8>,
    names: HashMap<String, u16>,
}

impl Default for BinaryXmlEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl BinaryXmlEncoder {
    pub fn new() -> Self {
        Self {
            dict: vec![FT_CHAR_SIZE, 1],
            doc: Vec::new(),
            names: HashMap::new(),
        }
    }

    fn write_name(&mut self, name: &str) {
        let id = if let Some(&existing) = self.names.get(name) {
            existing
        } else {
            let new_id = self.names.len() as u16;
            self.names.insert(name.to_owned(), new_id);
            let bytes = name.as_bytes();
            self.dict.push(FT_NAME);
            self.dict.extend_from_slice(&new_id.to_le_bytes());
            self.dict
                .extend_from_slice(&(bytes.len() as u16).to_le_bytes());
            self.dict.extend_from_slice(bytes);
            new_id
        };
        self.doc.extend_from_slice(&id.to_le_bytes());
    }

    pub fn start_tag(&mut self, name: &str) {
        self.doc.push(FT_START_TAG);
        self.write_name(name);
    }

    pub fn end_tag(&mut self, name: &str) {
        self.doc.push(FT_END_TAG);
        self.write_name(name);
    }

    pub fn attr_str(&mut self, name: &str, value: &str) {
        self.doc.push(FT_STRING);
        self.write_name(name);
        let bytes = value.as_bytes();
        self.doc
            .extend_from_slice(&(bytes.len() as i32).to_le_bytes());
        self.doc.extend_from_slice(bytes);
    }

    pub fn attr_i32(&mut self, name: &str, value: i32) {
        self.doc.push(FT_INT);
        self.write_name(name);
        self.doc.extend_from_slice(&value.to_le_bytes());
    }

    pub fn attr_i64(&mut self, name: &str, value: i64) {
        self.doc.push(FT_LONG_LONG);
        self.write_name(name);
        self.doc.extend_from_slice(&value.to_le_bytes());
    }

    pub fn attr_bool(&mut self, name: &str, value: bool) {
        self.doc.push(FT_BOOL);
        self.write_name(name);
        self.doc.push(u8::from(value));
    }

    pub fn attr_f32(&mut self, name: &str, value: f32, digits: i32) {
        self.doc.push(FT_FLOAT);
        self.write_name(name);
        self.doc.extend_from_slice(&value.to_le_bytes());
        self.doc.extend_from_slice(&digits.to_le_bytes());
    }

    pub fn attr_f64(&mut self, name: &str, value: f64, digits: i32) {
        self.doc.push(FT_DOUBLE);
        self.write_name(name);
        self.doc.extend_from_slice(&value.to_le_bytes());
        self.doc.extend_from_slice(&digits.to_le_bytes());
    }

    pub fn write_data(&mut self, value: &str) {
        self.doc.push(FT_DATA);
        let bytes = value.as_bytes();
        self.doc
            .extend_from_slice(&(bytes.len() as i32).to_le_bytes());
        self.doc.extend_from_slice(bytes);
    }

    pub fn finish(self) -> (Vec<u8>, Vec<u8>) {
        (self.dict, self.doc)
    }
}

/// Decodes an Audacity `.aup3` `(dict, doc)` binary XML pair back into structured events.
pub fn decode_binary_xml(dict: &[u8], doc: &[u8]) -> Result<Vec<BinaryXmlEvent>, String> {
    let mut combined = Vec::with_capacity(dict.len() + doc.len());
    combined.extend_from_slice(dict);
    combined.extend_from_slice(doc);

    let mut pos = 0_usize;
    let mut char_size: u8 = 1;
    let mut ids: HashMap<u16, String> = HashMap::new();
    let mut stack: Vec<HashMap<u16, String>> = Vec::new();
    let mut events = Vec::new();

    let read_slice = |p: &mut usize, n: usize| -> Result<&[u8], String> {
        if *p + n > combined.len() {
            return Err("unexpected EOF in binary XML".to_owned());
        }
        let s = &combined[*p..*p + n];
        *p += n;
        Ok(s)
    };

    let decode_str = |raw: &[u8], cs: u8| -> Result<String, String> {
        match cs {
            1 => Ok(String::from_utf8_lossy(raw).into_owned()),
            2 => {
                let u16s: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| u16::from_le_bytes(c))
                    .collect();
                Ok(String::from_utf16_lossy(&u16s))
            }
            4 => {
                let mut out = String::new();
                for &c in raw.as_chunks::<4>().0 {
                    let code = u32::from_le_bytes(c);
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                    }
                }
                Ok(out)
            }
            other => Err(format!("unsupported charSize: {other}")),
        }
    };

    while pos < combined.len() {
        let tag = combined[pos];
        pos += 1;
        match tag {
            FT_CHAR_SIZE => {
                char_size = read_slice(&mut pos, 1)?[0];
            }
            FT_PUSH => {
                stack.push(std::mem::take(&mut ids));
            }
            FT_POP => {
                ids = stack.pop().ok_or("unbalanced FT_POP")?;
            }
            FT_NAME => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let len = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap()) as usize;
                let s = decode_str(read_slice(&mut pos, len)?, char_size)?;
                ids.insert(id, s);
            }
            FT_START_TAG => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown start tag id")?.clone();
                events.push(BinaryXmlEvent::StartTag(name));
            }
            FT_END_TAG => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown end tag id")?.clone();
                events.push(BinaryXmlEvent::EndTag(name));
            }
            FT_STRING => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let len = i32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap()) as usize;
                let val = decode_str(read_slice(&mut pos, len)?, char_size)?;
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrStr(name, val));
            }
            FT_INT | FT_LONG => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let val = i32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrI32(name, val));
            }
            FT_BOOL => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let val = read_slice(&mut pos, 1)?[0] != 0;
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrBool(name, val));
            }
            FT_LONG_LONG => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let val = i64::from_le_bytes(read_slice(&mut pos, 8)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrI64(name, val));
            }
            FT_SIZE_T => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let val = u32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrU32(name, val));
            }
            FT_FLOAT => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let val = f32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap());
                let digits = i32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrF32(name, val, digits));
            }
            FT_DOUBLE => {
                let id = u16::from_le_bytes(read_slice(&mut pos, 2)?.try_into().unwrap());
                let val = f64::from_le_bytes(read_slice(&mut pos, 8)?.try_into().unwrap());
                let digits = i32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap());
                let name = ids.get(&id).ok_or("unknown attr id")?.clone();
                events.push(BinaryXmlEvent::AttrF64(name, val, digits));
            }
            FT_DATA => {
                let len = i32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap()) as usize;
                let val = decode_str(read_slice(&mut pos, len)?, char_size)?;
                events.push(BinaryXmlEvent::Data(val));
            }
            FT_RAW => {
                let len = i32::from_le_bytes(read_slice(&mut pos, 4)?.try_into().unwrap()) as usize;
                let val = decode_str(read_slice(&mut pos, len)?, char_size)?;
                events.push(BinaryXmlEvent::Raw(val));
            }
            other => return Err(format!("unknown binary XML field type: {other}")),
        }
    }

    Ok(events)
}
