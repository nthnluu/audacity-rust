"""
Evaluation Suite for audacity-effects (Audacity 3.7.9 Reverb_libSoX, Amplify,
Normalize, Fade In/Out, Invert, Reverse, Repeat, Echo, Compressor, Tone Generators).
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float = 440.0, sr: float = 44100.0, amp: float = 0.5) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def _impulse(n: int, amp: float = 0.9) -> list[float]:
    return [amp] + [0.0] * max(0, n - 1)


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    sig = _sine(256, 440.0)

    # Real Audacity libSoX Reverb (impulse + sine)
    cases.append({
        "id": "pub_reverb_impulse",
        "op": "reverb_libsox",
        "edge_tag": "impulse",
        "tolerance": "f32_dsp",
        "args": {
            "samples": _impulse(2048),
            "sample_rate": 44100.0,
            "wet_gain_db": -1.0,
            "dry_gain_db": -1.0,
            "room_scale": 75.0,
            "reverberance": 50.0,
            "hf_damping": 50.0,
            "pre_delay_ms": 10.0,
            "stereo_depth": 100.0,
            "tone_low": 100.0,
            "tone_high": 100.0,
            "wet_only": False,
        },
    })
    cases.append({
        "id": "pub_reverb_wet_only",
        "op": "reverb_libsox",
        "edge_tag": "wet_only",
        "tolerance": "f32_dsp",
        "args": {
            "samples": _sine(2048, 880.0, 48000.0, 0.4),
            "sample_rate": 48000.0,
            "wet_gain_db": 0.0,
            "dry_gain_db": 0.0,
            "room_scale": 50.0,
            "reverberance": 70.0,
            "hf_damping": 30.0,
            "pre_delay_ms": 5.0,
            "stereo_depth": 0.0,
            "tone_low": 80.0,
            "tone_high": 60.0,
            "wet_only": True,
        },
    })

    cases.append({"id": "pub_amplify", "op": "amplify", "edge_tag": "standard", "tolerance": "f32_strict", "args": {"samples": sig, "db": 6.0}})
    cases.append({"id": "pub_normalize", "op": "normalize", "edge_tag": "dc_and_peak", "tolerance": "f32_strict", "args": {"samples": [x + 0.15 for x in sig], "target_db": -1.0, "remove_dc": True}})
    cases.append({"id": "pub_fade_in", "op": "fade", "edge_tag": "fade_in", "tolerance": "f32_strict", "args": {"samples": sig, "fade_in": True}})
    cases.append({"id": "pub_fade_out", "op": "fade", "edge_tag": "fade_out", "tolerance": "f32_strict", "args": {"samples": sig, "fade_in": False}})
    cases.append({"id": "pub_invert", "op": "invert", "edge_tag": "standard", "tolerance": "f32_strict", "args": {"samples": sig}})
    cases.append({"id": "pub_reverse", "op": "reverse", "edge_tag": "standard", "tolerance": "f32_strict", "args": {"samples": sig}})
    cases.append({"id": "pub_repeat", "op": "repeat", "edge_tag": "standard", "tolerance": "f32_strict", "args": {"samples": sig[:32], "count": 3}})
    cases.append({"id": "pub_echo", "op": "echo", "edge_tag": "standard", "tolerance": "f32_strict", "args": {"samples": sig, "sample_rate": 44100.0, "delay_sec": 0.002, "decay": 0.5}})
    cases.append({
        "id": "pub_compressor",
        "op": "compressor",
        "edge_tag": "standard",
        "tolerance": "f32_dsp",
        "args": {
            "samples": _sine(512, 440.0, 44100.0, 0.9),
            "sample_rate": 44100.0,
            "threshold_db": -12.0,
            "ratio": 4.0,
            "attack_sec": 0.005,
            "release_sec": 0.05,
            "makeup_db": 3.0,
        },
    })
    for wf in ["sine", "square", "sawtooth", "triangle"]:
        cases.append({
            "id": f"pub_tone_{wf}",
            "op": "generate_tone",
            "edge_tag": wf,
            "tolerance": "f32_strict",
            "args": {"waveform": wf, "freq": 440.0, "amp": 0.8, "sample_rate": 44100.0, "num_samples": 128},
        })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Reverb edge cases: zero pre-delay, 0% & 100% room scale, 96kHz sample rate, empty buffer
    for tag, sr, room, rev, pd in [
        ("zero_predelay", 44100.0, 100.0, 100.0, 0.0),
        ("min_room_96k", 96000.0, 0.0, 0.0, 20.0),
        ("small_22k", 22050.0, 35.0, 85.0, 15.0),
    ]:
        cases.append({
            "id": f"hid_reverb_{tag}",
            "op": "reverb_libsox",
            "edge_tag": tag,
            "tolerance": "f32_dsp",
            "args": {
                "samples": _impulse(3000, 0.8),
                "sample_rate": sr,
                "wet_gain_db": -3.0,
                "dry_gain_db": 0.0,
                "room_scale": room,
                "reverberance": rev,
                "hf_damping": 75.0,
                "pre_delay_ms": pd,
                "stereo_depth": 50.0,
                "tone_low": 40.0,
                "tone_high": 90.0,
                "wet_only": False,
            },
        })
    cases.append({
        "id": "hid_reverb_empty",
        "op": "reverb_libsox",
        "edge_tag": "empty",
        "tolerance": "f32_strict",
        "args": {
            "samples": [], "sample_rate": 44100.0, "wet_gain_db": 0.0, "dry_gain_db": 0.0,
            "room_scale": 50.0, "reverberance": 50.0, "hf_damping": 50.0, "pre_delay_ms": 0.0,
            "stereo_depth": 0.0, "tone_low": 100.0, "tone_high": 100.0, "wet_only": False,
        },
    })

    # Normalize silence (peak=0), fade 1-sample, repeat 0, compressor silence
    cases.append({"id": "hid_norm_silence", "op": "normalize", "edge_tag": "silence", "tolerance": "f32_strict", "args": {"samples": [0.0] * 32, "target_db": -1.0, "remove_dc": True}})
    cases.append({"id": "hid_fade_single", "op": "fade", "edge_tag": "single", "tolerance": "f32_strict", "args": {"samples": [0.5], "fade_in": False}})
    cases.append({"id": "hid_repeat_zero", "op": "repeat", "edge_tag": "zero", "tolerance": "f32_strict", "args": {"samples": [0.1, 0.2], "count": 0}})
    cases.append({
        "id": "hid_comp_silence",
        "op": "compressor",
        "edge_tag": "silence",
        "tolerance": "f32_strict",
        "args": {"samples": [0.0] * 64, "sample_rate": 48000.0, "threshold_db": -20.0, "ratio": 8.0, "attack_sec": 0.001, "release_sec": 0.02, "makeup_db": 0.0},
    })
    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    for i in range(15):
        n = rng.randint(512, 2500)
        sig = [rng.uniform(-0.8, 0.8) if j < 64 else 0.0 for j in range(n)]
        cases.append({
            "id": f"fuzz_{seed}_rev_{i}",
            "op": "reverb_libsox",
            "edge_tag": "fuzz_reverb",
            "tolerance": "f32_dsp",
            "args": {
                "samples": sig,
                "sample_rate": rng.choice([22050.0, 44100.0, 48000.0]),
                "wet_gain_db": rng.uniform(-12.0, 3.0),
                "dry_gain_db": rng.uniform(-12.0, 0.0),
                "room_scale": rng.uniform(5.0, 100.0),
                "reverberance": rng.uniform(5.0, 95.0),
                "hf_damping": rng.uniform(0.0, 100.0),
                "pre_delay_ms": rng.uniform(0.0, 25.0),
                "stereo_depth": rng.uniform(0.0, 100.0),
                "tone_low": rng.uniform(10.0, 100.0),
                "tone_high": rng.uniform(10.0, 100.0),
                "wet_only": rng.choice([False, True]),
            },
        })

    for i in range(25):
        n = rng.randint(1, 96)
        sig = [rng.uniform(-1.0, 1.0) for _ in range(n)]
        op = rng.choice(["amplify", "normalize", "fade", "echo", "compressor"])
        if op == "amplify":
            args = {"samples": sig, "db": rng.uniform(-24.0, 12.0)}
        elif op == "normalize":
            args = {"samples": sig, "target_db": rng.uniform(-18.0, 0.0), "remove_dc": rng.choice([False, True])}
        elif op == "fade":
            args = {"samples": sig, "fade_in": rng.choice([False, True])}
        elif op == "echo":
            args = {"samples": sig, "sample_rate": 44100.0, "delay_sec": rng.uniform(0.0002, 0.001), "decay": rng.uniform(0.1, 0.7)}
        else:
            args = {
                "samples": sig, "sample_rate": 44100.0,
                "threshold_db": rng.uniform(-24.0, -3.0), "ratio": rng.uniform(1.5, 10.0),
                "attack_sec": rng.uniform(0.001, 0.02), "release_sec": rng.uniform(0.01, 0.2),
                "makeup_db": rng.uniform(0.0, 6.0),
            }
        cases.append({
            "id": f"fuzz_{seed}_fx_{i}",
            "op": op,
            "edge_tag": f"fuzz_{op}",
            "tolerance": "f32_dsp",
            "args": args,
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    sig_32k = _sine(32768, 440.0, 44100.0, 0.6)
    return [
        (
            "reverb_libsox_32k",
            [{
                "id": "b_rev",
                "op": "reverb_libsox",
                "args": {
                    "samples": sig_32k, "sample_rate": 44100.0,
                    "wet_gain_db": -1.0, "dry_gain_db": -1.0,
                    "room_scale": 75.0, "reverberance": 50.0, "hf_damping": 50.0,
                    "pre_delay_ms": 10.0, "stereo_depth": 100.0,
                    "tone_low": 100.0, "tone_high": 100.0, "wet_only": False,
                },
            }],
        ),
        (
            "compressor_32k",
            [{
                "id": "b_comp",
                "op": "compressor",
                "args": {
                    "samples": sig_32k, "sample_rate": 44100.0,
                    "threshold_db": -14.0, "ratio": 4.0,
                    "attack_sec": 0.005, "release_sec": 0.05, "makeup_db": 3.0,
                },
            }],
        ),
    ]
