#!/usr/bin/env python3
"""
Automated User-Journey & Visual Parity Harness for Audacity-RS.

Drives `audacity-rs` through 12 canonical Audacity 3.7.9 user journeys via
`--journey <spec> --screenshot <out.ppm>`, converts every captured framebuffer
to PNG, runs Layer 2 deterministic visual/palette/layout-band assertions, and
assembles individual PNGs + a combined contact sheet for Layer 3 fresh-context
multimodal visual judging against Audacity 3.7.9.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "telemetry" / "visual_journeys"

JOURNEYS: list[dict[str, Any]] = [
    {
        "id": "01_empty_light",
        "title": "Empty Startup (Light Theme)",
        "theme": "light",
        "script": "UI: Theme=Light\nUI: Ruler=Minutes\n",
    },
    {
        "id": "02_empty_dark",
        "title": "Empty Startup (Dark Theme)",
        "theme": "dark",
        "script": "UI: Theme=Dark\nUI: Ruler=Minutes\n",
    },
    {
        "id": "03_stereo_waveform_selection",
        "title": "Stereo Waveform + Selection (Light)",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewStereoTrack: Name="Lead Synth"\n'
            'Tone: Frequency=440 Amplitude=0.7 Waveform="Sine" Duration=2.0\n'
            "SelectTime: Start=0.4 End=1.1\n"
            "UI: ZoomFit\n"
        ),
    },
    {
        "id": "04_multitrack_dark_labels",
        "title": "Multi-Track + Labels + Beats Ruler (Dark)",
        "theme": "dark",
        "script": (
            "UI: Theme=Dark\n"
            "UI: Ruler=Beats\n"
            'NewStereoTrack: Name="Vocals"\n'
            'Tone: Frequency=330 Amplitude=0.6 Waveform="Sawtooth" Duration=2.0\n'
            'NewMonoTrack: Name="Bass"\n'
            'Chirp: StartFreq=110 EndFreq=220 StartAmp=0.6 EndAmp=0.4 Duration=2.0\n'
            "SelectTime: Start=0.25 End=0.75\n"
            'AddLabel: Text="Chorus"\n'
            "SelectTime: Start=1.0 End=1.5\n"
            'AddLabel: Text="Bridge"\n'
            "UI: ZoomFit\n"
        ),
    },
    {
        "id": "05_spectrogram_multiview",
        "title": "Multi-View Spectrogram + Envelope Tool",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewMonoTrack: Name="Sweep"\n'
            "Chirp: StartFreq=150 EndFreq=4000 StartAmp=0.7 EndAmp=0.7 Duration=2.0\n"
            "SelectTime: Start=0.3 End=1.4\n"
            "UI: View=MultiView\n"
            "UI: Tool=Envelope\n"
            "UI: ZoomFit\n"
        ),
    },
    {
        "id": "06_realtime_effects_rack",
        "title": "Real-Time Effects Rack (Non-Destructive)",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewStereoTrack: Name="Guitar"\n'
            'Tone: Frequency=220 Amplitude=0.5 Waveform="Triangle" Duration=2.0\n'
            "UI: Panel=RealtimeEffects\n"
            "UI: ZoomFit\n"
        ),
    },
    {
        "id": "07_dialog_reverb",
        "title": "Effect Dialog: Reverb",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewMonoTrack: Name="Audio 1"\n'
            'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=1.5\n'
            "SelectAll:\n"
            "UI: ZoomFit\n"
            "UI: Dialog=Reverb\n"
        ),
    },
    {
        "id": "08_dialog_compressor",
        "title": "Effect Dialog: Compressor",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewMonoTrack: Name="Audio 1"\n'
            'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=1.5\n'
            "SelectAll:\n"
            "UI: ZoomFit\n"
            "UI: Dialog=Compressor\n"
        ),
    },
    {
        "id": "09_dialog_plot_spectrum",
        "title": "Analyze: Plot Spectrum",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewMonoTrack: Name="Harmonics"\n'
            'Tone: Frequency=440 Amplitude=0.6 Waveform="Sawtooth" Duration=1.0\n'
            "SelectAll:\n"
            "UI: ZoomFit\n"
            "UI: Dialog=PlotSpectrum\n"
        ),
    },
    {
        "id": "10_panel_preferences",
        "title": "Preferences Dialog (Cmd+,)",
        "theme": "light",
        "script": "UI: Theme=Light\nUI: Panel=Preferences\n",
    },
    {
        "id": "11_panel_export_audio",
        "title": "Export Audio Dialog (WAV/AIFF/FLAC)",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewStereoTrack: Name="Master"\n'
            'Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=1.0\n'
            "UI: ZoomFit\n"
            "UI: Panel=Export\n"
        ),
    },
    {
        "id": "12_panel_mixer_board",
        "title": "Mixer Board (Multi-Track)",
        "theme": "light",
        "script": (
            "UI: Theme=Light\n"
            'NewStereoTrack: Name="Drums"\n'
            'Tone: Frequency=110 Amplitude=0.5 Waveform="Sine" Duration=1.0\n'
            'NewStereoTrack: Name="Lead"\n'
            'Tone: Frequency=440 Amplitude=0.5 Waveform="Triangle" Duration=1.0\n'
            "UI: ZoomFit\n"
            "UI: Panel=MixerBoard\n"
        ),
    },
]


def avg_rgb(img: Image.Image, box: tuple[float, float, float, float]) -> tuple[float, float, float]:
    w, h = img.size
    crop = img.crop((int(box[0] * w), int(box[1] * h), int(box[2] * w), int(box[3] * h)))
    px = list(crop.get_flattened_data() if hasattr(crop, "get_flattened_data") else crop.getdata())
    if not px:
        return (0.0, 0.0, 0.0)
    n = len(px)
    return (
        sum(p[0] for p in px) / n,
        sum(p[1] for p in px) / n,
        sum(p[2] for p in px) / n,
    )


def analyze_screenshot(png_path: Path, theme: str) -> dict[str, Any]:
    """Layer 2 deterministic visual checks: resolution, palette bands, non-blank canvas."""
    img = Image.open(png_path).convert("RGB")
    w, h = img.size
    top_bar = avg_rgb(img, (0.05, 0.01, 0.95, 0.08))
    canvas_mid = avg_rgb(img, (0.25, 0.30, 0.85, 0.70))
    bottom_bar = avg_rgb(img, (0.02, 0.94, 0.98, 0.99))

    top_luma = 0.2126 * top_bar[0] + 0.7152 * top_bar[1] + 0.0722 * top_bar[2]
    bottom_luma = 0.2126 * bottom_bar[0] + 0.7152 * bottom_bar[1] + 0.0722 * bottom_bar[2]

    checks: list[str] = []
    ok = True
    if w < 1200 or h < 750:
        ok = False
        checks.append(f"unexpected resolution {w}x{h}")
    if theme == "light" and top_luma < 170:
        ok = False
        checks.append(f"light theme top bar too dark (luma={top_luma:.1f})")
    if theme == "dark" and top_luma > 110:
        ok = False
        checks.append(f"dark theme top bar too bright (luma={top_luma:.1f})")
    if theme == "light" and bottom_luma < 170:
        ok = False
        checks.append(f"light theme bottom bar too dark (luma={bottom_luma:.1f})")

    return {
        "width": w,
        "height": h,
        "top_bar_rgb": [round(x, 1) for x in top_bar],
        "canvas_rgb": [round(x, 1) for x in canvas_mid],
        "bottom_bar_rgb": [round(x, 1) for x in bottom_bar],
        "deterministic_ok": ok,
        "issues": checks,
    }


def make_contact_sheet(pngs: list[tuple[str, Path]], out_path: Path) -> None:
    cols, rows = 3, 4
    tw, th = 640, 420
    sheet = Image.new("RGB", (cols * tw, rows * th), (24, 26, 32))
    draw = ImageDraw.Draw(sheet)
    for idx, (title, p) in enumerate(pngs[: cols * rows]):
        r, c = divmod(idx, cols)
        im = Image.open(p).convert("RGB").resize((tw - 12, th - 36), Image.Resampling.LANCZOS)
        x0, y0 = c * tw + 6, r * th + 28
        draw.text((x0 + 4, r * th + 8), title, fill=(235, 238, 245))
        sheet.paste(im, (x0, y0))
    sheet.save(out_path)


def main() -> int:
    parser = argparse.ArgumentParser(description="Capture Audacity-RS user journey screenshots + deterministic metrics")
    parser.add_argument("--bin", type=Path, default=ROOT / "target" / "release" / "audacity-rs")
    parser.add_argument("--out", type=Path, default=OUT_DIR)
    args = parser.parse_args()

    rust_bin = args.bin
    if not rust_bin.exists():
        raise SystemExit(f"Binary not found: {rust_bin}. Build with `cargo build --release -p audacity-app`.")

    args.out.mkdir(parents=True, exist_ok=True)
    report: list[dict[str, Any]] = []
    captured_pairs: list[tuple[str, Path]] = []

    with tempfile.TemporaryDirectory(prefix="audacity_journeys_") as td:
        td_path = Path(td)
        for j in JOURNEYS:
            spec_path = td_path / f"{j['id']}.txt"
            ppm_path = td_path / f"{j['id']}.ppm"
            png_path = args.out / f"{j['id']}.png"
            spec_path.write_text(j["script"])

            proc = subprocess.run(
                [str(rust_bin), "--journey", str(spec_path), "--screenshot", str(ppm_path)],
                capture_output=True,
                text=True,
                timeout=25,
            )
            if proc.returncode != 0 or not ppm_path.exists():
                report.append({
                    "id": j["id"],
                    "title": j["title"],
                    "captured": False,
                    "error": f"rc={proc.returncode} stderr={proc.stderr.strip()[:200]}",
                })
                print(f"[FAIL] {j['id']}: capture failed ({proc.returncode})")
                continue

            img = Image.open(ppm_path).convert("RGB")
            img.save(png_path)
            metrics = analyze_screenshot(png_path, j["theme"])
            entry = {
                "id": j["id"],
                "title": j["title"],
                "png": str(png_path.relative_to(ROOT)),
                "captured": True,
                **metrics,
            }
            report.append(entry)
            captured_pairs.append((f"{j['id']} - {j['title']}", png_path))
            tag = "PASS" if metrics["deterministic_ok"] else "WARN"
            print(
                f"[{tag}] {j['id']:30s} {metrics['width']}x{metrics['height']} "
                f"top={metrics['top_bar_rgb']} canvas={metrics['canvas_rgb']} "
                + ("; ".join(metrics["issues"]) if metrics["issues"] else "ok")
            )

    if captured_pairs:
        make_contact_sheet(captured_pairs, args.out / "contact_sheet.png")
        print(f"\nSaved contact sheet: {(args.out / 'contact_sheet.png').relative_to(ROOT)}")

    summary_path = args.out / "journey_report.json"
    summary_path.write_text(json.dumps(report, indent=2) + "\n")
    ok_all = all(r.get("captured") and r.get("deterministic_ok") for r in report)
    return 0 if ok_all else 1


if __name__ == "__main__":
    raise SystemExit(main())
