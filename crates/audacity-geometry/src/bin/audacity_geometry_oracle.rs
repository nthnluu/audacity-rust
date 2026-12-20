//! JSONL differential oracle binary for `audacity-geometry`.

use std::io::{self, BufRead, BufWriter, Write};

use audacity_geometry::{NumberScale, NumberScaleType, SelectedRegion, ZoomInfo};
use serde_json::{json, Value};

fn parse_scale(s: &str) -> NumberScaleType {
    match s {
        "linear" => NumberScaleType::Linear,
        "log" => NumberScaleType::Logarithmic,
        "mel" => NumberScaleType::Mel,
        "bark" => NumberScaleType::Bark,
        "erb" => NumberScaleType::Erb,
        "period" => NumberScaleType::Period,
        _ => NumberScaleType::None,
    }
}

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "zoom_time_to_pos" => {
            let z = ZoomInfo::new(
                args["hpos"].as_f64().unwrap_or(0.0),
                args["zoom"].as_f64().unwrap_or(1.0),
            );
            let origin = args["origin"].as_f64().unwrap_or(0.0) as i64;
            let pos = z.time_to_position(args["time"].as_f64().unwrap_or(0.0), origin);
            json!({ "ok": true, "result": pos.to_string() })
        }
        "zoom_pos_to_time" => {
            let z = ZoomInfo::new(
                args["hpos"].as_f64().unwrap_or(0.0),
                args["zoom"].as_f64().unwrap_or(1.0),
            );
            let pos = args["pos"].as_f64().unwrap_or(0.0) as i64;
            let origin = args["origin"].as_f64().unwrap_or(0.0) as i64;
            json!({ "ok": true, "result": z.position_to_time(pos, origin) })
        }
        "zoom_by" => {
            let mut z = ZoomInfo::new(
                args["hpos"].as_f64().unwrap_or(0.0),
                args["zoom"].as_f64().unwrap_or(1.0),
            );
            z.zoom_by(args["multiplier"].as_f64().unwrap_or(1.0));
            json!({
                "ok": true,
                "result": {
                    "zoom": z.zoom(),
                    "can_zoom_in": z.zoom_in_available(),
                    "can_zoom_out": z.zoom_out_available(),
                }
            })
        }
        "zoom_abs_offset" => {
            let z = ZoomInfo::new(
                args["hpos"].as_f64().unwrap_or(0.0),
                args["zoom"].as_f64().unwrap_or(1.0),
            );
            json!({ "ok": true, "result": z.absolute_offset(args["offset"].as_f64().unwrap_or(0.0)) })
        }
        "zoom_screen_end" => {
            let mut z = ZoomInfo::new(
                args["hpos"].as_f64().unwrap_or(0.0),
                args["zoom"].as_f64().unwrap_or(1.0),
            );
            z.width = args["width"].as_i64().unwrap_or(0) as i32;
            z.vruler_width = args["vruler_width"].as_i64().unwrap_or(36) as i32;
            json!({
                "ok": true,
                "result": {
                    "left_offset": z.left_offset(),
                    "usable_width": z.tracks_usable_width(),
                    "end_time": z.screen_end_time(),
                }
            })
        }
        "scale_pos_to_val" => {
            let mut ns = NumberScale::new(
                parse_scale(args["scale"].as_str().unwrap_or("linear")),
                args["v0"].as_f64().unwrap_or(0.0) as f32,
                args["v1"].as_f64().unwrap_or(1.0) as f32,
            );
            if args.get("reverse").and_then(Value::as_bool) == Some(true) {
                ns = ns.reversal();
            }
            let out: Vec<f64> = args["positions"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|p| f64::from(ns.position_to_value(p.as_f64().unwrap_or(0.0) as f32)))
                .collect();
            json!({ "ok": true, "result": out })
        }
        "scale_val_to_pos" => {
            let mut ns = NumberScale::new(
                parse_scale(args["scale"].as_str().unwrap_or("linear")),
                args["v0"].as_f64().unwrap_or(0.0) as f32,
                args["v1"].as_f64().unwrap_or(1.0) as f32,
            );
            if args.get("reverse").and_then(Value::as_bool) == Some(true) {
                ns = ns.reversal();
            }
            let out: Vec<f64> = args["values"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|v| f64::from(ns.value_to_position(v.as_f64().unwrap_or(0.0) as f32)))
                .collect();
            json!({ "ok": true, "result": out })
        }
        "scale_iterate" => {
            let ns = NumberScale::new(
                parse_scale(args["scale"].as_str().unwrap_or("linear")),
                args["v0"].as_f64().unwrap_or(0.0) as f32,
                args["v1"].as_f64().unwrap_or(1.0) as f32,
            );
            let count = args["count"].as_u64().unwrap_or(0) as usize;
            let out: Vec<f64> = ns
                .sample_positions(count)
                .into_iter()
                .map(f64::from)
                .collect();
            json!({ "ok": true, "result": out })
        }
        "selected_region_ops" => {
            let mut r = SelectedRegion::new(
                args["t0"].as_f64().unwrap_or(0.0),
                args["t1"].as_f64().unwrap_or(0.0),
            );
            let swapped_f = r.set_frequencies(
                args["f0"].as_f64().unwrap_or(-1.0),
                args["f1"].as_f64().unwrap_or(-1.0),
            );
            let mut swapped_t = false;
            if let Some(v) = args.get("set_t0").and_then(Value::as_f64) {
                swapped_t = r.set_t0(v, args["may_swap"].as_bool().unwrap_or(true));
            } else if let Some(v) = args.get("set_t1").and_then(Value::as_f64) {
                swapped_t = r.set_t1(v, args["may_swap"].as_bool().unwrap_or(true));
            } else if let Some(d) = args.get("move").and_then(Value::as_f64) {
                r.move_by(d);
            }
            json!({
                "ok": true,
                "result": {
                    "t0": r.t0(),
                    "t1": r.t1(),
                    "duration": r.duration(),
                    "is_point": r.is_point(),
                    "f0": r.f0(),
                    "f1": r.f1(),
                    "fc": r.fc(),
                    "swapped_t": swapped_t,
                    "swapped_f": swapped_f,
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
