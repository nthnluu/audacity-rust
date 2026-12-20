//! # audacity-formats
//!
//! Audacity 3.7.9 string/format utilities: 128-bit UUIDs, URL encoding/decoding,
//! URI & query parsing, strict numeric parsing/formatting, UTF-8 XML serialization,
//! and audio metadata tags—differentially verified against upstream C++.

pub mod chars;
pub mod tags;
pub mod url;
pub mod uuid;
pub mod xml;

pub use chars::{
    from_chars_bool, from_chars_f64_exact, from_chars_i64, from_chars_u64, to_chars_i64, ParseErr,
    ParseResult,
};
pub use tags::{
    Tags, TAG_ALBUM, TAG_ARTIST, TAG_COMMENTS, TAG_GENRE, TAG_TITLE, TAG_TRACK, TAG_YEAR,
};
pub use url::{parse_uri, parse_uri_query, url_decode, url_encode, UriFields};
pub use uuid::Uuid;
pub use xml::{xml_escape_utf8, XmlUtf8Writer};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_braced_round_trip() {
        let u = Uuid::from_audacity_str("{550E8400-E29B-41D4-A716-446655440000}");
        assert!(!u.is_nil());
        assert_eq!(
            u.to_canonical_string(),
            "550e8400-e29b-41d4-a716-446655440000"
        );
        assert_eq!(u.to_hex_string(), "550e8400e29b41d4a716446655440000");
    }

    #[test]
    fn xml_writer_tags_output() {
        let mut tags = Tags::new();
        tags.set(TAG_TITLE, "Demo <1> & \"Final\"");
        let mut w = XmlUtf8Writer::new();
        tags.write_xml(&mut w);
        assert_eq!(
            w.into_string(),
            "<tags><tag name=\"TITLE\" value=\"Demo &lt;1&gt; &amp; &quot;Final&quot;\"/></tags>"
        );
    }
}
