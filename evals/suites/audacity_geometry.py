"""
Evaluation Suite for audacity-geometry (Audacity 3.7.9 lib-screen-geometry &
lib-time-frequency-selection).

Covers ZoomInfo (TimeToPosition, PositionToTime, ZoomBy, GetAbsoluteOffset,
screen layout), NumberScale (Linear, Log, Mel, Bark, ERB, Period + Reversal +
Iterator), and SelectedRegion (time/frequency invariants & clamping).
"""

from __future__ import annotations

import random
from typing import Any


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # 1. ZoomInfo conversions
    for i, (hpos, zoom, origin, t) in enumerate([
        (0.0, 86.1328125, 0, 1.0),
        (5.0, 100.0, 200, 7.5),
        (10.0, 44100.0, 0, 10.001),
    ]):
        cases.append({
            "id": f"pub_t2p_{i}",
            "op": "zoom_time_to_pos",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"hpos": hpos, "zoom": zoom, "origin": origin, "time": t},
        })
        cases.append({
            "id": f"pub_p2t_{i}",
            "op": "zoom_pos_to_time",
            "edge_tag": "standard",
            "tolerance": "f64_tight",
            "args": {"hpos": hpos, "zoom": zoom, "origin": origin, "pos": origin + 250},
        })

    # 2. NumberScale across all 6 scales
    positions = [0.0, 0.25, 0.5, 0.75, 1.0]
    freqs = [100.0, 440.0, 1000.0, 4000.0, 8000.0]
    for scale in ["linear", "log", "mel", "bark", "erb", "period"]:
        cases.append({
            "id": f"pub_scale_p2v_{scale}",
            "op": "scale_pos_to_val",
            "edge_tag": scale,
            "tolerance": "f32_dsp",
            "args": {"scale": scale, "v0": 20.0, "v1": 20000.0, "positions": positions},
        })
        cases.append({
            "id": f"pub_scale_v2p_{scale}",
            "op": "scale_val_to_pos",
            "edge_tag": scale,
            "tolerance": "f32_strict",
            "args": {"scale": scale, "v0": 20.0, "v1": 20000.0, "values": freqs},
        })
        cases.append({
            "id": f"pub_scale_iter_{scale}",
            "op": "scale_iterate",
            "edge_tag": scale,
            "tolerance": "f32_dsp",
            "args": {"scale": scale, "v0": 20.0, "v1": 20000.0, "count": 16},
        })

    # 3. SelectedRegion
    cases.append({
        "id": "pub_sel_basic",
        "op": "selected_region_ops",
        "edge_tag": "standard",
        "tolerance": "exact",
        "args": {"t0": 1.0, "t1": 3.5, "f0": 200.0, "f1": 800.0},
    })
    cases.append({
        "id": "pub_sel_swap",
        "op": "selected_region_ops",
        "edge_tag": "swap",
        "tolerance": "exact",
        "args": {"t0": 5.0, "t1": 2.0, "f0": 1000.0, "f1": 250.0},
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Zoom clamping bounds (min 0.001, max 6,000,000), negative time, half-pixel rounding boundaries
    for i, (zoom, mult) in enumerate([
        (100.0, 1e9),
        (100.0, 1e-9),
        (6000000.0, 1.0),
        (0.001, 1.0),
        (86.1328125, 2.0),
    ]):
        cases.append({
            "id": f"hid_zoom_by_{i}",
            "op": "zoom_by",
            "edge_tag": "zoom_clamp",
            "tolerance": "exact",
            "args": {"hpos": 0.0, "zoom": zoom, "multiplier": mult},
        })

    for i, (hpos, zoom, origin, t) in enumerate([
        (10.0, 100.0, 50, 0.0),      # negative relative pixel
        (0.0, 10.0, 0, 0.05),        # exact 0.5 boundary -> floor(1.0)
        (0.0, 10.0, 0, -0.05),       # exact -0.5 boundary -> floor(0.0)
        (0.0, 10.0, 0, -0.15),       # negative floor
        (0.0, 6000000.0, 0, 1e15),   # INT64_MAX saturation
        (0.0, 6000000.0, 0, -1e15),  # INT64_MIN saturation
    ]):
        cases.append({
            "id": f"hid_t2p_edge_{i}",
            "op": "zoom_time_to_pos",
            "edge_tag": "boundary_and_clamp",
            "tolerance": "exact",
            "args": {"hpos": hpos, "zoom": zoom, "origin": origin, "time": t},
        })

    for i, (w, vr) in enumerate([(1280, 36), (100, 36), (0, 36), (2560, 48)]):
        cases.append({
            "id": f"hid_screen_end_{i}",
            "op": "zoom_screen_end",
            "edge_tag": "layout",
            "tolerance": "exact",
            "args": {"hpos": 2.5, "zoom": 100.0, "width": w, "vruler_width": vr},
        })

    # NumberScale: Reversal, Bark piecewise boundaries (<2.0 low freq & >20.1 high freq), Period <=1Hz clamp, count=1 iterator
    bark_vals = [10.0, 50.0, 150.0, 300.0, 1000.0, 6000.0, 10000.0, 18000.0]
    cases.append({
        "id": "hid_bark_piecewise",
        "op": "scale_val_to_pos",
        "edge_tag": "bark_piecewise",
        "tolerance": "f32_strict",
        "args": {"scale": "bark", "v0": 20.0, "v1": 22050.0, "values": bark_vals},
    })
    cases.append({
        "id": "hid_bark_piecewise_inv",
        "op": "scale_pos_to_val",
        "edge_tag": "bark_piecewise_inv",
        "tolerance": "f32_dsp",
        "args": {"scale": "bark", "v0": 20.0, "v1": 22050.0, "positions": [0.0, 0.05, 0.1, 0.5, 0.9, 0.98, 1.0]},
    })
    cases.append({
        "id": "hid_period_clamp_1hz",
        "op": "scale_val_to_pos",
        "edge_tag": "period_clamp",
        "tolerance": "f32_strict",
        "args": {"scale": "period", "v0": 0.5, "v1": 8000.0, "values": [0.0, 0.5, 1.0, 2.0, 440.0, 8000.0]},
    })
    for scale in ["linear", "log", "mel", "bark", "erb", "period"]:
        cases.append({
            "id": f"hid_scale_rev_{scale}",
            "op": "scale_pos_to_val",
            "edge_tag": f"reversed_{scale}",
            "tolerance": "f32_dsp",
            "args": {"scale": scale, "v0": 50.0, "v1": 16000.0, "reverse": True, "positions": [0.0, 0.3, 0.7, 1.0]},
        })
        cases.append({
            "id": f"hid_scale_iter1_{scale}",
            "op": "scale_iterate",
            "edge_tag": f"iter_single_{scale}",
            "tolerance": "f32_dsp",
            "args": {"scale": scale, "v0": 50.0, "v1": 16000.0, "count": 1},
        })

    # SelectedRegion: maySwap=false clamping, negative frequencies -> UndefinedFrequency (-1), move
    for i, a in enumerate([
        {"t0": 2.0, "t1": 5.0, "f0": -10.0, "f1": 500.0},
        {"t0": 2.0, "t1": 5.0, "f0": 100.0, "f1": -1.0},
        {"t0": 2.0, "t1": 5.0, "f0": 100.0, "f1": 400.0, "set_t0": 8.0, "may_swap": True},
        {"t0": 2.0, "t1": 5.0, "f0": 100.0, "f1": 400.0, "set_t0": 8.0, "may_swap": False},
        {"t0": 2.0, "t1": 5.0, "f0": 100.0, "f1": 400.0, "set_t1": 1.0, "may_swap": True},
        {"t0": 2.0, "t1": 5.0, "f0": 100.0, "f1": 400.0, "set_t1": 1.0, "may_swap": False},
        {"t0": 2.0, "t1": 5.0, "f0": 100.0, "f1": 400.0, "move": -1.5},
    ]):
        cases.append({
            "id": f"hid_sel_{i}",
            "op": "selected_region_ops",
            "edge_tag": "region_invariants",
            "tolerance": "exact",
            "args": a,
        })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    for i in range(40):
        hpos = rng.uniform(-10.0, 3600.0)
        zoom = 10.0 ** rng.uniform(-2.0, 5.0)
        origin = rng.randint(-500, 500)
        t = hpos + rng.uniform(-20.0, 20.0)
        cases.append({
            "id": f"fuzz_{seed}_t2p_{i}",
            "op": "zoom_time_to_pos",
            "edge_tag": "fuzz_zoom",
            "tolerance": "exact",
            "args": {"hpos": hpos, "zoom": zoom, "origin": origin, "time": t},
        })
        cases.append({
            "id": f"fuzz_{seed}_p2t_{i}",
            "op": "zoom_pos_to_time",
            "edge_tag": "fuzz_zoom",
            "tolerance": "f64_tight",
            "args": {"hpos": hpos, "zoom": zoom, "origin": origin, "pos": rng.randint(-2000, 4000)},
        })

    for i in range(30):
        scale = rng.choice(["linear", "log", "mel", "bark", "erb", "period"])
        v0 = rng.uniform(10.0, 500.0)
        v1 = rng.uniform(1000.0, 20000.0)
        rev = rng.choice([False, True])
        pos = [rng.uniform(0.0, 1.0) for _ in range(8)]
        vals = [rng.uniform(v0, v1) for _ in range(8)]
        cases.append({
            "id": f"fuzz_{seed}_sp2v_{i}",
            "op": "scale_pos_to_val",
            "edge_tag": f"fuzz_{scale}",
            "tolerance": "f32_dsp",
            "args": {"scale": scale, "v0": v0, "v1": v1, "reverse": rev, "positions": pos},
        })
        cases.append({
            "id": f"fuzz_{seed}_sv2p_{i}",
            "op": "scale_val_to_pos",
            "edge_tag": f"fuzz_{scale}",
            "tolerance": "f32_strict",
            "args": {"scale": scale, "v0": v0, "v1": v1, "reverse": rev, "values": vals},
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    positions = [i / 2047.0 for i in range(2048)]
    return [
        (
            "number_scale_bark_2048_x20",
            [{
                "id": f"b_bark_{i}",
                "op": "scale_pos_to_val",
                "args": {"scale": "bark", "v0": 20.0, "v1": 22050.0, "positions": positions},
            } for i in range(20)],
        ),
        (
            "number_scale_erb_2048_x20",
            [{
                "id": f"b_erb_{i}",
                "op": "scale_pos_to_val",
                "args": {"scale": "erb", "v0": 20.0, "v1": 22050.0, "positions": positions},
            } for i in range(20)],
        ),
        (
            "zoom_time_to_pos_x1000",
            [{
                "id": f"b_z_{i}",
                "op": "zoom_time_to_pos",
                "args": {"hpos": 12.5, "zoom": 441.0, "origin": 192, "time": 12.5 + i * 0.01},
            } for i in range(1000)],
        ),
    ]
