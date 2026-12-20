#!/usr/bin/env python3
"""
Audacity-RS Repo-Native Orchestrator & Verification CLI.

Designed so humans OR any autonomous coding agent (Antigravity, Claude Code, Codex)
can work through the Audacity 3.7.9 -> Rust rewrite systematically with strict
differential verification against the original C++ Audacity code.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "evals"))

from diff_cluster import format_report_text, run_diff_suite, run_oracle_process  # noqa: E402
from gate import (  # noqa: E402
    build_rust_oracle,
    compute_eval_checksums,
    load_unit_eval_module,
    run_gate,
)

MANIFEST_PATH = ROOT / "plan" / "manifest.json"
TOLERANCES_PATH = ROOT / "plan" / "tolerances.json"


def load_manifest() -> dict[str, Any]:
    return json.loads(MANIFEST_PATH.read_text())


def save_manifest(data: dict[str, Any]) -> None:
    MANIFEST_PATH.write_text(json.dumps(data, indent=2) + "\n")


def find_unit(manifest: dict[str, Any], unit_id: str) -> dict[str, Any]:
    for u in manifest["units"]:
        if u["id"] == unit_id:
            return u
    raise SystemExit(f"Unknown unit '{unit_id}'. Run `./tools/harness.py status` to see valid units.")


def unlocked_units(manifest: dict[str, Any]) -> list[dict[str, Any]]:
    status_by_id = {u["id"]: u["status"] for u in manifest["units"]}
    ready = []
    for u in manifest["units"]:
        if u["status"] in ("pending", "in_progress", "public_pass", "needs_real_oracle"):
            if all(status_by_id.get(dep) == "verified" for dep in u["depends_on"]):
                ready.append(u)
    return ready


def cmd_status(_args: argparse.Namespace) -> int:
    m = load_manifest()
    verified = sum(1 for u in m["units"] if u["status"] == "verified")
    total = len(m["units"])
    print(f"Audacity-RS Rewrite Progress (Reference: {m['reference_tag']}): {verified}/{total} genuinely verified\n")
    print(f"{'PHASE':<6} {'UNIT':<20} {'STATUS':<19} {'ORACLE TYPE':<25} {'ATTEMPTS':<9} {'DEPENDS ON'}")
    print("-" * 108)
    status_by_id = {u["id"]: u["status"] for u in m["units"]}
    for u in m["units"]:
        deps = ", ".join(u["depends_on"]) if u["depends_on"] else "-"
        is_ready = u["status"] != "verified" and all(status_by_id.get(d) == "verified" for d in u["depends_on"])
        st = f"{u['status']}*" if is_ready and u["status"] in ("pending", "needs_real_oracle") else u["status"]
        att = f"{u['attempts']}/{u['max_attempts']}"
        okind = u.get("oracle_kind", "unknown")
        print(f"P{u['phase']:<5} {u['id']:<20} {st:<19} {okind:<25} {att:<9} {deps}")
    print("\n(* = unlocked and ready to work on)")
    port_manifest = ROOT / "plan" / "port_manifest.json"
    if port_manifest.exists():
        pm = json.loads(port_manifest.read_text())
        s = pm.get("summary", {})
        print(
            f"\nFull Audacity 3.7.9 Port Inventory (plan/port_manifest.json): "
            f"{s.get('verified_items', 0)}/{s.get('total_items', 0)} real subsystems & effects verified"
        )
    return 0


def cmd_next(_args: argparse.Namespace) -> int:
    m = load_manifest()
    ready = unlocked_units(m)
    if not ready:
        all_done = all(u["status"] == "verified" for u in m["units"])
        print("All units verified!" if all_done else "No units unlocked (check dependencies).")
        return 0
    print("Unlocked units ready for porting (independent units can run in parallel):\n")
    for u in ready:
        print(f"  - {u['id']} (Phase {u['phase']}): {u['title']}")
        print(f"    Crate: {u['crate_path']} | Status: {u['status']} | Attempts: {u['attempts']}/{u['max_attempts']}")
    return 0


def cmd_claim(args: argparse.Namespace) -> int:
    m = load_manifest()
    u = find_unit(m, args.unit)
    status_by_id = {x["id"]: x["status"] for x in m["units"]}
    blocked = [d for d in u["depends_on"] if status_by_id.get(d) != "verified"]
    if blocked and not args.force:
        print(f"Unit '{u['id']}' is blocked by unverified dependencies: {', '.join(blocked)}")
        return 1
    if u["status"] == "pending":
        u["status"] = "in_progress"
        save_manifest(m)

    print(f"=== WORK PACKET: {u['id']} ===")
    print(f"Title:       {u['title']}")
    print(f"Description: {u['description']}")
    print(f"Crate Path:  {u['crate_path']}")
    print(f"C++ Oracle:  {u['oracle_bin']}")
    print(f"Rust Oracle: {u['rust_oracle_bin']}")
    print("\nC++ Reference Sources (read-only answer key):")
    for src in u["cpp_sources"]:
        exists = (ROOT / src).exists()
        mark = "OK" if exists else "MISSING"
        print(f"  [{mark}] {src}")
    print("\nWorkflow Commands:")
    print(f"  1. ./tools/harness.py oracle-build {u['id']}")
    print(f"  2. Implement Rust crate in {u['crate_path']} + oracle bin '{u['rust_oracle_bin']}'")
    print(f"  3. ./tools/harness.py diff {u['id']}   (public practice exam)")
    print(f"  4. ./tools/harness.py gate {u['id']}   (immutable secret exam + clippy + anti-cheat)")
    print(f"  5. ./tools/harness.py bench {u['id']}  (C++ vs Rust speedup benchmark)")
    return 0


def cmd_oracle_build(args: argparse.Namespace) -> int:
    m = load_manifest()
    u = find_unit(m, args.unit)
    build_script = ROOT / "oracle" / "build_oracle.py"
    if not build_script.exists():
        print(f"Missing oracle builder: {build_script}")
        return 1
    proc = subprocess.run([sys.executable, str(build_script), u["id"]], cwd=ROOT)
    return proc.returncode


def cmd_diff(args: argparse.Namespace) -> int:
    m = load_manifest()
    u = find_unit(m, args.unit)
    tolerances = json.loads(TOLERANCES_PATH.read_text())
    eval_mod = load_unit_eval_module(u["id"])
    if eval_mod is None:
        print(f"No eval suite found for {u['id']} in evals/suites/")
        return 1
    cpp_bin = ROOT / u["oracle_bin"]
    if not cpp_bin.exists():
        print(f"C++ oracle binary missing ({cpp_bin}). Run `./tools/harness.py oracle-build {u['id']}` first.")
        return 1
    ok_build, rust_bin, out = build_rust_oracle(u)
    if not ok_build or rust_bin is None:
        print(f"Failed building Rust oracle binary:\n{out[:2000]}")
        return 1
    pub_cases = eval_mod.public_cases()
    report = run_diff_suite("public_practice", [str(cpp_bin)], [str(rust_bin)], pub_cases, tolerances)
    print(format_report_text(report, max_clusters=10))
    if report.failed == 0 and u["status"] == "in_progress":
        u["status"] = "public_pass"
        save_manifest(m)
    return 0 if report.failed == 0 else 1


def cmd_gate(args: argparse.Namespace) -> int:
    m = load_manifest()
    u = find_unit(m, args.unit)
    u["attempts"] = int(u.get("attempts", 0)) + 1
    save_manifest(m)

    passed, _ = run_gate(u["id"], skip_integrity=args.skip_integrity)
    m = load_manifest()
    u = find_unit(m, args.unit)
    if passed:
        u["status"] = "verified"
        save_manifest(m)
        return 0
    if u["attempts"] >= u["max_attempts"]:
        print(f"\n[ESCALATE] Unit '{u['id']}' reached max_attempts ({u['max_attempts']}). Consider splitting or inspecting war stories.")
    return 1


def cmd_bench(args: argparse.Namespace) -> int:
    m = load_manifest()
    u = find_unit(m, args.unit)
    eval_mod = load_unit_eval_module(u["id"])
    if eval_mod is None or not hasattr(eval_mod, "benchmark_cases"):
        print(f"No benchmark workload defined for {u['id']}")
        return 1
    cpp_bin = ROOT / u["oracle_bin"]
    if not cpp_bin.exists():
        print(f"C++ oracle missing: {cpp_bin}")
        return 1
    ok_build, rust_bin, out = build_rust_oracle(u)
    if not ok_build or rust_bin is None:
        print(f"Failed building Rust oracle binary:\n{out[:2000]}")
        return 1

    workloads = eval_mod.benchmark_cases()
    rounds = args.rounds
    results: list[dict[str, Any]] = []
    print(f"=== BENCHMARK: {u['id']} ({rounds} rounds each, -O2 C++ vs --release Rust) ===\n")
    print(f"{'WORKLOAD':<30} {'C++ (ms)':>10} {'RUST (ms)':>10} {'SPEEDUP':>10}")
    print("-" * 64)
    for name, cases in workloads:
        cpp_times = []
        rust_times = []
        for _ in range(rounds):
            _, c_ms = run_oracle_process([str(cpp_bin)], cases)
            _, r_ms = run_oracle_process([str(rust_bin)], cases)
            cpp_times.append(c_ms)
            rust_times.append(r_ms)
        c_med = sorted(cpp_times)[len(cpp_times) // 2]
        r_med = sorted(rust_times)[len(rust_times) // 2]
        speedup = c_med / r_med if r_med > 0 else 0.0
        print(f"{name:<30} {c_med:>10.2f} {r_med:>10.2f} {speedup:>9.2f}x")
        results.append(
            {
                "workload": name,
                "cpp_median_ms": round(c_med, 3),
                "rust_median_ms": round(r_med, 3),
                "speedup": round(speedup, 3),
            }
        )

    tel_dir = ROOT / "telemetry"
    tel_dir.mkdir(parents=True, exist_ok=True)
    record = {
        "timestamp": datetime.now(timezone.utc).isoformat(),
        "unit": u["id"],
        "rounds": rounds,
        "workloads": results,
    }
    with (tel_dir / "benchmarks.jsonl").open("a") as f:
        f.write(json.dumps(record) + "\n")
    print("\nLogged benchmark results to telemetry/benchmarks.jsonl")
    return 0


def cmd_lock_evals(_args: argparse.Namespace) -> int:
    checksums = compute_eval_checksums()
    out_path = ROOT / "evals" / "checksums.json"
    out_path.write_text(json.dumps(checksums, indent=2, sort_keys=True) + "\n")
    print(f"Locked {len(checksums)} immutable eval files into {out_path.relative_to(ROOT)}")
    return 0


def cmd_e2e_check(_args: argparse.Namespace) -> int:
    app_bin = ROOT / "reference" / "bin" / "Audacity.app" / "Contents" / "MacOS" / "Audacity"
    ref_src = ROOT / "reference" / "audacity"
    print(f"Reference C++ source: {'OK' if ref_src.exists() else 'MISSING'} ({ref_src})")
    print(f"Reference Audacity.app: {'OK' if app_bin.exists() else 'MISSING'} ({app_bin})")
    if app_bin.exists():
        mod_pipe = ROOT / "reference" / "bin" / "Audacity.app" / "Contents" / "modules"
        pipes = list(mod_pipe.glob("*script-pipe*")) if mod_pipe.exists() else []
        print(f"mod-script-pipe module: {'OK (' + pipes[0].name + ')' if pipes else 'NOT FOUND'}")
    return 0 if (ref_src.exists() and app_bin.exists()) else 1


def cmd_report(_args: argparse.Namespace) -> int:
    m = load_manifest()
    runs_path = ROOT / "telemetry" / "runs.jsonl"
    bench_path = ROOT / "telemetry" / "benchmarks.jsonl"

    latest_run: dict[str, dict[str, Any]] = {}
    if runs_path.exists():
        for ln in runs_path.read_text().splitlines():
            if ln.strip():
                row = json.loads(ln)
                latest_run[row["unit"]] = row

    latest_bench: dict[str, dict[str, Any]] = {}
    if bench_path.exists():
        for ln in bench_path.read_text().splitlines():
            if ln.strip():
                row = json.loads(ln)
                latest_bench[row["unit"]] = row

    verified = sum(1 for u in m["units"] if u["status"] == "verified")
    lines = [
        "# Audacity-RS Parity & Benchmark Report",
        "",
        f"- **Reference Oracle:** `{m['reference_tag']}` (`{m['reference_commit'][:10]}`)",
        f"- **Genuinely Verified Against Real Upstream C++ / Audacity Binary:** **{verified} / {len(m['units'])}** crates",
        f"- **Generated:** `{datetime.now(timezone.utc).strftime('%Y-%m-%d %H:%M UTC')}`",
        "",
        "> **Honesty & Anti-Drift Notice:** Only crates whose oracle compiles unmodified `reference/audacity/` C++ sources or runs the real Audacity 3.7.9 binary (`mod-script-pipe` / `.aup3`) are marked **verified**. Crates currently tested only against hand-written C++ mirror shims are marked **needs_real_oracle** and are blocked by `evals/gate.py` until re-verified against real Audacity 3.7.9.",
        "",
        "## Crate Verification Matrix",
        "",
        "| Phase | Unit | Status | Oracle Authenticity | Rust LOC | Public Exam | Secret Held-Out | Adversarial Fuzz | Attempts |",
        "| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: |",
    ]
    unit_kind = {u["id"]: u.get("oracle_kind", "unknown") for u in m["units"]}
    for u in m["units"]:
        r = latest_run.get(u["id"], {})
        checks = r.get("checks", {})
        loc = r.get("rust_loc", "-")
        pub = checks.get("public_exam")
        hid = checks.get("secret_held_out")
        fuz = checks.get("adversarial_fuzz")
        pub_s = f"{pub['passed']}/{pub['total']} ({pub['pass_rate']*100:.1f}%)" if pub else "-"
        hid_s = f"{hid['passed']}/{hid['total']} ({hid['pass_rate']*100:.1f}%)" if hid else "-"
        fuz_s = f"{fuz['passed']}/{fuz['total']} ({fuz['pass_rate']*100:.1f}%)" if fuz else "-"
        okind = u.get("oracle_kind", "unknown")
        lines.append(
            f"| P{u['phase']} | `{u['id']}` | **{u['status']}** | `{okind}` | {loc} | {pub_s} | {hid_s} | {fuz_s} | {u['attempts']} |"
        )

    port_manifest = ROOT / "plan" / "port_manifest.json"
    if port_manifest.exists():
        pm = json.loads(port_manifest.read_text())
        s = pm.get("summary", {})
        lines.extend([
            "",
            "## Full Audacity 3.7.9 Port Coverage (Excluding Cloud/Network)",
            "",
            f"- **Total Tracked Audacity 3.7.9 Items:** `{s.get('total_items', 0)}` (Core C++ libs, 35 built-in C++ effects, 28 bundled stock effects, UI subsystems, recording & packaging)",
            f"- **Verified Against Real Audacity 3.7.9:** `{s.get('verified_items', 0)}`",
            f"- **Implemented (Needs Real Audacity Verification):** `{s.get('needs_real_oracle_items', 0)}`",
            f"- **Not Yet Ported:** `{s.get('pending_items', 0)}`",
            "",
            "See [`plan/port_manifest.json`](plan/port_manifest.json) for the complete item-by-item inventory.",
        ])

    if latest_bench:
        lines.extend([
            "",
            "## C++ Audacity 3.7.9 vs. Audacity-RS Benchmarks (Real Upstream C++ Oracles Only)",
            "",
            "| Unit | Workload | C++ Median (ms) | Rust Median (ms) | Speedup |",
            "| :--- | :--- | ---: | ---: | ---: |",
        ])
        for uid, b in latest_bench.items():
            if unit_kind.get(uid) not in ("upstream_cpp", "real_audacity_app"):
                continue
            for w in b["workloads"]:
                lines.append(
                    f"| `{uid}` | {w['workload']} | {w['cpp_median_ms']:.2f} | {w['rust_median_ms']:.2f} | **{w['speedup']:.2f}x** |"
                )
        lines.extend([
            "",
            "> Benchmarks for `audacity-effects` (`Reverb_libSoX`: **4.55x**) and Phase 2–4 custom shims are withheld from the headline table above until every benchmark in those crates runs exclusively against unmodified Audacity C++ or real `Audacity.app`.",
        ])

    out_path = ROOT / "PARITY_REPORT.md"
    out_path.write_text("\n".join(lines) + "\n")
    print(f"Wrote {out_path.relative_to(ROOT)}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Audacity-RS rewrite orchestrator & differential harness")
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("status", help="Show rewrite checklist progress").set_defaults(func=cmd_status)
    sub.add_parser("next", help="Show unlocked units ready to port").set_defaults(func=cmd_next)

    p_claim = sub.add_parser("claim", help="Print a self-contained work packet for a unit")
    p_claim.add_argument("unit")
    p_claim.add_argument("--force", action="store_true")
    p_claim.set_defaults(func=cmd_claim)

    p_ob = sub.add_parser("oracle-build", help="Compile the C++ reference oracle binary for a unit")
    p_ob.add_argument("unit")
    p_ob.set_defaults(func=cmd_oracle_build)

    p_diff = sub.add_parser("diff", help="Run public practice tests against C++ oracle vs Rust")
    p_diff.add_argument("unit")
    p_diff.set_defaults(func=cmd_diff)

    p_gate = sub.add_parser("gate", help="Run immutable secret exam, anti-cheat, clippy & telemetry")
    p_gate.add_argument("unit")
    p_gate.add_argument("--skip-integrity", action="store_true")
    p_gate.set_defaults(func=cmd_gate)

    p_bench = sub.add_parser("bench", help="Benchmark C++ Audacity vs Rust on heavy workloads")
    p_bench.add_argument("unit")
    p_bench.add_argument("--rounds", type=int, default=5)
    p_bench.set_defaults(func=cmd_bench)

    sub.add_parser("lock-evals", help="Snapshot SHA-256 checksums of immutable eval files").set_defaults(func=cmd_lock_evals)
    sub.add_parser("e2e-check", help="Verify reference Audacity 3.7.9 source and macOS app").set_defaults(func=cmd_e2e_check)
    sub.add_parser("report", help="Generate PARITY_REPORT.md from telemetry").set_defaults(func=cmd_report)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
