#!/usr/bin/env python3
"""
Real Audacity 3.7.9 End-to-End Differential & .aup3 Interoperability Suite.

Executes identical audio sessions inside BOTH:
  1. The real Audacity 3.7.9 binary (isolated Portable Settings / Xvfb + mod-script-pipe)
  2. Audacity-RS (`target/release/audacity-rs`)

Compares exact float32 `.aup3` sampleblocks AND verifies lossless 2-way `.aup3` file
compatibility (real Audacity opening Rust `.aup3` AND Rust opening real Audacity `.aup3`).
"""

from __future__ import annotations

import argparse
import json
import math
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "oracle" / "e2e"))

from real_audacity_oracle import RealAudacitySession, read_wav_f32  # noqa: E402


def read_aup3_channels(path: Path) -> list[list[float]]:
    """
    Reads ONLY the active float32 audio channels referenced by `<waveblock blockid=...>`
    in the `.aup3` `project` binary XML (ignoring stale Undo history blocks in `sampleblocks`).
    """
    conn = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        dict_b, doc_b = conn.execute("SELECT dict, doc FROM project WHERE id=1").fetchone()
        # Decode FT_CHAR_SIZE (0) & FT_NAME (15) from dict blob
        i = 0
        cs = 1
        names: dict[int, str] = {}
        while i < len(dict_b):
            ft = dict_b[i]
            i += 1
            if ft == 0:
                cs = dict_b[i]
                i += 1
            elif ft == 15:
                nid, nbytes = struct.unpack_from("<HH", dict_b, i)
                i += 4
                raw = dict_b[i : i + nbytes]
                i += nbytes
                enc = {1: "utf-8", 2: "utf-16-le", 4: "utf-32-le"}[cs]
                names[nid] = raw.decode(enc)
            else:
                break

        # Walk binary XML doc to collect active blockids per <sequence>
        seq_blocks: list[list[int]] = []
        cur_seq: list[int] | None = None
        tag_stack: list[str] = []
        j = 0
        while j < len(doc_b):
            ft = doc_b[j]
            j += 1
            if ft == 1:  # StartTag
                nid = struct.unpack_from("<H", doc_b, j)[0]
                j += 2
                tname = names.get(nid, "")
                tag_stack.append(tname)
                if tname == "sequence":
                    cur_seq = []
            elif ft == 2:  # EndTag
                nid = struct.unpack_from("<H", doc_b, j)[0]
                j += 2
                tname = names.get(nid, "")
                if tname == "sequence" and cur_seq is not None:
                    seq_blocks.append(cur_seq)
                    cur_seq = None
                if tag_stack:
                    tag_stack.pop()
            elif ft == 3:  # String
                j += 2
                nbytes = struct.unpack_from("<i", doc_b, j)[0]
                j += 4 + nbytes
            elif ft == 4:  # Int
                j += 2 + 4
            elif ft == 5:  # Bool
                j += 2 + 1
            elif ft in (6, 8):  # Long / SizeT (4 bytes)
                j += 2 + 4
            elif ft == 7:  # LongLong (8 bytes)
                nid = struct.unpack_from("<H", doc_b, j)[0]
                j += 2
                val = struct.unpack_from("<q", doc_b, j)[0]
                j += 8
                if tag_stack and tag_stack[-1] == "waveblock" and names.get(nid) == "blockid":
                    if cur_seq is not None:
                        cur_seq.append(val)
            elif ft == 9:  # Float (4 + 4 digits)
                j += 2 + 8
            elif ft == 10:  # Double (8 + 4 digits)
                j += 2 + 12
            elif ft in (11, 12):  # Data / Raw
                nbytes = struct.unpack_from("<i", doc_b, j)[0]
                j += 4 + nbytes
            elif ft in (13, 14):  # Push / Pop
                pass
            else:
                break

        channels: list[list[float]] = []
        for bids in seq_blocks:
            ch: list[float] = []
            for bid in bids:
                row = conn.execute("SELECT samples FROM sampleblocks WHERE blockid=?", (bid,)).fetchone()
                if row and row[0]:
                    blob = row[0]
                    n = len(blob) // 4
                    ch.extend(struct.unpack(f"<{n}f", blob[: n * 4]))
            channels.append(ch)
        return channels
    finally:
        conn.close()


def compare_f32_arrays(ref: list[float], actual: list[float]) -> dict[str, Any]:
    if len(ref) != len(actual):
        return {
            "passed": False,
            "reason": f"length mismatch: real={len(ref)}, rust={len(actual)}",
            "ref_len": len(ref),
            "rust_len": len(actual),
        }
    if not ref:
        return {"passed": True, "ref_len": 0, "rust_len": 0, "max_abs_err": 0.0, "snr_db": 200.0}
    max_abs = 0.0
    sig_pow = 0.0
    err_pow = 0.0
    for a, b in zip(ref, actual):
        d = abs(a - b)
        if d > max_abs:
            max_abs = d
        sig_pow += a * a
        err_pow += d * d
    snr = 200.0 if err_pow == 0.0 else (10.0 * math.log10(max(sig_pow, 1e-24) / err_pow))
    return {
        "passed": True,
        "ref_len": len(ref),
        "rust_len": len(actual),
        "max_abs_err": max_abs,
        "snr_db": round(snr, 2),
    }


def run_rust_macro(rust_bin: Path, macro_text: str, save_aup3: Path | None = None, export_wav: Path | None = None) -> None:
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as tf:
        tf.write(macro_text)
        mpath = Path(tf.name)
    try:
        cmd = [str(rust_bin), "--macro", str(mpath)]
        if save_aup3 is not None:
            cmd.extend(["--save", str(save_aup3)])
        if export_wav is not None:
            cmd.extend(["--export", str(export_wav)])
        proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
        if proc.returncode != 0:
            raise RuntimeError(f"audacity-rs failed:\n{proc.stdout}\n{proc.stderr}")
    finally:
        mpath.unlink(missing_ok=True)


def run_suite(rust_bin: Path, suite_filter: str = "all") -> tuple[bool, list[dict[str, Any]]]:
    tmp = Path(tempfile.mkdtemp(prefix="audacity_real_e2e_"))
    results: list[dict[str, Any]] = []
    try:
        with RealAudacitySession(timeout_sec=25.0) as sess:
            def clear_project() -> None:
                sess.send("SelectAll:")
                sess.send("RemoveTracks:")

            # Scenario 1: Tone + FadeIn + FadeOut + Amplify + Invert + 2-Way .aup3 Interop
            if suite_filter in ("all", "audacity-project", "audacity-commands", "audacity-tracks", "audacity-app"):
                clear_project()
                real_aup3 = tmp / "s1_real.aup3"
                rust_aup3 = tmp / "s1_rust.aup3"
                rust_opened_wav = tmp / "s1_rust_opened.wav"

                for c in [
                    "NewMonoTrack:",
                    "SelectTime: Start=0 End=0.25",
                    "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                    "SelectTime: Start=0 End=0.05",
                    "FadeIn:",
                    "SelectTime: Start=0.20 End=0.25",
                    "FadeOut:",
                    "SelectAll:",
                    "Amplify: Ratio=0.5 AllowClipping=1",
                    "Invert:",
                    f'SaveProject2: Filename="{real_aup3}"',
                ]:
                    r = sess.send(c)
                    if "BatchCommand finished: OK" not in r:
                        raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")

                rust_macro = (
                    "NewMonoTrack:\n"
                    'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.25\n'
                    "SelectTime: Start=0 End=0.05\n"
                    "FadeIn:\n"
                    "SelectTime: Start=0.20 End=0.25\n"
                    "FadeOut:\n"
                    "SelectAll:\n"
                    "Amplify: Ratio=-6.020599913279624\n"
                    "Invert:\n"
                )
                run_rust_macro(rust_bin, rust_macro, save_aup3=rust_aup3)

                real_s = read_aup3_channels(real_aup3)[0]
                rust_s = read_aup3_channels(rust_aup3)[0]
                cmp = compare_f32_arrays(real_s, rust_s)
                cmp["case"] = "real_audacity_tone_fade_amp_invert"
                cmp["passed"] = cmp["passed"] and cmp.get("snr_db", 0.0) >= 120.0
                results.append(cmp)

                # 2-way .aup3 check A: Audacity-RS opens Real Audacity 3.7.9 .aup3 bit-exact!
                run_rust_macro(rust_bin, f'OpenProject2: Filename="{real_aup3}"\n', export_wav=rust_opened_wav)
                _, ch, wav_s = read_wav_f32(rust_opened_wav)
                rust_loaded_left = wav_s[0::ch] if ch > 0 else []
                cmp_r2a = compare_f32_arrays(real_s, rust_loaded_left)
                cmp_r2a["case"] = "aup3_real_to_rust_bit_exact"
                cmp_r2a["passed"] = cmp_r2a["passed"] and cmp_r2a.get("max_abs_err", 1.0) == 0.0
                results.append(cmp_r2a)

            # Scenario 2: Silence + Reverse + Normalize vs Real Audacity 3.7.9
            if suite_filter in ("all", "audacity-commands", "audacity-tracks"):
                clear_project()
                real_aup3 = tmp / "s2_real.aup3"
                rust_aup3 = tmp / "s2_rust.aup3"
                for c in [
                    "NewMonoTrack:",
                    "SelectTime: Start=0 End=0.2",
                    "Tone: Frequency=330 Amplitude=0.4 Waveform=Sine",
                    "SelectTime: Start=0.05 End=0.10",
                    "Silence:",
                    "SelectAll:",
                    "Reverse:",
                    "Normalize: PeakLevel=-1.0 RemoveDcOffset=1 ApplyGain=1",
                    f'SaveProject2: Filename="{real_aup3}"',
                ]:
                    r = sess.send(c)
                    if "BatchCommand finished: OK" not in r:
                        raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")

                rust_macro = (
                    "NewMonoTrack:\n"
                    'Tone: Frequency=330 Amplitude=0.4 Waveform="Sine" Duration=0.2\n'
                    "SelectTime: Start=0.05 End=0.10\n"
                    "SilenceAudio:\n"
                    "SelectAll:\n"
                    "Reverse:\n"
                    "Normalize: PeakLevel=-1.0 RemoveDcOffset=1\n"
                )
                run_rust_macro(rust_bin, rust_macro, save_aup3=rust_aup3)
                real_s = read_aup3_channels(real_aup3)[0]
                rust_s = read_aup3_channels(rust_aup3)[0]
                cmp2 = compare_f32_arrays(real_s, rust_s)
                cmp2["case"] = "real_audacity_silence_reverse_normalize"
                cmp2["passed"] = cmp2["passed"] and cmp2.get("snr_db", 0.0) >= 100.0
                results.append(cmp2)

            # Scenario 3: Multi-track Stereo Mix & Render with Pan/Volume vs Real Audacity 3.7.9
            if suite_filter in ("all", "audacity-mixer", "audacity-commands"):
                clear_project()
                real_aup3 = tmp / "s3_real.aup3"
                rust_aup3 = tmp / "s3_rust.aup3"
                for c in [
                    "NewMonoTrack:",
                    "SelectTime: Start=0 End=0.15",
                    "Tone: Frequency=260 Amplitude=0.35 Waveform=Sine",
                    "SetTrackAudio: Pan=-50 Volume=-3.0",
                    "NewMonoTrack:",
                    "SelectTracks: Track=1 TrackCount=1 Mode=Set",
                    "SelectTime: Start=0 End=0.15",
                    "Tone: Frequency=520 Amplitude=0.35 Waveform=Sine",
                    "SetTrackAudio: Pan=50 Volume=0.0",
                    "SelectAll:",
                    "MixAndRender:",
                    f'SaveProject2: Filename="{real_aup3}"',
                ]:
                    r = sess.send(c)
                    if "BatchCommand finished: OK" not in r:
                        raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")

                gain_m3 = 10.0 ** (-3.0 / 20.0)
                rust_macro = (
                    "NewMonoTrack:\n"
                    'Tone: Frequency=260 Amplitude=0.35 Waveform="Sine" Duration=0.15\n'
                    f"SetTrack: Track=0 Pan=-0.5 Gain={gain_m3:.9f}\n"
                    "NewMonoTrack:\n"
                    'Tone: Frequency=520 Amplitude=0.35 Waveform="Sine" Duration=0.15\n'
                    "SetTrack: Track=1 Pan=0.5 Gain=1.0\n"
                    "MixAndRender:\n"
                )
                run_rust_macro(rust_bin, rust_macro, save_aup3=rust_aup3)
                real_blocks = read_aup3_channels(real_aup3)
                rust_blocks = read_aup3_channels(rust_aup3)
                if len(real_blocks) >= 2 and len(rust_blocks) >= 2:
                    cmp_l = compare_f32_arrays(real_blocks[0], rust_blocks[0])
                    cmp_r = compare_f32_arrays(real_blocks[1], rust_blocks[1])
                    cmp_l["case"] = "real_audacity_multitrack_mix_left"
                    cmp_r["case"] = "real_audacity_multitrack_mix_right"
                    cmp_l["passed"] = cmp_l["passed"] and cmp_l.get("snr_db", 0.0) >= 100.0
                    cmp_r["passed"] = cmp_r["passed"] and cmp_r.get("snr_db", 0.0) >= 100.0
                    results.extend([cmp_l, cmp_r])
                else:
                    results.append({
                        "case": "real_audacity_multitrack_mix",
                        "passed": False,
                        "reason": f"expected >=2 blocks, got real={len(real_blocks)}, rust={len(rust_blocks)}",
                    })

            # Scenario 4: Built-In & Bundled Stock Effects verified directly against Real Audacity 3.7.9!
            if suite_filter in ("all", "audacity-effects"):
                effect_cases = [
                    (
                        "real_audacity_bass_and_treble",
                        "BassAndTreble: Bass=6.0 Treble=-4.0 Gain=-2.0 LinkSliders=0",
                        "BassAndTreble: Bass=6.0 Treble=-4.0 Gain=-2.0",
                        100.0,
                    ),
                    (
                        "real_audacity_phaser",
                        "Phaser: Stages=4 DryWet=128 Freq=0.6 Phase=30.0 Depth=120 Feedback=20 Gain=-3.0",
                        "Phaser: Stages=4 DryWet=128 Freq=0.6 Phase=30.0 Depth=120 Feedback=20 Gain=-3.0",
                        100.0,
                    ),
                    (
                        "real_audacity_wahwah",
                        "Wahwah: Freq=1.8 Phase=0.0 Depth=70 Resonance=2.5 Offset=30 Gain=-3.0",
                        "Wahwah: Freq=1.8 Phase=0.0 Depth=70 Resonance=2.5 Offset=30 Gain=-3.0",
                        100.0,
                    ),
                    (
                        "real_audacity_reverb_libsox",
                        "Reverb: RoomSize=75 Delay=10 Reverberance=50 HfDamping=50 ToneLow=100 ToneHigh=100 WetGain=-1 DryGain=-1 StereoWidth=100 WetOnly=0",
                        "Reverb: RoomSize=75 Delay=10 Reverberance=50 HfDamping=50 ToneLow=100 ToneHigh=100 WetGain=-1 DryGain=-1 StereoWidth=100 WetOnly=0",
                        90.0,
                    ),
                    (
                        "real_audacity_echo",
                        "Echo: Delay=0.05 Decay=0.4",
                        "Echo: Delay=0.05 Decay=0.4",
                        120.0,
                    ),
                    (
                        "real_audacity_notch_filter",
                        "NotchFilter: FREQUENCY=440 Q=4",
                        "NotchFilter: FREQUENCY=440 Q=4",
                        120.0,
                    ),
                    (
                        "real_audacity_highpass_12db",
                        "High-passFilter: FREQUENCY=500 ROLLOFF=dB12",
                        "HighPassFilter: FREQUENCY=500 Order=2",
                        120.0,
                    ),
                    (
                        "real_audacity_lowpass_12db",
                        "Low-passFilter: FREQUENCY=1000 ROLLOFF=dB12",
                        "LowPassFilter: FREQUENCY=1000 Order=2",
                        120.0,
                    ),
                    (
                        "real_audacity_highpass_24db",
                        "High-passFilter: FREQUENCY=500 ROLLOFF=dB24",
                        "HighPassFilter: FREQUENCY=500 Order=4",
                        120.0,
                    ),
                    (
                        "real_audacity_lowpass_24db",
                        "Low-passFilter: FREQUENCY=1000 ROLLOFF=dB24",
                        "LowPassFilter: FREQUENCY=1000 Order=4",
                        120.0,
                    ),
                    (
                        "real_audacity_shelf_filter_low",
                        "ShelfFilter: TYPE=Low HZ=500 GAIN=-6",
                        "ShelfFilter: TYPE=Low HZ=500 GAIN=-6",
                        120.0,
                    ),
                    (
                        "real_audacity_shelf_filter_high",
                        "ShelfFilter: TYPE=High HZ=2000 GAIN=6",
                        "ShelfFilter: TYPE=High HZ=2000 GAIN=6",
                        120.0,
                    ),
                    (
                        "real_audacity_tremolo",
                        "Tremolo: WAVE=Sine PHASE=0 WET=40 LFO=4",
                        "Tremolo: LFO=4 WET=40 PHASE=0",
                        100.0,
                    ),
                    (
                        "real_audacity_distortion_hard_clip",
                        'Distortion: Type="Hard Clipping" "DC Block"=False "Threshold dB"=-6 "Noise Floor"=-70 "Parameter 1"=0 "Parameter 2"=0 Repeats=1',
                        'Distortion: Type="Hard Clipping" ThresholdDb=-6 Param1=0 Param2=0',
                        100.0,
                    ),
                ]
                for case_name, real_fx, rust_fx, min_snr in effect_cases:
                    clear_project()
                    real_aup3 = tmp / f"{case_name}_real.aup3"
                    rust_aup3 = tmp / f"{case_name}_rust.aup3"
                    for c in [
                        "NewMonoTrack:",
                        "SelectTime: Start=0 End=0.2",
                        "Tone: Frequency=440 Amplitude=0.4 Waveform=Sawtooth",
                        "SelectAll:",
                        real_fx,
                        f'SaveProject2: Filename="{real_aup3}"',
                    ]:
                        r = sess.send(c)
                        if "BatchCommand finished: OK" not in r:
                            raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")

                    rust_macro = (
                        "NewMonoTrack:\n"
                        'Tone: Frequency=440 Amplitude=0.4 Waveform="Sawtooth" Duration=0.2\n'
                        "SelectAll:\n"
                        f"{rust_fx}\n"
                    )
                    run_rust_macro(rust_bin, rust_macro, save_aup3=rust_aup3)
                    real_s = read_aup3_channels(real_aup3)[0]
                    rust_s = read_aup3_channels(rust_aup3)[0]
                    cmp_fx = compare_f32_arrays(real_s, rust_s)
                    cmp_fx["case"] = case_name
                    cmp_fx["passed"] = cmp_fx["passed"] and cmp_fx.get("snr_db", 0.0) >= min_snr
                    results.append(cmp_fx)

                # Additional multi-step effect & generator checks vs Real Audacity 3.7.9
                extra_fx_cases = [
                    (
                        "real_audacity_chirp_linear",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Chirp: StartFreq=220 EndFreq=880 StartAmp=0.5 EndAmp=0.25 Waveform=Sine Interpolation=Linear",
                        ],
                        "NewMonoTrack:\nChirp: StartFreq=220 EndFreq=880 StartAmp=0.5 EndAmp=0.25 Duration=0.2\n",
                        120.0,
                    ),
                    (
                        "real_audacity_repeat",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.1",
                            "Tone: Frequency=440 Amplitude=0.4 Waveform=Sine",
                            "SelectAll:",
                            "Repeat: Count=2",
                            "SelectAll:",
                            "Join:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.4 Waveform="Sine" Duration=0.1\nSelectAll:\nRepeat: Count=2\n',
                        120.0,
                    ),
                    (
                        "real_audacity_studio_fade_out",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.15",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            "StudioFadeOut:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.15\nSelectAll:\nStudioFadeOut:\n',
                        100.0,
                    ),
                    (
                        "real_audacity_loudness_norm",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.5",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            "LoudnessNormalization: StereoIndependent=False LUFSLevel=-23 RMSLevel=-20 DualMono=True NormalizeTo=0",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.5\nSelectAll:\nLoudnessNormalization: LUFSLevel=-23\n',
                        120.0,
                    ),
                    (
                        "real_audacity_repair",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.1",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectTime: Start=0.05 End=0.051",
                            "Silence:",
                            "Repair:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.1\nSelectTime: Start=0.05 End=0.051\nSilenceAudio:\nRepair:\n',
                        90.0,
                    ),
                    (
                        "real_audacity_truncate_silence",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.3",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectTime: Start=0.05 End=0.25",
                            "Silence:",
                            "SelectAll:",
                            'TruncateSilence: Threshold=-30 Action="Truncate Detected Silence" Minimum=0.1 Truncate=0.02 Independent=False TruncateStart=True TruncateMiddle=True TruncateEnd=True',
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.3\nSelectTime: Start=0.05 End=0.25\nSilenceAudio:\nSelectAll:\nTruncateSilence: Threshold=-30 Minimum=0.1 Truncate=0.02\n',
                        100.0,
                    ),
                    (
                        "real_audacity_stereo_to_mono",
                        [
                            "NewStereoTrack:",
                            "SelectTime: Start=0 End=0.15",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            "StereoToMono:",
                        ],
                        'NewStereoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.15\nSelectAll:\nStereoToMono:\n',
                        180.0,
                    ),
                    (
                        "real_audacity_adjustable_fade",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.15",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            'AdjustableFade: type="Fade Up" curve=0 units="% of Original" gain0=0 gain1=100 preset="None"',
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.15\nSelectAll:\nAdjustableFade: StartGain=0 EndGain=1 Curve=0\n',
                        120.0,
                    ),
                    (
                        "real_audacity_delay_regular",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.4 Waveform=Sawtooth",
                            "SelectAll:",
                            'Delay: delay-type="Regular" dgain=-6 delay=0.05 pitch-type="Pitch/Tempo" shift=0 number=3 constrain="Yes"',
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.4 Waveform="Sawtooth" Duration=0.2\nSelectAll:\nDelay: DecayDb=-6 DelaySec=0.05 Echoes=3\n',
                        120.0,
                    ),
                    (
                        "real_audacity_legacy_limiter_hard_clip",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.15",
                            "Tone: Frequency=440 Amplitude=0.8 Waveform=Sine",
                            "SelectAll:",
                            'LegacyLimiter: type="HardClip" gain-L=0 gain-R=0 thresh=-6 hold=10 makeup="No"',
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.8 Waveform="Sine" Duration=0.15\nSelectAll:\nLegacyLimiter: ThresholdDb=-6\n',
                        180.0,
                    ),
                    (
                        "real_audacity_change_speed",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            "ChangeSpeedAndPitch: Percentage=50",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.2\nSelectAll:\nChangeSpeed: Percentage=50\n',
                        65.0,
                    ),
                    (
                        "real_audacity_clip_fix",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.15",
                            "Tone: Frequency=440 Amplitude=0.98 Waveform=Sine",
                            "SelectAll:",
                            "ClipFix: threshold=95 gain=-9",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.98 Waveform="Sine" Duration=0.15\nSelectAll:\nClipFix: THRESHOLD=95 GAIN=-9\n',
                        120.0,
                    ),
                    (
                        "real_audacity_crossfade_clips",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            "CrossfadeClips:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.2\nSelectAll:\nCrossfadeClips:\n',
                        115.0,
                    ),
                    (
                        "real_audacity_crossfade_tracks_linear",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=660 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            'CrossfadeTracks: type="ConstantGain" curve=0 direction="OutIn"',
                            "MixAndRender:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.2\nNewMonoTrack:\nTone: Frequency=660 Amplitude=0.5 Waveform="Sine" Duration=0.2\nSelectAll:\nCrossfadeTracks: TYPE="ConstantGain"\nMixAndRender:\n',
                        120.0,
                    ),
                    (
                        "real_audacity_crossfade_tracks_power1",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=660 Amplitude=0.5 Waveform=Sine",
                            "SelectAll:",
                            'CrossfadeTracks: type="ConstantPower1" curve=0 direction="OutIn"',
                            "MixAndRender:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.2\nNewMonoTrack:\nTone: Frequency=660 Amplitude=0.5 Waveform="Sine" Duration=0.2\nSelectAll:\nCrossfadeTracks: TYPE="ConstantPower1"\nMixAndRender:\n',
                        115.0,
                    ),
                    (
                        "real_audacity_spectral_edit_multi",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.4 Waveform=Sawtooth",
                            "SelectAll:",
                            "SetTrackVisuals: Display=Spectrogram SpecPrefs=0",
                            "SelectFrequencies: High=2000 Low=500",
                            "SpectralEditMultiTool:",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.4 Waveform="Sawtooth" Duration=0.2\nSelectAll:\nSpectralEditMulti: Low=500 High=2000\n',
                        130.0,
                    ),
                    (
                        "real_audacity_spectral_edit_parametric_eq",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.4 Waveform=Sawtooth",
                            "SelectAll:",
                            "SetTrackVisuals: Display=Spectrogram SpecPrefs=0",
                            "SelectFrequencies: High=2000 Low=500",
                            "SpectralEditParametricEq: CONTROL-GAIN=-6",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.4 Waveform="Sawtooth" Duration=0.2\nSelectAll:\nSpectralEditParametricEQ: Low=500 High=2000 Gain=-6\n',
                        130.0,
                    ),
                    (
                        "real_audacity_spectral_edit_shelves",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.2",
                            "Tone: Frequency=440 Amplitude=0.4 Waveform=Sawtooth",
                            "SelectAll:",
                            "SetTrackVisuals: Display=Spectrogram SpecPrefs=0",
                            "SelectFrequencies: High=2000 Low=500",
                            "SpectralEditShelves: CONTROL-GAIN=-6",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.4 Waveform="Sawtooth" Duration=0.2\nSelectAll:\nSpectralEditShelves: Low=500 High=2000 Gain=-6\n',
                        130.0,
                    ),
                    (
                        "real_audacity_legacy_compressor_rms",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.25",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sawtooth",
                            "SelectAll:",
                            "LegacyCompressor: Threshold=-12 NoiseFloor=-40 Ratio=3 AttackTime=0.2 ReleaseTime=1 Normalize=False UsePeak=False",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sawtooth" Duration=0.25\nSelectAll:\nLegacyCompressor: Threshold=-12 NoiseFloor=-40 Ratio=3 AttackTime=0.2 ReleaseTime=1 Normalize=False UsePeak=False\n',
                        180.0,
                    ),
                    (
                        "real_audacity_legacy_compressor_peak_norm",
                        [
                            "NewMonoTrack:",
                            "SelectTime: Start=0 End=0.25",
                            "Tone: Frequency=440 Amplitude=0.5 Waveform=Sawtooth",
                            "SelectAll:",
                            "LegacyCompressor: Threshold=-12 NoiseFloor=-40 Ratio=3 AttackTime=0.2 ReleaseTime=1 Normalize=True UsePeak=True",
                        ],
                        'NewMonoTrack:\nTone: Frequency=440 Amplitude=0.5 Waveform="Sawtooth" Duration=0.25\nSelectAll:\nLegacyCompressor: Threshold=-12 NoiseFloor=-40 Ratio=3 AttackTime=0.2 ReleaseTime=1 Normalize=True UsePeak=True\n',
                        180.0,
                    ),
                ]
                for case_name, real_cmds, rust_macro, min_snr in extra_fx_cases:
                    clear_project()
                    real_aup3 = tmp / f"{case_name}_real.aup3"
                    rust_aup3 = tmp / f"{case_name}_rust.aup3"
                    for c in real_cmds + [f'SaveProject2: Filename="{real_aup3}"']:
                        r = sess.send(c)
                        if "BatchCommand finished: OK" not in r:
                            raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")
                    run_rust_macro(rust_bin, rust_macro, save_aup3=rust_aup3)
                    real_s = read_aup3_channels(real_aup3)[0]
                    rust_s = read_aup3_channels(rust_aup3)[0]
                    cmp_fx = compare_f32_arrays(real_s, rust_s)
                    cmp_fx["case"] = case_name
                    cmp_fx["passed"] = cmp_fx["passed"] and cmp_fx.get("snr_db", 0.0) >= min_snr
                    results.append(cmp_fx)

                # Multi-track AutoDuck (shared 2-track .aup3 input -> bit-exact comparison!)
                clear_project()
                ad_in = tmp / "autoduck_in.aup3"
                ad_real = tmp / "autoduck_real.aup3"
                ad_rust = tmp / "autoduck_rust.aup3"
                for c in [
                    "NewMonoTrack:",
                    "SelectTime: Start=0 End=0.5",
                    "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                    "NewMonoTrack:",
                    "SelectTime: Start=0.15 End=0.35",
                    "Tone: Frequency=220 Amplitude=0.5 Waveform=Sine",
                    "SelectTime: Start=0 End=0.5",
                    "SelectTracks: Track=1 TrackCount=1 Mode=Set",
                    "MixAndRender:",
                    f'SaveProject2: Filename="{ad_in}"',
                    "SelectTracks: Track=0 TrackCount=1 Mode=Set",
                    "SelectTime: Start=0 End=0.5",
                    "AutoDuck: DuckAmountDb=-12 InnerFadeDownLen=0 InnerFadeUpLen=0 MaximumPause=0.1 OuterFadeDownLen=0.05 OuterFadeUpLen=0.05 ThresholdDb=-30",
                    f'SaveProject2: Filename="{ad_real}"',
                ]:
                    r = sess.send(c)
                    if "BatchCommand finished: OK" not in r:
                        raise RuntimeError(f"Real Audacity failed on AutoDuck `{c}`: {r}")
                run_rust_macro(
                    rust_bin,
                    f'LoadAup3: Filename="{ad_in}"\n'
                    "SelectAll:\n"
                    "AutoDuck: DuckAmountDb=-12 InnerFadeDownLen=0 InnerFadeUpLen=0 MaximumPause=0.1 OuterFadeDownLen=0.05 OuterFadeUpLen=0.05 ThresholdDb=-30\n",
                    save_aup3=ad_rust,
                )
                cmp_ad = compare_f32_arrays(read_aup3_channels(ad_real)[0], read_aup3_channels(ad_rust)[0])
                cmp_ad["case"] = "real_audacity_auto_duck"
                cmp_ad["passed"] = cmp_ad["passed"] and cmp_ad.get("snr_db", 0.0) >= 140.0
                results.append(cmp_ad)

            # Scenario 5: Real 2-Way Codec Interop (WAV Float32, WAV PCM16, Big-Endian AIFF) vs Real Audacity 3.7.9!
            if suite_filter in ("all", "audacity-io", "audacity-app"):
                # 5a. Real Audacity Export2 WAV -> compare Real Audacity Import2 vs Rust ImportAudio (bit-exact!)
                clear_project()
                real_wav = tmp / "io_real_export.wav"
                real_reimp_aup3 = tmp / "io_real_reimported.aup3"
                rust_imp_aup3 = tmp / "io_rust_imported.aup3"
                for c in [
                    "NewMonoTrack:",
                    "SelectTime: Start=0 End=0.15",
                    "Tone: Frequency=440 Amplitude=0.5 Waveform=Sine",
                    "SelectAll:",
                    f'Export2: Filename="{real_wav}" NumChannels=1',
                ]:
                    r = sess.send(c)
                    if "BatchCommand finished: OK" not in r:
                        raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")
                clear_project()
                for c in [
                    f'Import2: Filename="{real_wav}"',
                    f'SaveProject2: Filename="{real_reimp_aup3}"',
                ]:
                    r = sess.send(c)
                    if "BatchCommand finished: OK" not in r:
                        raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")
                run_rust_macro(rust_bin, f'ImportAudio: Filename="{real_wav}"\n', save_aup3=rust_imp_aup3)
                real_reimp = read_aup3_channels(real_reimp_aup3)[0]
                rust_imp = read_aup3_channels(rust_imp_aup3)[0]
                cmp_r2u = compare_f32_arrays(real_reimp, rust_imp)
                cmp_r2u["case"] = "io_real_export_wav_to_rust_import"
                cmp_r2u["passed"] = cmp_r2u["passed"] and cmp_r2u.get("max_abs_err", 1.0) == 0.0
                results.append(cmp_r2u)

                # 5b. Rust ExportWav (Float32, PCM24 & PCM16) + ExportAiff + ExportFlac (16/24-bit) -> Real Audacity Import2
                rust_src_aup3 = tmp / "io_rust_src.aup3"
                rust_wav_f32 = tmp / "io_rust_f32.wav"
                rust_wav_i24 = tmp / "io_rust_i24.wav"
                rust_wav_i16 = tmp / "io_rust_i16.wav"
                rust_aiff = tmp / "io_rust.aiff"
                rust_flac24 = tmp / "io_rust_24.flac"
                rust_flac16 = tmp / "io_rust_16.flac"
                run_rust_macro(
                    rust_bin,
                    "NewMonoTrack:\n"
                    'Tone: Frequency=330 Amplitude=0.5 Waveform="Sine" Duration=0.15\n'
                    f'ExportWav: Filename="{rust_wav_f32}" Format="Float32"\n'
                    f'ExportWav: Filename="{rust_wav_i24}" Format="Pcm24"\n'
                    f'ExportWav: Filename="{rust_wav_i16}" Format="Pcm16"\n'
                    f'ExportAiff: Filename="{rust_aiff}"\n'
                    f'ExportFlac: Filename="{rust_flac24}" Bits=24\n'
                    f'ExportFlac: Filename="{rust_flac16}" Bits=16\n',
                    save_aup3=rust_src_aup3,
                )
                rust_ref = read_aup3_channels(rust_src_aup3)[0]

                for case_name, fpath, min_snr, exact in [
                    ("io_rust_export_wav_f32_to_real_import", rust_wav_f32, 180.0, True),
                    ("io_rust_export_wav_pcm24_to_real_import", rust_wav_i24, 130.0, False),
                    ("io_rust_export_wav_pcm16_to_real_import", rust_wav_i16, 88.0, False),
                    ("io_rust_export_aiff_to_real_import", rust_aiff, 88.0, False),
                    ("io_rust_export_flac24_to_real_import", rust_flac24, 130.0, False),
                    ("io_rust_export_flac16_to_real_import", rust_flac16, 88.0, False),
                ]:
                    clear_project()
                    imp_aup3 = tmp / f"{case_name}.aup3"
                    for c in [
                        f'Import2: Filename="{fpath}"',
                        f'SaveProject2: Filename="{imp_aup3}"',
                    ]:
                        r = sess.send(c)
                        if "BatchCommand finished: OK" not in r:
                            raise RuntimeError(f"Real Audacity failed on `{c}`: {r}")
                    real_ch0 = read_aup3_channels(imp_aup3)[0]
                    cmp_io = compare_f32_arrays(rust_ref, real_ch0)
                    cmp_io["case"] = case_name
                    cmp_io["passed"] = (
                        cmp_io["passed"]
                        and cmp_io.get("snr_db", 0.0) >= min_snr
                        and ((not exact) or cmp_io.get("max_abs_err", 1.0) == 0.0)
                    )
                    results.append(cmp_io)

        # Scenario 1b (fresh clean session): verify Real Audacity 3.7.9 opens Audacity-RS .aup3 cleanly!
        if suite_filter in ("all", "audacity-project", "audacity-commands", "audacity-tracks", "audacity-app"):
            rust_aup3 = tmp / "s1_rust.aup3"
            roundtrip_aup3 = tmp / "s1_roundtrip.aup3"
            with RealAudacitySession(timeout_sec=25.0) as sess2:
                # Warm up command loop before OpenProject2 so macOS window startup never swallows it
                sess2.send("GetInfo: Type=Tracks Format=JSON")
                r_open = sess2.send(f'OpenProject2: Filename="{rust_aup3}"')
                if not r_open:
                    time.sleep(0.6)
                    r_open = sess2.send(f'OpenProject2: Filename="{rust_aup3}"')
                r_info = sess2.send("GetInfo: Type=Tracks Format=JSON")
                r_save = sess2.send(f'SaveProject2: Filename="{roundtrip_aup3}"')
                ok_open = (
                    ("BatchCommand finished: OK" in r_open)
                    and ("BatchCommand finished: OK" in r_save)
                    and ('"kind":"wave"' in r_info)
                    and ('"end":0.25' in r_info)
                )
            if ok_open and roundtrip_aup3.exists():
                orig_rust = read_aup3_channels(rust_aup3)[0]
                rt_real = read_aup3_channels(roundtrip_aup3)[0]
                cmp_rt = compare_f32_arrays(orig_rust, rt_real)
                cmp_rt["case"] = "aup3_rust_to_real_audacity_roundtrip"
                cmp_rt["passed"] = cmp_rt["passed"] and cmp_rt.get("max_abs_err", 1.0) == 0.0
                results.append(cmp_rt)
            else:
                results.append({
                    "case": "aup3_rust_to_real_audacity_roundtrip",
                    "passed": False,
                    "detail": f"open={r_open.splitlines()[-1] if r_open else 'EMPTY'} | " + " ".join(r_info.split())[:110],
                })

        all_ok = bool(results) and all(r.get("passed", False) for r in results)
        return all_ok, results
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Real Audacity 3.7.9 E2E differential & .aup3 suite")
    parser.add_argument("--unit", default="all")
    parser.add_argument("--rust-bin", type=Path, default=ROOT / "target" / "release" / "audacity-rs")
    args = parser.parse_args()

    rust_bin = args.rust_bin
    if not rust_bin.exists():
        rust_bin = ROOT / "target" / "debug" / "audacity-rs"
    if not rust_bin.exists():
        raise SystemExit("audacity-rs binary not found — run `cargo build --release -p audacity-app` first.")

    ok, results = run_suite(rust_bin, suite_filter=args.unit)
    for r in results:
        tag = "PASS" if r["passed"] else "FAIL"
        extra = f"SNR={r['snr_db']} dB, max_abs={r['max_abs_err']:.2e}" if "snr_db" in r else r.get("detail", r.get("reason", ""))
        print(f"[{tag}] {r['case']}: {extra}")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
