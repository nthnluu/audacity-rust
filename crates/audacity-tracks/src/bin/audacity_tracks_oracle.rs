//! JSONL differential oracle binary for `audacity-tracks`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_tracks::{Envelope, WaveTrack};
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
        "envelope_get_values" => {
            let mut env = Envelope::new(
                args["exponential"].as_bool().unwrap_or(true),
                args["min_val"].as_f64().unwrap_or(0.001),
                args["max_val"].as_f64().unwrap_or(2.0),
                args["default_val"].as_f64().unwrap_or(1.0),
            );
            env.set_offset(args["offset"].as_f64().unwrap_or(0.0));
            for pt in args["points"].as_array().unwrap_or(&vec![]) {
                env.insert_or_replace(
                    pt["t"].as_f64().unwrap_or(0.0),
                    pt["val"].as_f64().unwrap_or(1.0),
                );
            }
            let len = args["len"].as_u64().unwrap_or(0) as usize;
            let mut buf = vec![0.0_f64; len];
            env.get_values(
                &mut buf,
                args["t0"].as_f64().unwrap_or(0.0),
                args["tstep"].as_f64().unwrap_or(0.01),
            );
            json!({ "ok": true, "result": buf })
        }
        "wave_edit_ops" => {
            let samples = read_f32_vec(&args["samples"]);
            let sr = args["sample_rate"].as_f64().unwrap_or(44100.0);
            let t0 = args["t0"].as_f64().unwrap_or(0.0);
            let t1 = args["t1"].as_f64().unwrap_or(0.0);
            let action = args["action"].as_str().unwrap_or("");
            let mut track = WaveTrack::from_mono("T", sr, samples);
            match action {
                "silence" => track.silence_range(t0, t1),
                "delete" => track.delete_range(t0, t1),
                "trim" => track.trim_to(t0, t1),
                "paste" => {
                    let paste = read_f32_vec(&args["paste_samples"]);
                    track.paste_range(t0, t1, &[paste]);
                }
                _ => return json!({ "ok": false, "error": format!("unknown_action:{action}") }),
            }
            let out: Vec<f64> = track
                .render_flat()
                .into_iter()
                .next()
                .unwrap_or_default()
                .into_iter()
                .map(f64::from)
                .collect();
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
