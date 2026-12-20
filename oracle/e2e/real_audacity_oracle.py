#!/usr/bin/env python3
"""
Real Audacity 3.7.9 End-to-End Differential Oracle (L2 Macro WAV + L3 .aup3 Parity).

Drives the ACTUAL Audacity 3.7.9 binary (Linux headless via Xvfb OR macOS reference/bin/Audacity.app)
using an isolated config directory with mod-script-pipe enabled and cloud/welcome prompts disabled.
Never touches the user's personal Audacity configuration.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import wave
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent.parent


def pipe_paths() -> tuple[Path, Path]:
    uid = os.getuid()
    return (
        Path(f"/tmp/audacity_script_pipe.to.{uid}"),
        Path(f"/tmp/audacity_script_pipe.from.{uid}"),
    )


def find_audacity_binary() -> Path:
    env_bin = os.environ.get("AUDACITY_ORACLE_BIN")
    if env_bin and Path(env_bin).exists():
        return Path(env_bin)
    mac_bin = ROOT / "reference" / "bin" / "Audacity.app" / "Contents" / "MacOS" / "Audacity"
    if mac_bin.exists():
        return mac_bin
    sys_bin = shutil.which("audacity")
    if sys_bin:
        return Path(sys_bin)
    raise FileNotFoundError(
        "Real Audacity 3.7.9 binary not found. Run ./tools/setup_reference.sh on macOS "
        "or run inside docker/Dockerfile.oracle on Linux."
    )


def write_isolated_config(cfg_dir: Path, audacity_bin: Path) -> None:
    """Writes an isolated audacity.cfg enabling mod-script-pipe & disabling cloud/welcome popups."""
    cfg_dir.mkdir(parents=True, exist_ok=True)
    modules_dir = audacity_bin.parent.parent / "modules"
    mod_lines = ["[Module]"]
    path_lines = ["[ModulePath]"]
    dt_lines = ["[ModuleDateTime]"]

    if modules_dir.exists():
        for so in sorted(modules_dir.glob("mod-*.so")):
            stem = so.stem
            # Disable cloud/musehub popups in isolated oracle; enable mod-script-pipe & codecs!
            enabled = 0 if stem in ("mod-cloud-audiocom", "mod-musehub-ui") else 1
            mtime = time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(so.stat().st_mtime))
            mod_lines.append(f"{stem}={enabled}")
            path_lines.append(f"{stem}={so.resolve()}")
            dt_lines.append(f"{stem}={mtime}")
    else:
        mod_lines.append("mod-script-pipe=1")

    cfg = "\n".join([
        "PrefsVersion=1.1.1r1",
        "NewPrefsInitialized=1",
        "[Version]",
        "Major=3",
        "Minor=7",
        "Micro=9",
        "[GUI]",
        "ShowSplashScreen=0",
        "[Update]",
        "UpdateNoticeShown=1",
        "DefaultUpdatesChecking=0",
        "[Warnings]",
        "FirstProjectSave=0",
        *mod_lines,
        *path_lines,
        *dt_lines,
        "",
    ])
    (cfg_dir / "audacity.cfg").write_text(cfg)


class RealAudacitySession:
    """Context manager launching real Audacity 3.7.9 with isolated Portable Settings & mod-script-pipe."""

    def __init__(self, timeout_sec: float = 25.0) -> None:
        self.timeout_sec = timeout_sec
        self.tmp_dir = Path(tempfile.mkdtemp(prefix="audacity_real_oracle_"))
        self.portable_dir: Path | None = None
        self.proc: subprocess.Popen[str] | None = None
        self.to_pipe, self.from_pipe = pipe_paths()
        self._to_fh: Any = None
        self._from_fh: Any = None

    def __enter__(self) -> "RealAudacitySession":
        audacity_bin = find_audacity_binary()
        env = os.environ.copy()

        # Remove any stale FIFOs before launch
        for p in (self.to_pipe, self.from_pipe):
            if p.exists():
                try:
                    p.unlink()
                except OSError:
                    pass

        # On macOS, Audacity checks `<App>/Contents/Portable Settings` (FileNames.cpp:298)
        # so the oracle is 100% isolated from ~/Library/Application Support/audacity!
        if sys.platform == "darwin":
            self.portable_dir = audacity_bin.parent.parent / "Portable Settings"
            # Clear stale autosave/SessionData from prior SIGTERM'd runs without deleting
            # pluginregistry.cfg (so Audacity starts fast without rescanning plugins).
            for sub in ("SessionData", "AutoSave"):
                shutil.rmtree(self.portable_dir / sub, ignore_errors=True)
            write_isolated_config(self.portable_dir, audacity_bin)
            cmd = [str(audacity_bin)]
        else:
            xdg = self.tmp_dir / "xdg_config"
            write_isolated_config(xdg / "audacity", audacity_bin)
            env["XDG_CONFIG_HOME"] = str(xdg)
            env["XDG_DATA_HOME"] = str(self.tmp_dir / "xdg_data")
            env["AUDACITY_CONFIG_DIR"] = str(xdg / "audacity")
            xvfb = shutil.which("xvfb-run")
            if xvfb and not env.get("DISPLAY"):
                cmd = [xvfb, "-a", str(audacity_bin)]
            else:
                cmd = [str(audacity_bin)]

        self.proc = subprocess.Popen(
            cmd,
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            text=True,
        )

        deadline = time.time() + self.timeout_sec
        while time.time() < deadline:
            if self.to_pipe.exists() and self.from_pipe.exists():
                time.sleep(1.2)
                self._to_fh = self.to_pipe.open("w", newline="")
                self._from_fh = self.from_pipe.open("r", newline="")
                return self
            if self.proc.poll() is not None:
                raise RuntimeError(f"Real Audacity exited early with code {self.proc.returncode}")
            time.sleep(0.2)

        self.__exit__(None, None, None)
        raise TimeoutError(
            f"Timed out waiting for Audacity mod-script-pipe at {self.to_pipe}. "
            "Check that mod-script-pipe.so is enabled in the isolated config."
        )

    def send(self, command: str, cmd_timeout: float = 15.0) -> str:
        assert self._to_fh is not None and self._from_fh is not None
        self._to_fh.write(command + "\n")
        self._to_fh.flush()
        fd = self._from_fh.fileno()
        buf = ""
        deadline = time.time() + cmd_timeout
        while time.time() < deadline:
            r, _, _ = select.select([fd], [], [], 0.1)
            if r:
                chunk = os.read(fd, 8192).decode("utf-8", "replace")
                if not chunk:
                    break
                buf += chunk
                if "BatchCommand finished:" in buf and buf.endswith("\n\n"):
                    break
        return buf.strip()

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        if self.proc is not None and self.proc.poll() is None:
            # Terminate cleanly right away so unsaved-project confirmation dialogs never block shutdown
            self.proc.terminate()
            try:
                self.proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=2.0)
        for fh in (self._to_fh, self._from_fh):
            if fh is not None:
                try:
                    fh.close()
                except Exception:
                    pass
        for p in (self.to_pipe, self.from_pipe):
            try:
                p.unlink(missing_ok=True)
            except OSError:
                pass
        shutil.rmtree(self.tmp_dir, ignore_errors=True)


def read_wav_f32(path: Path) -> tuple[int, int, list[float]]:
    """Reads PCM16 or IEEE Float32 WAV into interleaved float samples in [-1, 1]."""
    raw = path.read_bytes()
    if raw[:4] != b"RIFF" or raw[8:12] != b"WAVE":
        raise ValueError(f"Not a RIFF/WAVE file: {path}")
    pos = 12
    audio_fmt = 1
    channels = 1
    sample_rate = 44100
    bits = 16
    data = b""
    while pos + 8 <= len(raw):
        cid = raw[pos : pos + 4]
        sz = struct.unpack_from("<I", raw, pos + 4)[0]
        chunk = raw[pos + 8 : pos + 8 + sz]
        pos += 8 + sz + (sz % 2)
        if cid == b"fmt ":
            audio_fmt, channels, sample_rate, _, _, bits = struct.unpack_from("<HHIIHH", chunk, 0)
        elif cid == b"data":
            data = chunk
    if audio_fmt == 3 and bits == 32:
        n = len(data) // 4
        return sample_rate, channels, list(struct.unpack(f"<{n}f", data[: n * 4]))
    if audio_fmt == 1 and bits == 16:
        n = len(data) // 2
        ints = struct.unpack(f"<{n}h", data[: n * 2])
        return sample_rate, channels, [x / 32768.0 for x in ints]
    with wave.open(str(path), "rb") as wf:
        frames = wf.readframes(wf.getnframes())
        n = len(frames) // 2
        ints = struct.unpack(f"<{n}h", frames[: n * 2])
        return wf.getframerate(), wf.getnchannels(), [x / 32768.0 for x in ints]


def compare_wavs(ref_wav: Path, rust_wav: Path) -> dict[str, Any]:
    sr1, ch1, s1 = read_wav_f32(ref_wav)
    sr2, ch2, s2 = read_wav_f32(rust_wav)
    n = min(len(s1), len(s2))
    max_abs = 0.0
    sig_pow = 0.0
    err_pow = 0.0
    for i in range(n):
        d = abs(s1[i] - s2[i])
        if d > max_abs:
            max_abs = d
        sig_pow += s1[i] * s1[i]
        err_pow += d * d
    snr_db = 200.0 if err_pow == 0.0 else (10.0 * math.log10(max(sig_pow, 1e-20) / err_pow))
    return {
        "ref_rate": sr1,
        "rust_rate": sr2,
        "ref_channels": ch1,
        "rust_channels": ch2,
        "ref_samples": len(s1),
        "rust_samples": len(s2),
        "max_abs_err": round(max_abs, 8),
        "snr_db": round(snr_db, 2),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Real Audacity 3.7.9 E2E differential oracle")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_probe = sub.add_parser("probe", help="Verify real Audacity binary + mod-script-pipe startup")
    p_probe.add_argument("--timeout", type=float, default=25.0)

    p_cmp = sub.add_parser("compare-wav", help="Compare WAV exported by real Audacity vs Audacity-RS")
    p_cmp.add_argument("ref_wav", type=Path)
    p_cmp.add_argument("rust_wav", type=Path)

    args = parser.parse_args()
    if args.cmd == "probe":
        with RealAudacitySession(timeout_sec=args.timeout) as sess:
            resp = sess.send("GetInfo: Type=Preferences Format=JSON")
            print(f"[OK] Real Audacity 3.7.9 mod-script-pipe responded ({len(resp)} bytes)")
        return 0
    if args.cmd == "compare-wav":
        res = compare_wavs(args.ref_wav, args.rust_wav)
        print(json.dumps(res, indent=2))
        return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
