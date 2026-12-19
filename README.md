# Audacity-RS

An open-source (GPLv3) Rust rewrite of **Audacity 3.7.9**—including its core audio engine, `.aup3` SQLite project compatibility, built-in effects, scriptable command bus, and a native desktop GUI (`egui`)—verified systematically against the original C++ Audacity 3.7.9 implementation.

## How We Prove Equivalence

Inspired by Anthropic's [*Migrating our Messages API to Rust*](https://www.anthropic.com/research/migrating-api-to-rust) and [`erkamyaman/rust-anything`](https://github.com/erkamyaman/rust-anything), **Old Audacity (C++ 3.7.9) serves as the answer key** across four verification layers:

1. **Library Differential Testing (`L1`):** Standalone C++ oracle binaries compiled directly from Audacity 3.7.9's `libraries/lib-*` run side-by-side against each Rust crate on public tests, hidden held-out tests, and seeded adversarial fuzzing.
2. **End-to-End Macro Parity (`L2`):** Identical multi-step editing commands run through both real Audacity 3.7.9 (`mod-script-pipe`) and Audacity-RS, comparing exported audio waveforms (SNR / max-abs error / sample count).
3. **`.aup3` Round-Trip Compatibility (`L3`):** Projects saved by Audacity-RS open cleanly in C++ Audacity 3.7.9 (and vice versa) with identical audio and metadata.
4. **Waveform Geometry & Headless GUI Verification (`L4`):** Exact waveform peak/RMS & ruler coordinate parity with Audacity's paint/viewport math, plus deterministic offscreen UI regression tests (`egui_kittest`).

## Quick Start

```bash
# Check overall progress across the rewrite checklist
./tools/harness.py status

# See which modules are unlocked and ready to port
./tools/harness.py next

# Build the C++ reference oracle for a unit and run public practice diffs
./tools/harness.py oracle-build audacity-math
./tools/harness.py diff audacity-math

# Run the immutable secret exam + anti-cheat + clippy + telemetry gate
./tools/harness.py gate audacity-math

# Benchmark C++ Audacity vs Rust
./tools/harness.py bench audacity-math

# Generate the live parity & benchmark report
./tools/harness.py report
```

## Live Parity Report

See [PARITY_REPORT.md](PARITY_REPORT.md) for current module pass rates (public vs. hidden held-out exams) and C++-vs-Rust benchmarks.

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`), matching upstream Audacity. See [LICENSE](LICENSE).
