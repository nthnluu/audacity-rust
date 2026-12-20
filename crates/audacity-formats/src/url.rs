//! URL percent-encoding/decoding and URI / query parsing.
//!
//! Ported from `libraries/lib-string-utils/{UrlEncode,UrlDecode,UriParser}.cpp`.

use std::collections::BTreeMap;

use crate::uuid::hex_val;

/// Percent-encodes UTF-8 bytes leaving RFC 3986 unreserved characters intact.
pub fn url_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'~' | b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Decodes `%XX` hex escapes, stopping cleanly on truncated trailing escapes
/// (matching Audacity's `UrlDecode`).
pub fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0_usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
        } else {
            if i + 2 >= bytes.len() {
                break;
            }
            let hi = hex_val(bytes[i + 1]).unwrap_or(0);
            let lo = hex_val(bytes[i + 2]).unwrap_or(0);
            out.push((hi << 4) | lo);
            i += 3;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parsed URI components matching Audacity's `UriFields`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UriFields<'a> {
    pub scheme: &'a str,
    pub user_info: &'a str,
    pub host: &'a str,
    pub port: &'a str,
    pub path: &'a str,
    pub query: &'a str,
    pub fragment: &'a str,
}

/// Splits a URI string into components matching Audacity's `ParseUri`.
pub fn parse_uri(mut uri: &str) -> UriFields<'_> {
    let mut result = UriFields::default();

    if let Some(pos) = uri.find("://") {
        result.scheme = &uri[..pos];
        uri = &uri[pos + 3..];
    }

    if let Some(pos) = uri.find('#') {
        result.fragment = &uri[pos + 1..];
        uri = &uri[..pos];
    }

    if let Some(pos) = uri.find('?') {
        result.query = &uri[pos + 1..];
        uri = &uri[..pos];
    }

    if let Some(pos) = uri.find('/') {
        result.path = &uri[pos + 1..];
        uri = &uri[..pos];
    }

    if let Some(pos) = uri.find('@') {
        result.user_info = &uri[..pos];
        uri = &uri[pos + 1..];
    }

    if let Some(pos) = uri.find(':') {
        result.port = &uri[pos + 1..];
        uri = &uri[..pos];
    }

    result.host = uri;
    result
}

/// Parses a delimited query string into key/value pairs matching Audacity's `ParseUriQuery`.
pub fn parse_uri_query<'a>(mut query: &'a str, delimiter: &str) -> BTreeMap<&'a str, &'a str> {
    let mut result = BTreeMap::new();
    while !query.is_empty() {
        let (item, rest) = match query.find(delimiter) {
            Some(pos) => (&query[..pos], &query[pos + 1..]),
            None => (query, ""),
        };
        query = rest;

        let (k, v) = match item.find('=') {
            Some(pos) => (&item[..pos], &item[pos + 1..]),
            None => (item, ""),
        };
        result.entry(k).or_insert(v);
    }
    result
}
