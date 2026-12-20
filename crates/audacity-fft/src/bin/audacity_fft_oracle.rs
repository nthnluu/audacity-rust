//! JSONL differential oracle binary for `audacity-fft`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_fft::{
    complex_fft, compute_spectrum, derivative_of_window_func, inverse_real_fft, new_window_func,
    power_spectrum, real_fft, window_func, WindowFunc,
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

fn parse_wf(v: &Value) -> WindowFunc {
    WindowFunc::from_i32(v.as_i64().unwrap_or(0) as i32).unwrap_or(WindowFunc::Rectangular)
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "power_spectrum" => {
            let input = read_f32_vec(&args["samples"]);
            let mut out = vec![0.0_f32; input.len() / 2 + 1];
            power_spectrum(&input, &mut out);
            json!({ "ok": true, "result": f32_vec_to_json(&out) })
        }
        "real_fft" => {
            let input = read_f32_vec(&args["samples"]);
            let n = input.len();
            let mut re = vec![0.0_f32; n];
            let mut im = vec![0.0_f32; n];
            real_fft(&input, &mut re, &mut im);
            let mut interleaved = Vec::with_capacity(2 * n);
            for i in 0..n {
                interleaved.push(re[i]);
                interleaved.push(im[i]);
            }
            json!({ "ok": true, "result": f32_vec_to_json(&interleaved) })
        }
        "inverse_real_fft" => {
            let n = args["n"].as_u64().unwrap_or(2) as usize;
            let re = read_f32_vec(&args["real"]);
            let im = read_f32_vec(&args["imag"]);
            let mut out = vec![0.0_f32; n];
            inverse_real_fft(
                n,
                &re,
                if im.is_empty() { None } else { Some(&im) },
                &mut out,
            );
            json!({ "ok": true, "result": f32_vec_to_json(&out) })
        }
        "complex_fft" => {
            let inv = args["inverse"].as_bool().unwrap_or(false);
            let re_in = read_f32_vec(&args["real"]);
            let im_in = args.get("imag").map(read_f32_vec).unwrap_or_default();
            let n = re_in.len();
            let mut re_out = vec![0.0_f32; n];
            let mut im_out = vec![0.0_f32; n];
            complex_fft(
                inv,
                &re_in,
                if im_in.is_empty() { None } else { Some(&im_in) },
                &mut re_out,
                &mut im_out,
            );
            let mut interleaved = Vec::with_capacity(2 * n);
            for i in 0..n {
                interleaved.push(re_out[i]);
                interleaved.push(im_out[i]);
            }
            json!({ "ok": true, "result": f32_vec_to_json(&interleaved) })
        }
        "window_func" => {
            let wf = parse_wf(&args["func"]);
            let mut data = read_f32_vec(&args["samples"]);
            window_func(wf, &mut data);
            json!({ "ok": true, "result": f32_vec_to_json(&data) })
        }
        "new_window_func" => {
            let wf = parse_wf(&args["func"]);
            let extra = args["extra_sample"].as_bool().unwrap_or(false);
            let mut data = read_f32_vec(&args["samples"]);
            new_window_func(wf, extra, &mut data);
            json!({ "ok": true, "result": f32_vec_to_json(&data) })
        }
        "derivative_window_func" => {
            let wf = parse_wf(&args["func"]);
            let extra = args["extra_sample"].as_bool().unwrap_or(false);
            let mut data = read_f32_vec(&args["samples"]);
            derivative_of_window_func(wf, extra, &mut data);
            json!({ "ok": true, "result": f32_vec_to_json(&data) })
        }
        "window_func_name" => {
            let wf = parse_wf(&args["func"]);
            json!({ "ok": true, "result": wf.name() })
        }
        "compute_spectrum" => {
            let data = read_f32_vec(&args["samples"]);
            let ws = args["window_size"].as_u64().unwrap_or(64) as usize;
            let autocorr = args["autocorrelation"].as_bool().unwrap_or(false);
            let wf = parse_wf(&args["window_func"]);
            let mut out = vec![0.0_f32; ws / 2];
            if compute_spectrum(&data, ws, &mut out, autocorr, wf) {
                json!({ "ok": true, "result": f32_vec_to_json(&out) })
            } else {
                json!({ "ok": false, "error": "width_too_small" })
            }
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
