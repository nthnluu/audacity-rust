#!/usr/bin/env python3
"""
Scans reference/audacity (Audacity 3.7.9) to generate an honest, complete item-by-item
port inventory (plan/port_manifest.json) covering every non-cloud Audacity subsystem:
  - Core C++ libraries (libraries/lib-*, excluding cloud/network/update/3rd-party plugin hosts)
  - All built-in C++ effects, generators & analyzers (libraries/lib-builtin-effects/)
  - All bundled stock Audacity script effects (plug-ins/*.ny -> ported directly to Rust)
  - Desktop UI subsystems (toolbars, menus, track views, dialogs, themes)
  - Recording, codecs, .aup3 interoperability & standalone macOS/Linux/Windows packaging
"""

from __future__ import annotations

import json
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
REF = ROOT / "reference" / "audacity"

# Explicitly excluded from Audacity core port (cloud services, update telemetry, 3rd-party plugin loaders)
EXCLUDED_LIBS = {
    "lib-cloud-audiocom",
    "lib-network-manager",
    "lib-sentry-reporting",
    "lib-wx-init",
    "lib-wx-wrappers",
    "lib-shuttlegui",
    "lib-vst",
    "lib-vst3",
    "lib-lv2",
    "lib-ladspa",
    "lib-audio-unit",
    "lib-nyquist-effects",
}

# Verified against unmodified upstream C++ Audacity 3.7.9 OR real Audacity 3.7.9 binary E2E
VERIFIED_LIBS = {
    "lib-math": "crates/audacity-math",
    "lib-fft": "crates/audacity-fft",
    "lib-uuid": "crates/audacity-formats",
    "lib-string-utils": "crates/audacity-formats",
    "lib-screen-geometry": "crates/audacity-geometry",
    "lib-time-frequency-selection": "crates/audacity-geometry",
    "lib-sqlite-helpers": "crates/audacity-project",
    "lib-project-file-io": "crates/audacity-project",
    "lib-project-history": "crates/audacity-project",
    "lib-wave-track": "crates/audacity-tracks",
    "lib-mixer": "crates/audacity-mixer",
    "lib-command-manager": "crates/audacity-commands",
    "lib-builtin-effects": "crates/audacity-effects",
    "lib-import-export": "crates/audacity-io",
    "lib-wave-track-paint": "crates/audacity-paint",
}

# Implemented in Rust but awaiting real Audacity 3.7.9 oracle verification
SHIM_LIBS = {
    "lib-numeric-formats": "crates/audacity-formats",
    "lib-xml": "crates/audacity-formats",
    "lib-tags": "crates/audacity-formats",
    "lib-label-track": "crates/audacity-tracks",
    "lib-time-track": "crates/audacity-tracks/src/time_track.rs",
    "lib-note-track": "crates/audacity-tracks/src/note_track.rs",
    "lib-stretching-sequence": "crates/audacity-tracks/src/lib.rs",
    "lib-realtime-effects": "crates/audacity-commands/src/realtime.rs",
    "lib-music-information-retrieval": "crates/audacity-effects/src/stage4.rs",
    "lib-preferences": "crates/audacity-app/src/prefs_io.rs",
    "lib-preference-pages": "crates/audacity-app/src/panels.rs",
    "lib-export-ui": "crates/audacity-app/src/panels.rs",
    "lib-file-formats": "crates/audacity-io",
    "lib-audio-io": "crates/audacity-io",
    "lib-audio-devices": "crates/audacity-io/src/playback.rs",
    "lib-dynamic-range-processor": "crates/audacity-effects",
    "lib-time-and-pitch": "crates/audacity-effects/src/stage3.rs",
    "lib-wave-track-fft": "crates/audacity-app/src/timeline.rs",
    "lib-snapping": "crates/audacity-app/src/lib.rs",
    "lib-theme": "crates/audacity-app/src/lib.rs",
}

VERIFIED_EFFECTS = {
    "ReverbBase.cpp": "crates/audacity-effects/src/reverb.rs",
    "AmplifyBase.cpp": "crates/audacity-effects/src/basic.rs",
    "NormalizeBase.cpp": "crates/audacity-effects/src/basic.rs",
    "LoudnessBase.cpp": "crates/audacity-effects/src/basic.rs",
    "Fade.cpp": "crates/audacity-effects/src/basic.rs",
    "FadeIn.cpp": "crates/audacity-effects/src/basic.rs",
    "Invert.cpp": "crates/audacity-effects/src/basic.rs",
    "Reverse.cpp": "crates/audacity-effects/src/basic.rs",
    "RepeatBase.cpp": "crates/audacity-effects/src/basic.rs",
    "EchoBase.cpp": "crates/audacity-effects/src/basic.rs",
    "TruncSilenceBase.cpp": "crates/audacity-effects/src/basic.rs",
    "ToneGenBase.cpp": "crates/audacity-effects/src/generators.rs",
    "SilenceBase.cpp": "crates/audacity-effects/src/generators.rs",
    "BassTrebleBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "PhaserBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "WahWahBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "DistortionBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "Repair.cpp": "crates/audacity-effects/src/stage2.rs",
    "ChangeSpeedBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "StereoToMono.cpp": "crates/audacity-commands/src/session.rs",
}

SHIM_EFFECTS = {
    "NoiseBase.cpp": "crates/audacity-effects/src/generators.rs",
    "CompressorInstance.cpp": "crates/audacity-effects/src/dynamics.rs",
    "ScienFilterBase.cpp": "crates/audacity-effects/src/basic.rs",
    "DtmfBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "FindClippingBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "ContrastBase.cpp": "crates/audacity-effects/src/stage2.rs",
    "PlotSpectrumBase.cpp": "crates/audacity-app/src/dialogs.rs",
    "ClickRemovalBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "EqualizationBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "NoiseReductionBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "PaulstretchBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "ChangePitchBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "ChangeTempoBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "AutoDuckBase.cpp": "crates/audacity-effects/src/stage3.rs",
    "LegacyCompressorBase.cpp": "crates/audacity-effects/src/stage4.rs",
    "TimeScaleBase.cpp": "crates/audacity-effects/src/stage4.rs",
    "SBSMSBase.cpp": "crates/audacity-effects/src/stage4.rs",
    "SoundTouchBase.cpp": "crates/audacity-effects/src/stage3.rs",
}

VERIFIED_NY_EFFECTS = {
    "highpass.ny": "crates/audacity-effects/src/basic.rs",
    "lowpass.ny": "crates/audacity-effects/src/basic.rs",
    "notch.ny": "crates/audacity-effects/src/stage2.rs",
    "tremolo.ny": "crates/audacity-effects/src/stage2.rs",
    "StudioFadeOut.ny": "crates/audacity-effects/src/stage2.rs",
    "ShelfFilter.ny": "crates/audacity-effects/src/stage4.rs",
    "adjustable-fade.ny": "crates/audacity-effects/src/stage3.rs",
    "delay.ny": "crates/audacity-effects/src/stage3.rs",
    "legacy-limiter.ny": "crates/audacity-effects/src/dynamics.rs",
}

SHIM_NY_EFFECTS = {
    "noisegate.ny": "crates/audacity-effects/src/stage2.rs",
    "crossfadeclips.ny": "crates/audacity-effects/src/stage3.rs",
    "clipfix.ny": "crates/audacity-effects/src/stage3.rs",
    "vocoder.ny": "crates/audacity-effects/src/stage3.rs",
    "pluck.ny": "crates/audacity-effects/src/stage3.rs",
    "rhythmtrack.ny": "crates/audacity-effects/src/stage3.rs",
    "rissetdrum.ny": "crates/audacity-effects/src/stage3.rs",
    "beat.ny": "crates/audacity-effects/src/stage3.rs",
    "label-sounds.ny": "crates/audacity-effects/src/stage3.rs",
    "rms.ny": "crates/audacity-effects/src/stage3.rs",
    "equalabel.ny": "crates/audacity-commands/src/session.rs",
    "SpectralEditMulti.ny": "crates/audacity-effects/src/stage4.rs",
    "SpectralEditParametricEQ.ny": "crates/audacity-effects/src/stage4.rs",
    "SpectralEditShelves.ny": "crates/audacity-effects/src/stage4.rs",
    "spectral-delete.ny": "crates/audacity-effects/src/stage4.rs",
    "crossfadetracks.ny": "crates/audacity-effects/src/stage4.rs",
    "sample-data-export.ny": "crates/audacity-effects/src/stage4.rs",
    "sample-data-import.ny": "crates/audacity-effects/src/stage4.rs",
}


def count_cpp_loc(path: Path) -> int:
    total = 0
    if path.is_file():
        return len(path.read_text(errors="replace").splitlines())
    for p in path.rglob("*"):
        if p.is_file() and p.suffix in (".cpp", ".h", ".c"):
            total += len(p.read_text(errors="replace").splitlines())
    return total


def build_inventory() -> dict[str, Any]:
    items: list[dict[str, Any]] = []

    # 1. Core Audacity C++ libraries (excluding cloud/network/wx/3rd-party plugin hosts)
    libs_dir = REF / "libraries"
    if libs_dir.exists():
        for d in sorted(libs_dir.iterdir()):
            if not d.is_dir() or not d.name.startswith("lib-") or d.name in EXCLUDED_LIBS:
                continue
            loc = count_cpp_loc(d)
            if loc == 0:
                continue
            if d.name in VERIFIED_LIBS:
                st, target = "verified", VERIFIED_LIBS[d.name]
            elif d.name in SHIM_LIBS:
                st, target = "needs_real_oracle", SHIM_LIBS[d.name]
            else:
                st, target = "pending", None
            items.append({
                "id": f"lib:{d.name}",
                "category": "core_library",
                "stage": 1,
                "upstream_path": f"reference/audacity/libraries/{d.name}",
                "upstream_loc": loc,
                "rust_target": target,
                "status": st,
            })

    # 2. All built-in C++ effects, generators & analyzers
    eff_dir = REF / "libraries" / "lib-builtin-effects"
    skip_helpers = {
        "EqualizationCurves.cpp",
        "EqualizationCurvesList.cpp",
        "EqualizationFilter.cpp",
        "EqualizationParameters.cpp",
        "Generator.cpp",
        "TwoPassSimpleMono.cpp",
    }
    if eff_dir.exists():
        for f in sorted(eff_dir.glob("*.cpp")):
            if f.name in skip_helpers:
                continue
            if f.name in VERIFIED_EFFECTS:
                st, target = "verified", VERIFIED_EFFECTS[f.name]
            elif f.name in SHIM_EFFECTS:
                st, target = "needs_real_oracle", SHIM_EFFECTS[f.name]
            else:
                st, target = "pending", None
            items.append({
                "id": f"builtin_effect:{f.stem}",
                "category": "builtin_cpp_effect",
                "stage": 2,
                "upstream_path": f"reference/audacity/libraries/lib-builtin-effects/{f.name}",
                "upstream_loc": count_cpp_loc(f),
                "rust_target": target,
                "status": st,
            })

    # 3. All bundled stock Audacity script effects (plug-ins/*.ny -> ported directly to Rust)
    ny_dir = REF / "plug-ins"
    if ny_dir.exists():
        for f in sorted(ny_dir.glob("*.ny")):
            if f.name == "nyquist-plug-in-installer.ny":
                continue
            if f.name in VERIFIED_NY_EFFECTS:
                st, target = "verified", VERIFIED_NY_EFFECTS[f.name]
            elif f.name in SHIM_NY_EFFECTS:
                st, target = "needs_real_oracle", SHIM_NY_EFFECTS[f.name]
            else:
                st, target = "pending", None
            items.append({
                "id": f"stock_effect:{f.stem}",
                "category": "bundled_stock_effect",
                "stage": 2,
                "upstream_path": f"reference/audacity/plug-ins/{f.name}",
                "upstream_loc": count_cpp_loc(f),
                "rust_target": target,
                "status": st,
            })

    # 4. Desktop UI, Live Recording & Standalone Packaging milestones
    ui_items = [
        ("ui:theme_and_palette", "Light & Dark Audacity 3.7.9 theme system", "needs_real_oracle", "crates/audacity-app/src/lib.rs"),
        ("ui:menu_bar_full", "Full categorized Audacity menus (File/Edit/Select/View/Transport/Tracks/Generate/Effect/Analyze/Tools/Help)", "needs_real_oracle", "crates/audacity-app/src/lib.rs"),
        ("ui:transport_and_toolbars", "Vector-icon Transport, 2x2 Tools (Selection/Envelope/Draw/Multi), Edit & Zoom toolbars", "needs_real_oracle", "crates/audacity-app/src/lib.rs"),
        ("ui:calibrated_db_meters", "Dual stacked calibrated -54..0 dB Recording & Playback VU meters", "needs_real_oracle", "crates/audacity-app/src/lib.rs"),
        ("ui:timeline_and_ruler", "Aligned Minutes/Beats ruler, vertical amplitude ruler, waveform, spectrogram & multi-view tracks", "needs_real_oracle", "crates/audacity-app/src/timeline.rs"),
        ("ui:clip_and_envelope_editing", "Direct clip header drag, selection edge resize, Envelope Tool (F2) & Draw Tool (F3)", "needs_real_oracle", "crates/audacity-app/src/timeline.rs"),
        ("ui:bottom_tempo_snap_bar", "Bottom Selection Start/End/Length spinners + Tempo / Time Signature / Snap unit bar", "needs_real_oracle", "crates/audacity-app/src/lib.rs"),
        ("ui:plot_spectrum_analyzer", "Interactive Plot Spectrum FFT frequency-response window", "needs_real_oracle", "crates/audacity-app/src/dialogs.rs"),
        ("ui:preferences_dialog", "Preferences (Cmd+,), Unified Export Audio (Cmd+Shift+E), Mixer Board & Edit Labels", "needs_real_oracle", "crates/audacity-app/src/panels.rs"),
        ("audio:live_recording", "Real-time cpal microphone/line-in recording & live preview", "needs_real_oracle", "crates/audacity-io/src/recorder.rs"),
        ("e2e:aup3_real_audacity_roundtrip", "Lossless .aup3 open/save verified inside real Audacity 3.7.9 binary", "verified", "evals/real_audacity_suite.py"),
        ("pkg:standalone_macos_app", "Standalone double-clickable Audacity-RS.app & .dmg installer", "needs_real_oracle", "tools/package_macos.sh"),
    ]
    for uid, desc, st, target in ui_items:
        items.append({
            "id": uid,
            "category": "desktop_ui_and_app",
            "stage": 3 if uid.startswith(("ui:", "pkg:")) else 1,
            "description": desc,
            "rust_target": target,
            "status": st,
        })

    verified = sum(1 for x in items if x["status"] == "verified")
    needs_real = sum(1 for x in items if x["status"] == "needs_real_oracle")
    pending = sum(1 for x in items if x["status"] == "pending")

    return {
        "reference_tag": "Audacity-3.7.9",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "excluded_scopes": [
            "Audacity Cloud / audio.com sync (lib-cloud-audiocom, lib-network-manager)",
            "Third-party external plugin binaries (Apple AudioUnits, Xfer VSTs, etc.)",
            "Crash reporting / auto-updater (lib-sentry-reporting, src/update)",
        ],
        "summary": {
            "total_items": len(items),
            "verified_items": verified,
            "needs_real_oracle_items": needs_real,
            "pending_items": pending,
        },
        "items": items,
    }


def main() -> int:
    inv = build_inventory()
    out = ROOT / "plan" / "port_manifest.json"
    out.write_text(json.dumps(inv, indent=2) + "\n")
    s = inv["summary"]
    print(
        f"Wrote {out.relative_to(ROOT)}: {s['total_items']} total Audacity 3.7.9 items "
        f"({s['verified_items']} verified, {s['needs_real_oracle_items']} need real oracle, {s['pending_items']} pending)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
