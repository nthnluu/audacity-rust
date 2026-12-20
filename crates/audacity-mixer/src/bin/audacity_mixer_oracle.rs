//! JSONL differential oracle binary for `audacity-mixer`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_mixer::{audacity_pan_gains, mix_tracks_stereo, resample_linear};
use audacity_tracks::WaveTrack;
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
        "pan_gains" => {
            let g = args["gain"].as_f64().unwrap_or(1.0) as f32;
            let p = args["pan"].as_f64().unwrap_or(0.0) as f32;
            let (l, r) = audacity_pan_gains(g, p);
            json!({ "ok": true, "result": [f64::from(l), f64::from(r)] })
        }
        "resample_linear" => {
            let src = read_f32_vec(&args["samples"]);
            let out: Vec<f64> = resample_linear(
                &src,
                args["src_rate"].as_f64().unwrap_or(44100.0),
                args["dst_rate"].as_f64().unwrap_or(44100.0),
            )
            .into_iter()
            .map(f64::from)
            .collect();
            json!({ "ok": true, "result": out })
        }
        "mix_stereo" => {
            let out_rate = args["out_rate"].as_f64().unwrap_or(48000.0);
            let mut tracks = Vec::new();
            for t in args["tracks"].as_array().unwrap_or(&vec![]) {
                let sr = t["sample_rate"].as_f64().unwrap_or(48000.0);
                let chs: Vec<Vec<f32>> = t["channels"]
                    .as_array()
                    .unwrap_or(&vec![])
                    .iter()
                    .map(read_f32_vec)
                    .collect();
                let mut tr = WaveTrack::from_channels("T", sr, chs);
                tr.gain = t["gain"].as_f64().unwrap_or(1.0) as f32;
                tr.pan = t["pan"].as_f64().unwrap_or(0.0) as f32;
                tr.muted = t["muted"].as_bool().unwrap_or(false);
                tr.solo = t["solo"].as_bool().unwrap_or(false);
                tracks.push(tr);
            }
            let (l, r) = mix_tracks_stereo(&tracks, out_rate);
            let mut interleaved = Vec::with_capacity(l.len() * 2);
            for (&a, &b) in l.iter().zip(r.iter()) {
                interleaved.push(f64::from(a));
                interleaved.push(f64::from(b));
            }
            json!({ "ok": true, "result": interleaved })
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
