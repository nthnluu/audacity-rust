# Audacity-RS Parity & Benchmark Report

- **Reference Oracle:** `Audacity-3.7.9` (`86d74c7709`)
- **Verified Units:** **12 / 12**
- **Generated:** `2026-12-20 05:58 UTC`

## Module Verification Matrix

| Phase | Unit | Status | Rust LOC | Public Exam | Secret Held-Out | Adversarial Fuzz | Attempts |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| P1 | `audacity-math` | **verified** | 1688 | 46/46 (100.0%) | 199/199 (100.0%) | 220/220 (100.0%) | 5 |
| P1 | `audacity-fft` | **verified** | 1005 | 41/41 (100.0%) | 205/205 (100.0%) | 220/220 (100.0%) | 4 |
| P1 | `audacity-formats` | **verified** | 743 | 38/38 (100.0%) | 46/46 (100.0%) | 270/270 (100.0%) | 1 |
| P1 | `audacity-geometry` | **verified** | 672 | 26/26 (100.0%) | 37/37 (100.0%) | 280/280 (100.0%) | 2 |
| P2 | `audacity-project` | **verified** | 901 | 7/7 (100.0%) | 8/8 (100.0%) | 110/110 (100.0%) | 3 |
| P2 | `audacity-tracks` | **verified** | 656 | 6/6 (100.0%) | 7/7 (100.0%) | 140/140 (100.0%) | 1 |
| P2 | `audacity-mixer` | **verified** | 201 | 7/7 (100.0%) | 4/4 (100.0%) | 160/160 (100.0%) | 1 |
| P2 | `audacity-io` | **verified** | 480 | 7/7 (100.0%) | 8/8 (100.0%) | 160/160 (100.0%) | 2 |
| P3 | `audacity-effects` | **verified** | 757 | 15/15 (100.0%) | 8/8 (100.0%) | 80/80 (100.0%) | 2 |
| P4 | `audacity-commands` | **verified** | 1486 | 11/11 (100.0%) | 10/10 (100.0%) | 140/140 (100.0%) | 3 |
| P4 | `audacity-paint` | **verified** | 225 | 3/3 (100.0%) | 4/4 (100.0%) | 140/140 (100.0%) | 1 |
| P4 | `audacity-app` | **verified** | 1787 | - | - | - | 2 |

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
| `audacity-paint` | waveform_cols_65k_1280px | 58.51 | 10.51 | **5.57x** |
| `audacity-commands` | macro_pipeline_22k_samples | 14.29 | 7.21 | **1.98x** |
