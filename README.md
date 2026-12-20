# Audacity-RS

An open-source (GPLv3) rewrite of **Audacity 3.7.9** in **100% safe Rust** (`0` `unsafe` blocks across **12 crates** / **10,601 lines of Rust**) — including its core DSP math, FFT & spectrum engine, lossless `.aup3` SQLite project compatibility, multi-track clip/envelope editor, mixer, audio codecs & real-time playback, built-in effects (including `Reverb_libSoX`), Audacity macro command bus, waveform/spectrogram renderer, and a native desktop GUI (`egui` / `eframe`) + CLI.

Every core library crate is **verified differentially against unmodified C++ Audacity 3.7.9** across **2,663 differential test cases** (`207` public practice, `536` secret held-out edge cases, `1,920` fresh-seeded adversarial fuzz cases) — **100.00% passing** — while running **1.6x to 6.7x faster** than C++ Audacity `-O2` on Apple Silicon.

## Launch the Native Desktop App

```bash
# Launch the native desktop GUI (macOS / Linux / Windows)
cargo run --release -p audacity-app

# Open an existing .aup3 project or WAV/FLAC/MP3/OGG file directly
cargo run --release -p audacity-app -- path/to/project.aup3

# Run an Audacity macro script headlessly and save .aup3 + export WAV
cargo run --release -p audacity-app -- --macro my_macro.txt --save out.aup3 --export mix.wav
```

> **macOS note:** If your machine defaults `xcrun` to a beta SDK, set `export SDKROOT="$(realpath /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk)"` before running `cargo`.

## Architecture (12/12 Verified Crates)

| Phase | Crate | Role | Differential Cases | C++ vs Rust Speedup |
| :--- | :--- | :--- | ---: | ---: |
| P1 | [`audacity-math`](crates/audacity-math) | Biquad filters, EBU-R128 loudness, matrix algebra, pitch, dithering, LSAR audio interpolation | 465 / 465 | **2.8x – 6.7x** |
| P1 | [`audacity-fft`](crates/audacity-fft) | `RealFFTf`, FFT/IFFT, window functions & derivatives, power spectrum, autocorrelation | 466 / 466 | **3.4x – 5.9x** |
| P1 | [`audacity-formats`](crates/audacity-formats) | Numeric timecode formatters, `FromChars`/`ToChars`, XML writer, URL codecs, Tags, UUID | 354 / 354 | **1.6x – 4.3x** |
| P1 | [`audacity-geometry`](crates/audacity-geometry) | `ZoomInfo` pixel-to-time mapping, `NumberScale` (Linear/Log/Mel/Bark/ERB/Period), `SelectedRegion` | 343 / 343 | **2.3x – 6.0x** |
| P2 | [`audacity-project`](crates/audacity-project) | Lossless `.aup3` SQLite reader/writer, `SqliteSampleBlock` 256/64k summaries, binary XML, `UndoManager` | 125 / 125 | **6.49x** |
| P2 | [`audacity-tracks`](crates/audacity-tracks) | `WaveTrack`, `WaveClip`, piecewise-linear & exponential `Envelope`, `LabelTrack` | 153 / 153 | **3.23x** |
| P2 | [`audacity-mixer`](crates/audacity-mixer) | Multi-track summing, 0 dB linear balance pan law, mute/solo routing, resampler, Mix & Render | 171 / 171 | **5.60x** |
| P2 | [`audacity-io`](crates/audacity-io) | RIFF/WAVE 16/24/32f encoder, Symphonia WAV/FLAC/MP3/OGG/AIFF decoder, `cpal` real-time playback, VU meters | 175 / 175 | **3.9x – 6.6x** |
| P3 | [`audacity-effects`](crates/audacity-effects) | `Reverb_libSoX`, Amplify, Normalize, Loudness Norm, Fade, Invert, Reverse, Repeat, Echo, Compressor, Limiter, Butterworth filters, Truncate Silence, Generators | 103 / 103 | **4.6x – 4.8x** |
| P4 | [`audacity-paint`](crates/audacity-paint) | Waveform min/max/RMS pixel-column summaries & STFT Roseus spectrogram tile renderer | 147 / 147 | **5.57x** |
| P4 | [`audacity-commands`](crates/audacity-commands) | Typed command bus, Audacity scripting macro parser, full session Undo/Redo, lossless `.aup3` save/load | 161 / 161 | **1.98x** |
| P4 | [`audacity-app`](crates/audacity-app) | Native desktop GUI (`egui` / `eframe`) with waveforms, spectrogram toggle, transport, VU meters, effect dialogs, Undo History, and headless GUI tests | Headless UI + `.aup3` E2E | — |

## How We Proved Equivalence

Inspired by Anthropic's [*Migrating our Messages API to Rust*](https://www.anthropic.com/research/migrating-api-to-rust) and [`erkamyaman/rust-anything`](https://github.com/erkamyaman/rust-anything), **original C++ Audacity 3.7.9 serves as the ground-truth answer key**:

1. **Unmodified C++ Oracles:** Standalone C++ oracle binaries compile directly against Audacity 3.7.9 (`-ffp-contract=off` for strict IEEE-754 reproducibility) and stream JSONL test cases side-by-side with each Rust crate.
2. **Split Exams + Adversarial Fuzzing:** Every gated module passes a public practice suite, a hidden held-out edge-case suite, and fresh seeded adversarial fuzzing — locked via SHA-256 checksums (`evals/checksums.json`) so tests cannot be weakened to make code pass.
3. **Anti-Cheat & Quality Gates:** `evals/gate.py` enforces eval SHA-256 integrity, static anti-cheat scanning (forbidding skipped tests, oracle shelling, or hardcoded lookup tables), `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.
4. **Honest GUI Verification:** Rather than comparing wxWidgets vs. `egui` pixels, we differentially verify all waveform/ruler/spectrogram math (`audacity-geometry`, `audacity-paint`), verify every editing action and `.aup3` file through the shared `audacity-commands` bus, and run deterministic headless `egui` rendering tests.

## Reproducing Differential Tests & Benchmarks

```bash
# 1. Fetch read-only Audacity 3.7.9 C++ reference sources (gitignored)
./tools/setup_reference.sh

# 2. Check progress across all 12 units
./tools/harness.py status

# 3. Compile any C++ reference oracle and run the full immutable gate
./tools/harness.py oracle-build audacity-math
./tools/harness.py gate audacity-math

# 4. Run C++ vs. Rust median benchmarks and refresh PARITY_REPORT.md
./tools/harness.py bench audacity-math --rounds 5
./tools/harness.py report
```

## Reports & War Stories

- **[PARITY_REPORT.md](PARITY_REPORT.md)** — Live verification matrix (12/12) and full C++ vs. Rust benchmark table.
- **[telemetry/war-stories.md](telemetry/war-stories.md)** — 8 real C++ Audacity 3.7.9 quirks and upstream bugs uncovered by our differential fuzzer (including `Uuid::GetHash()` hashing the constant seed instead of the UUID bytes, `FromChars.cpp:71` parsing `":"` as `10`, ARM64 FMA residuals in `Matrix::InvertMatrix`, and `NumberScale::hzToBark` 32-bit float promotion).
- **[telemetry/runs.jsonl](telemetry/runs.jsonl)** & **[telemetry/benchmarks.jsonl](telemetry/benchmarks.jsonl)** — Structured per-attempt verification and performance telemetry.

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`), matching upstream Audacity. See [LICENSE](LICENSE).
