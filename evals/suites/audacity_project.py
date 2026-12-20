"""
Evaluation Suite for audacity-project (.aup3 SQLite format, SqliteSampleBlock
CalcSummary, ProjectSerializer binary XML, and UndoManager).
"""

from __future__ import annotations

import math
import random
from typing import Any


def _sine(n: int, freq: float = 440.0, sr: float = 44100.0, amp: float = 0.6) -> list[float]:
    return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    cases.append({
        "id": "pub_aup3_constants",
        "op": "aup3_header_constants",
        "edge_tag": "header",
        "tolerance": "exact",
        "args": {},
    })

    for n in [1, 16, 256, 512, 1000]:
        cases.append({
            "id": f"pub_summary_{n}",
            "op": "calc_summary",
            "edge_tag": f"len_{n}",
            "tolerance": "f32_strict",
            "args": {"samples": _sine(n)},
        })

    cases.append({
        "id": "pub_binxml_basic",
        "op": "binary_xml_encode",
        "edge_tag": "project_doc",
        "tolerance": "exact",
        "args": {
            "events": [
                {"kind": "start", "name": "project"},
                {"kind": "attr_str", "name": "version", "value": "1.3.0"},
                {"kind": "attr_f64", "name": "rate", "value": 44100.0, "digits": -1},
                {"kind": "attr_bool", "name": "snapto", "value": False},
                {"kind": "start", "name": "wavetrack"},
                {"kind": "attr_str", "name": "name", "value": "Audio Track"},
                {"kind": "attr_i32", "name": "channel", "value": 2},
                {"kind": "attr_i64", "name": "blockid", "value": "42"},
                {"kind": "end", "name": "wavetrack"},
                {"kind": "end", "name": "project"},
            ]
        },
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Edge summary sizes: empty, 255, 256, 257 (partial tail!), 65535, 65536, 65537 (2nd 64k frame!), silence, DC, clipped
    for tag, sig in [
        ("empty", []),
        ("len_255", _sine(255, 1000.0)),
        ("len_257", _sine(257, 1000.0)),
        ("silence_600", [0.0] * 600),
        ("dc_neg", [-0.75] * 300),
        ("clipped_mix", [1.5 if i % 7 == 0 else -1.25 for i in range(513)]),
        ("cross_64k_boundary", [0.5 * math.sin(i * 0.01) for i in range(65600)]),
    ]:
        cases.append({
            "id": f"hid_summary_{tag}",
            "op": "calc_summary",
            "edge_tag": tag,
            "tolerance": "f32_strict",
            "args": {"samples": sig},
        })

    # Binary XML: repeated dictionary names, UTF-8 text, data nodes, negative i32/i64, empty strings
    cases.append({
        "id": "hid_binxml_utf8_and_reuse",
        "op": "binary_xml_encode",
        "edge_tag": "dict_reuse_utf8",
        "tolerance": "exact",
        "args": {
            "events": [
                {"kind": "start", "name": "project"},
                {"kind": "start", "name": "tags"},
                {"kind": "start", "name": "tag"},
                {"kind": "attr_str", "name": "name", "value": "TITLE"},
                {"kind": "attr_str", "name": "value", "value": "Café ♫ C♯4"},
                {"kind": "end", "name": "tag"},
                {"kind": "start", "name": "tag"},
                {"kind": "attr_str", "name": "name", "value": "EMPTY"},
                {"kind": "attr_str", "name": "value", "value": ""},
                {"kind": "attr_i32", "name": "idx", "value": -999},
                {"kind": "attr_i64", "name": "big", "value": "-9223372036854775808"},
                {"kind": "data", "name": "", "value": "raw text"},
                {"kind": "end", "name": "tag"},
                {"kind": "end", "name": "tags"},
                {"kind": "end", "name": "project"},
            ]
        },
    })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    for i in range(30):
        n = rng.choice([1, 2, 13, 255, 256, 257, 511, 512, 777, 1500])
        sig = [rng.uniform(-1.5, 1.5) for _ in range(n)]
        cases.append({
            "id": f"fuzz_{seed}_sum_{i}",
            "op": "calc_summary",
            "edge_tag": "fuzz_summary",
            "tolerance": "f32_strict",
            "args": {"samples": sig},
        })

    tag_names = ["project", "wavetrack", "waveclip", "sequence", "waveblock", "envelope", "controlpoint"]
    attr_names = ["name", "offset", "rate", "start", "len", "blockid", "muted", "gain"]
    for i in range(25):
        events = []
        depth = []
        for _ in range(rng.randint(2, 6)):
            t = rng.choice(tag_names)
            events.append({"kind": "start", "name": t})
            depth.append(t)
            for _ in range(rng.randint(0, 3)):
                a = rng.choice(attr_names)
                k = rng.choice(["attr_str", "attr_i32", "attr_i64", "attr_bool", "attr_f64"])
                if k == "attr_str":
                    events.append({"kind": k, "name": a, "value": f"v_{rng.randint(0, 999)}"})
                elif k == "attr_i32":
                    events.append({"kind": k, "name": a, "value": rng.randint(-100000, 100000)})
                elif k == "attr_i64":
                    events.append({"kind": k, "name": a, "value": str(rng.randint(-10**12, 10**12))})
                elif k == "attr_bool":
                    events.append({"kind": k, "name": a, "value": rng.choice([False, True])})
                else:
                    events.append({"kind": k, "name": a, "value": rng.uniform(-100.0, 100.0), "digits": -1})
        for t in reversed(depth):
            events.append({"kind": "end", "name": t})
        cases.append({
            "id": f"fuzz_{seed}_binxml_{i}",
            "op": "binary_xml_encode",
            "edge_tag": "fuzz_binxml",
            "tolerance": "exact",
            "args": {"events": events},
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    block_131k = _sine(131072, 440.0)
    return [
        (
            "calc_summary_131k_block",
            [{"id": "b_sum", "op": "calc_summary", "args": {"samples": block_131k}}],
        ),
    ]
