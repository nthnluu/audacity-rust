#!/usr/bin/env bash
set -euo pipefail

# Agent-agnostic autonomous porting loop for audacity-rust.
#
# Usage:
#   ./tools/autoloop.sh --dry-run                 # Print the next unit & exact agent prompt
#   AGENT_CMD="claude -p" ./tools/autoloop.sh     # Run unattended with Claude Code CLI
#   AGENT_CMD="codex exec" ./tools/autoloop.sh    # Run unattended with Codex CLI
#
# In Antigravity, you can also run `/goal` or `/teamwork` directly with the prompt printed by `--dry-run`.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DRY_RUN=0
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN=1
fi

MAX_LOOPS="${MAX_LOOPS:-20}"

next_unit() {
  python3 - <<'PY'
import json
from pathlib import Path
m = json.loads(Path("plan/manifest.json").read_text())
st = {u["id"]: u["status"] for u in m["units"]}
for u in m["units"]:
    if u["status"] != "verified" and u["attempts"] < u["max_attempts"]:
        if all(st.get(d) == "verified" for d in u["depends_on"]):
            print(u["id"])
            break
PY
}

build_prompt() {
  local unit="$1"
  cat <<EOF
Read AGENTS.md and run \`./tools/harness.py claim ${unit}\`.
Port \`${unit}\` from Audacity 3.7.9 (\`reference/audacity\`) into \`crates/${unit}\`:
1. If \`oracle/shims/oracle_${unit//-/_}.cpp\` or \`evals/suites/${unit//-/_}.py\` does not yet exist, build the C++ reference oracle against unmodified \`reference/audacity\` sources (\`-ffp-contract=off\`), write public + hidden held-out + adversarial fuzz + benchmark suites, run \`./tools/harness.py lock-evals\`, and commit the evals first (\`test(evals): add evaluation suite for ${unit}\`).
2. Implement clean, idiomatic, safe Rust in \`crates/${unit}\` with unit tests and its JSONL oracle binary.
3. Iterate with \`./tools/harness.py diff ${unit}\` until public practice tests are 100% green.
4. Run \`./tools/harness.py gate ${unit}\` until the immutable secret exam, adversarial fuzzer, anti-cheat scan, rustfmt, and clippy all pass (do NOT modify \`evals/\` or \`plan/tolerances.json\`).
5. Run \`./tools/harness.py bench ${unit}\` and \`./tools/harness.py report\`, log any subtle C++ quirks in \`telemetry/war-stories.md\`, and create a clean commit for \`${unit}\`.
EOF
}

for ((i = 1; i <= MAX_LOOPS; i++)); do
  UNIT="$(next_unit)"
  if [[ -z "$UNIT" ]]; then
    echo "No more unlocked units under max_attempts. Run ./tools/harness.py status."
    exit 0
  fi

  PROMPT="$(build_prompt "$UNIT")"
  echo "=== [autoloop $i/$MAX_LOOPS] Next unlocked unit: $UNIT ==="

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo ""
    echo "$PROMPT"
    echo ""
    exit 0
  fi

  if [[ -z "${AGENT_CMD:-}" ]]; then
    echo "Set AGENT_CMD (e.g. AGENT_CMD='claude -p' ./tools/autoloop.sh) or run with --dry-run."
    exit 2
  fi

  # shellcheck disable=SC2086
  $AGENT_CMD "$PROMPT"

  # Independent verification check after agent turn
  if ./tools/harness.py gate "$UNIT"; then
    echo "[autoloop] Unit $UNIT verified!"
  else
    echo "[autoloop] Unit $UNIT did not pass gate yet; continuing loop..."
  fi
done
