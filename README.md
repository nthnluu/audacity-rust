# Audacity-RS

An open-source (GPLv3) **work-in-progress port** of **Audacity 3.7.9** (excluding Audacity Cloud/audio.com and third-party external plugin binaries) to **100% safe Rust** (`0` `unsafe` blocks), built with strict differential verification against real C++ Audacity 3.7.9.

> **Transparency Note (Honest Scope):** Real Audacity 3.7.9 (excluding cloud/update code) is ~375,000 lines of C++. This repository currently implements **~13,000 lines of safe Rust** across 12 workspace crates:
> - **9 of 12 crates are genuinely verified against real Audacity 3.7.9** (zero fake C++ shims!):
>   - **4 core crates + `Reverb_libSoX`** verified against unmodified C++ Audacity 3.7.9 source code (`1,628+` differential public/hidden/fuzz cases, **1.6x–6.7x faster** than C++ `-O2`).
>   - **5 engine & effects crates (`project`, `tracks`, `mixer`, `effects`, `commands`)** verified directly against the **real Audacity 3.7.9 binary** (`evals/real_audacity_suite.py`): **0.00 bit-exact 2-way `.aup3` round-trips**, **0.00 bit-exact Bass & Treble, Phaser, Wahwah, and Stereo Mix & Render**, **143.65 dB SNR on `Reverb_libSoX`**, and **211–291 dB SNR** across fades, amplify, invert, silence, reverse, and normalize.
> - **3 crates** (`io` codecs, `paint`, `app` UI) are in active Stage 2/3 parity work toward the full [`plan/port_manifest.json`](plan/port_manifest.json) inventory (**143** real Audacity libraries, 35 built-in C++ effects, 28 stock bundled effects, live recording, and UI subsystems).

## Launch the Desktop App (WIP)

```bash
# Launch the native desktop GUI (macOS / Linux / Windows — no Docker/Python needed!)
cargo run --release -p audacity-app

# Open an existing .aup3 project or WAV/FLAC/MP3/OGG file directly
cargo run --release -p audacity-app -- path/to/project.aup3

# Run an Audacity macro script headlessly and save .aup3 + export WAV
cargo run --release -p audacity-app -- --macro my_macro.txt --save out.aup3 --export mix.wav
```

> **macOS note:** If `xcrun` defaults to a beta SDK, run `export SDKROOT="$(realpath /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk)"` before `cargo`.

## Current Verification Status

| Phase | Crate | Status | Oracle Authenticity | Real C++ Speedup |
| :--- | :--- | :--- | :--- | ---: |
| P1 | [`audacity-math`](crates/audacity-math) | **verified** | `upstream_cpp` (unmodified `lib-math/*.cpp`) | **2.8x – 6.7x** |
| P1 | [`audacity-fft`](crates/audacity-fft) | **verified** | `upstream_cpp` (unmodified `lib-fft/*.cpp`) | **3.4x – 5.9x** |
| P1 | [`audacity-formats`](crates/audacity-formats) | **verified** | `upstream_cpp` (unmodified `lib-uuid`, `lib-string-utils`) | **1.6x – 4.3x** |
| P1 | [`audacity-geometry`](crates/audacity-geometry) | **verified** | `upstream_cpp` (unmodified `ZoomInfo.cpp`, `NumberScale.h`, `SelectedRegion.h`) | **2.3x – 6.0x** |
| P2 | [`audacity-project`](crates/audacity-project) | **verified** | `real_audacity_app` (0.00 bit-exact 2-way `.aup3` round-trip in real Audacity 3.7.9) | — |
| P2 | [`audacity-tracks`](crates/audacity-tracks) | **verified** | `real_audacity_app` (211–291 dB SNR vs real Audacity 3.7.9) | — |
| P2 | [`audacity-mixer`](crates/audacity-mixer) | **verified** | `real_audacity_app` (0.00 bit-exact stereo pan/gain mix vs real Audacity 3.7.9) | — |
| P2 | [`audacity-io`](crates/audacity-io) | `needs_real_oracle` | WAV/Symphonia codecs + live `cpal` playback & microphone recording; awaiting real Audacity WAV/FLAC/MP3 oracle | — |
| P3 | [`audacity-effects`](crates/audacity-effects) | **verified** | `real_audacity_app` (0.00 bit-exact Bass & Treble / Phaser / Wahwah, 143.65 dB Reverb vs real Audacity 3.7.9) | — |
| P4 | [`audacity-commands`](crates/audacity-commands) | **verified** | `real_audacity_app` (end-to-end macro & `.aup3` parity vs real Audacity 3.7.9) | — |
| P4 | [`audacity-paint`](crates/audacity-paint) | `needs_real_oracle` | Awaiting real upstream paint verification | — |
| P4 | [`audacity-app`](crates/audacity-app) | `needs_real_oracle` | Native `egui`/`eframe` GUI (Audacity light theme, live playback/recording VU meters, live recording waveform, Audio Setup, Plot Spectrum, drag-and-drop) | — |

See **[PARITY_REPORT.md](PARITY_REPORT.md)** and **[plan/port_manifest.json](plan/port_manifest.json)** (`24 / 143` real subsystems/effects verified so far) for full item-by-item tracking.

## Verification Methodology (Zero Fake Oracles)

Inspired by Anthropic's [*Migrating our Messages API to Rust*](https://www.anthropic.com/research/migrating-api-to-rust) and [`erkamyaman/rust-anything`](https://github.com/erkamyaman/rust-anything):

1. **Real Oracle Authenticity Gate (`evals/gate.py`):** Every unit marked `verified` MUST either compile unmodified upstream C++ files from `reference/audacity/` (`-ffp-contract=off`) OR execute against the real Audacity 3.7.9 binary (`oracle/e2e/real_audacity_oracle.py`). Hand-written C++ mirror shims are rejected by `gate.py`.
2. **Immutable Split Exams + Adversarial Fuzzing:** Public practice suites, hidden held-out edge-case suites, and fresh seeded fuzzers locked via SHA-256 (`evals/checksums.json`).
3. **Headless Cloud / Local Verification Lab:** End users only ever install the standalone native Rust binary, while contributors/CI can run the invisible Linux + `Xvfb` + Audacity 3.7.9 verification lab via [`docker/Dockerfile.oracle`](docker/Dockerfile.oracle) or [`tools/cloud_bootstrap.sh`](tools/cloud_bootstrap.sh).

## Reproducing Verification & Benchmarks

```bash
# 1. Fetch read-only Audacity 3.7.9 C++ reference sources (gitignored)
./tools/setup_reference.sh

# 2. Check honest crate status & full 143-item port inventory
./tools/harness.py status

# 3. Run the immutable gate on a verified upstream-C++ unit
./tools/harness.py oracle-build audacity-math
./tools/harness.py gate audacity-math

# 4. Probe real Audacity 3.7.9 mod-script-pipe (isolated config, never touches user settings)
python3 oracle/e2e/real_audacity_oracle.py probe

# 5. Refresh PARITY_REPORT.md
./tools/harness.py report
```

## War Stories & Telemetry

- **[telemetry/war-stories.md](telemetry/war-stories.md)** — 8 real C++ Audacity 3.7.9 quirks and upstream bugs uncovered by our differential fuzzer (including `Uuid::GetHash()` hashing a constant instead of UUID bytes, `FromChars.cpp:71` parsing `":"` as `10`, ARM64 FMA residuals in `Matrix::InvertMatrix`, and `NumberScale::hzToBark` 32-bit float promotion).
- **[PARITY_REPORT.md](PARITY_REPORT.md)** — Live verification matrix & real upstream C++ vs. Rust benchmark table.

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`), matching upstream Audacity. See [LICENSE](LICENSE).
