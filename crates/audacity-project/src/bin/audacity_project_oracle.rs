//! JSONL differential oracle binary for `audacity-project`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_project::{
    calc_summary, BinaryXmlEncoder, AUDACITY_APPLICATION_ID, AUDACITY_PAGE_SIZE,
    AUDACITY_USER_VERSION,
};
use serde_json::{json, Value};

fn to_hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 0x0F) as usize] as char);
    }
    s
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "aup3_header_constants" => json!({
            "ok": true,
            "result": {
                "application_id": AUDACITY_APPLICATION_ID,
                "user_version": AUDACITY_USER_VERSION,
                "page_size": AUDACITY_PAGE_SIZE,
            }
        }),
        "calc_summary" => {
            let samples: Vec<f32> = args["samples"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|x| x.as_f64().unwrap_or(0.0) as f32)
                .collect();
            let s = calc_summary(&samples);
            let valid256 = samples.len().div_ceil(256);
            let mut flat: Vec<f64> = Vec::new();
            flat.push(f64::from(s.sum_min));
            flat.push(f64::from(s.sum_max));
            flat.push(f64::from(s.sum_rms));
            for &v in &s.summary64k {
                flat.push(f64::from(v));
            }
            for &v in s.summary256.iter().take(valid256 * 3) {
                flat.push(f64::from(v));
            }
            json!({ "ok": true, "result": flat })
        }
        "binary_xml_encode" => {
            let mut enc = BinaryXmlEncoder::new();
            for ev in args["events"].as_array().unwrap_or(&vec![]) {
                let kind = ev["kind"].as_str().unwrap_or("");
                let name = ev["name"].as_str().unwrap_or("");
                match kind {
                    "start" => enc.start_tag(name),
                    "end" => enc.end_tag(name),
                    "attr_str" => enc.attr_str(name, ev["value"].as_str().unwrap_or("")),
                    "attr_i32" => enc.attr_i32(name, ev["value"].as_i64().unwrap_or(0) as i32),
                    "attr_i64" => {
                        let v: i64 = ev["value"].as_str().unwrap_or("0").parse().unwrap_or(0);
                        enc.attr_i64(name, v);
                    }
                    "attr_bool" => enc.attr_bool(name, ev["value"].as_bool().unwrap_or(false)),
                    "attr_f64" => {
                        let v = ev["value"].as_f64().unwrap_or(0.0);
                        let d = ev.get("digits").and_then(Value::as_i64).unwrap_or(-1) as i32;
                        enc.attr_f64(name, v, d);
                    }
                    "data" => enc.write_data(ev["value"].as_str().unwrap_or("")),
                    _ => {}
                }
            }
            let (dict, doc) = enc.finish();
            json!({
                "ok": true,
                "result": {
                    "dict_hex": to_hex(&dict),
                    "doc_hex": to_hex(&doc),
                }
            })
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
