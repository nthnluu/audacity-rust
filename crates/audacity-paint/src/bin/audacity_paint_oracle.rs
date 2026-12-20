//! JSONL differential oracle binary for `audacity-paint`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_fft::{new_window_func, power_spectrum, WindowFunc};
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
        "spectrogram_stft_tile" => {
            let samples = read_f32_vec(&args["samples"]);
            let sr = args["sample_rate"].as_f64().unwrap_or(44_100.0);
            let hpos = args["hpos"].as_f64().unwrap_or(0.0);
            let zoom = args["zoom"].as_f64().unwrap_or(500.0);
            let width = args["width"].as_u64().unwrap_or(0) as usize;
            let height = args["height"].as_u64().unwrap_or(0) as usize;
            let fft_len = (args["fft_size"].as_u64().unwrap_or(256) as usize)
                .next_power_of_two()
                .max(64);
            let half = fft_len / 2;
            let mut frame = vec![0.0_f32; fft_len];
            let mut ps = vec![0.0_f32; half + 1];
            let mut out = Vec::with_capacity(width * height);

            for x in 0..width {
                let t = hpos + (x as f64) / zoom;
                let center = (t * sr).round() as isize;
                let start = center - (half as isize);
                for (i, slot) in frame.iter_mut().enumerate() {
                    let idx = start + (i as isize);
                    *slot = if idx >= 0 && (idx as usize) < samples.len() {
                        samples[idx as usize]
                    } else {
                        0.0
                    };
                }
                new_window_func(WindowFunc::Hann, false, &mut frame);
                power_spectrum(&frame, &mut ps);
                let normed = normalize_spectrogram_db(&ps[..half], 20.0, 80.0);
                for y in 0..height {
                    let frac = 1.0 - (y as f64) / (height.max(1) as f64);
                    let bin = ((frac * (half as f64)) as usize).min(half - 1);
                    out.push(normed[bin]);
                }
            }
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
