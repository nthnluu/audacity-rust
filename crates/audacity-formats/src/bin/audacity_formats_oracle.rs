//! JSONL differential oracle binary for `audacity-formats`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_formats::{
    from_chars_bool, from_chars_f64_exact, from_chars_i64, from_chars_u64, parse_uri,
    parse_uri_query, to_chars_i64, url_decode, url_encode, xml_escape_utf8, Uuid,
};
use serde_json::{json, Map, Value};

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "uuid_parse_format" => {
            let s = args["input"].as_str().unwrap_or("");
            let u = Uuid::from_audacity_str(s);
            json!({
                "ok": true,
                "result": {
                    "is_nil": u.is_nil(),
                    "canonical": u.to_canonical_string(),
                    "hex": u.to_hex_string(),
                }
            })
        }
        "url_encode" => {
            let s = args["input"].as_str().unwrap_or("");
            json!({ "ok": true, "result": url_encode(s) })
        }
        "url_decode" => {
            let s = args["input"].as_str().unwrap_or("");
            json!({ "ok": true, "result": url_decode(s) })
        }
        "parse_uri" => {
            let u = args["uri"].as_str().unwrap_or("");
            let f = parse_uri(u);
            json!({
                "ok": true,
                "result": {
                    "scheme": f.scheme,
                    "user_info": f.user_info,
                    "host": f.host,
                    "port": f.port,
                    "path": f.path,
                    "query": f.query,
                    "fragment": f.fragment,
                }
            })
        }
        "parse_uri_query" => {
            let q = args["query"].as_str().unwrap_or("");
            let delim = args.get("delimiter").and_then(Value::as_str).unwrap_or("&");
            let map = parse_uri_query(q, delim);
            let mut obj = Map::new();
            for (k, v) in map {
                obj.insert(k.to_owned(), Value::String(v.to_owned()));
            }
            json!({ "ok": true, "result": Value::Object(obj) })
        }
        "from_chars_i64" => {
            let s = args["input"].as_str().unwrap_or("");
            let res = from_chars_i64(s);
            json!({
                "ok": true,
                "result": {
                    "ec": res.err.as_str(),
                    "consumed": res.consumed,
                    "value": res.value.to_string(),
                }
            })
        }
        "from_chars_u64" => {
            let s = args["input"].as_str().unwrap_or("");
            let res = from_chars_u64(s);
            json!({
                "ok": true,
                "result": {
                    "ec": res.err.as_str(),
                    "consumed": res.consumed,
                    "value": res.value.to_string(),
                }
            })
        }
        "from_chars_bool" => {
            let s = args["input"].as_str().unwrap_or("");
            let res = from_chars_bool(s);
            json!({
                "ok": true,
                "result": {
                    "ec": res.err.as_str(),
                    "consumed": res.consumed,
                    "value": res.value,
                }
            })
        }
        "from_chars_f64" => {
            let s = args["input"].as_str().unwrap_or("");
            match from_chars_f64_exact(s) {
                Some(v) => json!({ "ok": true, "result": v }),
                None => json!({ "ok": false, "error": "parse_failed" }),
            }
        }
        "to_chars_i64" => {
            let s = args["value"].as_str().unwrap_or("0");
            match s.parse::<i64>() {
                Ok(v) => json!({ "ok": true, "result": to_chars_i64(v) }),
                Err(_) => json!({ "ok": false, "error": "overflow" }),
            }
        }
        "xml_escape" => {
            let s = args["input"].as_str().unwrap_or("");
            json!({ "ok": true, "result": xml_escape_utf8(s) })
        }
        other => json!({ "ok": false, "error": format!("unknown_op:{other}") }),
    }
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(&line) {
            Ok(req) => handle_case(&req),
            Err(e) => json!({ "ok": false, "error": format!("parse_error:{e}") }),
        };
        let _ = writeln!(out, "{resp}");
    }
    let _ = out.flush();
}
