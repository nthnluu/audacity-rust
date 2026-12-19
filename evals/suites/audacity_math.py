"""
Evaluation Suite for audacity-math (Audacity 3.7.9 libraries/lib-math).

Separated into:
  - public_cases()    : visible practice suite for iterative development
  - hidden_cases()    : immutable held-out edge cases & boundary conditions
  - fuzz_cases(seed)  : fresh randomized & perturbed inputs (anti-memorization)
  - benchmark_cases() : heavy workloads for C++ vs Rust speedup telemetry
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float, sr: float = 44100.0, amp: float = 0.5) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def _chirp(n: int, f0: float = 80.0, f1: float = 8000.0, sr: float = 44100.0, amp: float = 0.7) -> list[float]:
    out = []
    for i in range(n):
        t = i / sr
        dur = max(n / sr, 1e-6)
        inst_f = f0 + (f1 - f0) * (t / dur)
        out.append(amp * math.sin(2.0 * math.pi * inst_f * t))
    return out


def _impulse(n: int, amp: float = 1.0) -> list[float]:
    return [amp] + [0.0] * max(0, n - 1)


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # 1. ExpGain
    for i, g in enumerate([0.0, 0.25, 0.5, 0.75, 1.0]):
        cases.append({
            "id": f"pub_exp_gain_{i}",
            "op": "exp_gain",
            "edge_tag": "standard",
            "tolerance": "f64_tight",
            "args": {"gain": g},
        })

    # 2. PitchName conversions
    for i, freq in enumerate([220.0, 440.0, 880.0, 261.6255653]):
        cases.append({
            "id": f"pub_freq_to_midi_{i}",
            "op": "freq_to_midi",
            "edge_tag": "standard",
            "tolerance": "f64_tight",
            "args": {"freq": freq},
        })
    for i, midi in enumerate([0.0, 60.0, 69.0, 72.0, 127.0]):
        cases.append({
            "id": f"pub_midi_to_freq_{i}",
            "op": "midi_to_freq",
            "edge_tag": "standard",
            "tolerance": "f64_tight",
            "args": {"midi": midi},
        })
        cases.append({
            "id": f"pub_pitch_idx_{i}",
            "op": "pitch_index",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"midi": midi},
        })
        cases.append({
            "id": f"pub_pitch_oct_{i}",
            "op": "pitch_octave",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"midi": midi},
        })
        cases.append({
            "id": f"pub_pitch_abs_{i}",
            "op": "pitch_name_absolute",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"midi": midi, "choice": "sharps"},
        })

    # 3. Matrix multiply & invert
    cases.append({
        "id": "pub_mat_mul_2x2",
        "op": "matrix_multiply",
        "edge_tag": "standard",
        "tolerance": "f64_tight",
        "args": {"a": [[1.0, 2.0], [3.0, 4.0]], "b": [[5.0, 6.0], [7.0, 8.0]]},
    })
    cases.append({
        "id": "pub_mat_inv_3x3",
        "op": "matrix_invert",
        "edge_tag": "standard",
        "tolerance": "f64_tight",
        "args": {"a": [[2.0, 1.0, 1.0], [1.0, 3.0, 2.0], [1.0, 0.0, 0.0]]},
    })

    # 4. Biquad filters
    sig = _sine(256, 1000.0)
    for kind in ["butterworth", "cheby1", "cheby2"]:
        for subtype in ["lowpass", "highpass"]:
            cases.append({
                "id": f"pub_biquad_{kind}_{subtype}",
                "op": "biquad_filter",
                "edge_tag": f"{kind}_{subtype}",
                "tolerance": "f32_dsp",
                "args": {
                    "kind": kind,
                    "order": 4,
                    "fn": 22050.0,
                    "fc": 1500.0,
                    "ripple": 1.5,
                    "subtype": subtype,
                    "samples": sig,
                },
            })

    # 5. EBUR128 loudness
    tone_mono = _sine(24000, 1000.0, sr=48000.0, amp=0.25)
    cases.append({
        "id": "pub_ebur128_mono",
        "op": "ebur128",
        "edge_tag": "standard",
        "tolerance": "f64_medium",
        "args": {"rate": 48000.0, "channels": [tone_mono]},
    })
    cases.append({
        "id": "pub_ebur128_stereo",
        "op": "ebur128",
        "edge_tag": "standard",
        "tolerance": "f64_medium",
        "args": {"rate": 48000.0, "channels": [tone_mono, tone_mono]},
    })

    # 6. Sample format & Dither
    ramp = [-1.0 + 2.0 * i / 63.0 for i in range(64)]
    cases.append({
        "id": "pub_dither_none",
        "op": "dither_f32_to_i16",
        "edge_tag": "none",
        "tolerance": "pcm_int16_exact",
        "args": {"mode": "none", "samples": ramp},
    })
    for mode in ["rectangle", "triangle", "shaped"]:
        cases.append({
            "id": f"pub_dither_{mode}",
            "op": "dither_f32_to_i16",
            "edge_tag": mode,
            "tolerance": "pcm_int16_dither",
            "args": {"mode": mode, "samples": ramp},
        })
    cases.append({
        "id": "pub_i16_to_f32",
        "op": "dither_i16_to_f32",
        "edge_tag": "standard",
        "tolerance": "f32_strict",
        "args": {"samples": [-32768, -16384, -1, 0, 1, 16384, 32767]},
    })
    cases.append({
        "id": "pub_i16_to_i24",
        "op": "dither_i16_to_i24",
        "edge_tag": "standard",
        "tolerance": "exact",
        "args": {"samples": [-32768, -100, 0, 100, 32767]},
    })

    # 7. InterpolateAudio (linear fallback case)
    lin_sig = [i * 0.05 for i in range(12)]
    lin_sig[5] = 99.0
    lin_sig[6] = -99.0
    cases.append({
        "id": "pub_interp_linear",
        "op": "interpolate_audio",
        "edge_tag": "linear_fallback",
        "tolerance": "f32_strict",
        "args": {"samples": lin_sig, "first_bad": 5, "num_bad": 2},
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Edge ExpGain: negative, tiny epsilon boundary, > 1.0 clamp
    for i, g in enumerate([-1.0, -1e-9, 0.0, 1e-17, 1e-15, 0.001, 0.999, 1.0, 1.5, 10.0]):
        cases.append({
            "id": f"hid_exp_gain_{i}",
            "op": "exp_gain",
            "edge_tag": "boundary_clamp",
            "tolerance": "f64_tight",
            "args": {"gain": g},
        })

    # Edge PitchName: negative MIDI notes, rounding boundaries, flats/both Unicode symbols
    edge_midis = [-12.5, -12.4, -1.0, -0.51, -0.5, -0.49, 0.0, 0.49, 0.5, 59.5, 60.5, 61.0, 63.0, 66.0, 68.0, 70.0, 127.5]
    for i, m in enumerate(edge_midis):
        cases.append({
            "id": f"hid_pitch_idx_{i}",
            "op": "pitch_index",
            "edge_tag": "neg_and_half_round",
            "tolerance": "exact",
            "args": {"midi": m},
        })
        cases.append({
            "id": f"hid_pitch_oct_{i}",
            "op": "pitch_octave",
            "edge_tag": "neg_and_half_round",
            "tolerance": "exact",
            "args": {"midi": m},
        })
        for ch in ["sharps", "flats", "both"]:
            cases.append({
                "id": f"hid_pitch_name_{i}_{ch}",
                "op": "pitch_name_absolute",
                "edge_tag": f"unicode_{ch}",
                "tolerance": "exact",
                "args": {"midi": m, "choice": ch},
            })

    # All ChebyPoly orders 1..10 at edge norm frequencies
    for order in range(1, 11):
        for j, nf in enumerate([-1.5, 0.0, 0.5, 1.0, 2.0]):
            cases.append({
                "id": f"hid_cheby_poly_{order}_{j}",
                "op": "cheby_poly",
                "edge_tag": f"order_{order}",
                "tolerance": "f64_tight",
                "args": {"order": order, "norm_freq": nf},
            })

    # Matrix inversion edge cases: singular, zero diagonal pivot, 1x1, 5x5
    cases.append({
        "id": "hid_mat_inv_singular_zero",
        "op": "matrix_invert",
        "edge_tag": "singular",
        "tolerance": "exact",
        "args": {"a": [[1.0, 2.0], [2.0, 4.0]]},
    })
    cases.append({
        "id": "hid_mat_inv_pivot_required",
        "op": "matrix_invert",
        "edge_tag": "zero_diagonal_pivot",
        "tolerance": "f64_tight",
        "args": {"a": [[0.0, 0.0, 2.0], [0.0, 3.0, 0.0], [4.0, 0.0, 0.0]]},
    })
    cases.append({
        "id": "hid_mat_inv_1x1",
        "op": "matrix_invert",
        "edge_tag": "dim_1x1",
        "tolerance": "f64_tight",
        "args": {"a": [[0.25]]},
    })
    cases.append({
        "id": "hid_mat_inv_hilbert_4x4",
        "op": "matrix_invert",
        "edge_tag": "ill_conditioned",
        "tolerance": "f64_medium",
        "args": {"a": [[1.0 / (i + j + 1) for j in range(4)] for i in range(4)]},
    })

    # Biquad: EVERY order 1..10, odd & even, Nyquist clamping, ripple=0 clamp, empty/1-sample/chirp
    chirp = _chirp(300)
    imp = _impulse(128)
    for kind in ["butterworth", "cheby1", "cheby2"]:
        for order in [1, 2, 3, 5, 7, 10]:
            for subtype in ["lowpass", "highpass"]:
                cases.append({
                    "id": f"hid_biquad_{kind}_o{order}_{subtype}",
                    "op": "biquad_filter",
                    "edge_tag": f"{kind}_o{order}_{subtype}",
                    "tolerance": "f32_dsp",
                    "args": {
                        "kind": kind,
                        "order": order,
                        "fn": 24000.0,
                        "fc": 3200.0,
                        "ripple": 0.5,
                        "subtype": subtype,
                        "samples": chirp,
                    },
                })
    # Nyquist clamp & tiny ripple & empty buffer
    for kind in ["butterworth", "cheby1", "cheby2"]:
        cases.append({
            "id": f"hid_biquad_nyquist_clamp_{kind}",
            "op": "biquad_filter",
            "edge_tag": "nyquist_clamp",
            "tolerance": "f32_dsp",
            "args": {
                "kind": kind,
                "order": 3,
                "fn": 22050.0,
                "fc": 22050.0,
                "ripple": 0.0,
                "subtype": "lowpass",
                "samples": imp,
            },
        })
    cases.append({
        "id": "hid_biquad_empty",
        "op": "biquad_filter",
        "edge_tag": "empty_buffer",
        "tolerance": "f32_strict",
        "args": {
            "kind": "butterworth",
            "order": 4,
            "fn": 22050.0,
            "fc": 1000.0,
            "subtype": "lowpass",
            "samples": [],
        },
    })

    # EBUR128 edge cases: short incomplete block (<400ms), silence, very quiet, multi-channel 44.1k
    cases.append({
        "id": "hid_ebur128_short_block",
        "op": "ebur128",
        "edge_tag": "short_incomplete_block",
        "tolerance": "f64_medium",
        "args": {"rate": 44100.0, "channels": [_sine(4000, 440.0, 44100.0, 0.5)]},
    })
    cases.append({
        "id": "hid_ebur128_silence",
        "op": "ebur128",
        "edge_tag": "silence",
        "tolerance": "f64_tight",
        "args": {"rate": 48000.0, "channels": [[0.0] * 24000]},
    })
    cases.append({
        "id": "hid_ebur128_quiet_below_gate",
        "op": "ebur128",
        "edge_tag": "below_abs_gate",
        "tolerance": "f64_medium",
        "args": {"rate": 48000.0, "channels": [_sine(24000, 1000.0, 48000.0, 1e-5)]},
    })
    cases.append({
        "id": "hid_ebur128_3ch_44100",
        "op": "ebur128",
        "edge_tag": "multichannel_44100",
        "tolerance": "f64_medium",
        "args": {
            "rate": 44100.0,
            "channels": [
                _sine(26460, 500.0, 44100.0, 0.3),
                _sine(26460, 1200.0, 44100.0, 0.2),
                _sine(26460, 2500.0, 44100.0, 0.15),
            ],
        },
    })

    # Dither edge cases: out-of-range clipping (>1.0, <-1.0), empty, 1-sample, NaN in shaped
    clipped = [-5.0, -1.0001, -1.0, -0.99999, -0.5, 0.0, 0.5, 0.99999, 1.0, 1.0001, 5.0]
    cases.append({
        "id": "hid_dither_none_clipped",
        "op": "dither_f32_to_i16",
        "edge_tag": "clipping",
        "tolerance": "pcm_int16_exact",
        "args": {"mode": "none", "samples": clipped},
    })
    cases.append({
        "id": "hid_dither_empty",
        "op": "dither_f32_to_i16",
        "edge_tag": "empty",
        "tolerance": "pcm_int16_exact",
        "args": {"mode": "shaped", "samples": []},
    })
    cases.append({
        "id": "hid_dither_shaped_nan",
        "op": "dither_f32_to_i16",
        "edge_tag": "nan_handling",
        "tolerance": "pcm_int16_dither",
        "args": {"mode": "shaped", "samples": [0.1, "NaN", -0.1, 0.0, 0.2]},
    })

    # InterpolateAudio edge cases: left edge (first_bad=0), right edge (first_bad+num_bad=len)
    edge_left = [0.0, 0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6]
    cases.append({
        "id": "hid_interp_left_edge",
        "op": "interpolate_audio",
        "edge_tag": "left_edge_reverse",
        "tolerance": "f32_strict",
        "args": {"samples": edge_left, "first_bad": 0, "num_bad": 2},
    })
    edge_right = [0.6, 0.5, 0.4, 0.3, 0.2, 0.1, 0.0, 0.0]
    cases.append({
        "id": "hid_interp_right_edge",
        "op": "interpolate_audio",
        "edge_tag": "right_edge_decay",
        "tolerance": "f32_strict",
        "args": {"samples": edge_right, "first_bad": 6, "num_bad": 2},
    })
    # Real LSAR repair on a clean sine wave (gap of 4 samples in 128 samples)
    sine_lsar = _sine(128, 880.0, 44100.0, 0.8)
    for k in range(60, 64):
        sine_lsar[k] = 0.0
    cases.append({
        "id": "hid_interp_lsar_sine",
        "op": "interpolate_audio",
        "edge_tag": "lsar_sine_repair",
        "tolerance": "f32_dsp",
        "args": {"samples": sine_lsar, "first_bad": 60, "num_bad": 4},
    })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    # 20 random ExpGain
    for i in range(20):
        g = rng.uniform(-0.2, 1.3)
        cases.append({
            "id": f"fuzz_{seed}_gain_{i}",
            "op": "exp_gain",
            "edge_tag": "fuzz",
            "tolerance": "f64_tight",
            "args": {"gain": g},
        })

    # 20 random Pitch ops
    for i in range(20):
        m = rng.uniform(-24.0, 140.0)
        f = 20.0 * (1000.0 ** rng.random())
        cases.append({
            "id": f"fuzz_{seed}_f2m_{i}",
            "op": "freq_to_midi",
            "edge_tag": "fuzz",
            "tolerance": "f64_tight",
            "args": {"freq": f},
        })
        cases.append({
            "id": f"fuzz_{seed}_pabs_{i}",
            "op": "pitch_name_absolute",
            "edge_tag": "fuzz",
            "tolerance": "exact",
            "args": {"midi": m, "choice": rng.choice(["sharps", "flats", "both"])},
        })

    # 15 random invertible diagonally dominant matrices
    for i in range(15):
        n = rng.randint(2, 6)
        mat = [[rng.uniform(-2.0, 2.0) for _ in range(n)] for _ in range(n)]
        for d in range(n):
            mat[d][d] += 10.0 * (1 if rng.random() > 0.5 else -1)
        cases.append({
            "id": f"fuzz_{seed}_matinv_{i}",
            "op": "matrix_invert",
            "edge_tag": "fuzz",
            "tolerance": "f64_tight",
            "args": {"a": mat},
        })

    # 20 random Biquad filters on random signals
    for i in range(20):
        kind = rng.choice(["butterworth", "cheby1", "cheby2"])
        order = rng.randint(1, 8)
        fn = rng.choice([8000.0, 22050.0, 24000.0, 48000.0])
        fc = rng.uniform(0.05 * fn, 0.95 * fn)
        ripple = rng.uniform(0.1, 6.0)
        subtype = rng.choice(["lowpass", "highpass"])
        sig_len = rng.choice([1, 7, 33, 128])
        sig = [rng.uniform(-1.5, 1.5) for _ in range(sig_len)]
        cases.append({
            "id": f"fuzz_{seed}_biquad_{i}",
            "op": "biquad_filter",
            "edge_tag": f"fuzz_{kind}",
            "tolerance": "f32_dsp",
            "args": {
                "kind": kind,
                "order": order,
                "fn": fn,
                "fc": fc,
                "ripple": ripple,
                "subtype": subtype,
                "samples": sig,
            },
        })

    # 15 random dither_f32_to_i16 (exact none + stochastic)
    for i in range(15):
        mode = "none" if i < 8 else rng.choice(["rectangle", "triangle", "shaped"])
        tol = "pcm_int16_exact" if mode == "none" else "pcm_int16_dither"
        sig = [rng.uniform(-1.2, 1.2) for _ in range(rng.randint(1, 64))]
        cases.append({
            "id": f"fuzz_{seed}_dither_{i}",
            "op": "dither_f32_to_i16",
            "edge_tag": f"fuzz_{mode}",
            "tolerance": tol,
            "args": {"mode": mode, "samples": sig},
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    sig_65k = _chirp(65536, 50.0, 14000.0, 44100.0, 0.8)
    ebur_l = _sine(96000, 440.0, 48000.0, 0.35)
    ebur_r = _sine(96000, 660.0, 48000.0, 0.25)

    rng = random.Random(999)
    mats = []
    for i in range(25):
        n = 16
        mat = [[rng.uniform(-1.0, 1.0) for _ in range(n)] for _ in range(n)]
        for d in range(n):
            mat[d][d] += 20.0
        mats.append({"id": f"b_mat_{i}", "op": "matrix_invert", "args": {"a": mat}})

    return [
        (
            "biquad_cheby2_o10_65k",
            [{
                "id": "b_biq",
                "op": "biquad_filter",
                "args": {
                    "kind": "cheby2",
                    "order": 10,
                    "fn": 22050.0,
                    "fc": 2500.0,
                    "ripple": 40.0,
                    "subtype": "lowpass",
                    "samples": sig_65k,
                },
            }],
        ),
        (
            "ebur128_stereo_2s_48k",
            [{
                "id": "b_ebur",
                "op": "ebur128",
                "args": {"rate": 48000.0, "channels": [ebur_l, ebur_r]},
            }],
        ),
        (
            "dither_shaped_65k",
            [{
                "id": "b_dith",
                "op": "dither_f32_to_i16",
                "args": {"mode": "shaped", "samples": sig_65k},
            }],
        ),
        ("matrix_invert_16x16_x25", mats),
    ]
