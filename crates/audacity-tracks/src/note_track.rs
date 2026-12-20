//! MIDI `NoteTrack` (`libraries/lib-note-track`) with Standard MIDI File (`.mid`) parser
//! and lightweight polyphonic synthesizer rendering for playback.

use std::f64::consts::PI;

/// A single MIDI note event in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidiNote {
    pub start_sec: f64,
    pub end_sec: f64,
    pub pitch: u8,
    pub velocity: u8,
    pub channel: u8,
}

/// Audacity MIDI Note Track displayed as a Piano Roll.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteTrack {
    pub name: String,
    pub muted: bool,
    pub gain: f32,
    pub notes: Vec<MidiNote>,
}

impl NoteTrack {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            muted: false,
            gain: 0.4,
            notes: Vec::new(),
        }
    }

    pub fn duration(&self) -> f64 {
        self.notes.iter().map(|n| n.end_sec).fold(0.0_f64, f64::max)
    }

    /// Parses Standard MIDI File (SMF Format 0 or 1) bytes into a `NoteTrack`.
    pub fn from_midi_bytes(name: impl Into<String>, data: &[u8]) -> Result<Self, String> {
        if data.len() < 14 || &data[0..4] != b"MThd" {
            return Err("Invalid MIDI header (expected MThd)".into());
        }
        let hdr_len = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
        let division = u16::from_be_bytes([data[12], data[13]]);
        let ticks_per_quarter = f64::from((division & 0x7FFF).max(1));
        let mut us_per_quarter = 500_000.0_f64; // Default 120 BPM

        let mut notes = Vec::new();
        let mut pos = 8 + hdr_len;

        while pos + 8 <= data.len() {
            let chunk_id = &data[pos..pos + 4];
            let chunk_len =
                u32::from_be_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]])
                    as usize;
            pos += 8;
            let end = (pos + chunk_len).min(data.len());
            if chunk_id != b"MTrk" {
                pos = end;
                continue;
            }

            let mut cur = pos;
            let mut tick = 0_u64;
            let mut running_status = 0_u8;
            let mut active: Vec<(u8, u8, f64, u8)> = Vec::new();

            while cur < end {
                let Some((delta, next)) = read_vlq(data, cur, end) else {
                    break;
                };
                cur = next;
                tick += delta;
                if cur >= end {
                    break;
                }
                let time_sec = (tick as f64) * (us_per_quarter / 1_000_000.0) / ticks_per_quarter;

                let mut status = data[cur];
                if (status & 0x80) != 0 {
                    cur += 1;
                    if status < 0xF0 {
                        running_status = status;
                    }
                } else {
                    status = running_status;
                }

                if status == 0xFF {
                    if cur >= end {
                        break;
                    }
                    let meta_type = data[cur];
                    cur += 1;
                    let Some((mlen, mnext)) = read_vlq(data, cur, end) else {
                        break;
                    };
                    cur = mnext;
                    let mlen = mlen as usize;
                    if meta_type == 0x51 && mlen == 3 && cur + 3 <= end {
                        let tempo = ((data[cur] as u32) << 16)
                            | ((data[cur + 1] as u32) << 8)
                            | (data[cur + 2] as u32);
                        if tempo > 0 {
                            us_per_quarter = f64::from(tempo);
                        }
                    }
                    cur = (cur + mlen).min(end);
                } else if status == 0xF0 || status == 0xF7 {
                    let Some((slen, snext)) = read_vlq(data, cur, end) else {
                        break;
                    };
                    cur = (snext + slen as usize).min(end);
                } else {
                    let kind = status & 0xF0;
                    let ch = status & 0x0F;
                    match kind {
                        0x80 | 0x90 if cur + 2 <= end => {
                            let pitch = data[cur] & 0x7F;
                            let vel = data[cur + 1] & 0x7F;
                            cur += 2;
                            if kind == 0x90 && vel > 0 {
                                active.push((ch, pitch, time_sec, vel));
                            } else if let Some(idx) = active
                                .iter()
                                .position(|&(c, p, _, _)| c == ch && p == pitch)
                            {
                                let (c, p, t0, v) = active.remove(idx);
                                notes.push(MidiNote {
                                    start_sec: t0,
                                    end_sec: time_sec.max(t0 + 0.02),
                                    pitch: p,
                                    velocity: v,
                                    channel: c,
                                });
                            }
                        }
                        0xA0 | 0xB0 | 0xE0 => cur = (cur + 2).min(end),
                        0xC0 | 0xD0 => cur = (cur + 1).min(end),
                        _ => break,
                    }
                }
            }
            pos = end;
        }

        notes.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        Ok(Self {
            name: name.into(),
            muted: false,
            gain: 0.4,
            notes,
        })
    }

    /// Synthesizes a clean polyphonic triangle/sine preview of this MIDI track.
    pub fn render_synth(&self, sample_rate: f64) -> Vec<f32> {
        if self.muted || self.notes.is_empty() {
            return Vec::new();
        }
        let total = (self.duration() * sample_rate).ceil() as usize;
        let mut out = vec![0.0_f32; total];
        for n in &self.notes {
            let s0 = (n.start_sec * sample_rate).round().max(0.0) as usize;
            let s1 = ((n.end_sec * sample_rate).round() as usize).min(total);
            if s1 <= s0 {
                continue;
            }
            let freq = 440.0 * 2.0_f64.powf((f64::from(n.pitch) - 69.0) / 12.0);
            let amp = (f64::from(n.velocity) / 127.0) * f64::from(self.gain) * 0.25;
            let len = s1 - s0;
            let att = ((0.008 * sample_rate) as usize).min(len / 2).max(1);
            let rel = ((0.025 * sample_rate) as usize).min(len / 2).max(1);
            for (i, slot) in out[s0..s1].iter_mut().enumerate() {
                let t = (i as f64) / sample_rate;
                let env = if i < att {
                    (i as f64) / (att as f64)
                } else if i + rel > len {
                    ((len - i) as f64) / (rel as f64)
                } else {
                    1.0
                };
                let wave = (2.0 * PI * freq * t).sin() + 0.3 * (4.0 * PI * freq * t).sin();
                *slot += (amp * env * wave) as f32;
            }
        }
        out
    }
}

fn read_vlq(data: &[u8], mut pos: usize, end: usize) -> Option<(u64, usize)> {
    let mut val = 0_u64;
    for _ in 0..4 {
        if pos >= end {
            return None;
        }
        let b = data[pos];
        pos += 1;
        val = (val << 7) | u64::from(b & 0x7F);
        if (b & 0x80) == 0 {
            return Some((val, pos));
        }
    }
    Some((val, pos))
}
