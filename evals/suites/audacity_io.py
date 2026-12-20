"""
Evaluation Suite for audacity-io (RIFF/WAVE 16/24/32f encoding/decoding & VU metering).
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float = 440.0, sr: float = 44100.0, amp: float = 0.7) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    s = _sine(32)
    for fmt in ["i16", "i24", "f32"]:
        cases.append({
            "id": f"pub_wav_mono_{fmt}",
            "op": "wav_encode_hex",
            "edge_tag": f"mono_{fmt}",
            "tolerance": "exact",
            "args": {"channels": [s], "sample_rate": 44100, "format": fmt},
        })
        cases.append({
            "id": f"pub_wav_stereo_{fmt}",
            "op": "wav_encode_hex",
            "edge_tag": f"stereo_{fmt}",
            "tolerance": "exact",
            "args": {"channels": [s, _sine(32, 880.0)], "sample_rate": 48000, "format": fmt},
        })
    cases.append({
        "id": "pub_meter_sine",
        "op": "meter_peak_rms",
        "edge_tag": "sine",
        "tolerance": "f64_medium",
        "args": {"samples": _sine(512, 1000.0, 48000.0, 0.5)},
    })
    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    clipped = [-2.0, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0]
    for fmt in ["i16", "i24", "f32"]:
        cases.append({
            "id": f"hid_wav_clipped_{fmt}",
            "op": "wav_encode_hex",
            "edge_tag": f"clipped_{fmt}",
            "tolerance": "exact",
            "args": {"channels": [clipped], "sample_rate": 96000, "format": fmt},
        })
        cases.append({
            "id": f"hid_wav_empty_{fmt}",
            "op": "wav_encode_hex",
            "edge_tag": f"empty_{fmt}",
            "tolerance": "exact",
            "args": {"channels": [[]], "sample_rate": 44100, "format": fmt},
        })
    cases.append({
        "id": "hid_meter_silence",
        "op": "meter_peak_rms",
        "edge_tag": "silence",
        "tolerance": "f64_tight",
        "args": {"samples": [0.0] * 128},
    })
    cases.append({
        "id": "hid_meter_empty",
        "op": "meter_peak_rms",
        "edge_tag": "empty",
        "tolerance": "f64_tight",
        "args": {"samples": []},
    })
    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    for i in range(40):
        n_ch = rng.choice([1, 2])
        n = rng.randint(1, 32)
        chs = [[rng.uniform(-1.2, 1.2) for _ in range(n)] for _ in range(n_ch)]
        fmt = rng.choice(["i16", "i24", "f32"])
        sr = rng.choice([8000, 22050, 44100, 48000, 96000])
        cases.append({
            "id": f"fuzz_{seed}_wav_{i}",
            "op": "wav_encode_hex",
            "edge_tag": f"fuzz_{fmt}",
            "tolerance": "exact",
            "args": {"channels": chs, "sample_rate": sr, "format": fmt},
        })

    for i in range(40):
        n = rng.randint(0, 128)
        sig = [rng.uniform(-1.5, 1.5) for _ in range(n)]
        cases.append({
            "id": f"fuzz_{seed}_meter_{i}",
            "op": "meter_peak_rms",
            "edge_tag": "fuzz_meter",
            "tolerance": "f64_medium",
            "args": {"samples": sig},
        })
    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    s = _sine(16384, 440.0, 44100.0)
    return [
        (
            "wav_encode_i16_stereo_16k",
            [{"id": "b_w16", "op": "wav_encode_hex", "args": {"channels": [s, s], "sample_rate": 44100, "format": "i16"}}],
        ),
        (
            "meter_peak_rms_16k_x10",
            [{"id": f"b_m_{i}", "op": "meter_peak_rms", "args": {"samples": s}} for i in range(10)],
        ),
    ]
