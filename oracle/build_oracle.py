#!/usr/bin/env python3
"""Compiles standalone C++ reference oracle binaries directly against Audacity 3.7.9 sources."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REF = ROOT / "reference" / "audacity"
COMPAT = ROOT / "oracle" / "compat"
SHIMS = ROOT / "oracle" / "shims"
BUILD = ROOT / "oracle" / "build"


def detect_macos_sdk_flags() -> list[str]:
    if sys.platform != "darwin":
        return []
    default_sdk = Path("/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk")
    if default_sdk.exists():
        return ["-isysroot", str(default_sdk.resolve())]
    return []


def build_audacity_math() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_math"
    lib_math = REF / "libraries" / "lib-math"
    lib_util = REF / "libraries" / "lib-utility"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        "-DMATH_API=",
        "-DUTILITY_API=",
        f"-I{COMPAT}",
        f"-I{lib_math}",
        f"-I{lib_util}",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_math.cpp"),
        str(lib_math / "Biquad.cpp"),
        str(lib_math / "EBUR128.cpp"),
        str(lib_math / "Matrix.cpp"),
        str(lib_math / "InterpolateAudio.cpp"),
        str(lib_math / "PitchName.cpp"),
        str(lib_math / "Dither.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-math...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_fft() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_fft"
    lib_fft = REF / "libraries" / "lib-fft"
    lib_util = REF / "libraries" / "lib-utility"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        "-DFFT_API=",
        "-DUTILITY_API=",
        f"-I{COMPAT}",
        f"-I{lib_fft}",
        f"-I{lib_util}",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_fft.cpp"),
        str(lib_fft / "RealFFTf.cpp"),
        str(lib_fft / "FFT.cpp"),
        str(lib_fft / "Spectrum.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-fft...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_formats() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_formats"
    lib_uuid = REF / "libraries" / "lib-uuid"
    lib_str = REF / "libraries" / "lib-string-utils"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        "-DUSE_LIBUUID",
        "-DUUID_API=",
        "-DSTRING_UTILS_API=",
        f"-I{COMPAT}",
        f"-I{lib_uuid}",
        f"-I{lib_str}",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_formats.cpp"),
        str(lib_uuid / "Uuid.cpp"),
        str(lib_str / "FromChars.cpp"),
        str(lib_str / "ToChars.cpp"),
        str(lib_str / "UrlEncode.cpp"),
        str(lib_str / "UrlDecode.cpp"),
        str(lib_str / "UriParser.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-formats...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_geometry() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_geometry"
    lib_geom = REF / "libraries" / "lib-screen-geometry"
    lib_sel = REF / "libraries" / "lib-time-frequency-selection"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        "-DSCREEN_GEOMETRY_API=",
        "-DTIME_FREQUENCY_SELECTION_API=",
        f"-I{COMPAT}",
        f"-I{lib_geom}",
        f"-I{lib_sel}",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_geometry.cpp"),
        str(lib_geom / "ZoomInfo.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-geometry...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_project() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_project"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_project.cpp"),
        "-lsqlite3",
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-project...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_tracks() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_tracks"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_tracks.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-tracks...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_mixer() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_mixer"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_mixer.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-mixer...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_io() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_io"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_io.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-io...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_effects() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_effects"
    lib_math = REF / "libraries" / "lib-math"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        f"-I{COMPAT}",
        f"-I{lib_math}",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_effects.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-effects...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_paint() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_paint"
    lib_fft = REF / "libraries" / "lib-fft"
    lib_math = REF / "libraries" / "lib-math"
    lib_util = REF / "libraries" / "lib-utility"
    lib_paint = REF / "libraries" / "lib-wave-track-paint"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        "-DFFT_API=",
        "-DMATH_API=",
        "-DUTILITY_API=",
        "-DWAVE_TRACK_PAINT_API=",
        f"-I{COMPAT}",
        f"-I{lib_fft}",
        f"-I{lib_math}",
        f"-I{lib_util}",
        f"-I{lib_paint}",
        f"-I{lib_paint / 'waveform'}",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_paint.cpp"),
        str(lib_paint / "PixelSampleMapper.cpp"),
        str(lib_paint / "waveform" / "WaveData.cpp"),
        str(lib_fft / "RealFFTf.cpp"),
        str(lib_fft / "FFT.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-paint (upstream lib-wave-track-paint + lib-fft)...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


def build_audacity_commands() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    out = BUILD / "oracle_audacity_commands"
    cmd = [
        "clang++",
        *detect_macos_sdk_flags(),
        "-std=c++17",
        "-O2",
        "-ffp-contract=off",
        "-Wno-deprecated-declarations",
        f"-I{SHIMS}",
        str(SHIMS / "oracle_audacity_commands.cpp"),
        "-o",
        str(out),
    ]
    print("Compiling C++ reference oracle for audacity-commands...")
    proc = subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True)
    if proc.returncode != 0:
        print(proc.stderr)
        raise SystemExit(proc.returncode)
    print(f"Built {out.relative_to(ROOT)}")
    return out


BUILDERS = {
    "audacity-math": build_audacity_math,
    "audacity-fft": build_audacity_fft,
    "audacity-formats": build_audacity_formats,
    "audacity-geometry": build_audacity_geometry,
    "audacity-project": build_audacity_project,
    "audacity-tracks": build_audacity_tracks,
    "audacity-mixer": build_audacity_mixer,
    "audacity-io": build_audacity_io,
    "audacity-effects": build_audacity_effects,
    "audacity-paint": build_audacity_paint,
    "audacity-commands": build_audacity_commands,
}


if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1] not in BUILDERS:
        print(f"Usage: oracle/build_oracle.py <{'|'.join(BUILDERS.keys())}>")
        sys.exit(2)
    BUILDERS[sys.argv[1]]()
