"""
Evaluation Suite for audacity-mixer (Audacity 3.7.9 pan law, mute/solo,
multi-track stereo/mono downmix, and sample-rate conversion).
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float, sr: float = 44100.0, amp: float = 0.5) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    for i, (g, p) in enumerate([(1.0, 0.0), (1.0, -1.0), (1.0, 1.0), (0.5, -0.5), (0.8, 0.4)]):
        cases.append({
            "id": f"pub_pan_{i}",
            "op": "pan_gains",
            "edge_tag": "pan_law",
            "tolerance": "f32_strict",
            "args": {"gain": g, "pan": p},
        })

    cases.append({
        "id": "pub_resample_44k_to_48k",
        "op": "resample_linear",
        "edge_tag": "upsample",
        "tolerance": "f32_strict",
        "args": {"samples": _sine(100, 440.0, 44100.0), "src_rate": 44100.0, "dst_rate": 48000.0},
    })

    cases.append({
        "id": "pub_mix_2tracks",
        "op": "mix_stereo",
        "edge_tag": "stereo_mix",
        "tolerance": "f32_strict",
        "args": {
            "out_rate": 48000.0,
            "tracks": [
                {"sample_rate": 48000.0, "gain": 0.8, "pan": -0.5, "muted": False, "solo": False, "channels": [_sine(64, 440.0, 48000.0)]},
                {"sample_rate": 48000.0, "gain": 0.6, "pan": 0.5, "muted": False, "solo": False, "channels": [_sine(64, 880.0, 48000.0), _sine(64, 660.0, 48000.0)]},
            ],
        },
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Solo + mute interaction, mixed sample rates (44.1k + 48k -> 96k), all muted, empty tracks
    cases.append({
        "id": "hid_mix_solo_mute",
        "op": "mix_stereo",
        "edge_tag": "solo_mute",
        "tolerance": "f32_strict",
        "args": {
            "out_rate": 48000.0,
            "tracks": [
                {"sample_rate": 48000.0, "gain": 1.0, "pan": 0.0, "muted": False, "solo": False, "channels": [_sine(32, 440.0)]},
                {"sample_rate": 44100.0, "gain": 0.7, "pan": -0.25, "muted": False, "solo": True, "channels": [_sine(32, 880.0)]},
                {"sample_rate": 48000.0, "gain": 1.0, "pan": 0.0, "muted": True, "solo": True, "channels": [_sine(32, 1200.0)]},
            ],
        },
    })
    cases.append({
        "id": "hid_mix_all_muted",
        "op": "mix_stereo",
        "edge_tag": "all_muted",
        "tolerance": "f32_strict",
        "args": {
            "out_rate": 44100.0,
            "tracks": [
                {"sample_rate": 44100.0, "gain": 1.0, "pan": 0.0, "muted": True, "solo": False, "channels": [_sine(16, 440.0)]},
            ],
        },
    })
    cases.append({
        "id": "hid_resample_downsample",
        "op": "resample_linear",
        "edge_tag": "downsample",
        "tolerance": "f32_strict",
        "args": {"samples": _sine(200, 1000.0, 96000.0), "src_rate": 96000.0, "dst_rate": 22050.0},
    })
    cases.append({
        "id": "hid_resample_empty",
        "op": "resample_linear",
        "edge_tag": "empty",
        "tolerance": "f32_strict",
        "args": {"samples": [], "src_rate": 44100.0, "dst_rate": 48000.0},
    })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    for i in range(30):
        cases.append({
            "id": f"fuzz_{seed}_pan_{i}",
            "op": "pan_gains",
            "edge_tag": "fuzz_pan",
            "tolerance": "f32_strict",
            "args": {"gain": rng.uniform(0.0, 2.0), "pan": rng.uniform(-1.0, 1.0)},
        })

    for i in range(25):
        n = rng.randint(2, 64)
        src = [rng.uniform(-1.0, 1.0) for _ in range(n)]
        sr1 = rng.choice([8000.0, 22050.0, 44100.0, 48000.0, 96000.0])
        sr2 = rng.choice([8000.0, 22050.0, 44100.0, 48000.0, 96000.0])
        cases.append({
            "id": f"fuzz_{seed}_rs_{i}",
            "op": "resample_linear",
            "edge_tag": "fuzz_resample",
            "tolerance": "f32_strict",
            "args": {"samples": src, "src_rate": sr1, "dst_rate": sr2},
        })

    for i in range(25):
        n_tracks = rng.randint(1, 4)
        out_rate = rng.choice([44100.0, 48000.0])
        tracks = []
        for _ in range(n_tracks):
            n_ch = rng.choice([1, 2])
            ln = rng.randint(4, 32)
            chs = [[rng.uniform(-0.8, 0.8) for _ in range(ln)] for _ in range(n_ch)]
            tracks.append({
                "sample_rate": rng.choice([22050.0, 44100.0, 48000.0]),
                "gain": rng.uniform(0.0, 1.5),
                "pan": rng.uniform(-1.0, 1.0),
                "muted": rng.random() < 0.2,
                "solo": rng.random() < 0.2,
                "channels": chs,
            })
        cases.append({
            "id": f"fuzz_{seed}_mix_{i}",
            "op": "mix_stereo",
            "edge_tag": "fuzz_mix",
            "tolerance": "f32_strict",
            "args": {"out_rate": out_rate, "tracks": tracks},
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    s1 = _sine(32768, 440.0, 44100.0)
    s2 = _sine(32768, 660.0, 48000.0)
    return [
        (
            "mix_2tracks_resample_32k",
            [{
                "id": "b_mix",
                "op": "mix_stereo",
                "args": {
                    "out_rate": 48000.0,
                    "tracks": [
                        {"sample_rate": 44100.0, "gain": 0.7, "pan": -0.3, "muted": False, "solo": False, "channels": [s1]},
                        {"sample_rate": 48000.0, "gain": 0.6, "pan": 0.3, "muted": False, "solo": False, "channels": [s2, s2]},
                    ],
                },
            }],
        ),
    ]
