//! Stereo reverberation effect ported from Audacity 3.7.9's `Reverb_libSoX.h`
//! (Jezar Wakefield Freeverb / libSoX filter topology).

use std::f64::consts::{LN_10, PI};

const COMB_LENGTHS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_LENGTHS: [usize; 4] = [225, 341, 441, 556];
const STEREO_ADJUST: f64 = 12.0;

#[inline]
fn db_to_lin_sox(x: f64) -> f64 {
    (x * LN_10 * 0.05).exp()
}

#[inline]
fn midi_to_freq_sox(n: f64) -> f64 {
    440.0 * 2.0_f64.powf((n - 69.0) / 12.0)
}

#[derive(Debug, Clone)]
struct DelayFilter {
    buffer: Vec<f32>,
    ptr: usize,
    store: f32,
}

impl DelayFilter {
    fn new(size: usize) -> Self {
        Self {
            buffer: vec![0.0_f32; size.max(1)],
            ptr: 0,
            store: 0.0,
        }
    }

    #[inline]
    fn advance(&mut self) {
        if self.ptr == 0 {
            self.ptr = self.buffer.len() - 1;
        } else {
            self.ptr -= 1;
        }
    }

    #[inline]
    fn comb_process(&mut self, input: f32, feedback: f32, hf_damping: f32) -> f32 {
        let output = self.buffer[self.ptr];
        self.store = output + (self.store - output) * hf_damping;
        self.buffer[self.ptr] = input + self.store * feedback;
        self.advance();
        output
    }

    #[inline]
    fn allpass_process(&mut self, input: f32) -> f32 {
        let output = self.buffer[self.ptr];
        self.buffer[self.ptr] = (f64::from(input) + f64::from(output) * 0.5) as f32;
        self.advance();
        output - input
    }
}

#[derive(Debug, Clone, Default)]
struct OnePole {
    b0: f64,
    b1: f64,
    a1: f64,
    i1: f64,
    o1: f64,
}

impl OnePole {
    #[inline]
    fn process(&mut self, i0: f32) -> f32 {
        let i0d = f64::from(i0);
        let o0 = (i0d * self.b0 + self.i1 * self.b1 - self.o1 * self.a1) as f32;
        self.i1 = i0d;
        self.o1 = f64::from(o0);
        o0
    }
}

#[derive(Debug, Clone)]
struct FilterArray {
    combs: Vec<DelayFilter>,
    allpasses: Vec<DelayFilter>,
    one_pole: [OnePole; 2],
}

impl FilterArray {
    fn new(rate: f64, scale: f64, mut offset: f64, fc_hp: f64, fc_lp: f64) -> Self {
        let r = rate * (1.0 / 44_100.0);
        let mut combs = Vec::with_capacity(COMB_LENGTHS.len());
        for &len in &COMB_LENGTHS {
            let sz = (scale * r * (len as f64 + STEREO_ADJUST * offset) + 0.5) as usize;
            combs.push(DelayFilter::new(sz));
            offset = -offset;
        }
        let mut allpasses = Vec::with_capacity(ALLPASS_LENGTHS.len());
        for &len in &ALLPASS_LENGTHS {
            let sz = (r * (len as f64 + STEREO_ADJUST * offset) + 0.5) as usize;
            allpasses.push(DelayFilter::new(sz));
            offset = -offset;
        }

        let mut hp = OnePole::default();
        hp.a1 = -(-2.0 * PI * fc_hp / rate).exp();
        hp.b0 = (1.0 - hp.a1) / 2.0;
        hp.b1 = -hp.b0;

        let mut lp = OnePole::default();
        lp.a1 = -(-2.0 * PI * fc_lp / rate).exp();
        lp.b0 = 1.0 + lp.a1;
        lp.b1 = 0.0;

        Self {
            combs,
            allpasses,
            one_pole: [hp, lp],
        }
    }

    fn process(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        feedback: f32,
        hf_damping: f32,
        gain: f32,
    ) {
        for (&inp, out_slot) in input.iter().zip(output.iter_mut()) {
            let mut out = 0.0_f32;
            for c in self.combs.iter_mut().rev() {
                out += c.comb_process(inp, feedback, hf_damping);
            }
            for ap in self.allpasses.iter_mut().rev() {
                out = ap.allpass_process(out);
            }
            out = self.one_pole[0].process(out);
            out = self.one_pole[1].process(out);
            *out_slot = out * gain;
        }
    }
}

/// Parameters for Audacity's built-in Reverb effect.
#[derive(Debug, Clone, Copy)]
pub struct ReverbParams {
    pub room_scale: f64,
    pub pre_delay_ms: f64,
    pub reverberance: f64,
    pub hf_damping: f64,
    pub tone_low: f64,
    pub tone_high: f64,
    pub wet_gain_db: f64,
    pub dry_gain_db: f64,
    pub stereo_depth: f64,
    pub wet_only: bool,
}

impl Default for ReverbParams {
    fn default() -> Self {
        Self {
            room_scale: 75.0,
            pre_delay_ms: 10.0,
            reverberance: 50.0,
            hf_damping: 50.0,
            tone_low: 100.0,
            tone_high: 100.0,
            wet_gain_db: -1.0,
            dry_gain_db: -1.0,
            stereo_depth: 100.0,
            wet_only: false,
        }
    }
}

/// Applies Audacity's libSoX reverb to a mono buffer, matching `Reverb_libSoX.h`.
pub fn apply_reverb_mono(input: &[f32], sample_rate: f64, params: &ReverbParams) -> Vec<f32> {
    let n = input.len();
    if n == 0 {
        return Vec::new();
    }

    let a = -1.0 / (1.0_f64 - 0.3).ln();
    let b = 100.0 / ((1.0_f64 - 0.98).ln() * a + 1.0);
    let feedback = (1.0 - ((params.reverberance - b) / (a * b)).exp()) as f32;
    let hf_damping = (params.hf_damping / 100.0 * 0.3 + 0.2) as f32;
    let gain = (db_to_lin_sox(params.wet_gain_db) * 0.015) as f32;

    let fc_hp = midi_to_freq_sox(72.0 - params.tone_low / 100.0 * 48.0);
    let fc_lp = midi_to_freq_sox(72.0 + params.tone_high / 100.0 * 48.0);
    let scale = params.room_scale / 100.0 * 0.9 + 0.1;

    let delay = (params.pre_delay_ms / 1000.0 * sample_rate + 0.5) as usize;
    let mut delayed = vec![0.0_f32; delay + n];
    delayed[delay..delay + n].copy_from_slice(input);

    let mut chan0 = FilterArray::new(sample_rate, scale, 0.0, fc_hp, fc_lp);
    let mut wet = vec![0.0_f32; n];
    chan0.process(&delayed[..n], &mut wet, feedback, hf_damping, gain);

    let dry_mult = if params.wet_only {
        0.0_f32
    } else {
        db_to_lin_sox(params.dry_gain_db) as f32
    };

    let mut out = vec![0.0_f32; n];
    for i in 0..n {
        out[i] = dry_mult * input[i] + wet[i];
    }
    out
}
