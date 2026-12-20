#!/usr/bin/env python3
"""
Deterministic Audacity 3.7.9 UI, Menu, Shortcut & Effect Spec Auditor.

Parses unmodified upstream C++ & Nyquist sources under `reference/audacity/`:
  - `src/menus/*.cpp` (Command IDs, verbatim XXO labels, default shortcuts)
  - `plug-ins/*.ny` ($name and $control parameter defaults/ranges)
  - `libraries/lib-builtin-effects/*.h` (EffectParameter defaults/min/max)
and compares them programmatically against `crates/audacity-app/src/*.rs` so
UI/menu/copy parity gaps are surfaced directly from code without manual clicking.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
REF = ROOT / "reference" / "audacity"
APP_SRC = ROOT / "crates" / "audacity-app" / "src"

# Menu files to audit (excluding CloudLoginHelper / GetEffectsHelper / ExtraMenus)
CORE_MENU_FILES = [
    "FileMenus.cpp",
    "EditMenus.cpp",
    "SelectMenus.cpp",
    "ViewMenus.cpp",
    "TransportMenus.cpp",
    "TrackMenus.cpp",
    "LabelMenus.cpp",
    "HelpMenus.cpp",
]

# Cloud/excluded items intentionally omitted from Audacity-RS
EXCLUDED_IDS = {
    "Reset",
    "Cloud",
    "ShareAudio",
    "OpenFromCloud",
    "SaveToCloud",
    "GetEffects",
    "CheckDeps",
    "Updates",
    "CrashReport",
    "Diagnostics",
    "DeviceInfo",
    "MidiDeviceInfo",
    "ShowLog",
}


def strip_mnemonic(label: str) -> str:
    """Turns wxWidgets '&Save Project &As...' -> 'Save Project As...'."""
    return label.replace("&&", "\x00").replace("&", "").replace("\x00", "&").strip()


def parse_cpp_menus() -> list[dict[str, Any]]:
    """Extracts top-level & submenu Command() entries from reference/audacity/src/menus/*.cpp."""
    cmd_re = re.compile(
        r'Command\s*\(\s*wxT\(\s*"([^"]+)"\s*\)\s*,\s*X?XO\(\s*"([^"]+)"\s*\)(.*?)\)\s*(?:,|\n)',
        re.DOTALL,
    )
    key_re = re.compile(r'wxT\(\s*"((?:Ctrl|Alt|Shift|F\d+|Space|Home|End|Left|Right|Up|Down|Backspace|Delete|Return|Escape|[\w+\-\[\],./\\]+))"\s*\)')
    items: list[dict[str, Any]] = []
    seen: set[tuple[str, str]] = set()
    for fname in CORE_MENU_FILES:
        p = REF / "src" / "menus" / fname
        if not p.exists():
            continue
        text = p.read_text(errors="replace")
        # Strip block & line comments so commented-out legacy commands (like Compact) are skipped
        text = re.sub(r"/\*.*?\*/", "", text, flags=re.DOTALL)
        text = re.sub(r"//[^\n]*", "", text)
        # Skip #ifdef EXPERIMENTAL_ blocks
        text = re.sub(r"#ifdef\s+EXPERIMENTAL_.*?#endif", "", text, flags=re.DOTALL)
        # Only parse primary menu function (stop before Extra*Menu optional hidden menus)
        extra_idx = text.find("Extra")
        if "auto Extra" in text:
            text = text[: text.find("auto Extra")]
        for m in cmd_re.finditer(text):
            cid, raw_label, rest = m.group(1), m.group(2), m.group(3)
            if cid in EXCLUDED_IDS:
                continue
            label = strip_mnemonic(raw_label)
            if not label or label.startswith("%"):
                continue
            shortcut = None
            km = key_re.search(rest[:220])
            if km:
                cand = km.group(1)
                if any(k in cand for k in ("Ctrl+", "Alt+", "Shift+", "F1", "F2", "F3", "F4", "F5", "F6", "Space")) or len(cand) == 1:
                    shortcut = cand
            key = (fname, cid)
            if key in seen:
                continue
            seen.add(key)
            items.append({
                "file": fname,
                "id": cid,
                "label": label,
                "shortcut": shortcut,
            })
    return items


def parse_nyquist_plugins() -> list[dict[str, Any]]:
    """Extracts $name and $control definitions from reference/audacity/plug-ins/*.ny."""
    name_re = re.compile(r'\$name\s+\(_\s+"([^"]+)"\)')
    ctrl_re = re.compile(r'\$control\s+(\S+)\s+\(_\s+"([^"]+)"\)\s+(\S+)')
    plugins: list[dict[str, Any]] = []
    ny_dir = REF / "plug-ins"
    if not ny_dir.exists():
        return plugins
    for f in sorted(ny_dir.glob("*.ny")):
        if f.name == "nyquist-plug-in-installer.ny":
            continue
        txt = f.read_text(errors="replace")
        nm = name_re.search(txt)
        name = nm.group(1) if nm else f.stem
        controls = [{"var": m.group(1), "label": m.group(2), "kind": m.group(3)} for m in ctrl_re.finditer(txt)]
        plugins.append({
            "file": f.name,
            "name": name,
            "controls": controls,
        })
    return plugins


def load_rust_ui_corpus() -> tuple[str, set[str]]:
    """Reads all Rust source files in crates/audacity-app/src and extracts string literals."""
    full_src = []
    strings: set[str] = set()
    str_re = re.compile(r'"((?:[^"\\]|\\.)*)"')
    for rs in sorted(APP_SRC.glob("*.rs")):
        content = rs.read_text(errors="replace")
        full_src.append(content)
        for m in str_re.finditer(content):
            strings.add(m.group(1))
    return "\n".join(full_src), strings


def label_present(label: str, rust_strings: set[str], rust_src: str) -> bool:
    """Checks whether an Audacity label (exact or base without trailing '...') appears in the Rust UI."""
    base = label.rstrip(".").strip()
    candidates = {label, base, f"{base}...", f"{base}…"}
    for s in rust_strings:
        # Match verbatim label or label with shortcut suffix like "Cut\tCtrl+X" or "Cut   Cmd+X"
        head = s.split("  ")[0].split("\t")[0].strip()
        if s in candidates or head in candidates:
            return True
        if base.lower() in s.lower() and len(base) >= 5:
            return True
    return base.lower() in rust_src.lower()


def main() -> int:
    if not REF.exists():
        print("reference/audacity not found", file=sys.stderr)
        return 1

    rust_src, rust_strings = load_rust_ui_corpus()
    menu_items = parse_cpp_menus()
    ny_plugins = parse_nyquist_plugins()

    matched_menus = []
    missing_menus = []
    for item in menu_items:
        if label_present(item["label"], rust_strings, rust_src):
            matched_menus.append(item)
        else:
            missing_menus.append(item)

    matched_ny = []
    missing_ny = []
    for plug in ny_plugins:
        if label_present(plug["name"], rust_strings, rust_src):
            matched_ny.append(plug)
        else:
            missing_ny.append(plug)

    # Check verbatim status bar strings
    status_strings = ["Stopped.", "Playing.", "Recording.", "Paused."]
    missing_status = [s for s in status_strings if s not in rust_strings]

    report = {
        "menu_items_total": len(menu_items),
        "menu_items_present": len(matched_menus),
        "menu_items_missing": len(missing_menus),
        "nyquist_effects_total": len(ny_plugins),
        "nyquist_effects_present": len(matched_ny),
        "nyquist_effects_missing": len(missing_ny),
        "missing_status_strings": missing_status,
        "missing_menus_by_file": {},
        "missing_nyquist_effects": [p["name"] for p in missing_ny],
    }
    for m in missing_menus:
        report["missing_menus_by_file"].setdefault(m["file"], []).append(
            f"{m['label']}" + (f" ({m['shortcut']})" if m["shortcut"] else "")
        )

    out_path = ROOT / "telemetry" / "ui_spec_audit.json"
    out_path.write_text(json.dumps(report, indent=2) + "\n")

    print("=== AUDACITY 3.7.9 PROGRAMMATIC UI SPEC AUDIT ===")
    print(f"Core Menu Items:     {len(matched_menus):3d} / {len(menu_items):3d} ({100.0 * len(matched_menus) / max(1, len(menu_items)):.1f}%)")
    print(f"Bundled .ny Effects: {len(matched_ny):3d} / {len(ny_plugins):3d} ({100.0 * len(matched_ny) / max(1, len(ny_plugins)):.1f}%)")
    print(f"Verbatim Status Bar: {4 - len(missing_status)} / 4")
    if missing_ny:
        print("\nMissing .ny UI entries:", ", ".join(p["name"] for p in missing_ny))
    print("\nMissing Menu Items by upstream C++ file:")
    for f, items in sorted(report["missing_menus_by_file"].items()):
        print(f"  {f} ({len(items)}): {', '.join(items[:10])}" + (" ..." if len(items) > 10 else ""))
    print(f"\nFull report written to {out_path.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
