# Audacity 3.7.9 (C++) vs. Audacity-RS (Safe Rust) — Realistic CUJ Benchmarks

Measured on Apple Silicon macOS (median of 3 runs per CUJ, exact same audio/projects, with output parity verified on every run).

| Critical User Journey (CUJ) | Audacity 3.7.9 Time | Audacity-RS Time | Speedup | Audacity 3.7.9 Peak RAM | Audacity-RS Peak RAM | Memory Reduction | Output Parity (SNR) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Cold GUI Launch & Idle Footprint** | 17063 ms | 1683 ms | **10.14x** | 196.9 MiB | 109.8 MiB | **1.79x** | Bundle: 97.3 → 11.1 MiB (8.8x) |
| **60s Stereo Podcast Mastering (HPF 24dB + LegacyCompressor + LoudnessNorm + Save)** | 1897 ms | 649 ms | **2.92x** | 220.0 MiB | 130.2 MiB | **1.69x** | 85.79 dB |
| **30s 2-Track Music Mix + Bass/Treble + Reverb (libSoX) + WAV/FLAC Export** | 3138 ms | 732 ms | **4.28x** | 217.9 MiB | 130.3 MiB | **1.67x** | 136.89 dB |
| **30s Voice Ducking (AutoDuck) + Shelf EQ + Save .aup3** | 712 ms | 207 ms | **3.44x** | 192.5 MiB | 57.2 MiB | **3.37x** | 200.0 dB |
| **2-Minute Stereo .aup3 (~42 MB) Open -> Fade In/Out + Normalize -> Re-Save** | 2124 ms | 730 ms | **2.91x** | 186.0 MiB | 259.2 MiB | **0.72x** | 402.85 dB |
| **30s Spectral Parametric EQ + Change Speed (+25%) + Save .aup3** | 1084 ms | 850 ms | **1.28x** | 185.9 MiB | 39.2 MiB | **4.74x** | 30.36 dB |

> **Methodology note (transparency):** CUJ 1 compares full GUI launch & idle memory for both apps (`Audacity.app` vs `Audacity-RS.app`). CUJs 2–6 drive Real Audacity 3.7.9 via `mod-script-pipe` inside a warm GUI session (so startup cost is excluded, though wxWidgets UI repaints & SQLite journaling still run) against `audacity-rs --macro` (which pays full process launch + SQLite open/save on every run). Every CUJ verifies sample-level SNR between the two engines' `.aup3` outputs.
