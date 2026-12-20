//! JSONL differential oracle binary for `audacity-paint`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_paint::{compute_waveform_columns, normalize_spectrogram_db};
use serde_json::{json, Value};

fn read_f32_vec(v: &Value) -> Vec<f32> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
        .unwrap_or_default()
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "waveform_columns" => {
            let samples = read_f32_vec(&args["samples"]);
            let cols = compute_waveform_columns(
                &samples,
                args["sample_rate"].as_f64().unwrap_or(44_100.0),
                args["hpos"].as_f64().unwrap_or(0.0),
                args["zoom"].as_f64().unwrap_or(100.0),
                args["width"].as_u64().unwrap_or(0) as usize,
            );
            let mut flat = Vec::with_capacity(cols.len() * 3);
            for c in cols {
                flat.push(f64::from(c.min));
                flat.push(f64::from(c.max));
                flat.push(f64::from(c.rms));
            }
            json!({ "ok": true, "result": flat })
        }
        "spectrogram_norm_db" => {
            let power = read_f32_vec(&args["power"]);
            let out = normalize_spectrogram_db(
                &power,
                args["gain_db"].as_f64().unwrap_or(20.0),
                args["range_db"].as_f64().unwrap_or(80.0),
            );
            json!({ "ok": true, "result": out })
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
