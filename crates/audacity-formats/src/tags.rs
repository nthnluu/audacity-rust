//! Project & audio file metadata tags (`TAG_TITLE`, `TAG_ARTIST`, etc.).
//!
//! Ported from `libraries/lib-tags/Tags.cpp`.

use std::collections::BTreeMap;

use crate::xml::XmlUtf8Writer;

pub const TAG_TITLE: &str = "TITLE";
pub const TAG_ARTIST: &str = "ARTIST";
pub const TAG_ALBUM: &str = "ALBUM";
pub const TAG_TRACK: &str = "TRACKNUMBER";
pub const TAG_YEAR: &str = "YEAR";
pub const TAG_GENRE: &str = "GENRE";
pub const TAG_COMMENTS: &str = "COMMENTS";

/// Key-value metadata map serialized inside Audacity `.aup3` projects (`<tags><tag .../></tags>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    entries: BTreeMap<String, String>,
}

impl Tags {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let k = name.into();
        let v = value.into();
        if v.is_empty() {
            self.entries.remove(&k);
        } else {
            self.entries.insert(k, v);
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries.get(name).map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn write_xml(&self, writer: &mut XmlUtf8Writer) {
        writer.start_tag("tags");
        for (k, v) in &self.entries {
            writer.start_tag("tag");
            writer.write_attr_str("name", k);
            writer.write_attr_str("value", v);
            writer.end_tag("tag");
        }
        writer.end_tag("tags");
    }
}
