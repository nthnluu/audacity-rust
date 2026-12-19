#!/usr/bin/env python3
"""
Differential Comparison & Root-Cause Failure Clustering Engine.

Inspired by Anthropic's "Migrating our Messages API to Rust" (diff fingerprinting
& root-cause clustering) and erkamyaman/rust-anything (old program as oracle).
"""

from __future__ import annotations

import json
import math
import subprocess
import time
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


@dataclass
class CaseDiff:
    case_id: str
    op: str
    edge_tag: str
    passed: bool
    profile: str
    failure_kind: str = ""
    detail: str = ""
    max_abs_err: float = 0.0
    snr_db: float | None = None
    expected_preview: Any = None
    actual_preview: Any = None


@dataclass
class ClusterSummary:
    signature: str
    count: int
    op: str
    failure_kind: str
    edge_tag: str
    sample_case_id: str
    sample_detail: str
    worst_abs_err: float = 0.0
    worst_snr_db: float | None = None


@dataclass
class DiffReport:
    suite_name: str
    total: int
    passed: int
    failed: int
    pass_rate: float
    cpp_elapsed_ms: float
    rust_elapsed_ms: float
    clusters: list[ClusterSummary] = field(default_factory=list)
    failures: list[CaseDiff] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "suite_name": self.suite_name,
            "total": self.total,
            "passed": self.passed,
            "failed": self.failed,
            "pass_rate": round(self.pass_rate, 6),
            "cpp_elapsed_ms": round(self.cpp_elapsed_ms, 3),
            "rust_elapsed_ms": round(self.rust_elapsed_ms, 3),
            "clusters": [
                {
                    "signature": c.signature,
                    "count": c.count,
                    "op": c.op,
                    "failure_kind": c.failure_kind,
                    "edge_tag": c.edge_tag,
                    "sample_case_id": c.sample_case_id,
                    "sample_detail": c.sample_detail,
                    "worst_abs_err": c.worst_abs_err,
                    "worst_snr_db": c.worst_snr_db,
                }
                for c in self.clusters
            ],
        }


def run_oracle_process(cmd: list[str], cases: list[dict[str, Any]], timeout_sec: float = 60.0) -> tuple[list[dict[str, Any]], float]:
    payload = "\n".join(json.dumps(c, separators=(",", ":")) for c in cases) + "\n"
    t0 = time.perf_counter()
    proc = subprocess.run(
        cmd,
        input=payload,
        text=True,
        capture_output=True,
        timeout=timeout_sec,
        check=False,
    )
    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(
            f"Oracle command failed (rc={proc.returncode}): {' '.join(cmd)}\n"
            f"STDERR:\n{proc.stderr[:2000]}"
        )
    lines = [ln for ln in proc.stdout.splitlines() if ln.strip()]
    if len(lines) != len(cases):
        raise RuntimeError(
            f"Oracle output line count mismatch for {' '.join(cmd)}: "
            f"expected {len(cases)}, got {len(lines)}\nSTDERR:\n{proc.stderr[:1000]}"
        )
    results = [json.loads(ln) for ln in lines]
    return results, elapsed_ms


def _is_special_float(v: Any) -> bool:
    return isinstance(v, float) and (math.isnan(v) or math.isinf(v))


def _compare_scalar_float(exp: Any, act: Any, abs_tol: float, rel_tol: float) -> tuple[bool, str, float]:
    # Support JSON-encoded NaN/Inf strings like "NaN", "Inf", "-Inf" as well as numbers.
    if isinstance(exp, str) or isinstance(act, str):
        if exp == act:
            return True, "", 0.0
        return False, f"special_float_mismatch (expected={exp!r}, actual={act!r})", float("inf")
    if not isinstance(exp, (int, float)) or not isinstance(act, (int, float)):
        return False, f"type_mismatch (expected={type(exp).__name__}, actual={type(act).__name__})", float("inf")
    exp_f, act_f = float(exp), float(act)
    if _is_special_float(exp_f) or _is_special_float(act_f):
        if math.isnan(exp_f) and math.isnan(act_f):
            return True, "", 0.0
        if exp_f == act_f:
            return True, "", 0.0
        return False, f"special_float_mismatch (expected={exp_f}, actual={act_f})", float("inf")
    diff = abs(exp_f - act_f)
    bound = max(abs_tol, rel_tol * max(abs(exp_f), abs(act_f)))
    if diff <= bound:
        return True, "", diff
    return False, f"float_exceeded (expected={exp_f:.12g}, actual={act_f:.12g}, diff={diff:.3e} > bound={bound:.3e})", diff


def _compare_audio_f32(exp: list[Any], act: list[Any], max_abs_err: float, min_snr_db: float) -> tuple[bool, str, float, float | None]:
    if not isinstance(exp, list) or not isinstance(act, list):
        return False, "type_mismatch", float("inf"), None
    if len(exp) != len(act):
        return False, f"length_mismatch (expected={len(exp)}, actual={len(act)})", float("inf"), None
    if len(exp) == 0:
        return True, "", 0.0, float("inf")

    worst_diff = 0.0
    worst_idx = -1
    sig_power = 0.0
    err_power = 0.0

    for i, (e, a) in enumerate(zip(exp, act)):
        if isinstance(e, str) or isinstance(a, str):
            if e != a:
                return False, f"special_float_at_{i} (expected={e!r}, actual={a!r})", float("inf"), None
            continue
        ef, af = float(e), float(a)
        d = abs(ef - af)
        if d > worst_diff:
            worst_diff = d
            worst_idx = i
        sig_power += ef * ef
        err_power += d * d

    if err_power == 0.0:
        snr_db = float("inf")
    elif sig_power == 0.0:
        snr_db = -float("inf") if worst_diff > max_abs_err else float("inf")
    else:
        snr_db = 10.0 * math.log10(sig_power / err_power)

    if worst_diff > max_abs_err:
        return (
            False,
            f"max_abs_exceeded at idx={worst_idx} (diff={worst_diff:.3e} > {max_abs_err:.3e}, snr={snr_db:.1f}dB)",
            worst_diff,
            snr_db if math.isfinite(snr_db) else None,
        )
    if sig_power > 1e-12 and snr_db < min_snr_db:
        return (
            False,
            f"snr_too_low (snr={snr_db:.2f}dB < {min_snr_db:.1f}dB, max_abs={worst_diff:.3e})",
            worst_diff,
            snr_db,
        )
    return True, "", worst_diff, snr_db if math.isfinite(snr_db) else None


def _compare_int_array(exp: list[Any], act: list[Any], max_abs_diff: int) -> tuple[bool, str, float]:
    if not isinstance(exp, list) or not isinstance(act, list):
        return False, "type_mismatch", float("inf")
    if len(exp) != len(act):
        return False, f"length_mismatch (expected={len(exp)}, actual={len(act)})", float("inf")
    worst = 0
    worst_idx = -1
    for i, (e, a) in enumerate(zip(exp, act)):
        d = abs(int(e) - int(a))
        if d > worst:
            worst = d
            worst_idx = i
    if worst > max_abs_diff:
        return False, f"int_diff_exceeded at idx={worst_idx} (diff={worst} > {max_abs_diff})", float(worst)
    return True, "", float(worst)


def compare_case(case: dict[str, Any], exp_row: dict[str, Any], act_row: dict[str, Any], tolerances: dict[str, Any]) -> CaseDiff:
    cid = str(case.get("id", "unknown"))
    op = str(case.get("op", "unknown"))
    edge_tag = str(case.get("edge_tag", "standard"))
    profile_name = str(case.get("tolerance", "exact"))
    profile = tolerances["profiles"][profile_name]
    kind = profile["kind"]

    if exp_row.get("ok") != act_row.get("ok"):
        return CaseDiff(
            case_id=cid,
            op=op,
            edge_tag=edge_tag,
            passed=False,
            profile=profile_name,
            failure_kind="ok_flag_mismatch",
            detail=f"expected ok={exp_row.get('ok')} ({exp_row.get('error')}), actual ok={act_row.get('ok')} ({act_row.get('error')})",
            expected_preview=exp_row,
            actual_preview=act_row,
        )
    if not exp_row.get("ok"):
        return CaseDiff(case_id=cid, op=op, edge_tag=edge_tag, passed=True, profile=profile_name)

    exp_val = exp_row.get("result")
    act_val = act_row.get("result")

    if kind == "exact":
        if exp_val == act_val:
            return CaseDiff(case_id=cid, op=op, edge_tag=edge_tag, passed=True, profile=profile_name)
        return CaseDiff(
            case_id=cid,
            op=op,
            edge_tag=edge_tag,
            passed=False,
            profile=profile_name,
            failure_kind="exact_mismatch",
            detail=f"expected={str(exp_val)[:120]} != actual={str(act_val)[:120]}",
            expected_preview=str(exp_val)[:120],
            actual_preview=str(act_val)[:120],
        )

    if kind == "float":
        abs_tol = float(profile["abs_tol"])
        rel_tol = float(profile["rel_tol"])
        if isinstance(exp_val, list) and isinstance(act_val, list):
            if len(exp_val) != len(act_val):
                return CaseDiff(
                    case_id=cid, op=op, edge_tag=edge_tag, passed=False, profile=profile_name,
                    failure_kind="length_mismatch",
                    detail=f"expected len={len(exp_val)}, actual len={len(act_val)}",
                )
            worst = 0.0
            for i, (e, a) in enumerate(zip(exp_val, act_val)):
                ok, reason, diff = _compare_scalar_float(e, a, abs_tol, rel_tol)
                if diff > worst:
                    worst = diff
                if not ok:
                    return CaseDiff(
                        case_id=cid, op=op, edge_tag=edge_tag, passed=False, profile=profile_name,
                        failure_kind=reason.split(" ")[0],
                        detail=f"idx={i}: {reason}",
                        max_abs_err=diff,
                    )
            return CaseDiff(case_id=cid, op=op, edge_tag=edge_tag, passed=True, profile=profile_name, max_abs_err=worst)
        ok, reason, diff = _compare_scalar_float(exp_val, act_val, abs_tol, rel_tol)
        return CaseDiff(
            case_id=cid,
            op=op,
            edge_tag=edge_tag,
            passed=ok,
            profile=profile_name,
            failure_kind="" if ok else reason.split(" ")[0],
            detail=reason,
            max_abs_err=diff,
        )

    if kind == "audio_f32":
        ok, reason, worst, snr = _compare_audio_f32(
            exp_val, act_val, float(profile["max_abs_err"]), float(profile["min_snr_db"])
        )
        return CaseDiff(
            case_id=cid,
            op=op,
            edge_tag=edge_tag,
            passed=ok,
            profile=profile_name,
            failure_kind="" if ok else reason.split(" ")[0],
            detail=reason,
            max_abs_err=worst,
            snr_db=snr,
        )

    if kind == "int_array":
        ok, reason, worst = _compare_int_array(exp_val, act_val, int(profile["max_abs_diff"]))
        return CaseDiff(
            case_id=cid,
            op=op,
            edge_tag=edge_tag,
            passed=ok,
            profile=profile_name,
            failure_kind="" if ok else reason.split(" ")[0],
            detail=reason,
            max_abs_err=worst,
        )

    raise ValueError(f"Unknown tolerance profile kind: {kind}")


def run_diff_suite(
    suite_name: str,
    cpp_cmd: list[str],
    rust_cmd: list[str],
    cases: list[dict[str, Any]],
    tolerances: dict[str, Any],
) -> DiffReport:
    cpp_results, cpp_ms = run_oracle_process(cpp_cmd, cases)
    rust_results, rust_ms = run_oracle_process(rust_cmd, cases)

    diffs: list[CaseDiff] = []
    passed = 0
    for case, exp_row, act_row in zip(cases, cpp_results, rust_results):
        d = compare_case(case, exp_row, act_row, tolerances)
        if d.passed:
            passed += 1
        else:
            diffs.append(d)

    grouped: dict[str, list[CaseDiff]] = defaultdict(list)
    for d in diffs:
        sig = f"{d.op} | {d.failure_kind} | {d.edge_tag}"
        grouped[sig].append(d)

    clusters: list[ClusterSummary] = []
    for sig, members in sorted(grouped.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        first = members[0]
        worst_err = max((m.max_abs_err for m in members if math.isfinite(m.max_abs_err)), default=0.0)
        snrs = [m.snr_db for m in members if m.snr_db is not None]
        worst_snr = min(snrs) if snrs else None
        clusters.append(
            ClusterSummary(
                signature=sig,
                count=len(members),
                op=first.op,
                failure_kind=first.failure_kind,
                edge_tag=first.edge_tag,
                sample_case_id=first.case_id,
                sample_detail=first.detail,
                worst_abs_err=worst_err,
                worst_snr_db=worst_snr,
            )
        )

    total = len(cases)
    failed = total - passed
    return DiffReport(
        suite_name=suite_name,
        total=total,
        passed=passed,
        failed=failed,
        pass_rate=(passed / total) if total else 1.0,
        cpp_elapsed_ms=cpp_ms,
        rust_elapsed_ms=rust_ms,
        clusters=clusters,
        failures=diffs,
    )


def format_report_text(report: DiffReport, max_clusters: int = 5) -> str:
    status = "PASS" if report.failed == 0 else "FAIL"
    lines = [
        f"[{status}] {report.suite_name}: {report.passed}/{report.total} passed ({report.pass_rate * 100:.2f}%)",
        f"       C++ oracle: {report.cpp_elapsed_ms:.1f} ms | Rust: {report.rust_elapsed_ms:.1f} ms",
    ]
    if report.clusters:
        lines.append(f"       Failure clusters ({len(report.clusters)} distinct root causes, showing top {min(max_clusters, len(report.clusters))}):")
        for c in report.clusters[:max_clusters]:
            snr_str = f", worst_snr={c.worst_snr_db:.1f}dB" if c.worst_snr_db is not None else ""
            lines.append(f"         - ({c.count}x) {c.signature}{snr_str}")
            lines.append(f"               example [{c.sample_case_id}]: {c.sample_detail}")
    return "\n".join(lines)
