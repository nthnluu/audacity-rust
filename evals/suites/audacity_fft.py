"""
Evaluation Suite for audacity-fft (Audacity 3.7.9 libraries/lib-fft).

Covers RealFFTf, RealFFT, InverseRealFFT, Complex FFT/IFFT, PowerSpectrum,
all 10 WindowFunc / NewWindowFunc / DerivativeOfWindowFunc variants, and
ComputeSpectrum (both standard dB spectrum and Tolonen-Karjalainen autocorrelation).
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float, sr: float = 44100.0, amp: float = 0.7) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def _multi_tone(n: int, sr: float = 44100.0) -> list[float]:
    return [
        0.4 * math.sin(2.0 * math.pi * 440.0 * i / sr)
        + 0.3 * math.cos(2.0 * math.pi * 1320.0 * i / sr)
        + 0.2 * math.sin(2.0 * math.pi * 3520.0 * i / sr)
        for i in range(n)
    ]


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    sig64 = _multi_tone(64)
    sig256 = _multi_tone(256)

    # 1. PowerSpectrum & RealFFT
    for n, sig in [(16, _sine(16, 2000.0)), (64, sig64), (256, sig256)]:
        cases.append({
            "id": f"pub_power_spectrum_{n}",
            "op": "power_spectrum",
            "edge_tag": f"n_{n}",
            "tolerance": "f32_dsp",
            "args": {"samples": sig},
        })
        cases.append({
            "id": f"pub_real_fft_{n}",
            "op": "real_fft",
            "edge_tag": f"n_{n}",
            "tolerance": "f32_dsp",
            "args": {"samples": sig},
        })

    # 2. InverseRealFFT (half spectrum + DC/Nyquist)
    n = 32
    re_half = [1.0] + [0.25 * math.cos(k) for k in range(1, n // 2)] + [-0.5]
    im_half = [0.0] + [0.15 * math.sin(k) for k in range(1, n // 2)] + [0.0]
    cases.append({
        "id": "pub_inv_real_fft_32",
        "op": "inverse_real_fft",
        "edge_tag": "standard",
        "tolerance": "f32_dsp",
        "args": {"n": n, "real": re_half, "imag": im_half},
    })

    # 3. Complex FFT forward & inverse
    im64 = _sine(64, 880.0, amp=0.4)
    cases.append({
        "id": "pub_complex_fft_fwd",
        "op": "complex_fft",
        "edge_tag": "forward",
        "tolerance": "f32_dsp",
        "args": {"inverse": False, "real": sig64, "imag": im64},
    })
    cases.append({
        "id": "pub_complex_fft_inv",
        "op": "complex_fft",
        "edge_tag": "inverse",
        "tolerance": "f32_dsp",
        "args": {"inverse": True, "real": sig64, "imag": im64},
    })

    # 4. Window functions (all 10)
    ones64 = [1.0] * 64
    for wf in range(10):
        cases.append({
            "id": f"pub_win_name_{wf}",
            "op": "window_func_name",
            "edge_tag": f"wf_{wf}",
            "tolerance": "exact",
            "args": {"func": wf},
        })
        cases.append({
            "id": f"pub_win_legacy_{wf}",
            "op": "window_func",
            "edge_tag": f"wf_{wf}",
            "tolerance": "f32_strict",
            "args": {"func": wf, "samples": ones64},
        })
        cases.append({
            "id": f"pub_win_new_{wf}",
            "op": "new_window_func",
            "edge_tag": f"wf_{wf}",
            "tolerance": "f32_strict",
            "args": {"func": wf, "extra_sample": False, "samples": ones64},
        })

    # 5. ComputeSpectrum (standard & autocorrelation)
    sig512 = _multi_tone(512)
    cases.append({
        "id": "pub_spectrum_std",
        "op": "compute_spectrum",
        "edge_tag": "standard_db",
        "tolerance": "f32_dsp",
        "args": {"samples": sig512, "window_size": 128, "autocorrelation": False, "window_func": 3},
    })
    cases.append({
        "id": "pub_spectrum_autocorr",
        "op": "compute_spectrum",
        "edge_tag": "autocorrelation",
        "tolerance": "f32_dsp",
        "args": {"samples": sig512, "window_size": 128, "autocorrelation": True, "window_func": 3},
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Edge FFT sizes: 4, 8, 512, 1024, 2048; impulse, DC, alternating Nyquist (+1/-1), silence
    for n in [4, 8, 512, 1024]:
        dc = [1.0] * n
        nyq = [1.0 if i % 2 == 0 else -1.0 for i in range(n)]
        imp = [1.0] + [0.0] * (n - 1)
        zeros = [0.0] * n
        for tag, sig in [("dc", dc), ("nyquist", nyq), ("impulse", imp), ("zeros", zeros)]:
            cases.append({
                "id": f"hid_ps_{n}_{tag}",
                "op": "power_spectrum",
                "edge_tag": f"{tag}_{n}",
                "tolerance": "f32_dsp",
                "args": {"samples": sig},
            })
            cases.append({
                "id": f"hid_rfft_{n}_{tag}",
                "op": "real_fft",
                "edge_tag": f"{tag}_{n}",
                "tolerance": "f32_dsp",
                "args": {"samples": sig},
            })

    # Complex FFT with NULL/empty imag, size 2 (minimum power of 2!) and 1024
    for n in [2, 4, 128]:
        re = [math.sin(i * 0.7) for i in range(n)]
        cases.append({
            "id": f"hid_cfft_real_only_{n}",
            "op": "complex_fft",
            "edge_tag": f"real_only_{n}",
            "tolerance": "f32_dsp",
            "args": {"inverse": False, "real": re, "imag": []},
        })
        cases.append({
            "id": f"hid_cfft_inv_real_only_{n}",
            "op": "complex_fft",
            "edge_tag": f"inv_real_only_{n}",
            "tolerance": "f32_dsp",
            "args": {"inverse": True, "real": re, "imag": []},
        })

    # InverseRealFFT with empty imag (nullptr branch!) and larger N
    for n in [8, 64, 256]:
        re_h = [0.5 * math.cos(0.3 * k) for k in range(n // 2 + 1)]
        cases.append({
            "id": f"hid_irfft_null_imag_{n}",
            "op": "inverse_real_fft",
            "edge_tag": f"null_imag_{n}",
            "tolerance": "f32_dsp",
            "args": {"n": n, "real": re_h, "imag": []},
        })

    # ALL 10 window functions: odd & even sizes, extraSample=true & false, AND DerivativeOfWindowFunc!
    for wf in range(10):
        for n in [5, 8, 17, 64]:
            vals = [0.5 + 0.1 * ((i % 7) - 3) for i in range(n)]
            for extra in [False, True]:
                cases.append({
                    "id": f"hid_newwin_wf{wf}_n{n}_ex{int(extra)}",
                    "op": "new_window_func",
                    "edge_tag": f"wf{wf}_extra{int(extra)}",
                    "tolerance": "f32_strict",
                    "args": {"func": wf, "extra_sample": extra, "samples": vals},
                })
                cases.append({
                    "id": f"hid_deriv_wf{wf}_n{n}_ex{int(extra)}",
                    "op": "derivative_window_func",
                    "edge_tag": f"deriv_wf{wf}_extra{int(extra)}",
                    "tolerance": "f32_strict",
                    "args": {"func": wf, "extra_sample": extra, "samples": vals},
                })

    # ComputeSpectrum edge cases: width < windowSize (returns false), silence (0 dB safety), exact 1 window, odd width
    cases.append({
        "id": "hid_spec_too_short",
        "op": "compute_spectrum",
        "edge_tag": "width_too_small",
        "tolerance": "exact",
        "args": {"samples": [0.1] * 60, "window_size": 64, "autocorrelation": False, "window_func": 3},
    })
    cases.append({
        "id": "hid_spec_silence",
        "op": "compute_spectrum",
        "edge_tag": "silence_log_safety",
        "tolerance": "f32_strict",
        "args": {"samples": [0.0] * 256, "window_size": 64, "autocorrelation": False, "window_func": 3},
    })
    cases.append({
        "id": "hid_spec_exact_one_win",
        "op": "compute_spectrum",
        "edge_tag": "single_window",
        "tolerance": "f32_dsp",
        "args": {"samples": _multi_tone(128), "window_size": 128, "autocorrelation": False, "window_func": 5},
    })
    cases.append({
        "id": "hid_spec_autocorr_nonaligned",
        "op": "compute_spectrum",
        "edge_tag": "autocorr_odd_len",
        "tolerance": "f32_dsp",
        "args": {"samples": _multi_tone(333), "window_size": 64, "autocorrelation": True, "window_func": 4},
    })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    # 20 random RealFFT + PowerSpectrum
    for i in range(20):
        n = rng.choice([8, 16, 32, 64, 128, 256])
        sig = [rng.uniform(-1.0, 1.0) for _ in range(n)]
        cases.append({
            "id": f"fuzz_{seed}_rfft_{i}",
            "op": "real_fft",
            "edge_tag": f"fuzz_n{n}",
            "tolerance": "f32_dsp",
            "args": {"samples": sig},
        })
        cases.append({
            "id": f"fuzz_{seed}_ps_{i}",
            "op": "power_spectrum",
            "edge_tag": f"fuzz_n{n}",
            "tolerance": "f32_dsp",
            "args": {"samples": sig},
        })

    # 15 random InverseRealFFT
    for i in range(15):
        n = rng.choice([8, 16, 32, 64, 128])
        re_h = [rng.uniform(-5.0, 5.0) for _ in range(n // 2 + 1)]
        im_h = [0.0] + [rng.uniform(-5.0, 5.0) for _ in range(n // 2 - 1)] + [0.0]
        cases.append({
            "id": f"fuzz_{seed}_irfft_{i}",
            "op": "inverse_real_fft",
            "edge_tag": f"fuzz_n{n}",
            "tolerance": "f32_dsp",
            "args": {"n": n, "real": re_h, "imag": im_h},
        })

    # 15 random Complex FFT (fwd & inv)
    for i in range(15):
        n = rng.choice([4, 8, 16, 32, 64, 128])
        re = [rng.uniform(-2.0, 2.0) for _ in range(n)]
        im = [rng.uniform(-2.0, 2.0) for _ in range(n)]
        cases.append({
            "id": f"fuzz_{seed}_cfft_{i}",
            "op": "complex_fft",
            "edge_tag": "fuzz_cfft",
            "tolerance": "f32_dsp",
            "args": {"inverse": rng.choice([False, True]), "real": re, "imag": im},
        })

    # 30 random WindowFunc & DerivativeOfWindowFunc
    for i in range(30):
        wf = rng.randint(0, 9)
        n = rng.randint(3, 97)
        extra = rng.choice([False, True])
        sig = [rng.uniform(-1.0, 1.0) for _ in range(n)]
        op = rng.choice(["new_window_func", "derivative_window_func", "window_func"])
        args: dict[str, Any] = {"func": wf, "samples": sig}
        if op != "window_func":
            args["extra_sample"] = extra
        cases.append({
            "id": f"fuzz_{seed}_win_{i}",
            "op": op,
            "edge_tag": f"fuzz_wf{wf}",
            "tolerance": "f32_strict",
            "args": args,
        })

    # 10 random ComputeSpectrum
    for i in range(10):
        ws = rng.choice([32, 64, 128])
        width = rng.randint(ws, ws * 5)
        sig = [rng.uniform(-1.0, 1.0) for _ in range(width)]
        cases.append({
            "id": f"fuzz_{seed}_spec_{i}",
            "op": "compute_spectrum",
            "edge_tag": "fuzz_spec",
            "tolerance": "f32_dsp",
            "args": {
                "samples": sig,
                "window_size": ws,
                "autocorrelation": rng.choice([False, True]),
                "window_func": rng.randint(0, 9),
            },
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    sig_4096 = _multi_tone(4096)
    sig_32k = _multi_tone(32768)
    return [
        (
            "real_fft_4096_x20",
            [{"id": f"b_rfft_{i}", "op": "real_fft", "args": {"samples": sig_4096}} for i in range(20)],
        ),
        (
            "power_spectrum_4096_x20",
            [{"id": f"b_ps_{i}", "op": "power_spectrum", "args": {"samples": sig_4096}} for i in range(20)],
        ),
        (
            "compute_spectrum_32k_w1024",
            [{
                "id": "b_spec",
                "op": "compute_spectrum",
                "args": {"samples": sig_32k, "window_size": 1024, "autocorrelation": False, "window_func": 5},
            }],
        ),
        (
            "autocorr_spectrum_16k_w512",
            [{
                "id": "b_ac",
                "op": "compute_spectrum",
                "args": {"samples": sig_32k[:16384], "window_size": 512, "autocorrelation": True, "window_func": 3},
            }],
        ),
    ]
