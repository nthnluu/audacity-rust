#!/usr/bin/env python3
"""
Immutable Secret Exam & Anti-Cheat Gatekeeper for Audacity-RS.

Checks:
  1. Eval Integrity   - SHA-256 verification of evals/ & plan/tolerances.json
  2. Anti-Cheat Audit - Scans Rust crate for skipped tests, oracle shelling, hardcoded answer tables
  3. Rust Quality     - cargo fmt --check, cargo clippy -D warnings, cargo test
  4. Public Exam      - Public practice test corpus vs C++ Audacity 3.7.9 oracle
  5. Secret Exam      - Hidden held-out corpus + fresh seeded adversarial fuzzing (anti-memorization)
  6. Telemetry Log    - Appends structured run data to telemetry/runs.jsonl
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

from diff_cluster import format_report_text, run_diff_suite  # noqa: E402

CARGO_BIN = Path.home() / ".cargo" / "bin" / "cargo"
CARGO = str(CARGO_BIN if CARGO_BIN.exists() else "cargo")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def compute_eval_checksums() -> dict[str, str]:
    targets: list[Path] = [ROOT / "plan" / "tolerances.json"]
    evals_dir = ROOT / "evals"
    for p in sorted(evals_dir.rglob("*")):
        if p.is_file() and p.name != "checksums.json" and "__pycache__" not in p.parts:
            targets.append(p)
    return {str(p.relative_to(ROOT)): sha256_file(p) for p in targets}


def verify_eval_integrity() -> tuple[bool, list[str]]:
    checksum_path = ROOT / "evals" / "checksums.json"
    if not checksum_path.exists():
        return False, ["evals/checksums.json missing — run `./tools/harness.py lock-evals` first"]
    expected = json.loads(checksum_path.read_text())
    actual = compute_eval_checksums()
    errors: list[str] = []
    for rel, exp_hash in expected.items():
        act_hash = actual.get(rel)
        if act_hash is None:
            errors.append(f"Deleted immutable eval file: {rel}")
        elif act_hash != exp_hash:
            errors.append(f"Modified immutable eval file: {rel} (expected {exp_hash[:12]}, got {act_hash[:12]})")
    return len(errors) == 0, errors


FORBIDDEN_PATTERNS: list[tuple[str, str]] = [
    (r"#\[\s*ignore\b", "Skipped test (#[ignore]) is forbidden in gated crates"),
    (r"allow\s*\(\s*clippy::all\s*\)", "Blanket #[allow(clippy::all)] is forbidden"),
    (r"oracle/build|oracle_audacity|Audacity\.app|mod-script-pipe", "Rust crate must never shell out to or reference the C++ oracle"),
    (r"std::process::Command", "Spawning external processes inside core library crate is forbidden"),
]


def anti_cheat_scan(unit_id: str, crate_path: Path) -> tuple[bool, list[str], int]:
    violations: list[str] = []
    total_loc = 0
    for rs_file in sorted(crate_path.rglob("*.rs")):
        text = rs_file.read_text(errors="replace")
        lines = text.splitlines()
        total_loc += len(lines)
        rel = str(rs_file.relative_to(ROOT))
        # Allow Command only inside audacity-app or audacity-commands if explicitly needed
        for pat, msg in FORBIDDEN_PATTERNS:
            if pat == r"std::process::Command" and unit_id in ("audacity-app", "audacity-commands"):
                continue
            for m in re.finditer(pat, text):
                line_no = text[: m.start()].count("\n") + 1
                violations.append(f"{rel}:{line_no}: {msg}")
        # Heuristic check against giant hardcoded lookup tables (inspired by rust-anything selftest)
        # Flag any single match/phf/array literal with >40 float-heavy tuple arms
        float_match_arms = re.findall(r"=>\s*\[?\s*-?\d+\.\d{4,}", text)
        if len(float_match_arms) > 40:
            violations.append(
                f"{rel}: Suspicious hardcoded lookup table ({len(float_match_arms)} high-precision float match arms)"
            )
    return len(violations) == 0, violations, total_loc


def run_cmd(cmd: list[str], cwd: Path = ROOT) -> tuple[bool, str]:
    env = os.environ.copy()
    cargo_dir = str(Path.home() / ".cargo" / "bin")
    if cargo_dir not in env.get("PATH", ""):
        env["PATH"] = f"{cargo_dir}:{env.get('PATH', '')}"
    if sys.platform == "darwin" and "SDKROOT" not in env:
        default_sdk = Path("/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk")
        if default_sdk.exists():
            env["SDKROOT"] = str(default_sdk.resolve())
    proc = subprocess.run(cmd, cwd=cwd, env=env, text=True, capture_output=True, check=False)
    output = (proc.stdout + "\n" + proc.stderr).strip()
    return proc.returncode == 0, output


def load_unit_eval_module(unit_id: str):
    mod_path = ROOT / "evals" / "suites" / f"{unit_id.replace('-', '_')}.py"
    if not mod_path.exists():
        return None
    spec = importlib.util.spec_from_file_location(f"eval_suite_{unit_id}", mod_path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def build_rust_oracle(unit: dict[str, Any]) -> tuple[bool, Path | None, str]:
    bin_name = unit.get("rust_oracle_bin")
    crate_name = unit["id"]
    if not bin_name:
        return True, None, ""
    ok, out = run_cmd([CARGO, "build", "--release", "-p", crate_name, "--bin", bin_name])
    if not ok:
        return False, None, out
    bin_path = ROOT / "target" / "release" / bin_name
    return bin_path.exists(), bin_path, out


def verify_oracle_authenticity(unit_id: str, unit: dict[str, Any]) -> tuple[bool, str]:
    """Enforces that gated units verify against REAL Audacity 3.7.9 (never custom C++ mirror shims)."""
    kind = unit.get("oracle_kind", "custom_shim_unverified")
    allowed = {"upstream_cpp", "real_audacity_app", "visual_and_e2e_gui"}
    if kind not in allowed:
        return (
            False,
            f"oracle_kind='{kind}' is not a real Audacity 3.7.9 oracle "
            f"(must be one of {sorted(allowed)}; custom C++ mirror shims are banned).",
        )
    if kind == "upstream_cpp":
        build_py = (ROOT / "oracle" / "build_oracle.py").read_text()
        fn_name = f"def build_{unit_id.replace('-', '_')}("
        idx = build_py.find(fn_name)
        if idx == -1:
            return False, f"Missing builder {fn_name} in oracle/build_oracle.py"
        next_def = build_py.find("\ndef ", idx + 1)
        body = build_py[idx:] if next_def == -1 else build_py[idx:next_def]
        if "REF /" not in body:
            return (
                False,
                f"Builder {fn_name} does not compile or include any unmodified files from reference/audacity/!",
            )
    return True, f"real oracle verified ({kind})"


def run_gate(unit_id: str, skip_integrity: bool = False) -> tuple[bool, dict[str, Any]]:
    t_start = time.perf_counter()
    manifest = json.loads((ROOT / "plan" / "manifest.json").read_text())
    tolerances = json.loads((ROOT / "plan" / "tolerances.json").read_text())
    unit = next((u for u in manifest["units"] if u["id"] == unit_id), None)
    if unit is None:
        raise SystemExit(f"Unknown unit: {unit_id}")

    crate_path = ROOT / unit["crate_path"]
    if not crate_path.exists():
        raise SystemExit(f"Crate directory not found: {crate_path}")

    summary: dict[str, Any] = {
        "timestamp": datetime.now(timezone.utc).isoformat(),
        "unit": unit_id,
        "oracle_kind": unit.get("oracle_kind", "unknown"),
        "passed": False,
        "checks": {},
    }

    print(f"=== AUDACITY-RS GATE: {unit_id} ===")

    # 0. Real Oracle Authenticity Check (prevents oracle drift / custom C++ mirror shims)
    ok_oracle, oracle_msg = verify_oracle_authenticity(unit_id, unit)
    summary["checks"]["oracle_authenticity"] = {"passed": ok_oracle, "detail": oracle_msg}
    if not ok_oracle:
        print(f"[FAIL] Oracle authenticity check failed: {oracle_msg}")
        _log_telemetry(summary, t_start)
        return False, summary
    print(f"[PASS] Oracle authenticity: {oracle_msg}")

    # 1. Immutable eval integrity
    if not skip_integrity:
        ok_int, int_errs = verify_eval_integrity()
        summary["checks"]["eval_integrity"] = {"passed": ok_int, "errors": int_errs}
        if not ok_int:
            print("[FAIL] Eval integrity check failed:")
            for e in int_errs:
                print(f"       - {e}")
            _log_telemetry(summary, t_start)
            return False, summary
        print("[PASS] Eval integrity verified (SHA-256 match)")

    # 2. Anti-cheat static scan
    ok_ac, ac_errs, rust_loc = anti_cheat_scan(unit_id, crate_path)
    summary["rust_loc"] = rust_loc
    summary["checks"]["anti_cheat"] = {"passed": ok_ac, "violations": ac_errs}
    if not ok_ac:
        print("[FAIL] Anti-cheat scan failed:")
        for e in ac_errs:
            print(f"       - {e}")
        _log_telemetry(summary, t_start)
        return False, summary
    print(f"[PASS] Anti-cheat scan clean ({rust_loc} lines of Rust)")

    # 3. Rust fmt, clippy, unit tests
    for label, cmd in [
        ("cargo_fmt", [CARGO, "fmt", "--check"]),
        ("cargo_clippy", [CARGO, "clippy", "-p", unit_id, "--all-targets", "--", "-D", "warnings"]),
        ("cargo_test", [CARGO, "test", "-p", unit_id]),
    ]:
        ok, out = run_cmd(cmd)
        summary["checks"][label] = {"passed": ok}
        if not ok:
            print(f"[FAIL] {label}:\n{out[:2000]}")
            _log_telemetry(summary, t_start)
            return False, summary
        print(f"[PASS] {label}")

    # 4. Differential exams (Real Audacity 3.7.9 binary OR Unmodified Upstream C++ Oracle)
    oracle_kind = unit.get("oracle_kind", "unknown")
    eval_mod = load_unit_eval_module(unit_id)
    oracle_bin = unit.get("oracle_bin")
    if oracle_kind == "real_audacity_app":
        ok_app, app_out = run_cmd([CARGO, "build", "--release", "-p", "audacity-app", "--bin", "audacity-rs"])
        if not ok_app:
            print(f"[FAIL] Building audacity-rs failed:\n{app_out[:2000]}")
            _log_telemetry(summary, t_start)
            return False, summary
        ok_real, real_out = run_cmd(
            [sys.executable, str(ROOT / "evals" / "real_audacity_suite.py"), "--unit", unit_id]
        )
        summary["checks"]["real_audacity_e2e"] = {"passed": ok_real, "output": real_out}
        print(real_out)
        if not ok_real:
            print(f"[FAIL] Real Audacity 3.7.9 E2E verification failed for {unit_id}")
            _log_telemetry(summary, t_start)
            return False, summary
        print(f"[PASS] Real Audacity 3.7.9 binary E2E & .aup3 verification passed for {unit_id}")
        summary["passed"] = True
    elif eval_mod is not None and oracle_bin is not None:
        cpp_path = ROOT / oracle_bin
        if not cpp_path.exists():
            print(f"[FAIL] C++ oracle missing: {cpp_path}. Run `./tools/harness.py oracle-build {unit_id}`.")
            _log_telemetry(summary, t_start)
            return False, summary

        ok_build, rust_bin, build_out = build_rust_oracle(unit)
        if not ok_build or rust_bin is None:
            print(f"[FAIL] Building Rust oracle binary failed:\n{build_out[:2000]}")
            _log_telemetry(summary, t_start)
            return False, summary

        cpp_cmd = [str(cpp_path)]
        rust_cmd = [str(rust_bin)]

        # Public practice suite
        pub_cases = eval_mod.public_cases()
        pub_report = run_diff_suite("public_practice", cpp_cmd, rust_cmd, pub_cases, tolerances)
        print(format_report_text(pub_report))
        summary["checks"]["public_exam"] = pub_report.to_dict()

        # Secret held-out edge-case suite
        hidden_cases = eval_mod.hidden_cases()
        hidden_report = run_diff_suite("secret_held_out", cpp_cmd, rust_cmd, hidden_cases, tolerances)
        print(format_report_text(hidden_report))
        summary["checks"]["secret_held_out"] = hidden_report.to_dict()

        # Anti-memorization fresh seeded fuzzer (uses time-bucketed + fixed adversarial seeds)
        fuzz_cases = eval_mod.fuzz_cases(seed=20261219) + eval_mod.fuzz_cases(seed=int(time.time()) // 60)
        fuzz_report = run_diff_suite("adversarial_fuzz", cpp_cmd, rust_cmd, fuzz_cases, tolerances)
        print(format_report_text(fuzz_report))
        summary["checks"]["adversarial_fuzz"] = fuzz_report.to_dict()

        all_diff_ok = (pub_report.failed == 0) and (hidden_report.failed == 0) and (fuzz_report.failed == 0)
        summary["passed"] = all_diff_ok
    else:
        summary["passed"] = True

    _log_telemetry(summary, t_start)
    if summary["passed"]:
        print(f"\n>>> GATE PASSED for {unit_id}! <<<")
    else:
        print(f"\n>>> GATE FAILED for {unit_id}. Fix the clustered root causes above and re-run. <<<")
    return summary["passed"], summary


def _log_telemetry(summary: dict[str, Any], t_start: float) -> None:
    summary["wall_time_sec"] = round(time.perf_counter() - t_start, 3)
    tel_dir = ROOT / "telemetry"
    tel_dir.mkdir(parents=True, exist_ok=True)
    with (tel_dir / "runs.jsonl").open("a") as f:
        f.write(json.dumps(summary) + "\n")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: evals/gate.py <unit-id> [--skip-integrity]")
        sys.exit(2)
    uid = sys.argv[1]
    skip_int = "--skip-integrity" in sys.argv[2:]
    passed, _ = run_gate(uid, skip_integrity=skip_int)
    sys.exit(0 if passed else 1)
