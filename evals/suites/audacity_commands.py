"""Differential eval suites (public, hidden, fuzz, benchmark) for audacity-commands."""

from __future__ import annotations

import random
from typing import Any


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    parse_samples = [
        'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.1',
        "AddLabel: Start=0.1 End=0.5 Text='Intro Section'",
        "SelectAll:",
        "Undo",
        "   # comment line",
        "   ",
        'SetTrack: Name="Lead Vocal" Gain=0.85 Pan=-0.25 Mute=0 Solo=1',
    ]
    for idx, line in enumerate(parse_samples):
        cases.append({
            "id": f"pub_parse_{idx}",
            "op": "parse_macro_line",
            "category": "exact",
            "args": {"line": line},
        })

    cases.append({
        "id": "pub_session_tone_fade_amp",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                'NewMonoTrack: Name="Synth"',
                'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.05',
                "SelectTime: Start=0.0 End=0.02",
                "FadeIn:",
                "SelectTime: Start=0.03 End=0.05",
                "FadeOut:",
                "SelectAll:",
                "Amplify: Ratio=-3.0",
            ],
        },
    })

    cases.append({
        "id": "pub_session_undo_redo_branch",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                "NewMonoTrack:",
                'Tone: Frequency=220 Amplitude=0.6 Waveform="Triangle" Duration=0.04',
                "Invert:",
                "Reverse:",
                "Undo:",
                "Redo:",
                "Undo:",
                "Normalize: PeakLevel=-1.0 RemoveDcOffset=1",
            ],
        },
    })

    cases.append({
        "id": "pub_session_multitrack_mix",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                'NewMonoTrack: Name="LeftTone"',
                'Tone: Frequency=300 Amplitude=0.4 Waveform="Sine" Duration=0.04',
                "SetTrack: Track=0 Pan=-0.75 Gain=0.9",
                'NewMonoTrack: Name="RightChirp"',
                "Chirp: StartFreq=200 EndFreq=600 StartAmp=0.3 EndAmp=0.5 Duration=0.04",
                "SetTrack: Track=1 Pan=0.75 Gain=0.8",
                'AddLabel: Start=0.01 End=0.03 Text="Overlap"',
                "MixAndRender:",
            ],
        },
    })

    cases.append({
        "id": "pub_session_cut_copy_paste_trim",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                "NewMonoTrack:",
                'Tone: Frequency=500 Amplitude=0.5 Waveform="Sawtooth" Duration=0.05',
                "SelectTime: Start=0.01 End=0.02",
                "Copy:",
                "SelectTime: Start=0.02 End=0.03",
                "Cut:",
                "SelectTime: Start=0.0 End=0.0",
                "Paste:",
                "SelectTime: Start=0.005 End=0.04",
                "Trim:",
            ],
        },
    })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    edge_lines = [
        ":",
        'CommandWithNoValue: FlagOnly Key="a=b c=d" Empty=""',
        "   SpacedCmd   :   A=1   B='two words'   ",
        "DuplicateKey: X=1 X=2 X=3",
        "TrailingColonOnly:",
        'UnclosedQuote: Text="still ok',
    ]
    for idx, line in enumerate(edge_lines):
        cases.append({
            "id": f"hid_parse_{idx}",
            "op": "parse_macro_line",
            "category": "exact",
            "args": {"line": line},
        })

    cases.append({
        "id": "hid_session_solo_mute_routing",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                "NewMonoTrack:",
                'Tone: Frequency=250 Amplitude=0.5 Waveform="Square" Duration=0.03',
                "SetTrack: Track=0 Mute=1",
                "NewStereoTrack:",
                'Tone: Frequency=600 Amplitude=0.4 Waveform="Sine" Duration=0.03',
                "SetTrack: Track=1 Solo=1 Pan=0.4 Gain=0.7",
                "NewMonoTrack:",
                'Tone: Frequency=900 Amplitude=0.6 Waveform="Triangle" Duration=0.03',
                "SetTrack: Track=2 Solo=0",
            ],
        },
    })

    cases.append({
        "id": "hid_session_echo_silence_delete_undo",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                "NewMonoTrack:",
                'Tone: Frequency=330 Amplitude=0.45 Waveform="Sine" Duration=0.06',
                "SelectTime: Start=0.01 End=0.05",
                "Echo: Delay=0.005 Decay=0.35",
                "SelectTime: Start=0.02 End=0.03",
                "SilenceAudio:",
                "SelectTime: Start=0.04 End=0.05",
                "Delete:",
                "Undo:",
                "Undo:",
                "Redo:",
            ],
        },
    })

    cases.append({
        "id": "hid_session_implicit_track_and_reversed_selection",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                "# Implicit track creation when Tone runs on empty project",
                'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.04',
                "SelectTime: Start=0.03 End=0.01",
                'AddLabel: Start=0.03 End=0.01 Text="Reversed Bounds"',
                "Reverse:",
                "RemoveTracks:",
                "Undo:",
            ],
        },
    })

    cases.append({
        "id": "hid_session_undo_underflow_and_redo_overflow",
        "op": "run_macro_session",
        "category": "dsp_waveform",
        "args": {
            "sample_rate": 8000.0,
            "lines": [
                "Undo:",
                "Undo:",
                "Redo:",
                "NewMonoTrack:",
                "Silence: Duration=0.02",
                "Redo:",
                "Redo:",
                "Undo:",
                "Undo:",
                "Undo:",
            ],
        },
    })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []

    waveforms = ["Sine", "Square", "Sawtooth", "Triangle"]

    # 40 randomized macro parser cases
    for i in range(40):
        cmd = rng.choice(["Tone", "SelectTime", "Amplify", "AddLabel", "SetTrack", "CustomCmd"])
        n_params = rng.randint(0, 4)
        parts = []
        for p in range(n_params):
            k = f"K{p}"
            style = rng.randint(0, 2)
            if style == 0:
                v = f"{rng.uniform(-10.0, 1000.0):.3f}"
                parts.append(f"{k}={v}")
            elif style == 1:
                v = f"val {rng.randint(0, 99)} txt"
                parts.append(f'{k}="{v}"')
            else:
                v = f"s_{rng.randint(0, 99)} x"
                parts.append(f"{k}='{v}'")
        sep = ":" if rng.random() < 0.85 else ""
        line = f"{' ' * rng.randint(0, 2)}{cmd}{sep} {' '.join(parts)}"
        cases.append({
            "id": f"fuzz_parse_{seed}_{i}",
            "op": "parse_macro_line",
            "category": "exact",
            "args": {"line": line},
        })

    # 30 randomized multi-step editing sessions
    for i in range(30):
        sr = rng.choice([8000.0, 16000.0])
        dur = rng.uniform(0.02, 0.05)
        lines: list[str] = [
            rng.choice(["NewMonoTrack:", "NewStereoTrack:"]),
            f'Tone: Frequency={rng.uniform(150.0, 1200.0):.1f} Amplitude={rng.uniform(0.2, 0.7):.2f} Waveform="{rng.choice(waveforms)}" Duration={dur:.4f}',
        ]
        n_ops = rng.randint(4, 10)
        for _ in range(n_ops):
            op = rng.choice([
                "SelectTime",
                "SelectAll",
                "Amplify",
                "Normalize",
                "FadeIn",
                "FadeOut",
                "Invert",
                "Reverse",
                "SilenceAudio",
                "Echo",
                "CopyPaste",
                "SetTrack",
                "AddLabel",
                "Undo",
                "Redo",
                "NewTrackTone",
            ])
            if op == "SelectTime":
                a = rng.uniform(0.0, dur)
                b = rng.uniform(0.0, dur)
                lines.append(f"SelectTime: Start={a:.4f} End={b:.4f}")
            elif op == "SelectAll":
                lines.append("SelectAll:")
            elif op == "Amplify":
                lines.append(f"Amplify: Ratio={rng.uniform(-6.0, 3.0):.2f}")
            elif op == "Normalize":
                lines.append(f"Normalize: PeakLevel={rng.uniform(-6.0, -0.5):.2f} RemoveDcOffset={rng.randint(0, 1)}")
            elif op in ("FadeIn", "FadeOut", "Invert", "Reverse", "SilenceAudio", "Undo", "Redo"):
                lines.append(f"{op}:")
            elif op == "Echo":
                lines.append(f"Echo: Delay={rng.uniform(0.002, 0.008):.4f} Decay={rng.uniform(0.1, 0.5):.2f}")
            elif op == "CopyPaste":
                a = rng.uniform(0.0, dur * 0.5)
                b = a + rng.uniform(0.002, dur * 0.25)
                lines.append(f"SelectTime: Start={a:.4f} End={b:.4f}")
                lines.append("Copy:")
                lines.append("Paste:")
            elif op == "SetTrack":
                lines.append(
                    f"SetTrack: Gain={rng.uniform(0.3, 1.2):.2f} Pan={rng.uniform(-1.0, 1.0):.2f} Mute={rng.choice([0, 0, 1])}"
                )
            elif op == "AddLabel":
                a = rng.uniform(0.0, dur)
                b = rng.uniform(0.0, dur)
                lines.append(f'AddLabel: Start={a:.4f} End={b:.4f} Text="L{rng.randint(1, 50)}"')
            elif op == "NewTrackTone":
                lines.append("NewMonoTrack:")
                lines.append(
                    f'Tone: Frequency={rng.uniform(200.0, 1000.0):.1f} Amplitude={rng.uniform(0.15, 0.5):.2f} Waveform="{rng.choice(waveforms)}" Duration={dur:.4f}'
                )
        if rng.random() < 0.4:
            lines.append("MixAndRender:")
        cases.append({
            "id": f"fuzz_session_{seed}_{i}",
            "op": "run_macro_session",
            "category": "dsp_waveform",
            "args": {"sample_rate": sr, "lines": lines},
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    lines = [
        'NewStereoTrack: Name="Lead"',
        'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.5',
        "SelectTime: Start=0.0 End=0.1",
        "FadeIn:",
        "SelectTime: Start=0.4 End=0.5",
        "FadeOut:",
        "SelectAll:",
        "Echo: Delay=0.02 Decay=0.35",
        "Normalize: PeakLevel=-1.0 RemoveDcOffset=1",
        'NewMonoTrack: Name="Harmony"',
        "Chirp: StartFreq=220 EndFreq=880 StartAmp=0.4 EndAmp=0.3 Duration=0.5",
        "SetTrack: Track=1 Pan=-0.4 Gain=0.75",
        "MixAndRender:",
        "Invert:",
        "Reverse:",
        "Undo:",
        "Redo:",
    ]
    return [
        (
            "macro_pipeline_22k_samples",
            [
                {
                    "id": "bench_macro_pipeline_22k_samples",
                    "op": "run_macro_session",
                    "category": "dsp_waveform",
                    "args": {"sample_rate": 44100.0, "lines": lines},
                }
            ],
        )
    ]
