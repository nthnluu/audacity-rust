//! Real-time non-destructive per-track and master effect chains (`lib-realtime-effects`).
//!
//! Slots are evaluated non-destructively during playback mixing and Mix & Render without
//! modifying the underlying `WaveClip` samples.

use audacity_effects::{
    apply_reverb_mono, bass_and_treble, butterworth_filter, compressor, distortion, limiter,
    noise_gate, notch_filter, phaser, tremolo, wahwah, BassTrebleParams, CompressorParams,
    DistortionParams, PhaserParams, ReverbParams, WahwahParams,
};

/// A single non-destructive real-time effect variant in a track or master effect chain.
#[derive(Debug, Clone)]
pub enum RealtimeEffectKind {
    BassAndTreble(BassTrebleParams),
    HighPass {
        cutoff_hz: f64,
        order: usize,
    },
    LowPass {
        cutoff_hz: f64,
        order: usize,
    },
    Notch {
        freq_hz: f64,
        q: f64,
    },
    Compressor(CompressorParams),
    Limiter {
        limit_db: f64,
    },
    Reverb(ReverbParams),
    Distortion(DistortionParams),
    Phaser(PhaserParams),
    Wahwah(WahwahParams),
    Tremolo {
        freq_hz: f64,
        wetness_pct: f64,
    },
    NoiseGate {
        threshold_db: f64,
        level_reduction_db: f64,
    },
}

impl RealtimeEffectKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::BassAndTreble(_) => "Bass and Treble",
            Self::HighPass { .. } => "High-Pass Filter",
            Self::LowPass { .. } => "Low-Pass Filter",
            Self::Notch { .. } => "Notch Filter",
            Self::Compressor(_) => "Compressor",
            Self::Limiter { .. } => "Limiter",
            Self::Reverb(_) => "Reverb",
            Self::Distortion(_) => "Distortion",
            Self::Phaser(_) => "Phaser",
            Self::Wahwah(_) => "Wahwah",
            Self::Tremolo { .. } => "Tremolo",
            Self::NoiseGate { .. } => "Noise Gate",
        }
    }

    /// Processes a single audio channel buffer non-destructively.
    pub fn process_channel(&self, samples: &[f32], sample_rate: f64) -> Vec<f32> {
        if samples.is_empty() {
            return Vec::new();
        }
        match self {
            Self::BassAndTreble(p) => bass_and_treble(samples, sample_rate, p),
            Self::HighPass { cutoff_hz, order } => {
                butterworth_filter(samples, sample_rate, *cutoff_hz, *order, true)
            }
            Self::LowPass { cutoff_hz, order } => {
                butterworth_filter(samples, sample_rate, *cutoff_hz, *order, false)
            }
            Self::Notch { freq_hz, q } => notch_filter(samples, sample_rate, *freq_hz, *q),
            Self::Compressor(p) => compressor(samples, sample_rate, p),
            Self::Limiter { limit_db } => limiter(samples, sample_rate, *limit_db),
            Self::Reverb(p) => apply_reverb_mono(samples, sample_rate, p),
            Self::Distortion(p) => distortion(samples, p),
            Self::Phaser(p) => phaser(samples, sample_rate, p, false),
            Self::Wahwah(p) => wahwah(samples, sample_rate, p, false),
            Self::Tremolo {
                freq_hz,
                wetness_pct,
            } => tremolo(samples, sample_rate, *freq_hz, *wetness_pct, 0.0),
            Self::NoiseGate {
                threshold_db,
                level_reduction_db,
            } => noise_gate(
                samples,
                sample_rate,
                *threshold_db,
                *level_reduction_db,
                10.0,
                50.0,
                100.0,
            ),
        }
    }
}

/// One toggleable slot inside a track's real-time effect rack.
#[derive(Debug, Clone)]
pub struct RealtimeEffectSlot {
    pub enabled: bool,
    pub expanded: bool,
    pub kind: RealtimeEffectKind,
}

impl RealtimeEffectSlot {
    pub fn new(kind: RealtimeEffectKind) -> Self {
        Self {
            enabled: true,
            expanded: true,
            kind,
        }
    }
}

/// Applies an ordered list of enabled `RealtimeEffectSlot`s to channel-planar audio.
pub fn apply_realtime_chain(
    channels: &mut [Vec<f32>],
    sample_rate: f64,
    slots: &[RealtimeEffectSlot],
) {
    for slot in slots {
        if !slot.enabled {
            continue;
        }
        for ch in channels.iter_mut() {
            *ch = slot.kind.process_channel(ch, sample_rate);
        }
    }
}
