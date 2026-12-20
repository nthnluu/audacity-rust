# Audacity-RS Parity & Benchmark Report

- **Reference Oracle:** `Audacity-3.7.9` (`86d74c7709`)
- **Verified Units:** **2 / 12**
- **Generated:** `2026-12-20 03:04 UTC`

## Module Verification Matrix

| Phase | Unit | Status | Rust LOC | Public Exam | Secret Held-Out | Adversarial Fuzz | Attempts |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| P1 | `audacity-math` | **verified** | 1688 | 46/46 (100.0%) | 199/199 (100.0%) | 220/220 (100.0%) | 5 |
| P1 | `audacity-fft` | **verified** | 1005 | 41/41 (100.0%) | 205/205 (100.0%) | 220/220 (100.0%) | 4 |
| P1 | `audacity-formats` | **pending** | - | - | - | - | 0 |
| P1 | `audacity-geometry` | **pending** | - | - | - | - | 0 |
| P2 | `audacity-project` | **pending** | - | - | - | - | 0 |
| P2 | `audacity-tracks` | **pending** | - | - | - | - | 0 |
| P2 | `audacity-mixer` | **pending** | - | - | - | - | 0 |
| P2 | `audacity-io` | **pending** | - | - | - | - | 0 |
| P3 | `audacity-effects` | **pending** | - | - | - | - | 0 |
| P4 | `audacity-commands` | **pending** | - | - | - | - | 0 |
| P4 | `audacity-paint` | **pending** | - | - | - | - | 0 |
| P4 | `audacity-app` | **pending** | - | - | - | - | 0 |

## C++ Audacity 3.7.9 vs. Audacity-RS Benchmarks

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
