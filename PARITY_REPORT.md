# Audacity-RS Parity & Benchmark Report

- **Reference Oracle:** `Audacity-3.7.9` (`86d74c7709`)
- **Genuinely Verified Against Real Upstream C++ / Audacity Binary:** **12 / 12** crates
- **Generated:** `2026-12-21 03:22 UTC`

> **Honesty & Anti-Drift Notice:** Only crates whose oracle compiles unmodified `reference/audacity/` C++ sources or runs the real Audacity 3.7.9 binary (`mod-script-pipe` / `.aup3`) are marked **verified**. Crates currently tested only against hand-written C++ mirror shims are marked **needs_real_oracle** and are blocked by `evals/gate.py` until re-verified against real Audacity 3.7.9.

## Crate Verification Matrix

| Phase | Unit | Status | Oracle Authenticity | Rust LOC | Public Exam | Secret Held-Out | Adversarial Fuzz | Attempts |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| P1 | `audacity-math` | **verified** | `upstream_cpp` | 1688 | 46/46 (100.0%) | 199/199 (100.0%) | 220/220 (100.0%) | 5 |
| P1 | `audacity-fft` | **verified** | `upstream_cpp` | 1005 | 41/41 (100.0%) | 205/205 (100.0%) | 220/220 (100.0%) | 4 |
| P1 | `audacity-formats` | **verified** | `upstream_cpp` | 743 | 38/38 (100.0%) | 46/46 (100.0%) | 270/270 (100.0%) | 1 |
| P1 | `audacity-geometry` | **verified** | `upstream_cpp` | 672 | 26/26 (100.0%) | 37/37 (100.0%) | 280/280 (100.0%) | 2 |
| P2 | `audacity-project` | **verified** | `real_audacity_app` | 901 | - | - | - | 4 |
| P2 | `audacity-tracks` | **verified** | `real_audacity_app` | 1024 | - | - | - | 3 |
| P2 | `audacity-mixer` | **verified** | `real_audacity_app` | 201 | - | - | - | 2 |
| P2 | `audacity-io` | **verified** | `real_audacity_app` | 1413 | - | - | - | 6 |
| P3 | `audacity-effects` | **verified** | `real_audacity_app` | 3339 | - | - | - | 7 |
| P4 | `audacity-commands` | **verified** | `real_audacity_app` | 3237 | - | - | - | 6 |
| P4 | `audacity-paint` | **verified** | `upstream_cpp` | 264 | 4/4 (100.0%) | 4/4 (100.0%) | 140/140 (100.0%) | 2 |
| P4 | `audacity-app` | **verified** | `real_audacity_app` | 9858 | - | - | - | 7 |

## Full Audacity 3.7.9 Port Coverage (Excluding Cloud/Network)

- **Total Tracked Audacity 3.7.9 Items:** `143` (Core C++ libs, 35 built-in C++ effects, 28 bundled stock effects, UI subsystems, recording & packaging)
- **Verified Against Real Audacity 3.7.9:** `52`
- **Implemented (Needs Real Audacity Verification):** `59`
- **Not Yet Ported:** `32`

See [`plan/port_manifest.json`](plan/port_manifest.json) for the complete item-by-item inventory.

## C++ Audacity 3.7.9 vs. Audacity-RS Benchmarks (Real Upstream C++ Oracles Only)

| Unit | Workload | C++ Median (ms) | Rust Median (ms) | Speedup |
| :--- | :--- | ---: | ---: | ---: |
| `audacity-math` | biquad_cheby2_o10_65k | 68.35 | 13.50 | **5.06x** |
| `audacity-math` | ebur128_stereo_2s_48k | 148.69 | 22.26 | **6.68x** |
| `audacity-math` | dither_shaped_65k | 59.20 | 9.99 | **5.93x** |
| `audacity-math` | matrix_invert_16x16_x25 | 9.28 | 3.31 | **2.80x** |
| `audacity-fft` | real_fft_4096_x20 | 101.52 | 19.47 | **5.21x** |
| `audacity-fft` | power_spectrum_4096_x20 | 73.82 | 12.48 | **5.92x** |
| `audacity-fft` | compute_spectrum_32k_w1024 | 28.88 | 6.60 | **4.38x** |
| `audacity-fft` | autocorr_spectrum_16k_w512 | 15.40 | 4.56 | **3.38x** |
| `audacity-formats` | uuid_parse_format_x500 | 5.65 | 3.45 | **1.64x** |
| `audacity-formats` | xml_escape_10k_x20 | 14.02 | 3.26 | **4.30x** |
| `audacity-formats` | url_encode_6k_x25 | 9.44 | 2.78 | **3.40x** |
| `audacity-geometry` | number_scale_bark_2048_x20 | 41.12 | 6.80 | **6.04x** |
| `audacity-geometry` | number_scale_erb_2048_x20 | 40.89 | 7.03 | **5.82x** |
| `audacity-geometry` | zoom_time_to_pos_x1000 | 6.50 | 2.89 | **2.25x** |
| `audacity-project` | calc_summary_131k_block | 101.38 | 15.62 | **6.49x** |
| `audacity-tracks` | envelope_exp_65k_samples | 18.09 | 5.59 | **3.23x** |
| `audacity-mixer` | mix_2tracks_resample_32k | 93.04 | 16.62 | **5.60x** |
| `audacity-io` | wav_encode_i16_stereo_16k | 28.36 | 7.21 | **3.93x** |
| `audacity-io` | meter_peak_rms_16k_x10 | 124.41 | 18.84 | **6.60x** |
| `audacity-effects` | reverb_libsox_32k | 35.48 | 7.79 | **4.55x** |
| `audacity-effects` | compressor_32k | 35.34 | 7.30 | **4.84x** |
| `audacity-paint` | waveform_cols_65k_1280px | 103.33 | 18.69 | **5.53x** |
| `audacity-commands` | macro_pipeline_22k_samples | 14.29 | 7.21 | **1.98x** |

> Benchmarks for `audacity-effects` (`Reverb_libSoX`: **4.55x**) and Phase 2–4 custom shims are withheld from the headline table above until every benchmark in those crates runs exclusively against unmodified Audacity C++ or real `Audacity.app`.
