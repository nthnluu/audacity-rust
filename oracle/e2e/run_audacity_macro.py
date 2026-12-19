#!/usr/bin/env python3
"""
End-to-End Audacity 3.7.9 Driver (L2 Macro Parity & L3 .aup3 Inspection).

Drives real Audacity 3.7.9 via its built-in mod-script-pipe named pipes and inspects
.aup3 SQLite project files so we can compare real Audacity sessions against Audacity-RS.
"""

from __future__ import annotations

import json
import os
import sqlite3
import sys
from pathlib import Path
from typing import Any


def get_pipe_paths() -> tuple[Path, Path]:
    uid = os.getuid()
    return (
        Path(f"/tmp/audacity_script_pipe.to.{uid}"),
        Path(f"/tmp/audacity_script_pipe.from.{uid}"),
    )


def send_audacity_command(command: str) -> str:
    to_path, from_path = get_pipe_paths()
    if not to_path.exists() or not from_path.exists():
        raise RuntimeError(
            f"Audacity mod-script-pipe not active ({to_path}). "
            "Launch reference/bin/Audacity.app with mod-script-pipe enabled in Preferences -> Modules."
        )
    with to_path.open("w") as to_pipe:
        to_pipe.write(command + "\n")
        to_pipe.flush()
    lines: list[str] = []
    with from_path.open("r") as from_pipe:
        for line in from_pipe:
            lines.append(line.rstrip("\n"))
            if line.strip() == "":
                break
    return "\n".join(lines)


def inspect_aup3(path: Path) -> dict[str, Any]:
    """Read key structural metadata from an Audacity .aup3 SQLite project file."""
    conn = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        cur = conn.cursor()
        tables = [r[0] for r in cur.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")]
        block_stats = None
        if "sampleblocks" in tables:
            row = cur.execute(
                "SELECT COUNT(*), COALESCE(SUM(LENGTH(samples)), 0), MIN(sampleformat), MAX(sampleformat) FROM sampleblocks"
            ).fetchone()
            block_stats = {
                "block_count": row[0],
                "total_sample_bytes": row[1],
                "min_sample_format": row[2],
                "max_sample_format": row[3],
            }
        project_doc_bytes = 0
        if "project" in tables:
            row = cur.execute("SELECT COALESCE(SUM(LENGTH(doc)), 0) FROM project").fetchone()
            project_doc_bytes = row[0]
        return {
            "path": str(path),
            "tables": tables,
            "project_doc_bytes": project_doc_bytes,
            "sampleblocks": block_stats,
        }
    finally:
        conn.close()


if __name__ == "__main__":
    if len(sys.argv) >= 3 and sys.argv[1] == "inspect-aup3":
        print(json.dumps(inspect_aup3(Path(sys.argv[2])), indent=2))
    elif len(sys.argv) >= 3 and sys.argv[1] == "pipe":
        print(send_audacity_command(" ".join(sys.argv[2:])))
    else:
        print("Usage:")
        print("  oracle/e2e/run_audacity_macro.py inspect-aup3 <file.aup3>")
        print("  oracle/e2e/run_audacity_macro.py pipe <AudacityCommand>")
