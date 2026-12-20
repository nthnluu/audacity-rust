//! Audacity `.aup3` SampleBlock summary calculation (`summary256`, `summary64k`, `summin`,
//! `summax`, `sumrms`) and little-endian sample blob encoding/decoding.
//!
//! Ported from `libraries/lib-project-file-io/SqliteSampleBlock.cpp`.

use audacity_math::{i16_to_f32, i24_to_f32, SampleFormat};

/// Precomputed multi-scale min/max/RMS summary blobs stored alongside every `.aup3` sample block.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockSummary {
    pub sum_min: f32,
    pub sum_max: f32,
    pub sum_rms: f32,
    pub summary256: Vec<f32>,
    pub summary64k: Vec<f32>,
}

/// Computes `summin`, `summax`, `sumrms`, `summary256`, and `summary64k` matching
/// `SqliteSampleBlock::CalcSummary`.
pub fn calc_summary(samples: &[f32]) -> BlockSummary {
    const FIELDS: usize = 3;
    let sample_count = samples.len();
    if sample_count == 0 {
        return BlockSummary {
            sum_min: 0.0,
            sum_max: 0.0,
            sum_rms: 0.0,
            summary256: Vec::new(),
            summary64k: Vec::new(),
        };
    }

    let frames64k = sample_count.div_ceil(65_536);
    let frames256 = frames64k * 256;
    let mut summary256 = vec![0.0_f32; frames256 * FIELDS];
    let mut summary64k = vec![0.0_f32; frames64k * FIELDS];

    let sum_len_256 = sample_count.div_ceil(256);
    let mut summaries: i32 = 256;
    let mut total_squares = 0.0_f64;
    let mut fraction = 0.0_f64;

    for i in 0..sum_len_256 {
        let base = i * 256;
        let mut min_v = samples[base];
        let mut max_v = samples[base];
        let mut sumsq = min_v * min_v;

        let mut jcount = 256_usize;
        if jcount > sample_count - base {
            jcount = sample_count - base;
            fraction = 1.0 - (jcount as f64 / 256.0);
        }

        for &f1 in &samples[base + 1..base + jcount] {
            sumsq += f1 * f1;
            if f1 < min_v {
                min_v = f1;
            } else if f1 > max_v {
                max_v = f1;
            }
        }

        total_squares += f64::from(sumsq);
        summary256[i * FIELDS] = min_v;
        summary256[i * FIELDS + 1] = max_v;
        summary256[i * FIELDS + 2] = (f64::from(sumsq) / (jcount as f64)).sqrt() as f32;
    }

    for i in sum_len_256..frames256 {
        summaries -= 1;
        summary256[i * FIELDS] = f32::MAX;
        summary256[i * FIELDS + 1] = -f32::MAX;
        summary256[i * FIELDS + 2] = 0.0;
    }

    let sum_rms = (total_squares / (sample_count as f64)).sqrt() as f32;

    for i in 0..frames64k {
        let mut min_v = summary256[3 * i * 256];
        let mut max_v = summary256[3 * i * 256 + 1];
        let mut sumsq = summary256[3 * i * 256 + 2];
        sumsq *= sumsq;

        for j in 1..256 {
            let idx = 3 * (i * 256 + j);
            if summary256[idx] < min_v {
                min_v = summary256[idx];
            }
            if summary256[idx + 1] > max_v {
                max_v = summary256[idx + 1];
            }
            let r1 = summary256[idx + 2];
            sumsq += r1 * r1;
        }

        let denom = if i < frames64k - 1 {
            256.0
        } else {
            f64::from(summaries) - fraction
        };
        let rms = (f64::from(sumsq) / denom).sqrt() as f32;
        summary64k[i * FIELDS] = min_v;
        summary64k[i * FIELDS + 1] = max_v;
        summary64k[i * FIELDS + 2] = rms;
    }

    let mut min_v = summary64k[0];
    let mut max_v = summary64k[1];
    for i in 1..frames64k {
        if summary64k[i * FIELDS] < min_v {
            min_v = summary64k[i * FIELDS];
        }
        if summary64k[i * FIELDS + 1] > max_v {
            max_v = summary64k[i * FIELDS + 1];
        }
    }

    BlockSummary {
        sum_min: min_v,
        sum_max: max_v,
        sum_rms,
        summary256,
        summary64k,
    }
}

/// Encodes `f32` slices into little-endian bytes for `.aup3` BLOB columns.
pub fn f32_slice_to_le_bytes(data: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 4);
    for &x in data {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

/// Decodes an `.aup3` `sampleblocks.samples` BLOB into `Vec<f32>` according to `SampleFormat`.
pub fn decode_sample_blob(format: SampleFormat, bytes: &[u8]) -> Vec<f32> {
    match format {
        SampleFormat::Float => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| f32::from_le_bytes(c))
            .collect(),
        SampleFormat::Int16 => {
            let ints: Vec<i16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| i16::from_le_bytes(c))
                .collect();
            let mut out = vec![0.0_f32; ints.len()];
            i16_to_f32(&ints, &mut out);
            out
        }
        SampleFormat::Int24 => {
            let ints: Vec<i32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&c| i32::from_le_bytes(c))
                .collect();
            let mut out = vec![0.0_f32; ints.len()];
            i24_to_f32(&ints, &mut out);
            out
        }
        SampleFormat::Undefined => Vec::new(),
    }
}
