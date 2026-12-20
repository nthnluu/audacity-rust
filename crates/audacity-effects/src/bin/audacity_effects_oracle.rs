//! JSONL differential oracle binary for `audacity-effects`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_effects::{
    amplify, apply_reverb_mono, compressor, echo, fade_in, fade_out, generate_tone, invert,
    normalize, repeat, reverse, CompressorParams, ReverbParams, Waveform,
};
use serde_json::{json, Value};

fn read_f32_vec(v: &Value) -> Vec<f32> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
        .unwrap_or_default()
}

fn f32_to_json(v: &[f32]) -> Value {
    Value::Array(v.iter().map(|&x| json!(f64::from(x))).collect())
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "reverb_libsox" => {
            let input = read_f32_vec(&args["samples"]);
            let sr = args["sample_rate"].as_f64().unwrap_or(44_100.0);
            let params = ReverbParams {
                room_scale: args["room_scale"].as_f64().unwrap_or(75.0),
                pre_delay_ms: args["pre_delay_ms"].as_f64().unwrap_or(10.0),
                reverberance: args["reverberance"].as_f64().unwrap_or(50.0),
                hf_damping: args["hf_damping"].as_f64().unwrap_or(50.0),
                tone_low: args["tone_low"].as_f64().unwrap_or(100.0),
                tone_high: args["tone_high"].as_f64().unwrap_or(100.0),
                wet_gain_db: args["wet_gain_db"].as_f64().unwrap_or(-1.0),
                dry_gain_db: args["dry_gain_db"].as_f64().unwrap_or(-1.0),
                stereo_depth: args["stereo_depth"].as_f64().unwrap_or(100.0),
                wet_only: args["wet_only"].as_bool().unwrap_or(false),
            };
            let out = apply_reverb_mono(&input, sr, &params);
            json!({ "ok": true, "result": f32_to_json(&out) })
        }
        "amplify" => {
            let mut s = read_f32_vec(&args["samples"]);
            amplify(&mut s, args["db"].as_f64().unwrap_or(0.0));
            json!({ "ok": true, "result": f32_to_json(&s) })
        }
        "normalize" => {
            let mut s = read_f32_vec(&args["samples"]);
            normalize(
                &mut s,
                args["target_db"].as_f64().unwrap_or(-1.0),
                args["remove_dc"].as_bool().unwrap_or(true),
            );
            json!({ "ok": true, "result": f32_to_json(&s) })
        }
        "fade" => {
            let mut s = read_f32_vec(&args["samples"]);
            if args["fade_in"].as_bool().unwrap_or(true) {
                fade_in(&mut s);
            } else {
                fade_out(&mut s);
            }
            json!({ "ok": true, "result": f32_to_json(&s) })
        }
        "invert" => {
            let mut s = read_f32_vec(&args["samples"]);
            invert(&mut s);
            json!({ "ok": true, "result": f32_to_json(&s) })
        }
        "reverse" => {
            let mut s = read_f32_vec(&args["samples"]);
            reverse(&mut s);
            json!({ "ok": true, "result": f32_to_json(&s) })
        }
        "repeat" => {
            let s = read_f32_vec(&args["samples"]);
            let out = repeat(&s, args["count"].as_u64().unwrap_or(0) as usize);
            json!({ "ok": true, "result": f32_to_json(&out) })
        }
        "echo" => {
            let s = read_f32_vec(&args["samples"]);
            let out = echo(
                &s,
                args["sample_rate"].as_f64().unwrap_or(44_100.0),
                args["delay_sec"].as_f64().unwrap_or(0.1),
                args["decay"].as_f64().unwrap_or(0.5) as f32,
            );
            json!({ "ok": true, "result": f32_to_json(&out) })
        }
        "compressor" => {
            let s = read_f32_vec(&args["samples"]);
            let out = compressor(
                &s,
                args["sample_rate"].as_f64().unwrap_or(44_100.0),
                &CompressorParams {
                    threshold_db: args["threshold_db"].as_f64().unwrap_or(-12.0),
                    ratio: args["ratio"].as_f64().unwrap_or(4.0),
                    attack_sec: args["attack_sec"].as_f64().unwrap_or(0.005),
                    release_sec: args["release_sec"].as_f64().unwrap_or(0.05),
                    makeup_db: args["makeup_db"].as_f64().unwrap_or(0.0),
                },
            );
            json!({ "ok": true, "result": f32_to_json(&out) })
        }
        "generate_tone" => {
            let wf = match args["waveform"].as_str().unwrap_or("sine") {
                "square" => Waveform::Square,
                "sawtooth" => Waveform::Sawtooth,
                "triangle" => Waveform::Triangle,
                _ => Waveform::Sine,
            };
            let out = generate_tone(
                wf,
                args["freq"].as_f64().unwrap_or(440.0),
                args["amp"].as_f64().unwrap_or(0.8),
                args["sample_rate"].as_f64().unwrap_or(44_100.0),
                args["num_samples"].as_u64().unwrap_or(0) as usize,
            );
            json!({ "ok": true, "result": f32_to_json(&out) })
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
