//! Dynamic range Compressor and Limiter.

/// Parameters for dynamic range compression.
#[derive(Debug, Clone, Copy)]
pub struct CompressorParams {
    pub threshold_db: f64,
    pub ratio: f64,
    pub attack_sec: f64,
    pub release_sec: f64,
    pub makeup_db: f64,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            threshold_db: -12.0,
            ratio: 4.0,
            attack_sec: 0.005,
            release_sec: 0.05,
            makeup_db: 0.0,
        }
    }
}

/// Applies feed-forward peak-envelope compression to `samples`.
pub fn compressor(samples: &[f32], sample_rate: f64, params: &CompressorParams) -> Vec<f32> {
    let att_coeff = (-1.0 / (params.attack_sec * sample_rate).max(1.0)).exp();
    let rel_coeff = (-1.0 / (params.release_sec * sample_rate).max(1.0)).exp();
    let makeup = 10.0_f64.powf(params.makeup_db / 20.0);

    let mut env = 0.0_f64;
    let mut out = vec![0.0_f32; samples.len()];
    for (dst, &s) in out.iter_mut().zip(samples.iter()) {
        let level = f64::from(s).abs();
        if level > env {
            env = att_coeff * env + (1.0 - att_coeff) * level;
        } else {
            env = rel_coeff * env + (1.0 - rel_coeff) * level;
        }
        let env_db = if env > 1e-12 {
            20.0 * env.log10()
        } else {
            -240.0
        };
        let gain_red_db = if env_db > params.threshold_db {
            (env_db - params.threshold_db) * (1.0 - 1.0 / params.ratio)
        } else {
            0.0
        };
        let g = 10.0_f64.powf(-gain_red_db / 20.0) * makeup;
        *dst = (f64::from(s) * g) as f32;
    }
    out
}

/// Brickwall soft/hard limiter built atop `compressor` with fast attack and high ratio.
pub fn limiter(samples: &[f32], sample_rate: f64, limit_db: f64) -> Vec<f32> {
    compressor(
        samples,
        sample_rate,
        &CompressorParams {
            threshold_db: limit_db,
            ratio: 20.0,
            attack_sec: 0.0005,
            release_sec: 0.02,
            makeup_db: 0.0,
        },
    )
}

/// Legacy Limiter Hard Clip mode (`plug-ins/legacy-limiter.ny`: `(clip *track* thresh-lin)`).
pub fn legacy_limiter_hard_clip(samples: &[f32], thresh_db: f64) -> Vec<f32> {
    let thresh = 10.0_f64.powf(thresh_db / 20.0) as f32;
    samples.iter().map(|&s| s.clamp(-thresh, thresh)).collect()
}
