//! Conversions between frequency (Hz), MIDI note numbers, pitch indices,
//! octaves, and musical note names.
//!
//! Ported from `libraries/lib-math/PitchName.cpp`.

/// Accidental display preference for musical note names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitchNameChoice {
    Sharps,
    Flats,
    Both,
}

const SHARP_NAMES: [&str; 12] = [
    "C",
    "C\u{266F}",
    "D",
    "D\u{266F}",
    "E",
    "F",
    "F\u{266F}",
    "G",
    "G\u{266F}",
    "A",
    "A\u{266F}",
    "B",
];

const FLAT_NAMES: [&str; 12] = [
    "C",
    "D\u{266D}",
    "D",
    "E\u{266D}",
    "E",
    "F",
    "G\u{266D}",
    "G",
    "A\u{266D}",
    "A",
    "B\u{266D}",
    "B",
];

const BOTH_NAMES: [&str; 12] = [
    "C",
    "C\u{266F}/D\u{266D}",
    "D",
    "D\u{266F}/E\u{266D}",
    "E",
    "F",
    "F\u{266F}/G\u{266D}",
    "G",
    "G\u{266F}/A\u{266D}",
    "A",
    "A\u{266F}/B\u{266D}",
    "B",
];

/// Converts a frequency in Hz to a continuous MIDI note number (A440 -> 69.0).
#[inline]
pub fn freq_to_midi_note(freq: f64) -> f64 {
    69.0 + (12.0 * ((freq / 440.0).ln() / 2.0_f64.ln()))
}

/// Converts a continuous MIDI note number to frequency in Hz (69.0 -> 440.0).
#[inline]
pub fn midi_note_to_freq(midi_note: f64) -> f64 {
    440.0 * 2.0_f64.powf((midi_note - 69.0) / 12.0)
}

/// Returns the chromatic pitch index in `0..12` (`0 = C`, `1 = C#`, ..., `11 = B`).
#[inline]
pub fn pitch_index(midi_note: f64) -> u32 {
    let d_round = if midi_note < 0.0 { -0.5 } else { 0.5 };
    let mut n_pitch_index = ((midi_note + d_round) as i32) % 12;
    if n_pitch_index < 0 {
        n_pitch_index += 12;
    }
    n_pitch_index as u32
}

/// Returns the scientific pitch octave index (`MIDI 0 = C-1`, `MIDI 60 = C4`).
///
/// Preserves C++ truncation-toward-zero semantics for exact parity with Audacity 3.7.9.
#[inline]
pub fn pitch_octave(midi_note: f64) -> i32 {
    let d_round = if midi_note < 0.0 { -0.5 } else { 0.5 };
    (((midi_note + d_round) / 12.0) as i32) - 1
}

/// Returns the pitch class name (e.g. `"C♯"`, `"D♭"`, `"C♯/D♭"`).
pub fn pitch_name(midi_note: f64, choice: PitchNameChoice) -> &'static str {
    let table = match choice {
        PitchNameChoice::Sharps => &SHARP_NAMES,
        PitchNameChoice::Flats => &FLAT_NAMES,
        PitchNameChoice::Both => &BOTH_NAMES,
    };
    table[pitch_index(midi_note) as usize]
}

/// Returns the absolute pitch name including octave (e.g. `"A4"`, `"C♯4"`).
pub fn pitch_name_absolute(midi_note: f64, choice: PitchNameChoice) -> String {
    format!(
        "{}{}",
        pitch_name(midi_note, choice),
        pitch_octave(midi_note)
    )
}

/// Converts `(pitch_index, octave)` back to a MIDI note number.
#[inline]
pub fn pitch_to_midi_note(pitch_idx: u32, octave: i32) -> f64 {
    (pitch_idx as f64) + (((octave as f64) + 1.0) * 12.0)
}

/// Converts `(pitch_index, octave)` directly to frequency in Hz.
#[inline]
pub fn pitch_to_freq(pitch_idx: u32, octave: i32) -> f64 {
    midi_note_to_freq(pitch_to_midi_note(pitch_idx, octave))
}
