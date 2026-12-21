# Audacity-RS

An open-source (GPLv3) **100% safe Rust** port of **Audacity 3.7.9** (`~25,000` LOC, **`0` `unsafe` blocks**, 12 workspace crates) — excluding Audacity Cloud/audio.com telemetry and third-party external plugin binaries — verified directly against unmodified C++ Audacity 3.7.9 source code and the real Audacity 3.7.9 desktop binary.

> **Honest Scope & Status:** Real Audacity 3.7.9 (excluding cloud/update code) is ~375,000 lines of C++. This repository implements **25,076 lines of safe Rust** across **12 / 12 verified crates**, with **111 / 143** tracked Audacity 3.7.9 subsystems & effects implemented (**52 / 143** strictly differential-verified against unmodified C++ or live Audacity 3.7.9, **59** implemented awaiting individual E2E oracles, **32** remaining long-tail items such as third-party VST3/AU/LV2 plugin hosting and full Nyquist Lisp runtime).

## Key Results at a Glance

- **12 / 12 crates verified** against unmodified upstream C++ (`-ffp-contract=off`) or the real Audacity 3.7.9 binary — **zero hand-written C++ mirror shims** (enforced by [`evals/gate.py`](evals/gate.py)).
- **48 / 48 live Real Audacity 3.7.9 E2E checks passing** ([`evals/real_audacity_suite.py`](evals/real_audacity_suite.py)), including **20 bit-for-bit (`0.00e+00`) matches**: lossless 2-way `.aup3` SQLite round-trips, `Bass & Treble`, `Phaser`, `Wahwah`, `Notch`, `High/Low-Pass 12/24 dB`, `Shelf Filter`, `Repeat`, `Truncate Silence`, `Stereo to Mono`, `Adjustable Fade`, `Legacy Limiter`, `Legacy Compressor` (RMS & Peak+Norm), `AutoDuck`, and `WAV Float32` I/O — plus `121–301 dB` SNR on `Reverb (libSoX)`, `Echo`, `Delay`, `Clip Fix`, `Crossfade Clips/Tracks`, `Spectral Edit` tools, `Loudness Normalization`, `WAV PCM16/24`, `AIFF`, and `FLAC 16/24-bit`.
- **1.5x–47x faster & 1.9x–11.3x less peak RAM** across all 6 realistic Critical User Journeys (CUJs), with an **8.8x smaller** macOS app bundle (**11.1 MiB** `.app` / **4.9 MiB** `.dmg` vs. **97.3 MiB** Audacity 3.7.9).
- **Copy-on-Write (`Arc`) 1 MiB Sample Blocks:** Mirrors Audacity 3.7.9's `Sequence`/`SampleBlock` design (`262,144`-sample blocks in [`crates/audacity-tracks/src/sequence.rs`](crates/audacity-tracks/src/sequence.rs)), making undo snapshots $O(\text{blocks})$ pointer copies and cutting peak RAM on a 2-minute stereo `.aup3` edit workflow from `259.2 MiB` down to `102.6 MiB`.
- **Audacity 3.7.9 UI Parity:** Native `egui`/`eframe` desktop GUI with verbatim Audacity 3.7.9 menus (**92/105** core menus, **27/27** bundled `.ny` effects, **4/4** verbatim status bar strings), Light/Dark themes, live `cpal` playback & microphone recording, split L/R Mixer Board, Multi-View Waveform + Spectrogram, Plot Spectrum, Preferences, and Retina side-by-side visual verification (**9/9/9/8** across 12 journeys via [`tools/visual_journey_harness.py`](tools/visual_journey_harness.py)).

---

## Realistic CUJ Benchmarks (Audacity 3.7.9 C++ vs. Audacity-RS)

Measured on Apple Silicon macOS via [`tools/bench_cujs.py`](tools/bench_cujs.py) (median of 3 runs per CUJ, exact same audio/projects, OS-measured peak RSS, with sample-level `.aup3` parity verified on every run). Full data in [`telemetry/cuj_benchmarks.md`](telemetry/cuj_benchmarks.md).

| Critical User Journey (CUJ) | Audacity 3.7.9 Time | Audacity-RS Time | Speedup | Audacity 3.7.9 Peak RAM | Audacity-RS Peak RAM | Memory Reduction | Output Parity (SNR) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **1. GUI Launch & Idle Footprint** | 16,932 ms | **360–1,683 ms\*** | **10.1x–47x** | 202.2 MiB | **106.5 MiB** | **1.90x** | Bundle: 97.3 → **11.1 MiB (8.8x)** |
| **2. 60s Stereo Podcast Mastering** *(HPF 24dB + LegacyCompressor + LoudnessNorm -16 LUFS + Save)* | 1,783 ms | **509 ms** | **3.50x** | 358.3 MiB | **97.4 MiB** | **3.68x** | `85.79 dB` |
| **3. 30s 2-Track Music Mix + Reverb + WAV/FLAC Export** | 2,356 ms | **479 ms** | **4.92x** | 364.9 MiB | **100.5 MiB** | **3.63x** | `136.89 dB` |
| **4. 30s Voice Ducking (`AutoDuck`) + Shelf EQ + Save** | 1,164 ms | **125 ms** | **9.31x** | 216.2 MiB | **39.0 MiB** | **5.54x** | **`200.0 dB` (`0.0`)** |
| **5. 2-Min Stereo `.aup3` (~42 MB) Round-Trip** *(Open → Fade In/Out + Normalize → Re-Save)* | 1,052 ms | **229 ms** | **4.59x** | 221.7 MiB | **102.6 MiB** | **2.16x** | **`402.85 dB`** |
| **6. 30s Spectral Parametric EQ + Change Speed (+25%)** | 1,013 ms | **694 ms** | **1.46x** | 342.0 MiB | **30.2 MiB** | **11.34x** | `30.36 dB`\*\* |

*\*CUJ 1 launch time: `1,683 ms` cold cache after fresh build; `360 ms` warm OS page cache (Audacity 3.7.9 stayed ~`16.9 s` in both). CUJs 2–6 drive Real Audacity 3.7.9 inside a warm GUI session via `mod-script-pipe` against fresh-process `audacity-rs --macro` invocations.*  
*\*\*CUJ 6 compares Audacity's SIMD `libsoxr` 64-tap Kaiser-sinc resampler against our scalar pure-Rust 16-tap Blackman-sinc resampler on a sharp-edged 30s sawtooth (`83.3 dB` on smooth sine waves).*

---

## How to Run Audacity-RS

### Prerequisites
- **Rust toolchain** (1.80+ via [rustup.rs](https://rustup.rs)) — no Python, Docker, C++ compiler, or existing Audacity install is needed to build and run the desktop app.
- **Linux audio/GUI libs** (Ubuntu/Debian only): `sudo apt install libasound2-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev`

### 1. Clone & Launch the Native Desktop GUI

```bash
git clone https://github.com/nthnluu/audacity-rust.git
cd audacity-rust

# Build and launch the standalone native desktop app (macOS / Linux / Windows)
cargo run --release -p audacity-app
```

### 2. Open an Existing Project or Audio File Directly

```bash
# Open a real Audacity 3.x .aup3 SQLite project or WAV / FLAC / AIFF / MP3 / OGG file
cargo run --release -p audacity-app -- path/to/project.aup3
cargo run --release -p audacity-app -- path/to/recording.wav
```

You can also drag-and-drop `.aup3`, `.wav`, `.flac`, `.aiff`, `.mp3`, or `.ogg` files straight onto the app window, or record live from your microphone via the **Record** button (`R`) and play back with **Space**.

### 3. Run Headless Batch Macros (CLI Mode)

```bash
# Execute an Audacity macro script headlessly, save a lossless .aup3 project, and export WAV
cargo run --release -p audacity-app -- \
  --macro my_macro.txt \
  --save output.aup3 \
  --export master.wav
```

### 4. Build & Launch a Standalone macOS `.app` Bundle

```bash
# Builds dist/Audacity-RS.app (~11.1 MiB standalone native bundle)
./tools/package_macos.sh

# Launch like any native macOS application
open dist/Audacity-RS.app
```

> **macOS troubleshooting:** If `xcrun` defaults to a beta Xcode SDK on your machine, run `export SDKROOT="$(realpath /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk)"` before running `cargo` or `./tools/package_macos.sh`.

---

## Crate Architecture & Verification Matrix

| Phase | Crate | Status | Oracle Authenticity | Rust LOC | Highlights |
| :--- | :--- | :--- | :--- | ---: | :--- |
| P1 | [`audacity-math`](crates/audacity-math) | **verified** | `upstream_cpp` | 1,688 | Biquad/Chebyshev IIR, EBU R128 loudness, triangular/shaped dither, LSAR interpolation, matrix inversion (**2.8x–6.7x** vs C++ `-O2`) |
| P1 | [`audacity-fft`](crates/audacity-fft) | **verified** | `upstream_cpp` | 1,005 | Real/complex FFT, power/autocorrelation spectra, Hann/Hamming/Blackman/Gaussian windows (**3.4x–5.9x** vs C++ `-O2`) |
| P1 | [`audacity-formats`](crates/audacity-formats) | **verified** | `upstream_cpp` | 743 | UUID, XML writer/escaping, URL encoding, tag metadata (**1.6x–4.3x** vs C++ `-O2`) |
| P1 | [`audacity-geometry`](crates/audacity-geometry) | **verified** | `upstream_cpp` | 672 | `ZoomInfo`, `SelectedRegion`, Linear/Log/Mel/Bark/ERB/Period `NumberScale` (**2.3x–6.0x** vs C++ `-O2`) |
| P2 | [`audacity-project`](crates/audacity-project) | **verified** | `real_audacity_app` | 901 | Lossless `.aup3` SQLite + Audacity binary XML encoder/decoder, branching `UndoManager` (`0.00` bit-exact 2-way round-trip) |
| P2 | [`audacity-tracks`](crates/audacity-tracks) | **verified** | `real_audacity_app` | 1,384 | CoW `Arc` 1 MiB `SampleSequence`, `WaveClip`, `WaveTrack`, `Envelope`, `LabelTrack`, `TimeTrack`, `NoteTrack` (SMF MIDI) |
| P2 | [`audacity-mixer`](crates/audacity-mixer) | **verified** | `real_audacity_app` | 201 | Multi-track stereo mixer with Audacity pan/gain law, mute/solo, and resampling (`298–299 dB` SNR vs 3.7.9) |
| P2 | [`audacity-io`](crates/audacity-io) | **verified** | `real_audacity_app` | 1,413 | `WAV` (PCM16/24/Float32), `AIFF`, `FLAC` (16/24-bit), Symphonia decode (`MP3`/`OGG`/`AAC`), live `cpal` playback & recording, peak/RMS VU meters |
| P3 | [`audacity-effects`](crates/audacity-effects) | **verified** | `real_audacity_app` | 3,339 | 45+ built-in & stock effects/generators (`Reverb_libSoX`, `LegacyCompressor`, `AutoDuck`, `LoudnessNorm`, `Bass/Treble`, `Phaser`, `Wahwah`, `ClipFix`, `SpectralEdit*`, `ChangeSpeed/Pitch/Tempo`, `NoiseReduction`, etc.) |
| P4 | [`audacity-commands`](crates/audacity-commands) | **verified** | `real_audacity_app` | 3,372 | Typed command bus, Audacity macro parser, real-time non-destructive effect rack, CoW session undo/redo, `.aup3` I/O |
| P4 | [`audacity-paint`](crates/audacity-paint) | **verified** | `upstream_cpp` | 264 | Waveform min/max/RMS column renderer & spectrogram tile rasterizer |
| P4 | [`audacity-app`](crates/audacity-app) | **verified** | `real_audacity_app` | 9,858 | Standalone `egui`/`eframe` desktop GUI matching Audacity 3.7.9 layout, themes, menus, shortcuts, dialogs, Mixer Board, and Plot Spectrum |

See **[PARITY_REPORT.md](PARITY_REPORT.md)** and **[plan/port_manifest.json](plan/port_manifest.json)** for full item-by-item tracking across all 143 Audacity 3.7.9 components.

---

## Verification Methodology (Zero Fake Oracles)

Inspired by Anthropic's [*Migrating our Messages API to Rust*](https://www.anthropic.com/research/migrating-api-to-rust) and [`erkamyaman/rust-anything`](https://github.com/erkamyaman/rust-anything):

1. **Real Oracle Authenticity Gate ([`evals/gate.py`](evals/gate.py)):** Every crate marked `verified` MUST compile unmodified upstream C++ files from `reference/audacity/` (`-ffp-contract=off`) OR execute directly against the real Audacity 3.7.9 binary (`oracle/e2e/real_audacity_oracle.py`). Hand-written C++ mirror shims are rejected automatically.
2. **Immutable Split Exams + Seeded Fuzzing:** Public practice tests, hidden held-out edge-case tests, and fresh seeded adversarial fuzzers locked with SHA-256 checksums (`evals/checksums.json`).
3. **48-Check Live Real Audacity 3.7.9 E2E Suite ([`evals/real_audacity_suite.py`](evals/real_audacity_suite.py)):** Drives real `Audacity.app` over `mod-script-pipe` in an isolated portable profile and compares `.aup3` / `WAV` / `FLAC` / `AIFF` outputs sample-for-sample against `audacity-rs`.
4. **Programmatic UI Spec Audit & Retina Visual Judge:** [`tools/audit_ui_spec.py`](tools/audit_ui_spec.py) parses upstream C++ menus/effects against `audacity-app`, and [`tools/visual_journey_harness.py`](tools/visual_journey_harness.py) renders 12 Retina `2560×1600` journeys for side-by-side visual scoring.

## Reproducing Verification & Benchmarks

```bash
# 1. Fetch read-only Audacity 3.7.9 C++ reference sources (gitignored)
./tools/setup_reference.sh

# 2. Check crate verification status & 143-item inventory
./tools/harness.py status

# 3. Run the immutable differential + clippy + anti-cheat gate on an upstream-C++ crate
./tools/harness.py oracle-build audacity-math
./tools/harness.py gate audacity-math

# 4. Run all 48 live Real Audacity 3.7.9 E2E parity checks
python3 evals/real_audacity_suite.py

# 5. Run the 6-CUJ latency & peak RSS benchmark suite vs. Real Audacity 3.7.9
python3 tools/bench_cujs.py

# 6. Run the programmatic C++ UI menu/string spec audit
python3 tools/audit_ui_spec.py

# 7. Refresh PARITY_REPORT.md
./tools/harness.py report
```

## War Stories & Reports

- **[telemetry/war-stories.md](telemetry/war-stories.md)** — **15 real C++ Audacity 3.7.9 quirks, upstream bugs, and porting lessons** exposed by differential fuzzing and CUJ benchmarking (including `Uuid::GetHash()` hashing a constant instead of UUID bytes, `FromChars.cpp:71` parsing `":"` as `10`, Nyquist's pre-warped Butterworth Q tables, `AutoDuck` control-track zero-padding, and fixing our own `259 MiB → 102 MiB` undo memory regression with CoW `Arc` blocks).
- **[telemetry/cuj_benchmarks.md](telemetry/cuj_benchmarks.md)** — Full 6-CUJ latency, peak RSS, and output parity table.
- **[PARITY_REPORT.md](PARITY_REPORT.md)** — Crate verification matrix and real upstream C++ vs. Rust microbenchmarks.

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`), matching upstream Audacity. See [LICENSE](LICENSE).
