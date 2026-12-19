# Autonomous Agent Operating Guide (`audacity-rust`)

This repository is designed for **autonomous, verification-gated porting** of Audacity 3.7.9 (C++) to Rust (`audacity-rust`), including its core audio engine, lossless `.aup3` SQLite support, built-in effects, scriptable command bus, and native `egui` desktop GUI.

## Golden Rules (Non-Negotiable)

1. **Old Audacity 3.7.9 is the answer key.** Every core library crate MUST be verified differentially against real C++ Audacity 3.7.9 (`reference/audacity` or `reference/bin/Audacity.app`).
2. **Never weaken the exam.** Do NOT modify `evals/` or `plan/tolerances.json` to make a failing Rust port pass. `evals/gate.py` enforces SHA-256 integrity over all immutable eval files.
3. **Write evals *before* implementing a new unit.** When starting a unit that does not yet have `oracle/shims/oracle_<unit>.cpp` or `evals/suites/<unit>.py`:
   - First build the C++ oracle shim compiling unmodified upstream C++ files from `reference/audacity/` (`-ffp-contract=off` for strict IEEE-754 reproducibility).
   - Write comprehensive `public_cases()`, `hidden_cases()`, `fuzz_cases(seed)`, and `benchmark_cases()` in `evals/suites/<unit>.py`.
   - Lock checksums with `./tools/harness.py lock-evals` and commit the eval suite in its own commit (`test(evals): ...`) **before** writing the Rust implementation.
4. **Zero cheats, zero warnings.** Crates must pass `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, the anti-cheat static scan, public practice tests, secret held-out tests, and fresh seeded adversarial fuzzing.
5. **Log war stories.** Whenever differential testing exposes a subtle Audacity C++ quirk, edge case, or UB, append a short entry to `telemetry/war-stories.md`.
6. **Keep commits clean and public-ready.** Make one logical commit per eval suite and one logical commit per verified unit. Never commit `reference/`, `target/`, `oracle/build/`, or local absolute paths.

## Step-by-Step Autonomous Loop

```bash
# 1. Inspect progress and unlocked units
./tools/harness.py status
./tools/harness.py next

# 2. Claim an unlocked unit (reads its C++ source list & acceptance rules)
./tools/harness.py claim <unit>

# 3. Build the C++ reference oracle (adding a builder in oracle/build_oracle.py if new)
./tools/harness.py oracle-build <unit>

# 4. Implement the Rust crate in crates/<unit> + its oracle binary
#    Iterate against public practice cases only:
./tools/harness.py diff <unit>

# 5. Run the immutable secret exam + anti-cheat + clippy + fuzz gate:
./tools/harness.py gate <unit>

# 6. Once GATE PASSED, run C++ vs Rust benchmarks and update the live report:
./tools/harness.py bench <unit>
./tools/harness.py report

# 7. Commit cleanly (manifest, crate, PARITY_REPORT.md, telemetry) and move to the next unlocked unit!
```

## Escalation Rule

If a unit fails `gate` more than `max_attempts` times (tracked in `plan/manifest.json`), **stop retrying blindly**:
1. Inspect the clustered root causes in the gate output.
2. Document the blocker in `telemetry/war-stories.md`.
3. Either split the unit into smaller sub-tasks or move to the next unlocked unit in `./tools/harness.py next`.
