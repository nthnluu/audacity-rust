# Audacity 3.7.9 (C++) vs. Audacity-RS (Safe Rust) — Realistic CUJ Benchmarks

Measured on Apple Silicon macOS (median of 3 runs per CUJ, exact same audio/projects, with output parity verified on every run).

| Critical User Journey (CUJ) | Audacity 3.7.9 Time | Audacity-RS Time | Speedup | Audacity 3.7.9 Peak RAM | Audacity-RS Peak RAM | Memory Reduction | Output Parity (SNR) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Cold GUI Launch & Idle Footprint** | 16932 ms | 360 ms | **46.99x** | 202.2 MiB | 106.5 MiB | **1.90x** | Bundle: 97.3 → 11.1 MiB (8.8x) |
| **60s Stereo Podcast Mastering (HPF 24dB + LegacyCompressor + LoudnessNorm + Save)** | 1782 ms | 509 ms | **3.50x** | 358.3 MiB | 97.4 MiB | **3.68x** | 85.79 dB |
| **30s 2-Track Music Mix + Bass/Treble + Reverb (libSoX) + WAV/FLAC Export** | 2356 ms | 479 ms | **4.92x** | 364.9 MiB | 100.5 MiB | **3.63x** | 136.89 dB |
| **30s Voice Ducking (AutoDuck) + Shelf EQ + Save .aup3** | 1164 ms | 125 ms | **9.31x** | 216.2 MiB | 39.0 MiB | **5.54x** | 200.0 dB |
| **2-Minute Stereo .aup3 (~42 MB) Open -> Fade In/Out + Normalize -> Re-Save** | 1052 ms | 229 ms | **4.59x** | 221.7 MiB | 102.6 MiB | **2.16x** | 402.85 dB |
| **30s Spectral Parametric EQ + Change Speed (+25%) + Save .aup3** | 1013 ms | 694 ms | **1.46x** | 342.0 MiB | 30.2 MiB | **11.34x** | 30.36 dB |

> **Methodology note (transparency):** CUJ 1 compares full GUI launch & idle memory for both apps (`Audacity.app` vs `Audacity-RS.app`). CUJs 2–6 drive Real Audacity 3.7.9 via `mod-script-pipe` inside a warm GUI session (so startup cost is excluded, though wxWidgets UI repaints & SQLite journaling still run) against `audacity-rs --macro` (which pays full process launch + SQLite open/save on every run). Every CUJ verifies sample-level SNR between the two engines' `.aup3` outputs.
