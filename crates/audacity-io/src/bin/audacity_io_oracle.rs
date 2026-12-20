//! JSONL differential oracle binary for `audacity-io`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_io::{encode_wav, measure_peak_rms, WavFormat};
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

fn read_f32_vec(v: &Value) -> Vec<f32> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
        .unwrap_or_default()
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "wav_encode_hex" => {
            let chs: Vec<Vec<f32>> = args["channels"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(read_f32_vec)
                .collect();
            let sr = args["sample_rate"].as_u64().unwrap_or(44_100) as u32;
            let fmt = match args["format"].as_str().unwrap_or("i16") {
                "i24" => WavFormat::Pcm24,
                "f32" => WavFormat::Float32,
                _ => WavFormat::Pcm16,
            };
            let bytes = encode_wav(&chs, sr, fmt);
            json!({ "ok": true, "result": to_hex(&bytes) })
        }
        "meter_peak_rms" => {
            let samples = read_f32_vec(&args["samples"]);
            let m = measure_peak_rms(&samples);
            json!({
                "ok": true,
                "result": [f64::from(m.peak), f64::from(m.rms), m.peak_db, m.rms_db]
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
