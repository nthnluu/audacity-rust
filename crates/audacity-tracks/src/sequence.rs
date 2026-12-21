//! Copy-on-Write (CoW) chunked sample buffer (`SampleSequence`), mirroring Audacity 3.7.9's
//! `Sequence` / `SampleBlock` architecture (`262,144` samples = 1 MiB per float32 block).
//!
//! Cloning a `SampleSequence` (for undo snapshots) only increments `Arc` reference counts —
//! zero audio bytes are copied. Mutating a time range (e.g., `FadeIn` on `0..3s` of a 2-minute
//! track) only clones the 1 MiB blocks overlapping that range via `Arc::make_mut`, sharing all
//! untouched blocks across undo history.

use std::sync::Arc;

/// Audacity 3.7.9 standard sample block size (`262,144` f32 samples = 1 MiB).
pub const DEFAULT_BLOCK_SAMPLES: usize = 262_144;

/// Copy-on-write channel audio sequence stored as `Arc<Vec<f32>>` sample blocks.
#[derive(Debug, Clone)]
pub struct SampleSequence {
    blocks: Vec<Arc<Vec<f32>>>,
    len: usize,
}

impl Default for SampleSequence {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for SampleSequence {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        // Fast path: identical block boundaries with Arc pointer equality
        if self.blocks.len() == other.blocks.len()
            && self
                .blocks
                .iter()
                .zip(other.blocks.iter())
                .all(|(a, b)| Arc::ptr_eq(a, b))
        {
            return true;
        }
        // General sample-by-sample comparison across potentially different block splits
        self.iter().eq(other.iter())
    }
}

impl PartialEq<Vec<f32>> for SampleSequence {
    fn eq(&self, other: &Vec<f32>) -> bool {
        self.len == other.len() && self.iter().eq(other.iter().copied())
    }
}

impl PartialEq<[f32]> for SampleSequence {
    fn eq(&self, other: &[f32]) -> bool {
        self.len == other.len() && self.iter().eq(other.iter().copied())
    }
}

impl SampleSequence {
    /// Creates an empty sequence.
    pub fn new() -> Self {
        Self {
            blocks: Vec::new(),
            len: 0,
        }
    }

    /// Creates a `SampleSequence` by chunking a contiguous `Vec<f32>` into CoW blocks.
    pub fn from_vec(samples: Vec<f32>) -> Self {
        let len = samples.len();
        if len == 0 {
            return Self::new();
        }
        if len <= DEFAULT_BLOCK_SAMPLES {
            return Self {
                blocks: vec![Arc::new(samples)],
                len,
            };
        }
        let mut blocks = Vec::with_capacity(len.div_ceil(DEFAULT_BLOCK_SAMPLES));
        for chunk in samples.chunks(DEFAULT_BLOCK_SAMPLES) {
            blocks.push(Arc::new(chunk.to_vec()));
        }
        Self { blocks, len }
    }

    /// Creates a `SampleSequence` directly from pre-chunked sample blocks (e.g. `.aup3` SQLite
    /// `sampleblocks`), avoiding any temporary full-track contiguous reallocation on load.
    pub fn from_blocks(raw_blocks: Vec<Vec<f32>>) -> Self {
        let mut blocks = Vec::with_capacity(raw_blocks.len());
        let mut len = 0_usize;
        for b in raw_blocks {
            if b.is_empty() {
                continue;
            }
            len += b.len();
            blocks.push(Arc::new(b));
        }
        Self { blocks, len }
    }

    /// Creates a `SampleSequence` from shared `Arc<Vec<f32>>` blocks.
    pub fn from_arc_blocks(arc_blocks: Vec<Arc<Vec<f32>>>) -> Self {
        let mut blocks = Vec::with_capacity(arc_blocks.len());
        let mut len = 0_usize;
        for b in arc_blocks {
            if b.is_empty() {
                continue;
            }
            len += b.len();
            blocks.push(b);
        }
        Self { blocks, len }
    }

    /// Total number of samples in this channel sequence.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the sequence contains zero samples.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Underlying read-only CoW sample blocks.
    #[inline]
    pub fn blocks(&self) -> &[Arc<Vec<f32>>] {
        &self.blocks
    }

    /// Iterates over every sample without allocating.
    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        self.blocks.iter().flat_map(|b| b.iter().copied())
    }

    /// Reads the sample at `index`, or `None` if out of bounds.
    pub fn get(&self, index: usize) -> Option<f32> {
        if index >= self.len {
            return None;
        }
        let mut pos = 0_usize;
        for blk in &self.blocks {
            let blen = blk.len();
            if index < pos + blen {
                return Some(blk[index - pos]);
            }
            pos += blen;
        }
        None
    }

    /// Sets a single sample at `index` using copy-on-write (only the block containing `index`
    /// is cloned if shared).
    pub fn set(&mut self, index: usize, value: f32) {
        if index >= self.len {
            return;
        }
        let mut pos = 0_usize;
        for blk in &mut self.blocks {
            let blen = blk.len();
            if index < pos + blen {
                Arc::make_mut(blk)[index - pos] = value;
                return;
            }
            pos += blen;
        }
    }

    /// Materializes the entire sequence into a contiguous `Vec<f32>`.
    pub fn to_vec(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.len);
        for blk in &self.blocks {
            out.extend_from_slice(blk);
        }
        out
    }

    /// Copies only `[start..end]` into a contiguous `Vec<f32>`.
    pub fn copy_range(&self, start: usize, end: usize) -> Vec<f32> {
        let s0 = start.min(self.len);
        let s1 = end.min(self.len).max(s0);
        let mut out = Vec::with_capacity(s1 - s0);
        self.for_each_range_slice(s0, s1, |slice, _| {
            out.extend_from_slice(slice);
        });
        out
    }

    /// Calls `f(slice, rel_offset)` over every contiguous sub-slice overlapping `[start..end]`
    /// without allocating, where `rel_offset` is the slice's offset relative to `start`.
    pub fn for_each_range_slice<F>(&self, start: usize, end: usize, mut f: F)
    where
        F: FnMut(&[f32], usize),
    {
        let s0 = start.min(self.len);
        let s1 = end.min(self.len).max(s0);
        if s0 == s1 {
            return;
        }
        let mut pos = 0_usize;
        for blk in &self.blocks {
            let blen = blk.len();
            let b_end = pos + blen;
            if b_end > s0 && pos < s1 {
                let lo = s0.saturating_sub(pos);
                let hi = (s1 - pos).min(blen);
                let rel = (pos + lo) - s0;
                f(&blk[lo..hi], rel);
            }
            pos = b_end;
            if pos >= s1 {
                break;
            }
        }
    }

    /// Mutates every block overlapping `[start..end]` in-place via `Arc::make_mut`, calling
    /// `f(slice, rel_offset)` where `rel_offset` is the offset relative to `start`.
    /// Untouched blocks remain shared with zero copies.
    pub fn mutate_range_blocks<F>(&mut self, start: usize, end: usize, mut f: F)
    where
        F: FnMut(&mut [f32], usize),
    {
        let s0 = start.min(self.len);
        let s1 = end.min(self.len).max(s0);
        if s0 == s1 {
            return;
        }
        let mut pos = 0_usize;
        for blk in &mut self.blocks {
            let blen = blk.len();
            let b_end = pos + blen;
            if b_end > s0 && pos < s1 {
                let lo = s0.saturating_sub(pos);
                let hi = (s1 - pos).min(blen);
                let rel = (pos + lo) - s0;
                let data = Arc::make_mut(blk);
                f(&mut data[lo..hi], rel);
            }
            pos = b_end;
            if pos >= s1 {
                break;
            }
        }
    }

    /// Replaces `[start..end]` in-place when `replacement.len() == end - start`, only CoW-mutating
    /// blocks overlapping `[start..end]`. Falls back to `splice_range` if lengths differ.
    pub fn replace_range_in_place(&mut self, start: usize, end: usize, replacement: &[f32]) {
        let s0 = start.min(self.len);
        let s1 = end.min(self.len).max(s0);
        if replacement.len() != s1 - s0 {
            self.splice_range(s0, s1, replacement);
            return;
        }
        if s0 == s1 {
            return;
        }
        let mut pos = 0_usize;
        for blk in &mut self.blocks {
            let blen = blk.len();
            let b_end = pos + blen;
            if b_end > s0 && pos < s1 {
                let lo = s0.saturating_sub(pos);
                let hi = (s1 - pos).min(blen);
                let rel = (pos + lo) - s0;
                let src = &replacement[rel..rel + (hi - lo)];
                if lo == 0 && hi == blen && Arc::strong_count(blk) > 1 {
                    // Whole block is overwritten while shared: allocate fresh block directly
                    // instead of cloning old samples only to overwrite them.
                    *blk = Arc::new(src.to_vec());
                } else {
                    Arc::make_mut(blk)[lo..hi].copy_from_slice(src);
                }
            }
            pos = b_end;
            if pos >= s1 {
                break;
            }
        }
    }

    /// Replaces `[start..end]` with an arbitrary-length `replacement`, preserving untouched
    /// prefix and suffix `Arc` blocks with zero copying.
    pub fn splice_range(&mut self, start: usize, end: usize, replacement: &[f32]) {
        let s0 = start.min(self.len);
        let s1 = end.min(self.len).max(s0);

        let mut new_blocks: Vec<Arc<Vec<f32>>> = Vec::new();
        let mut pos = 0_usize;
        let mut inserted = false;

        for blk in &self.blocks {
            let blen = blk.len();
            let b_end = pos + blen;

            if b_end <= s0 {
                // Entirely before range: share Arc as-is
                new_blocks.push(Arc::clone(blk));
            } else if pos >= s1 {
                // Entirely after range: flush replacement first, then share Arc as-is
                if !inserted {
                    for chunk in replacement.chunks(DEFAULT_BLOCK_SAMPLES) {
                        new_blocks.push(Arc::new(chunk.to_vec()));
                    }
                    inserted = true;
                }
                new_blocks.push(Arc::clone(blk));
            } else {
                // Overlaps [s0..s1]
                if pos < s0 {
                    new_blocks.push(Arc::new(blk[..s0 - pos].to_vec()));
                }
                if !inserted {
                    for chunk in replacement.chunks(DEFAULT_BLOCK_SAMPLES) {
                        new_blocks.push(Arc::new(chunk.to_vec()));
                    }
                    inserted = true;
                }
                if b_end > s1 {
                    new_blocks.push(Arc::new(blk[s1 - pos..].to_vec()));
                }
            }

            pos = b_end;
        }

        if !inserted {
            for chunk in replacement.chunks(DEFAULT_BLOCK_SAMPLES) {
                new_blocks.push(Arc::new(chunk.to_vec()));
            }
        }

        self.len = self.len - (s1 - s0) + replacement.len();
        self.blocks = new_blocks;
    }

    /// Splits the sequence at `at`, keeping `[0..at]` in `self` and returning `[at..len]`.
    /// Untouched blocks on both sides keep their `Arc` shares without copying.
    pub fn split_off(&mut self, at: usize) -> Self {
        let cut = at.min(self.len);
        if cut == 0 {
            return std::mem::take(self);
        }
        if cut >= self.len {
            return Self::new();
        }

        let mut left_blocks = Vec::new();
        let mut right_blocks = Vec::new();
        let mut pos = 0_usize;

        for blk in self.blocks.drain(..) {
            let blen = blk.len();
            let b_end = pos + blen;
            if b_end <= cut {
                left_blocks.push(blk);
            } else if pos >= cut {
                right_blocks.push(blk);
            } else {
                let local = cut - pos;
                left_blocks.push(Arc::new(blk[..local].to_vec()));
                right_blocks.push(Arc::new(blk[local..].to_vec()));
            }
            pos = b_end;
        }

        let right_len = self.len - cut;
        self.blocks = left_blocks;
        self.len = cut;
        Self {
            blocks: right_blocks,
            len: right_len,
        }
    }
}

impl From<Vec<f32>> for SampleSequence {
    fn from(v: Vec<f32>) -> Self {
        Self::from_vec(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cow_clone_shares_untouched_blocks_on_range_edit() {
        // 3 blocks (~786k samples)
        let n = DEFAULT_BLOCK_SAMPLES * 2 + 10_000;
        let data: Vec<f32> = (0..n).map(|i| (i % 97) as f32 * 0.01).collect();
        let seq1 = SampleSequence::from_vec(data);
        let mut seq2 = seq1.clone();
        assert_eq!(seq1.blocks().len(), 3);
        assert!(Arc::ptr_eq(&seq1.blocks()[0], &seq2.blocks()[0]));
        assert!(Arc::ptr_eq(&seq1.blocks()[1], &seq2.blocks()[1]));
        assert!(Arc::ptr_eq(&seq1.blocks()[2], &seq2.blocks()[2]));

        // Mutate only the first 1000 samples (Block 0)
        seq2.mutate_range_blocks(0, 1000, |blk, _| {
            for s in blk.iter_mut() {
                *s = 0.0;
            }
        });
        assert!(!Arc::ptr_eq(&seq1.blocks()[0], &seq2.blocks()[0]));
        // Blocks 1 and 2 MUST remain shared with zero copy!
        assert!(Arc::ptr_eq(&seq1.blocks()[1], &seq2.blocks()[1]));
        assert!(Arc::ptr_eq(&seq1.blocks()[2], &seq2.blocks()[2]));
    }

    #[test]
    fn split_off_and_splice_exact_values() {
        let data: Vec<f32> = (0..100).map(|i| i as f32).collect();
        let mut seq = SampleSequence::from_vec(data.clone());
        let right = seq.split_off(40);
        assert_eq!(seq, data[..40].to_vec());
        assert_eq!(right, data[40..].to_vec());

        let mut seq2 = SampleSequence::from_vec(data);
        seq2.splice_range(10, 20, &[99.0, 98.0]);
        assert_eq!(seq2.len(), 92);
        assert_eq!(seq2.get(9), Some(9.0));
        assert_eq!(seq2.get(10), Some(99.0));
        assert_eq!(seq2.get(11), Some(98.0));
        assert_eq!(seq2.get(12), Some(20.0));
    }
}
