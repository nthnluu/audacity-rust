//! VU Peak & RMS audio metering matching Audacity's `MeterPanel`.

/// Snapshot of linear and decibel peak/RMS levels for a single audio buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterReading {
    pub peak: f32,
    pub rms: f32,
    pub peak_db: f64,
    pub rms_db: f64,
}

/// Computes peak and RMS levels (linear & dBFS, floored at `-200 dB` for silence).
pub fn measure_peak_rms(samples: &[f32]) -> MeterReading {
    let mut peak = 0.0_f32;
    let mut sumsq = 0.0_f64;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        let sf = f64::from(s);
        sumsq += sf * sf;
    }
    let rms = if samples.is_empty() {
        0.0
    } else {
        (sumsq / (samples.len() as f64)).sqrt() as f32
    };
    let peak_db = if peak > 1e-10 {
        20.0 * f64::from(peak).log10()
    } else {
        -200.0
    };
    let rms_db = if rms > 1e-10 {
        20.0 * f64::from(rms).log10()
    } else {
        -200.0
    };
    MeterReading {
        peak,
        rms,
        peak_db,
        rms_db,
    }
}
