"""
Evaluation Suite for audacity-paint (waveform peak/RMS columns & spectrogram dB mapping).
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float = 440.0, sr: float = 44100.0, amp: float = 0.8) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def public_cases() -> list[dict[str, Any]]:
    sig = _sine(2048)
    return [
        {
            "id": "pub_wave_cols_zoomed_out",
            "op": "waveform_columns",
            "edge_tag": "zoomed_out",
            "tolerance": "f32_strict",
            "args": {"samples": sig, "sample_rate": 44100.0, "hpos": 0.0, "zoom": 1000.0, "width": 64},
        },
        {
            "id": "pub_wave_cols_zoomed_in",
            "op": "waveform_columns",
            "edge_tag": "zoomed_in",
            "tolerance": "f32_strict",
            "args": {"samples": sig, "sample_rate": 44100.0, "hpos": 0.01, "zoom": 44100.0, "width": 64},
        },
        {
            "id": "pub_spec_norm",
            "op": "spectrogram_norm_db",
            "edge_tag": "standard",
            "tolerance": "f64_tight",
            "args": {"power": [0.0, 1e-10, 1e-6, 1e-3, 0.1, 1.0, 10.0], "gain_db": 20.0, "range_db": 80.0},
        },
        {
            "id": "pub_spec_stft_tile",
            "op": "spectrogram_stft_tile",
            "edge_tag": "stft_tile",
            "tolerance": "f32_strict",
            "args": {"samples": sig, "sample_rate": 44100.0, "hpos": 0.0, "zoom": 1000.0, "width": 16, "height": 16, "fft_size": 256},
        },
    ]


def hidden_cases() -> list[dict[str, Any]]:
    sig = _sine(500)
    return [
        {
            "id": "hid_wave_cols_empty",
            "op": "waveform_columns",
            "edge_tag": "empty",
            "tolerance": "f32_strict",
            "args": {"samples": [], "sample_rate": 44100.0, "hpos": 0.0, "zoom": 500.0, "width": 32},
        },
        {
            "id": "hid_wave_cols_neg_hpos",
            "op": "waveform_columns",
            "edge_tag": "before_zero",
            "tolerance": "f32_strict",
            "args": {"samples": sig, "sample_rate": 44100.0, "hpos": -0.01, "zoom": 2000.0, "width": 40},
        },
        {
            "id": "hid_wave_cols_past_end",
            "op": "waveform_columns",
            "edge_tag": "past_end",
            "tolerance": "f32_strict",
            "args": {"samples": sig, "sample_rate": 44100.0, "hpos": 1.0, "zoom": 500.0, "width": 16},
        },
        {
            "id": "hid_spec_clamp",
            "op": "spectrogram_norm_db",
            "edge_tag": "clamp",
            "tolerance": "f64_tight",
            "args": {"power": [0.0, 1e-25, 1e-20, 1e-19, 1e5], "gain_db": 0.0, "range_db": 60.0},
        },
    ]


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []
    for i in range(40):
        n = rng.randint(1, 512)
        sig = [rng.uniform(-1.5, 1.5) for _ in range(n)]
        cases.append({
            "id": f"fuzz_{seed}_wc_{i}",
            "op": "waveform_columns",
            "edge_tag": "fuzz_cols",
            "tolerance": "f32_strict",
            "args": {
                "samples": sig,
                "sample_rate": rng.choice([8000.0, 44100.0, 48000.0]),
                "hpos": rng.uniform(-0.005, 0.02),
                "zoom": 10.0 ** rng.uniform(1.5, 5.0),
                "width": rng.randint(1, 64),
            },
        })
    for i in range(30):
        p = [0.0 if rng.random() < 0.2 else (10.0 ** rng.uniform(-12.0, 2.0)) for _ in range(32)]
        cases.append({
            "id": f"fuzz_{seed}_sp_{i}",
            "op": "spectrogram_norm_db",
            "edge_tag": "fuzz_spec",
            "tolerance": "f64_tight",
            "args": {"power": p, "gain_db": rng.uniform(-20.0, 40.0), "range_db": rng.uniform(20.0, 120.0)},
        })
    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    sig = _sine(65536)
    return [
        (
            "waveform_cols_65k_1280px",
            [{
                "id": "b_wc",
                "op": "waveform_columns",
                "args": {"samples": sig, "sample_rate": 44100.0, "hpos": 0.0, "zoom": 860.0, "width": 1280},
            }],
        ),
    ]
