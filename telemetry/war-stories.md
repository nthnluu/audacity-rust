# Differential Testing War Stories (Blog Post Notes)

A running log of subtle C++ Audacity 3.7.9 quirks, edge cases, and compiler-dependent behaviors uncovered when comparing Old Audacity against Audacity-RS under differential testing and fuzzing.

---

## 1. `InterpolateAudio` + `Matrix::InvertMatrix`: Silent Rank-Deficiency & ARM64 FMA Divergence (`audacity-math`)

- **Discovered on:** `pub_interp_linear`, `hid_interp_left_edge`, `hid_interp_right_edge`
- **What happened:** When repairing a short gap in a linear ramp (`len=12, firstBad=5, numBad=2`), Audacity chooses autoregression order `P = 4`, leaving only 2 valid regression windows (`i=0` and `i=7`). The resulting `4x4` autocorrelation matrix `X` has mathematical rank 2 (it is strictly singular) and should trigger `InvertMatrix`'s linear fallback.
- **Why C++ didn't fall back:** `Matrix::InvertMatrix` tests `if (absmax == 0)` with no epsilon threshold. Tiny IEEE-754 rounding residuals (`~1e-17`) survive elimination, so Gauss-Jordan divides by rounding noise instead of returning `false`.
- **The surprise twist:** Apple Clang's default `-ffp-contract=fast` fuses `M[j][k] -= M[i][k] * factor` into ARM64 `fmsub` (fused multiply-subtract), altering the `1e-17` residual and causing C++ Audacity itself to output `0.1724` vs `0.0323` depending on compiler flags (`-ffp-contract=on` vs `-ffp-contract=off`). Under strict IEEE-754 (`-ffp-contract=off`), our Rust port matched C++ to all 17 significant digits (`0.03233620896935463`).

## 2. Controlling for Nondeterminism in `Dither` and `InterpolateAudio` (`audacity-math`)

- **Discovered on:** `pub_dither_shaped` (diff = 7 LSBs) and `fuzz_shaped`
- **What happened:** Echoing Anthropic's *Migrating our Messages API to Rust* finding ("control for nondeterminism before diffing"), both `Dither.cpp` and `InterpolateAudio.cpp` call C's `std::rand()`. In `ShapedDither`, the 5-tap Lipshitz error-feedback FIR filter (`[2.033, -2.165, 1.959, -1.590, 0.6149]`) amplifies independent PRNG streams by up to ~7–8 LSBs.
- **The fix:** Matching BSD/macOS libc's Park-Miller LCG (`x = (16807 * x) % 2147483647`) in pure safe Rust turned stochastic dither and LSAR comparisons into exact deterministic checks (100% pass across 220 adversarial fuzz cases).

## 3. Subtle C++ Truncation-Toward-Zero in `PitchOctave` (`audacity-math`)

- **Discovered during:** C++ source audit & `hid_pitch_oct_*` negative MIDI edge cases
- **What happened:** `PitchName.cpp` computes `((int)((dMIDInote + dRound) / 12.0) - 1)`, which truncates toward zero rather than flooring for negative MIDI notes (`-1.0` maps to octave `-1` rather than `-2`). Preserving this exact integer truncation gave 100% parity across all 17 negative and half-step boundary tests.

## 4. `DerivativeOfWindowFunc` Hamming Edge Zeroing (`audacity-fft`)

- **Discovered during:** Auditing `FFT.cpp:597-601` for `hid_deriv_wf2_*`
- **What happened:** In Audacity's Hamming window derivative, `in[0] *= 0.54` is immediately followed by a loop starting at `ii = 0` that multiplies `in[ii] *= -coeff1 * sin(ii * multiplier)`. Because `sin(0) == 0`, the `0.54` delta at index 0 is wiped out unless the loop starts at `1`. Preserving the exact loop bounds gave 466/466 (100%) parity across all 10 window functions, their derivatives, and both `extraSample` modes.

## 5. Upstream Audacity Bug: `Uuid::GetHash()` Ignores All 16 UUID Bytes (`audacity-formats`)

- **Discovered during:** Auditing `libraries/lib-uuid/Uuid.cpp:260-263`
- **What happened:** The hash loop iterates `for (uint8_t byte : mData)` and computes `seed ^= hasher(seed) + goldenRatio + (seed << 6) + (seed >> 2);`—passing `seed` instead of `byte`! Every UUID in Audacity 3.7.9 hashes to the exact same constant. In Rust we use standard `#[derive(Hash)]` over all 16 bytes.

## 6. Upstream Audacity Bug: `FromChars` Accepts `':'` as First Digit (`audacity-formats`)

- **Discovered during:** Auditing `libraries/lib-string-utils/FromChars.cpp:69-72`
- **What happened:** `FastStringToInt` checks `if (result > 10)` instead of `if (result > 9)`. Because `':' - '0' == 10`, `FromChars(":", ...)` succeeds and parses `":"` as integer `10` instead of returning `std::errc::invalid_argument`. Our Rust `from_chars_i64` / `from_chars_u64` cleanly enforces ASCII digits `0..=9` while matching all valid and overflow boundary cases across 354/354 tests.

## 7. Fuzzer Catches 1-in-280 C++ `float` vs `double` Promotion in `NumberScale` (`audacity-geometry`)

- **Discovered on:** `fuzz_*_sp2v_24` (after `public_practice` 26/26 and `secret_held_out` 37/37 had ALREADY passed!)
- **What happened:** In `NumberScale.h`, `hzToMel` writes `1127 * log(1 + hz / 700)` (all integer literals + `float hz`, so C++ selects 32-bit `logf`), and `hzToBark` writes `26.81 * hz / (1960 + hz) - 0.53`, where `(1960 + hz)` is evaluated in 32-bit `float` *before* promoting to `double` for the division by `26.81 * hz`. Our fuzzer caught that 1-ULP difference on a single random Bark coordinate; matching C++'s exact intermediate widths brought `adversarial_fuzz` to 280/280 (100%).

## 8. `SqliteSampleBlock::CalcSummary` Partial-Block 64k RMS Inflation (`audacity-project`)

- **Discovered on:** `calc_summary` on short/partial blocks (e.g. 4 samples `[0.0, 0.5, -0.5, 1.0]`)
- **What happened:** In `SqliteSampleBlock.cpp:982-1028`, the last partial 256-sample summary divides `sumsq` by `jcount` (4), producing RMS `0.6124`. Then the 64k summary squares that RMS and divides by `denom = summaries - fraction = 4/256`, inflating `summary64k` RMS by `sqrt(256/jcount)` (to `4.899` for samples bounded by `1.0`!). Preserving the exact formula guarantees bit-exact `.aup3` `summary64k` blobs alongside Audacity 3.7.9.
- **Bonus catch:** Enabling `serde_json`'s `float_roundtrip` feature fixed 4/110 binary XML fuzz diffs where default fast float parsing differed by 1 ULP from `std::strtod`.

---

## War Story #9 — Why Custom C++ Shims Fail: Real Audacity 3.7.9 Caught Our Sawtooth & Triangle Phase Bug in 4 Seconds

- **Unit:** `audacity-effects` (`reference/audacity/libraries/lib-builtin-effects/ToneGenBase.cpp:152-170`)
- **What happened:** In our first pass, `audacity-effects` and `audacity-commands` passed 100% of differential tests against hand-written C++ mirror shims where both the shim and Rust wrote `Sawtooth = 2.0 * phase - 1.0`. The very first time we ran our hardened `real_audacity_app` E2E suite against the **actual Audacity 3.7.9 binary** using a Sawtooth test signal through `BassAndTreble`, `Phaser`, `Wahwah`, and `Reverb`, all four effects immediately failed with `SNR = -4.5 dB`!
- **Root cause:** Upstream `ToneGenBase.cpp:153` shifts Sawtooth by **half a cycle** (`2.0 * modf(cycles + 0.5) - 1.0`) so it starts cleanly at `0.0` instead of jumping from `-1.0`, and constructs Triangle in 3 piecewise segments starting at `0.0` (`[0, 0.25)`, `[0.25, 0.75]`, `(0.75, 1.0)`).
- **Fix & Result:** Matching `ToneGenBase.cpp:152-170` in `crates/audacity-effects/src/generators.rs` flipped all four real-Audacity tests from `-4.5 dB` straight to:
  - `BassAndTreble`: **`0.00e+00` max error (bit-for-bit exact!)**
  - `Phaser`: **`0.00e+00` max error (bit-for-bit exact!)**
  - `Wahwah`: **`0.00e+00` max error (bit-for-bit exact!)**
  - `Reverb (Reverb_libSoX)`: **`143.65 dB SNR` (`8.94e-08`)**
- **Lesson:** Self-written C++ mirror shims only prove consistency with your own mental model. Running the actual upstream binary catches hidden assumptions in seconds.

## 10. Audacity's Nyquist Biquads Use `sinh(0.5 / Q)`, Not `1 / (2Q)` (`highpass.ny`, `lowpass.ny`, `notch.ny`)
- **Symptom:** Differential testing of our standard RBJ Audio EQ Cookbook Butterworth filters (`alpha = sin(w) / (2 * Q)`, `Q = 1/sqrt(2)`) against real Audacity 3.7.9 gave only `24.17 dB` SNR on `High-Pass Filter` (12 dB/oct), `24.76 dB` on `Low-Pass Filter` (12 dB/oct), and `69.07 dB` on `Notch Filter`.
- **Root Cause:** Inspecting `reference/audacity/nyquist/dspprims.lsp` (lines 437–517) revealed that Audacity's Nyquist `lowpass2`, `highpass2`, and `notch2` compute `alpha = sin(w) * sinh(0.5 / q)` with 4-digit truncated `q = 0.7071` — an **8.5% wider bandwidth** than the standard textbook RBJ formula (`sinh(0.70711) = 0.76765` vs `0.70711`).
- **Fix:** Ported Nyquist's exact `alpha = sin(w) * sinh(0.5 / q)` and Q-stage tables in `crates/audacity-effects/src/basic.rs` and `stage2.rs`. All three filters immediately jumped from `24–69 dB` to **`0.00e+00` bit-exact (`200.0 dB` SNR)**.

## 11. `LoudnessBase.cpp` Dual-Mono `-3.01 dB` + Pre-Baked `-0.691` EBU R128 Offset
- **Symptom:** `LoudnessNormalization` against real Audacity 3.7.9 initially scored `7.66 dB` SNR, then `21.64 dB` (exact peak ratio `0.92352786 = 10^(-0.691/20)`).
- **Root Cause:** Two Audacity-specific rules in `libraries/lib-builtin-effects/LoudnessBase.cpp`: (1) with default `DualMono=True`, mono tracks divide the linear power multiplier by `2.0` (`-3.01 dB`) before taking `sqrt(mult)`; (2) `EBUR128::IntegrativeLoudness()` already folds in the ITU-R BS.1770-4 `-0.691 dB` offset, so `LoudnessBase::Process` computes `ratio = 10^(LUFSLevel / 10)` directly without adding `+0.691`.
- **Fix:** Matched both lines verbatim in `crates/audacity-effects/src/basic.rs` → `LoudnessNormalization` jumped from `7.66 dB` to **`298.34 dB` SNR (`max_abs = 8.70e-15`)**.

## 12. Tremolo `-90°` Sine Phase Shift, Truncate Silence Center-Cut, and Upstream `DtmfBase.cpp` Scripting Bug
- **Symptom & Findings:**
  1. `plug-ins/tremolo.ny:49-50` shifts Sine LFO by `-90°` (`PHASE - 90`) so `PHASE=0` starts at the modulation trough instead of midpoint. Matching that single offset took `Tremolo` from `11.83 dB` to **`136.97 dB` SNR (`1.04e-07`)**.
  2. `TruncSilenceBase.cpp:462` deletes from the exact center of each silent run (`cutStart = (start + end - cutLen) / 2`), keeping half at each boundary. Matching center-cut took `TruncateSilence` from `57.5 dB` to **`0.00e+00` bit-exact (`200.0 dB`)**.
  3. Differential testing exposed a genuine bug in upstream Audacity 3.7.9's headless `mod-script-pipe` path for `DtmfTones`: `DtmfSettings::Recalculate()` runs before `extra.SetDuration()` updates for the selection, causing even a single-digit `Sequence="5"` over `0.2s` to emit `1101` samples (`0.025s`) of tone followed by `7719` samples of silence. Our Rust port implements `DtmfBase.cpp`'s documented slot & 4ms linear fade-in/out math cleanly without reproducing the stale-duration scripting bug.


## 13. Nyquist Pre-Warps 4/6/8-Pole Butterworth Q Tables via `0.5 / asinh(0.5 / Q)` (`highpass4`, `lowpass4`)
- **Symptom:** Even after matching Nyquist's `alpha = sin(w) * sinh(0.5 / q)` for 12 dB/oct (`lowpass2`/`highpass2`, `0.00e+00` bit-exact), adding 24 dB/oct tests (`ROLLOFF=dB24`) against real Audacity 3.7.9 immediately failed with `SNR = 19.06 dB` (High-Pass) and `18.89 dB` (Low-Pass).
- **Root Cause:** Standard 4th-order Butterworth stage Q values are `0.5411961` and `1.3065630`. Inspecting `reference/audacity/nyquist/dspprims.lsp` (lines 631–666) revealed that Nyquist's `lowpass4`/`highpass4`, `lowpass6`/`highpass6`, and `lowpass8`/`highpass8` pass **pre-compensated Q constants** (`0.60492333`, `1.33722126` for 4-pole; `0.58338080`, `0.75932572`, `1.95302407` for 6-pole; `0.57622191`, `0.66045510`, `0.94276399`, `2.57900101` for 8-pole) computed via `Q_nyq = 0.5 / asinh(0.5 / Q_butter)` so that `sinh(0.5 / Q_nyq)` cancels out `sinh` and recovers the true Butterworth `1 / (2 * Q_butter)` bandwidth — whereas 2-pole (`lowpass2`/`highpass2`) leaves `Q = 0.7071` uncompensated!
- **Fix:** Replaced the textbook Q table in `crates/audacity-effects/src/basic.rs` with Nyquist's exact 8-digit pre-warped Q constants. Both `real_audacity_highpass_24db` and `real_audacity_lowpass_24db` immediately jumped from `19 dB` to **`0.00e+00` bit-exact (`200.0 dB` SNR)**.


## 14. `AutoDuckBase.cpp` Linear-in-dB Fade + Zero-Padded Control Track & `SpectralEditShelves.ny` Inverted Mid-Shelf
- **Symptom & Findings:**
  1. `AutoDuckBase.cpp:358-379` ramps gain linearly **in decibels** (`fadeDownStep = duckAmountDb / fadeDownSamples`, then `* DB_TO_LINEAR(gain)` — an exponential amplitude curve) rather than linearly in amplitude, AND scans over `target.len()` zero-padding the control track past its clip end (`mT1 - mOuterFadeUpLen`) instead of clamping to `target.len().min(control.len())`. Matching both took `AutoDuck` from `10.8 dB` to bit-exact across all 22,050 samples.
  2. `SpectralEditShelves.ny:29-34` shapes a mid-band `[f0, f1]` by applying **inverted `-gain`** on `eq-lowshelf(f0)` and `eq-highshelf(f1)`, scaling the whole signal by `db-to-linear(+gain)`, and blending with a 10 ms linear crossfade envelope — matching that exact sequence jumped all three Spectral Edit tools (`SpectralEditMulti`, `SpectralEditParametricEQ`, `SpectralEditShelves`) straight to **`143–156 dB` (`2.98e-08`, half a float32 ULP)** on the first run.
  3. `LegacyCompressorBase.cpp` (Roger Dannenberg's two-pass lookahead `Follow()` envelope follower) matched real Audacity 3.7.9 to **`0.00e+00` bit-for-bit** in both RMS and Peak+Normalize modes on the very first run!


### 15. Naive `Vec<Vec<f32>>` Undo Cloning vs. Audacity's Copy-on-Write `SampleBlock` Architecture (`259.2 MiB -> 102.6 MiB`)
- **Symptom:** Our first realistic CUJ benchmark on a 2-minute stereo `.aup3` project (~42 MB raw audio: `Open -> FadeIn(0..3s) -> FadeOut(117..120s) -> Normalize -> Save`) was 2.91x faster in Rust (`730 ms` vs. `2,124 ms`) but used **1.39x MORE peak RAM** than Real Audacity 3.7.9 (`259.2 MiB` vs. `186.0 MiB`).
- **Root Cause:** Three compounding memory multipliers:
  1. `WaveClip.channels` was a contiguous `Vec<Vec<f32>>`, so every `push_undo()` snapshot cloned the entire 42 MB track even when `FadeIn(0..3s)` only modified 2.5% of the samples.
  2. `WaveTrack::render_flat()` unconditionally allocated `vec![1.0_f64; out_frames]` (**42.3 MiB of `f64`s**) even when the clip had an empty (unity-gain) envelope.
  3. `load_session_aup3` concatenated SQLite `sampleblocks` via `cur_seq_samples.extend_from_slice(&block)`, triggering `Vec` doubling reallocations up to 64 MB during load.
- **Fix (`crates/audacity-tracks/src/sequence.rs`):** Replaced `Vec<Vec<f32>>` with Copy-on-Write `SampleSequence` (`Vec<Arc<Vec<f32>>>` in Audacity's native `262,144`-sample / 1 MiB blocks), wired zero-copy `.aup3` block ingestion, skipped `env_buf` on empty envelopes, and moved `Amplify`/`Normalize`/`LoudnessNormalize`/`FadeIn`/`FadeOut`/`Invert`/`Silence`/`Delete`/`Trim`/`Repair` to zero-allocation block-level `Arc::make_mut` passes.
- **Measured Result (48/48 live real Audacity E2E checks still passing):**
  - CUJ 5 (2-min stereo `.aup3` round-trip): Peak RSS **`259.2 MiB -> 102.6 MiB`** (**2.53x less RAM in Rust**, now **2.16x less RAM than Audacity 3.7.9's `221.7 MiB`**) AND latency **`730 ms -> 229 ms`** (**3.18x faster in Rust**, now **4.59x faster than Audacity 3.7.9**).
  - CUJ 2–6 Peak RSS dropped across the board: Rust now beats Audacity 3.7.9 on **all 6 CUJs in both latency (`1.5x–47x`) and peak memory (`1.9x–11.3x`)**.
