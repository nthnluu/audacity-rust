//! JSONL Differential Oracle binary for `audacity-commands`.

use std::io::{self, BufRead, Write};

use audacity_commands::{parse_macro_line, ProjectSession};
use serde_json::{json, Map, Value};

fn handle_case(req: &Value) -> Value {
    let op = req["op"].as_str().unwrap_or("");
    let args = &req["args"];

    match op {
        "parse_macro_line" => {
            let line = args["line"].as_str().unwrap_or("");
            let parsed = parse_macro_line(line);
            let mut params_obj = Map::new();
            for (k, v) in parsed.params {
                params_obj.insert(k, Value::String(v));
            }
            json!({
                "ok": true,
                "result": {
                    "valid": parsed.valid,
                    "name": parsed.name,
                    "params": Value::Object(params_obj),
                }
            })
        }
        "run_macro_session" => {
            let sr = args["sample_rate"].as_f64().unwrap_or(44_100.0);
            let mut session = ProjectSession::new(sr);
            if let Some(lines) = args["lines"].as_array() {
                for line in lines {
                    if let Some(s) = line.as_str() {
                        let _ = session.execute_macro_line(s);
                    }
                }
            }
            let (ml, mr) = session.mix_stereo();
            let labels: Vec<Value> = session
                .labels
                .labels
                .iter()
                .map(|l| json!({ "t0": l.t0, "t1": l.t1, "title": l.title }))
                .collect();
            json!({
                "ok": true,
                "result": {
                    "track_count": session.tracks.len(),
                    "label_count": session.labels.labels.len(),
                    "undo_index": session.undo.current_index().unwrap_or(0),
                    "undo_len": session.undo.num_states(),
                    "selection": [session.selection.t0(), session.selection.t1()],
                    "mixed_left": ml,
                    "mixed_right": mr,
                    "labels": labels,
                }
            })
        }
        other => json!({ "ok": false, "error": format!("unknown op: {other}") }),
    }
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) if !l.trim().is_empty() => l,
            Ok(_) => continue,
            Err(_) => break,
        };
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let _ = writeln!(out, "{}", json!({ "ok": false, "error": e.to_string() }));
                continue;
            }
        };
        let mut resp = handle_case(&req);
        if let Some(id) = req.get("id") {
            resp["id"] = id.clone();
        }
        let _ = writeln!(out, "{resp}");
    }
    let _ = out.flush();
}
