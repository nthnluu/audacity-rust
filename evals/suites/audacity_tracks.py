"""
Evaluation Suite for audacity-tracks (Envelope, WaveClip, WaveTrack, LabelTrack).
"""

from __future__ import annotations

import math
import random
from typing import Any


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Linear & exponential envelopes
    for exp in [False, True]:
        cases.append({
            "id": f"pub_env_exp{int(exp)}",
            "op": "envelope_get_values",
            "edge_tag": f"exp_{int(exp)}",
            "tolerance": "f64_tight",
            "args": {
                "exponential": exp,
                "min_val": 0.001,
                "max_val": 2.0,
                "default_val": 1.0,
                "offset": 0.0,
                "points": [{"t": 0.0, "val": 0.25}, {"t": 0.5, "val": 1.0}, {"t": 1.0, "val": 0.5}],
                "len": 100,
                "t0": 0.0,
                "tstep": 0.01,
            },
        })

    # Wave edits: silence, delete, trim, paste
    base = [math.sin(i * 0.1) for i in range(100)]
    for act in ["silence", "delete", "trim"]:
        cases.append({
            "id": f"pub_edit_{act}",
            "op": "wave_edit_ops",
            "edge_tag": act,
            "tolerance": "f32_strict",
            "args": {"samples": base, "sample_rate": 100.0, "action": act, "t0": 0.2, "t1": 0.6},
        })
    cases.append({
        "id": "pub_edit_paste",
        "op": "wave_edit_ops",
        "edge_tag": "paste",
        "tolerance": "f32_strict",
        "args": {
            "samples": base,
            "sample_rate": 100.0,
            "action": "paste",
            "t0": 0.25,
            "t1": 0.5,
            "paste_samples": [0.9, 0.8, 0.7, 0.6],
        },
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Empty envelope, single-point envelope, offset envelope, out-of-bounds clamping, before/after domain
    cases.append({
        "id": "hid_env_empty",
        "op": "envelope_get_values",
        "edge_tag": "empty",
        "tolerance": "f64_tight",
        "args": {
            "exponential": True, "min_val": 0.01, "max_val": 2.0, "default_val": 0.75,
            "offset": 1.0, "points": [], "len": 16, "t0": 0.0, "tstep": 0.1,
        },
    })
    cases.append({
        "id": "hid_env_single_pt",
        "op": "envelope_get_values",
        "edge_tag": "single_point",
        "tolerance": "f64_tight",
        "args": {
            "exponential": True, "min_val": 0.01, "max_val": 2.0, "default_val": 1.0,
            "offset": 2.0, "points": [{"t": 2.5, "val": 0.4}], "len": 20, "t0": 1.5, "tstep": 0.1,
        },
    })
    cases.append({
        "id": "hid_env_clamp_and_replace",
        "op": "envelope_get_values",
        "edge_tag": "clamp_replace",
        "tolerance": "f64_tight",
        "args": {
            "exponential": True, "min_val": 0.01, "max_val": 2.0, "default_val": 1.0,
            "offset": 0.5,
            "points": [
                {"t": 0.5, "val": -5.0},
                {"t": 1.0, "val": 10.0},
                {"t": 1.0, "val": 1.5},
                {"t": 2.0, "val": 0.05},
            ],
            "len": 60, "t0": 0.25, "tstep": 0.04,
        },
    })
    cases.append({
        "id": "hid_env_zero_len",
        "op": "envelope_get_values",
        "edge_tag": "zero_len",
        "tolerance": "f64_tight",
        "args": {
            "exponential": False, "min_val": 0.0, "max_val": 1.0, "default_val": 1.0,
            "offset": 0.0, "points": [{"t": 0.0, "val": 0.5}], "len": 0, "t0": 0.0, "tstep": 0.01,
        },
    })

    # Edge wave edits: reversed range, out-of-bounds range, empty buffer
    base = [0.1 * i for i in range(10)]
    for tag, args in [
        ("reversed_t", {"samples": base, "sample_rate": 10.0, "action": "silence", "t0": 0.7, "t1": 0.2}),
        ("oob_delete", {"samples": base, "sample_rate": 10.0, "action": "delete", "t0": -1.0, "t1": 5.0}),
        ("empty_paste", {"samples": [], "sample_rate": 10.0, "action": "paste", "t0": 0.0, "t1": 0.0, "paste_samples": [1.0, -1.0]}),
    ]:
        cases.append({
            "id": f"hid_edit_{tag}",
            "op": "wave_edit_ops",
            "edge_tag": tag,
            "tolerance": "f32_strict",
            "args": args,
        })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    for i in range(40):
        exp = rng.choice([False, True])
        min_v = 0.01 if exp else -1.0
        max_v = 2.0
        n_pts = rng.randint(0, 8)
        offset = rng.uniform(0.0, 2.0)
        pts = [{"t": offset + rng.uniform(0.0, 5.0), "val": rng.uniform(min_v, max_v)} for _ in range(n_pts)]
        cases.append({
            "id": f"fuzz_{seed}_env_{i}",
            "op": "envelope_get_values",
            "edge_tag": f"fuzz_exp{int(exp)}",
            "tolerance": "f64_medium",
            "args": {
                "exponential": exp, "min_val": min_v, "max_val": max_v, "default_val": 1.0,
                "offset": offset, "points": pts,
                "len": rng.randint(1, 64), "t0": offset - 0.5, "tstep": rng.uniform(0.01, 0.15),
            },
        })

    for i in range(30):
        n = rng.randint(4, 60)
        sig = [rng.uniform(-1.0, 1.0) for _ in range(n)]
        act = rng.choice(["silence", "delete", "trim", "paste"])
        a: dict[str, Any] = {
            "samples": sig, "sample_rate": 100.0, "action": act,
            "t0": rng.uniform(0.0, n / 100.0), "t1": rng.uniform(0.0, n / 100.0),
        }
        if act == "paste":
            a["paste_samples"] = [rng.uniform(-1.0, 1.0) for _ in range(rng.randint(0, 12))]
        cases.append({
            "id": f"fuzz_{seed}_edit_{i}",
            "op": "wave_edit_ops",
            "edge_tag": f"fuzz_{act}",
            "tolerance": "f32_strict",
            "args": a,
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    pts = [{"t": i * 0.1, "val": 0.2 + 1.5 * ((i % 5) / 4.0)} for i in range(20)]
    return [
        (
            "envelope_exp_65k_samples",
            [{
                "id": "b_env",
                "op": "envelope_get_values",
                "args": {
                    "exponential": True, "min_val": 0.01, "max_val": 2.0, "default_val": 1.0,
                    "offset": 0.0, "points": pts, "len": 65536, "t0": 0.0, "tstep": 1.0 / 44100.0,
                },
            }],
        ),
    ]
