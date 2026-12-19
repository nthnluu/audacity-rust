//! JSONL differential oracle binary for `audacity-math`.
//!
//! Speaks the Audacity-RS JSONL stdin/stdout differential protocol.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_math::{
    exp_gain, freq_to_midi_note, i16_to_f32, i16_to_i24, interpolate_audio, midi_note_to_freq,
    pitch_index, pitch_name, pitch_name_absolute, pitch_octave, process_cascade, Biquad, Dither,
    DitherType, EbuR128, FilterSubtype, Matrix, PitchNameChoice,
};
use serde_json::{json, Value};

fn read_f64(v: &Value) -> f64 {
    if let Some(s) = v.as_str() {
        return match s {
            "NaN" => f64::NAN,
            "Inf" => f64::INFINITY,
            "-Inf" => f64::NEG_INFINITY,
            _ => s.parse::<f64>().unwrap_or(f64::NAN),
        };
    }
    v.as_f64().unwrap_or(0.0)
}

fn read_f32_vec(v: &Value) -> Vec<f32> {
    v.as_array()
        .map(|a| a.iter().map(|el| read_f64(el) as f32).collect())
        .unwrap_or_default()
}

fn f64_to_json(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x.is_infinite() {
        if x.is_sign_positive() {
            json!("Inf")
        } else {
            json!("-Inf")
        }
    } else {
        json!(x)
    }
}

fn f32_vec_to_json(v: &[f32]) -> Value {
    Value::Array(v.iter().map(|&x| f64_to_json(f64::from(x))).collect())
}

fn read_matrix(v: &Value) -> Matrix {
    let rows = v
        .as_array()
        .expect("matrix rows")
        .iter()
        .map(|r| r.as_array().expect("row").iter().map(read_f64).collect())
        .collect();
    Matrix::from_rows(rows)
}

fn parse_choice(s: &str) -> PitchNameChoice {
    match s {
        "flats" => PitchNameChoice::Flats,
        "both" => PitchNameChoice::Both,
        _ => PitchNameChoice::Sharps,
    }
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "exp_gain" => {
            json!({ "ok": true, "result": f64_to_json(exp_gain(read_f64(&args["gain"]))) })
        }
        "freq_to_midi" => {
            json!({ "ok": true, "result": f64_to_json(freq_to_midi_note(read_f64(&args["freq"]))) })
        }
        "midi_to_freq" => {
            json!({ "ok": true, "result": f64_to_json(midi_note_to_freq(read_f64(&args["midi"]))) })
        }
        "pitch_index" => json!({ "ok": true, "result": pitch_index(read_f64(&args["midi"])) }),
        "pitch_octave" => json!({ "ok": true, "result": pitch_octave(read_f64(&args["midi"])) }),
        "pitch_name" => {
            let m = read_f64(&args["midi"]);
            let ch = parse_choice(args["choice"].as_str().unwrap_or("sharps"));
            json!({ "ok": true, "result": pitch_name(m, ch) })
        }
        "pitch_name_absolute" => {
            let m = read_f64(&args["midi"]);
            let ch = parse_choice(args["choice"].as_str().unwrap_or("sharps"));
            json!({ "ok": true, "result": pitch_name_absolute(m, ch) })
        }
        "cheby_poly" => {
            let order = args["order"].as_u64().unwrap_or(1) as usize;
            let nf = read_f64(&args["norm_freq"]);
            json!({ "ok": true, "result": f64_to_json(Biquad::cheby_poly(order, nf)) })
        }
        "matrix_multiply" => {
            let a = read_matrix(&args["a"]);
            let b = read_matrix(&args["b"]);
            let c = a.mul_mat(&b);
            let flat: Vec<Value> = c.to_flat_vec().into_iter().map(f64_to_json).collect();
            json!({ "ok": true, "result": flat })
        }
        "matrix_invert" => {
            let a = read_matrix(&args["a"]);
            match a.invert() {
                Some(inv) => {
                    let flat: Vec<Value> = inv.to_flat_vec().into_iter().map(f64_to_json).collect();
                    json!({ "ok": true, "result": flat })
                }
                None => json!({ "ok": false, "error": "singular" }),
            }
        }
        "biquad_filter" => {
            let kind = args["kind"].as_str().unwrap_or("butterworth");
            let order = args["order"].as_u64().unwrap_or(1) as usize;
            let fn_nyq = read_f64(&args["fn"]);
            let fc = read_f64(&args["fc"]);
            let ripple = if args.get("ripple").is_some() {
                read_f64(&args["ripple"])
            } else {
                1.0
            };
            let subtype = if args["subtype"].as_str() == Some("highpass") {
                FilterSubtype::HighPass
            } else {
                FilterSubtype::LowPass
            };
            let samples = read_f32_vec(&args["samples"]);
            let mut sections = match kind {
                "butterworth" => Biquad::calc_butterworth_filter(order, fn_nyq, fc, subtype),
                "cheby1" => Biquad::calc_chebyshev_type1_filter(order, fn_nyq, fc, ripple, subtype),
                "cheby2" => Biquad::calc_chebyshev_type2_filter(order, fn_nyq, fc, ripple, subtype),
                _ => return json!({ "ok": false, "error": "unknown_filter_kind" }),
            };
            let out = process_cascade(&mut sections, &samples);
            json!({ "ok": true, "result": f32_vec_to_json(&out) })
        }
        "ebur128" => {
            let rate = read_f64(&args["rate"]);
            let ch_arr = args["channels"].as_array().expect("channels");
            let channels: Vec<Vec<f32>> = ch_arr.iter().map(read_f32_vec).collect();
            let num_ch = channels.len();
            let num_frames = channels.first().map_or(0, Vec::len);
            let mut meter = EbuR128::new(rate, num_ch);
            for i in 0..num_frames {
                for (ch, chan) in channels.iter().enumerate() {
                    meter.process_sample_from_channel(chan[i], ch);
                }
                meter.next_sample();
            }
            json!({ "ok": true, "result": f64_to_json(meter.integrative_loudness()) })
        }
        "dither_f32_to_i16" => {
            let mode = match args["mode"].as_str().unwrap_or("none") {
                "rectangle" => DitherType::Rectangle,
                "triangle" => DitherType::Triangle,
                "shaped" => DitherType::Shaped,
                _ => DitherType::None,
            };
            let src = read_f32_vec(&args["samples"]);
            let mut dst = vec![0_i16; src.len()];
            let mut dither = Dither::with_seed(12345);
            dither.f32_to_i16(mode, &src, &mut dst);
            json!({ "ok": true, "result": dst })
        }
        "dither_i16_to_f32" => {
            let src: Vec<i16> = args["samples"]
                .as_array()
                .expect("samples")
                .iter()
                .map(|x| x.as_i64().unwrap_or(0) as i16)
                .collect();
            let mut dst = vec![0.0_f32; src.len()];
            i16_to_f32(&src, &mut dst);
            json!({ "ok": true, "result": f32_vec_to_json(&dst) })
        }
        "dither_i16_to_i24" => {
            let src: Vec<i16> = args["samples"]
                .as_array()
                .expect("samples")
                .iter()
                .map(|x| x.as_i64().unwrap_or(0) as i16)
                .collect();
            let mut dst = vec![0_i32; src.len()];
            i16_to_i24(&src, &mut dst);
            json!({ "ok": true, "result": dst })
        }
        "interpolate_audio" => {
            let mut buf = read_f32_vec(&args["samples"]);
            let first_bad = args["first_bad"].as_u64().unwrap_or(0) as usize;
            let num_bad = args["num_bad"].as_u64().unwrap_or(0) as usize;
            interpolate_audio(&mut buf, first_bad, num_bad);
            json!({ "ok": true, "result": f32_vec_to_json(&buf) })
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
