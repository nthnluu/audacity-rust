//! Stateful audio editing session driven by a unified typed `Command` bus and Audacity macro parser.

use std::path::PathBuf;

use audacity_effects::{
    adjustable_fade, amplify, analyze_beat_finder, analyze_label_sounds, apply_reverb_mono,
    auto_duck, bass_and_treble, butterworth_filter, capture_noise_profile, change_pitch,
    change_speed, change_tempo, click_removal, clip_fix, compressor, crossfade_clips_vec,
    crossfade_tracks, delay, distortion, echo, filter_curve_eq, find_clipping, generate_chirp,
    generate_dtmf, generate_noise, generate_pluck, generate_rhythm_track, generate_risset_drum,
    generate_silence, generate_tone, graphic_eq, invert, legacy_compressor,
    legacy_limiter_hard_clip, limiter, noise_gate, noise_reduction, notch_filter, paulstretch,
    phaser, repair_selection, repeat, reverse, sample_data_export_text, sample_data_import_text,
    shelf_filter, sliding_stretch, spectral_delete, spectral_edit_multi,
    spectral_edit_parametric_eq, spectral_edit_shelves, studio_fade_out, tremolo, truncate_silence,
    vocoder, wahwah, AutoDuckParams, BassTrebleParams, CompressorParams, DelayParams,
    DistortionParams, DistortionType, LegacyCompressorParams, NoiseKind, NoiseProfile,
    NoiseReductionParams, PhaserParams, ReverbParams, SlidingStretchParams, WahwahParams, Waveform,
};
use audacity_formats::Tags;
use audacity_geometry::SelectedRegion;
use audacity_io::{
    export_aiff_file, export_flac_file, export_wav_file, import_audio_file, WavFormat,
};
use audacity_math::{db_to_linear, EbuR128};
use audacity_mixer::{mix_and_render, mix_tracks_stereo};
use audacity_project::UndoManager;
use audacity_tracks::{
    Label, LabelTrack, NoteTrack, SampleSequence, TimeTrack, WaveClip, WaveTrack,
};

use crate::aup3_io::{load_session_aup3, save_session_aup3};
use crate::parser::{parse_macro_line, parse_macro_script, ParsedMacroLine};
use crate::realtime::{apply_realtime_chain, RealtimeEffectSlot};

/// Serializable undo snapshot of an open audio project.
#[derive(Debug, Clone)]
pub struct ProjectSnapshot {
    pub tracks: Vec<WaveTrack>,
    pub labels: LabelTrack,
    pub selection: SelectedRegion,
    pub tags: Tags,
}

/// Typed command bus shared by the GUI, CLI, and macro script runner.
#[derive(Debug, Clone)]
pub enum Command {
    NewMonoTrack {
        name: Option<String>,
    },
    NewStereoTrack {
        name: Option<String>,
    },
    AddRecordedTrack {
        name: Option<String>,
        sample_rate: f64,
        channels: Vec<Vec<f32>>,
    },
    RemoveTracks,
    RemoveTrack {
        index: usize,
    },
    SetTrack {
        track: Option<usize>,
        name: Option<String>,
        mute: Option<bool>,
        solo: Option<bool>,
        gain: Option<f32>,
        pan: Option<f32>,
    },
    SelectTime {
        start: f64,
        end: f64,
    },
    SelectAll,
    SelectNone,
    Tone {
        waveform: Waveform,
        frequency: f64,
        amplitude: f64,
        duration: f64,
    },
    Chirp {
        start_freq: f64,
        end_freq: f64,
        start_amp: f64,
        end_amp: f64,
        duration: f64,
    },
    Noise {
        kind: NoiseKind,
        amplitude: f32,
        duration: f64,
        seed: u64,
    },
    Silence {
        duration: f64,
    },
    Amplify {
        db: f64,
    },
    Normalize {
        peak_db: f64,
        remove_dc: bool,
    },
    LoudnessNormalize {
        target_lufs: f64,
    },
    FadeIn,
    FadeOut,
    Invert,
    Reverse,
    Repeat {
        count: usize,
    },
    Echo {
        delay_sec: f64,
        decay: f32,
    },
    Compressor {
        params: CompressorParams,
    },
    Limiter {
        limit_db: f64,
    },
    LegacyLimiterHardClip {
        thresh_db: f64,
    },
    Reverb {
        params: ReverbParams,
    },
    HighPass {
        cutoff_hz: f64,
        order: usize,
    },
    LowPass {
        cutoff_hz: f64,
        order: usize,
    },
    TruncateSilence {
        threshold_db: f64,
        min_duration_sec: f64,
        truncate_to_sec: f64,
    },
    BassAndTreble {
        params: BassTrebleParams,
    },
    Phaser {
        params: PhaserParams,
    },
    Wahwah {
        params: WahwahParams,
    },
    Distortion {
        params: DistortionParams,
    },
    ChangeSpeed {
        percent: f64,
    },
    Repair,
    Tremolo {
        freq_hz: f64,
        wetness_pct: f64,
        phase_deg: f64,
    },
    NoiseGate {
        threshold_db: f64,
        level_reduction_db: f64,
        attack_ms: f64,
        hold_ms: f64,
        release_ms: f64,
    },
    NotchFilter {
        freq_hz: f64,
        q: f64,
    },
    StudioFadeOut,
    DtmfTones {
        sequence: String,
        duration: f64,
        duty_cycle: f64,
        amplitude: f64,
    },
    FindClipping {
        start_threshold: usize,
        stop_threshold: usize,
    },
    ClickRemoval {
        threshold: i32,
        max_click_width: i32,
    },
    GraphicEq {
        band_gains_db: [f64; 31],
    },
    FilterCurveEq {
        points: Vec<(f64, f64)>,
    },
    GetNoiseProfile,
    NoiseReduction {
        params: NoiseReductionParams,
    },
    Paulstretch {
        stretch_factor: f64,
        time_resolution_sec: f64,
    },
    ChangePitch {
        semitones: f64,
    },
    ChangeTempo {
        percent_change: f64,
    },
    AutoDuck {
        params: AutoDuckParams,
    },
    Delay {
        params: DelayParams,
    },
    AdjustableFade {
        start_gain: f64,
        end_gain: f64,
        mid_fade_adjust: f64,
    },
    CrossfadeClips,
    ClipFix {
        threshold_pct: f64,
        reduce_amp_db: f64,
    },
    Vocoder {
        num_bands: usize,
    },
    Pluck {
        midi_pitch: i32,
        gradual_fade: bool,
        duration: f64,
    },
    RhythmTrack {
        tempo_bpm: f64,
        beats_per_bar: usize,
        num_bars: usize,
    },
    RissetDrum {
        freq_hz: f64,
        decay_sec: f64,
        noise_mix: f64,
        gain_db: f64,
    },
    BeatFinder {
        threshold_pct: f64,
    },
    LabelSounds {
        threshold_db: f64,
        min_silence_sec: f64,
        min_sound_sec: f64,
    },
    RegularIntervalLabels {
        interval_sec: f64,
        prefix: String,
    },
    ShelfFilter {
        high_shelf: bool,
        freq_hz: f64,
        gain_db: f64,
    },
    LegacyCompressor {
        params: LegacyCompressorParams,
    },
    SlidingStretch {
        params: SlidingStretchParams,
    },
    SpectralDelete {
        f_low: f64,
        f_high: f64,
    },
    SpectralEditMulti {
        f_low: Option<f64>,
        f_high: Option<f64>,
    },
    SpectralEditParametricEq {
        f_low: f64,
        f_high: f64,
        gain_db: f64,
    },
    SpectralEditShelves {
        f_low: Option<f64>,
        f_high: Option<f64>,
        gain_db: f64,
    },
    CrossfadeTracks {
        constant_power: bool,
    },
    SampleDataExport {
        path: PathBuf,
        csv: bool,
        max_samples: usize,
    },
    SampleDataImport {
        path: PathBuf,
    },
    AddTimeTrack,
    RemoveTimeTrack,
    AddNoteTrack {
        name: Option<String>,
    },
    RemoveNoteTrack {
        index: usize,
    },
    ImportMidi {
        path: PathBuf,
    },
    Split,
    SplitNew,
    SplitCut,
    SplitDelete,
    Duplicate,
    Join,
    SilenceAudio,
    Delete,
    Trim,
    Copy,
    Cut,
    Paste,
    SnapSelectionZeroCrossings,
    MuteAllTracks,
    UnmuteAllTracks,
    MixStereoToMono,
    MixAndRenderToNewTrack,
    MoveTrackUp {
        index: usize,
    },
    MoveTrackDown {
        index: usize,
    },
    MoveTrackTop {
        index: usize,
    },
    MoveTrackBottom {
        index: usize,
    },
    RenameTrack {
        index: usize,
        name: String,
    },
    SetTrackRate {
        index: usize,
        rate: f64,
    },
    SwapStereoChannels {
        index: usize,
    },
    SplitStereoTrack {
        index: usize,
    },
    SplitStereoToMono {
        index: usize,
    },
    MakeStereoTrack {
        index: usize,
    },
    CommitHistory {
        description: String,
    },
    JumpHistory {
        index: usize,
    },
    AddLabel {
        start: f64,
        end: f64,
        text: String,
    },
    MixAndRender,
    Undo,
    Redo,
    ImportAudio {
        path: PathBuf,
    },
    ExportWav {
        path: PathBuf,
        format: WavFormat,
    },
    ExportAiff {
        path: PathBuf,
    },
    ExportFlac {
        path: PathBuf,
        bits_per_sample: u8,
    },
    SaveAup3 {
        path: PathBuf,
    },
    LoadAup3 {
        path: PathBuf,
    },
}

/// Complete mutable project session with tracks, labels, selection, clipboard, and Undo/Redo history.
#[derive(Debug, Clone)]
pub struct ProjectSession {
    pub sample_rate: f64,
    pub tracks: Vec<WaveTrack>,
    pub time_track: Option<TimeTrack>,
    pub note_tracks: Vec<NoteTrack>,
    pub track_effects: Vec<Vec<RealtimeEffectSlot>>,
    pub track_effects_enabled: Vec<bool>,
    pub master_effects: Vec<RealtimeEffectSlot>,
    pub master_effects_enabled: bool,
    pub labels: LabelTrack,
    pub selection: SelectedRegion,
    pub tags: Tags,
    pub clipboard: Vec<Vec<f32>>,
    pub noise_profile: Option<NoiseProfile>,
    pub undo: UndoManager<ProjectSnapshot>,
}

impl Default for ProjectSession {
    fn default() -> Self {
        Self::new(44_100.0)
    }
}

impl ProjectSession {
    pub fn new(sample_rate: f64) -> Self {
        let mut session = Self {
            sample_rate,
            tracks: Vec::new(),
            time_track: None,
            note_tracks: Vec::new(),
            track_effects: Vec::new(),
            track_effects_enabled: Vec::new(),
            master_effects: Vec::new(),
            master_effects_enabled: true,
            labels: LabelTrack::new("Labels"),
            selection: SelectedRegion::default(),
            tags: Tags::new(),
            clipboard: Vec::new(),
            noise_profile: None,
            undo: UndoManager::new(),
        };
        let init = session.snapshot();
        session.undo.push_state(init, "New Project", "New", false);
        session.undo.mark_saved();
        session
    }

    pub fn snapshot(&self) -> ProjectSnapshot {
        ProjectSnapshot {
            tracks: self.tracks.clone(),
            labels: self.labels.clone(),
            selection: self.selection,
            tags: self.tags.clone(),
        }
    }

    fn restore(&mut self, snap: ProjectSnapshot) {
        self.tracks = snap.tracks;
        self.labels = snap.labels;
        self.selection = snap.selection;
        self.tags = snap.tags;
    }

    fn push_undo(&mut self, desc: &str) {
        let snap = self.snapshot();
        self.undo.push_state(snap, desc, desc, false);
    }

    fn ensure_track(&mut self) {
        if self.tracks.is_empty() {
            let name = format!("Audio {}", self.tracks.len() + 1);
            self.tracks.push(WaveTrack::new(name, self.sample_rate, 1));
        }
    }

    /// Total duration across all tracks in seconds.
    pub fn duration_sec(&self) -> f64 {
        self.tracks
            .iter()
            .map(WaveTrack::total_duration)
            .fold(0.0_f64, f64::max)
    }

    /// Ensures per-track realtime effect rack vectors match `self.tracks.len()`.
    pub fn sync_realtime_racks(&mut self) {
        let n = self.tracks.len();
        self.track_effects.resize_with(n, Vec::new);
        self.track_effects_enabled.resize(n, true);
    }

    /// Mixes all audible tracks into stereo `(left, right)` at `self.sample_rate`,
    /// applying enabled non-destructive per-track and master real-time effects.
    pub fn mix_stereo(&self) -> (Vec<f32>, Vec<f32>) {
        let has_track_fx = self.track_effects.iter().enumerate().any(|(i, rack)| {
            self.track_effects_enabled.get(i).copied().unwrap_or(true)
                && rack.iter().any(|s| s.enabled)
        });
        let (mut l, mut r) = if !has_track_fx {
            mix_tracks_stereo(&self.tracks, self.sample_rate)
        } else {
            let processed: Vec<WaveTrack> = self
                .tracks
                .iter()
                .enumerate()
                .map(|(i, tr)| {
                    let enabled = self.track_effects_enabled.get(i).copied().unwrap_or(true);
                    let rack = self.track_effects.get(i).map(Vec::as_slice).unwrap_or(&[]);
                    if !enabled || !rack.iter().any(|s| s.enabled) {
                        return tr.clone();
                    }
                    let mut flat = tr.render_flat();
                    apply_realtime_chain(&mut flat, tr.sample_rate, rack);
                    let mut nt = WaveTrack::from_channels(tr.name.clone(), tr.sample_rate, flat);
                    nt.gain = tr.gain;
                    nt.pan = tr.pan;
                    nt.muted = tr.muted;
                    nt.solo = tr.solo;
                    nt
                })
                .collect();
            mix_tracks_stereo(&processed, self.sample_rate)
        };
        if self.master_effects_enabled && self.master_effects.iter().any(|s| s.enabled) {
            let mut stereo = vec![l, r];
            apply_realtime_chain(&mut stereo, self.sample_rate, &self.master_effects);
            r = stereo.pop().unwrap_or_default();
            l = stereo.pop().unwrap_or_default();
        }
        // Mix in any unmuted MIDI NoteTracks
        for nt in &self.note_tracks {
            let synth = nt.render_synth(self.sample_rate);
            if synth.len() > l.len() {
                l.resize(synth.len(), 0.0);
                r.resize(synth.len(), 0.0);
            }
            for (i, &s) in synth.iter().enumerate() {
                l[i] += s;
                r[i] += s;
            }
        }
        // Apply non-destructive variable-speed TimeTrack if active
        if let Some(tt) = &self.time_track {
            if tt.is_active() {
                let mut warped = tt.warp_channels(&[l, r], self.sample_rate);
                r = warped.pop().unwrap_or_default();
                l = warped.pop().unwrap_or_default();
            }
        }
        (l, r)
    }

    fn selection_sample_range(&self, len: usize, sr: f64) -> (usize, usize) {
        if self.selection.is_point() {
            return (0, len);
        }
        let s0 = (self.selection.t0() * sr).round().max(0.0) as usize;
        let s1 = (self.selection.t1() * sr).round().max(0.0) as usize;
        let s0 = s0.min(len);
        let s1 = s1.min(len).max(s0);
        (s0, s1)
    }

    /// Zero-flatten, copy-on-write per-channel mutation across `[s0..s1]`.
    /// When the track is a single plain clip, only `[s0..s1]` of one channel at a time is
    /// materialized, and untouched 1 MiB `Arc` blocks remain shared across undo snapshots.
    fn mutate_tracks_in_selection<F>(&mut self, mut f: F)
    where
        F: FnMut(&mut Vec<f32>, usize, usize, f64),
    {
        for idx in 0..self.tracks.len() {
            let sr = self.tracks[idx].sample_rate;
            if self.tracks[idx].is_single_plain_clip() {
                let len = self.tracks[idx].clips[0].num_frames();
                let (s0, s1) = self.selection_sample_range(len, sr);
                if s0 == s1 {
                    continue;
                }
                for ch in &mut self.tracks[idx].clips[0].channels {
                    let mut buf = ch.copy_range(s0, s1);
                    let sel_len = buf.len();
                    f(&mut buf, 0, sel_len, sr);
                    ch.replace_range_in_place(s0, s1, &buf);
                }
            } else {
                let mut flat = self.tracks[idx].render_flat();
                for ch in &mut flat {
                    let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                    f(ch, s0, s1, sr);
                }
                let name = self.tracks[idx].name.clone();
                self.tracks[idx].clips.clear();
                if flat.first().map_or(0, Vec::len) > 0 {
                    self.tracks[idx].clips.push(WaveClip::new(name, sr, flat));
                }
            }
        }
    }

    /// Zero-allocation, block-by-block copy-on-write mutation for sample-wise / streaming
    /// effects (`Amplify`, `Normalize`, `LoudnessNormalize`, `FadeIn`, `FadeOut`, `Invert`).
    fn mutate_tracks_in_selection_cow<F>(&mut self, mut f: F)
    where
        F: FnMut(&mut SampleSequence, usize, usize, f64),
    {
        for idx in 0..self.tracks.len() {
            if !self.tracks[idx].is_single_plain_clip() {
                self.tracks[idx].flatten();
            }
            if self.tracks[idx].clips.is_empty() {
                continue;
            }
            let sr = self.tracks[idx].sample_rate;
            let len = self.tracks[idx].clips[0].num_frames();
            let (s0, s1) = self.selection_sample_range(len, sr);
            if s0 == s1 {
                continue;
            }
            for ch in &mut self.tracks[idx].clips[0].channels {
                f(ch, s0, s1, sr);
            }
        }
    }

    /// Executes a typed `Command` and returns a human-readable status message.
    pub fn execute(&mut self, cmd: Command) -> Result<String, String> {
        match cmd {
            Command::NewMonoTrack { name } => {
                let n = name.unwrap_or_else(|| format!("Audio {}", self.tracks.len() + 1));
                self.tracks
                    .push(WaveTrack::new(n.clone(), self.sample_rate, 1));
                self.push_undo("New Mono Track");
                Ok(format!("Created mono track '{n}'"))
            }
            Command::NewStereoTrack { name } => {
                let n = name.unwrap_or_else(|| format!("Stereo {}", self.tracks.len() + 1));
                self.tracks
                    .push(WaveTrack::new(n.clone(), self.sample_rate, 2));
                self.push_undo("New Stereo Track");
                Ok(format!("Created stereo track '{n}'"))
            }
            Command::AddRecordedTrack {
                name,
                sample_rate,
                channels,
            } => {
                let n = name.unwrap_or_else(|| format!("Recorded {}", self.tracks.len() + 1));
                let frames = channels.first().map_or(0, Vec::len);
                let dur = (frames as f64) / sample_rate.max(1.0);
                if self.tracks.is_empty() {
                    self.sample_rate = sample_rate;
                }
                self.tracks
                    .push(WaveTrack::from_channels(n.clone(), sample_rate, channels));
                self.push_undo("Record Audio");
                Ok(format!(
                    "Recorded '{n}' ({dur:.2}s @ {} Hz)",
                    sample_rate as u32
                ))
            }
            Command::RemoveTracks => {
                self.tracks.clear();
                self.push_undo("Remove Tracks");
                Ok("Removed all tracks".into())
            }
            Command::RemoveTrack { index } => {
                if index < self.tracks.len() {
                    let removed = self.tracks.remove(index);
                    self.push_undo("Remove Track");
                    Ok(format!("Removed track '{}'", removed.name))
                } else {
                    Err(format!("Track index {index} out of range"))
                }
            }
            Command::SetTrack {
                track,
                name,
                mute,
                solo,
                gain,
                pan,
            } => {
                if self.tracks.is_empty() {
                    return Ok("No tracks to update".into());
                }
                let idx = track.unwrap_or(self.tracks.len() - 1);
                if idx < self.tracks.len() {
                    let t = &mut self.tracks[idx];
                    if let Some(n) = name {
                        t.name = n;
                    }
                    if let Some(m) = mute {
                        t.muted = m;
                    }
                    if let Some(s) = solo {
                        t.solo = s;
                    }
                    if let Some(g) = gain {
                        t.gain = g;
                    }
                    if let Some(p) = pan {
                        t.pan = p;
                    }
                    self.push_undo("Set Track");
                    Ok(format!("Updated track {idx}"))
                } else {
                    Err(format!("Track index {idx} out of range"))
                }
            }
            Command::SelectTime { start, end } => {
                let mut s0 = start;
                let mut s1 = end;
                if s1 < s0 {
                    std::mem::swap(&mut s0, &mut s1);
                }
                s0 = s0.max(0.0);
                s1 = s1.max(s0);
                self.selection = SelectedRegion::new(s0, s1);
                Ok(format!("Selected [{s0:.4}s, {s1:.4}s]"))
            }
            Command::SelectAll => {
                let dur = self.duration_sec();
                self.selection = SelectedRegion::new(0.0, dur);
                Ok(format!("Selected all [0.0000s, {dur:.4}s]"))
            }
            Command::SelectNone => {
                self.selection = SelectedRegion::default();
                Ok("Cleared selection".into())
            }
            Command::Tone {
                waveform,
                frequency,
                amplitude,
                duration,
            } => {
                self.ensure_track();
                let n = (duration * self.sample_rate).round().max(0.0) as usize;
                let samples = generate_tone(waveform, frequency, amplitude, self.sample_rate, n);
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Tone");
                Ok(format!("Generated {frequency:.1} Hz tone ({n} samples)"))
            }
            Command::Chirp {
                start_freq,
                end_freq,
                start_amp,
                end_amp,
                duration,
            } => {
                self.ensure_track();
                let n = (duration * self.sample_rate).round().max(0.0) as usize;
                let samples = generate_chirp(
                    start_freq,
                    end_freq,
                    start_amp,
                    end_amp,
                    self.sample_rate,
                    n,
                );
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Chirp");
                Ok(format!("Generated chirp {start_freq:.1}->{end_freq:.1} Hz"))
            }
            Command::Noise {
                kind,
                amplitude,
                duration,
                seed,
            } => {
                self.ensure_track();
                let n = (duration * self.sample_rate).round().max(0.0) as usize;
                let samples = generate_noise(kind, amplitude, n, seed);
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Noise");
                Ok(format!("Generated {kind:?} noise ({n} samples)"))
            }
            Command::Silence { duration } => {
                self.ensure_track();
                let n = (duration * self.sample_rate).round().max(0.0) as usize;
                let samples = generate_silence(n);
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Silence");
                Ok(format!("Generated {n} samples of silence"))
            }
            Command::Amplify { db } => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    seq.mutate_range_blocks(s0, s1, |blk, _| amplify(blk, db));
                });
                self.push_undo("Amplify");
                Ok(format!("Amplified by {db:.2} dB"))
            }
            Command::Normalize { peak_db, remove_dc } => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    let count = s1.saturating_sub(s0);
                    if count == 0 {
                        return;
                    }
                    let dc = if remove_dc {
                        let mut sum = 0.0_f64;
                        seq.for_each_range_slice(s0, s1, |blk, _| {
                            sum += blk.iter().map(|&x| f64::from(x)).sum::<f64>();
                        });
                        sum / (count as f64)
                    } else {
                        0.0
                    };
                    let mut peak = 0.0_f32;
                    seq.for_each_range_slice(s0, s1, |blk, _| {
                        for &x in blk {
                            let v = if remove_dc {
                                (f64::from(x) - dc) as f32
                            } else {
                                x
                            };
                            peak = peak.max(v.abs());
                        }
                    });
                    if peak > 0.0 {
                        let mult = (db_to_linear(peak_db) as f32) / peak;
                        seq.mutate_range_blocks(s0, s1, |blk, _| {
                            if remove_dc {
                                for s in blk.iter_mut() {
                                    *s = ((f64::from(*s) - dc) as f32) * mult;
                                }
                            } else {
                                for s in blk.iter_mut() {
                                    *s *= mult;
                                }
                            }
                        });
                    } else if remove_dc {
                        seq.mutate_range_blocks(s0, s1, |blk, _| {
                            for s in blk.iter_mut() {
                                *s = (f64::from(*s) - dc) as f32;
                            }
                        });
                    }
                });
                self.push_undo("Normalize");
                Ok(format!("Normalized to {peak_db:.2} dB"))
            }
            Command::LoudnessNormalize { target_lufs } => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, sr| {
                    if s1 <= s0 {
                        return;
                    }
                    let mut meter = EbuR128::new(sr, 1);
                    seq.for_each_range_slice(s0, s1, |blk, _| {
                        for &x in blk {
                            meter.process_sample_from_channel(x, 0);
                            meter.next_sample();
                        }
                    });
                    let loudness = meter.integrative_loudness();
                    if loudness <= 0.0 {
                        return;
                    }
                    let ratio = 10.0_f64.powf(target_lufs.clamp(-72.5, 0.0) / 10.0);
                    let mult = (ratio / loudness) / 2.0;
                    let scale = mult.sqrt() as f32;
                    seq.mutate_range_blocks(s0, s1, |blk, _| {
                        for s in blk.iter_mut() {
                            *s *= scale;
                        }
                    });
                });
                self.push_undo("Loudness Normalize");
                Ok(format!("Loudness normalized to {target_lufs:.1} LUFS"))
            }
            Command::FadeIn => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    let cnt = (s1.saturating_sub(s0)) as f32;
                    if cnt <= 0.0 {
                        return;
                    }
                    seq.mutate_range_blocks(s0, s1, |blk, rel| {
                        for (j, s) in blk.iter_mut().enumerate() {
                            *s = (*s * ((rel + j) as f32)) / cnt;
                        }
                    });
                });
                self.push_undo("Fade In");
                Ok("Applied Fade In".into())
            }
            Command::FadeOut => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    let len = s1.saturating_sub(s0);
                    let cnt = len as f32;
                    if len == 0 {
                        return;
                    }
                    seq.mutate_range_blocks(s0, s1, |blk, rel| {
                        for (j, s) in blk.iter_mut().enumerate() {
                            *s = (*s * ((len - 1 - (rel + j)) as f32)) / cnt;
                        }
                    });
                });
                self.push_undo("Fade Out");
                Ok("Applied Fade Out".into())
            }
            Command::Invert => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    seq.mutate_range_blocks(s0, s1, |blk, _| invert(blk));
                });
                self.push_undo("Invert");
                Ok("Inverted polarity".into())
            }
            Command::Reverse => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| reverse(&mut ch[s0..s1]));
                self.push_undo("Reverse");
                Ok("Reversed selection".into())
            }
            Command::Repeat { count } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    let rep = repeat(&ch[s0..s1], count);
                    ch.splice(s0..s1, rep);
                });
                self.push_undo("Repeat");
                Ok(format!("Repeated selection {count} times"))
            }
            Command::Echo { delay_sec, decay } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = echo(&ch[s0..s1], sr, delay_sec, decay);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Echo");
                Ok(format!("Applied Echo (delay={delay_sec}s, decay={decay})"))
            }
            Command::Compressor { params } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = compressor(&ch[s0..s1], sr, &params);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Compressor");
                Ok("Applied Compressor".into())
            }
            Command::Limiter { limit_db } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = limiter(&ch[s0..s1], sr, limit_db);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Limiter");
                Ok(format!("Applied Limiter ({limit_db:.1} dB)"))
            }
            Command::LegacyLimiterHardClip { thresh_db } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    let processed = legacy_limiter_hard_clip(&ch[s0..s1], thresh_db);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Legacy Limiter");
                Ok(format!("Applied Legacy Limiter ({thresh_db:.1} dB)"))
            }
            Command::Reverb { params } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = apply_reverb_mono(&ch[s0..s1], sr, &params);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Reverb");
                Ok("Applied Reverb".into())
            }
            Command::HighPass { cutoff_hz, order } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = butterworth_filter(&ch[s0..s1], sr, cutoff_hz, order, true);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("High-Pass Filter");
                Ok(format!("Applied High-Pass Filter ({cutoff_hz:.1} Hz)"))
            }
            Command::LowPass { cutoff_hz, order } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = butterworth_filter(&ch[s0..s1], sr, cutoff_hz, order, false);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Low-Pass Filter");
                Ok(format!("Applied Low-Pass Filter ({cutoff_hz:.1} Hz)"))
            }
            Command::TruncateSilence {
                threshold_db,
                min_duration_sec,
                truncate_to_sec,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let truncated = truncate_silence(
                        &ch[s0..s1],
                        sr,
                        threshold_db,
                        min_duration_sec,
                        truncate_to_sec,
                    );
                    ch.splice(s0..s1, truncated);
                });
                self.push_undo("Truncate Silence");
                Ok("Truncated silence".into())
            }
            Command::BassAndTreble { params } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = bass_and_treble(&ch[s0..s1], sr, &params);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Bass and Treble");
                Ok(format!(
                    "Applied Bass ({:+.1} dB) & Treble ({:+.1} dB)",
                    params.bass_db, params.treble_db
                ))
            }
            Command::Phaser { params } => {
                for idx in 0..self.tracks.len() {
                    let sr = self.tracks[idx].sample_rate;
                    let mut flat = self.tracks[idx].render_flat();
                    for (c_idx, ch) in flat.iter_mut().enumerate() {
                        let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                        let processed = phaser(&ch[s0..s1], sr, &params, c_idx == 1);
                        ch[s0..s1].copy_from_slice(&processed);
                    }
                    let name = self.tracks[idx].name.clone();
                    self.tracks[idx].clips.clear();
                    if flat.first().map_or(0, Vec::len) > 0 {
                        self.tracks[idx].clips.push(WaveClip::new(name, sr, flat));
                    }
                }
                self.push_undo("Phaser");
                Ok("Applied Phaser".into())
            }
            Command::Wahwah { params } => {
                for idx in 0..self.tracks.len() {
                    let sr = self.tracks[idx].sample_rate;
                    let mut flat = self.tracks[idx].render_flat();
                    for (c_idx, ch) in flat.iter_mut().enumerate() {
                        let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                        let processed = wahwah(&ch[s0..s1], sr, &params, c_idx == 1);
                        ch[s0..s1].copy_from_slice(&processed);
                    }
                    let name = self.tracks[idx].name.clone();
                    self.tracks[idx].clips.clear();
                    if flat.first().map_or(0, Vec::len) > 0 {
                        self.tracks[idx].clips.push(WaveClip::new(name, sr, flat));
                    }
                }
                self.push_undo("Wahwah");
                Ok("Applied Wahwah".into())
            }
            Command::Distortion { params } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    let processed = distortion(&ch[s0..s1], &params);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Distortion");
                Ok(format!("Applied Distortion ({:?})", params.kind))
            }
            Command::ChangeSpeed { percent } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    let processed = change_speed(&ch[s0..s1], percent);
                    ch.splice(s0..s1, processed);
                });
                self.push_undo("Change Speed");
                Ok(format!("Changed Speed by {percent:+.1}%"))
            }
            Command::Repair => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    let len = s1.saturating_sub(s0).min(128);
                    if len == 0 {
                        return;
                    }
                    // Repair needs surrounding good context samples (Audacity uses up to ~128*9 = 1152)
                    let pad = (len * 16).max(512);
                    let ctx_start = s0.saturating_sub(pad);
                    let ctx_end = (s0 + len + pad).min(seq.len());
                    let mut win = seq.copy_range(ctx_start, ctx_end);
                    let local_s0 = s0 - ctx_start;
                    repair_selection(&mut win, local_s0, len);
                    seq.replace_range_in_place(s0, s0 + len, &win[local_s0..local_s0 + len]);
                });
                self.push_undo("Repair");
                Ok("Repaired selection via LSAR interpolation".into())
            }
            Command::Tremolo {
                freq_hz,
                wetness_pct,
                phase_deg,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = tremolo(&ch[s0..s1], sr, freq_hz, wetness_pct, phase_deg);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Tremolo");
                Ok(format!("Applied Tremolo ({freq_hz:.1} Hz)"))
            }
            Command::NoiseGate {
                threshold_db,
                level_reduction_db,
                attack_ms,
                hold_ms,
                release_ms,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = noise_gate(
                        &ch[s0..s1],
                        sr,
                        threshold_db,
                        level_reduction_db,
                        attack_ms,
                        hold_ms,
                        release_ms,
                    );
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Noise Gate");
                Ok(format!("Applied Noise Gate ({threshold_db:.1} dB)"))
            }
            Command::NotchFilter { freq_hz, q } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let processed = notch_filter(&ch[s0..s1], sr, freq_hz, q);
                    ch[s0..s1].copy_from_slice(&processed);
                });
                self.push_undo("Notch Filter");
                Ok(format!("Applied Notch Filter ({freq_hz:.1} Hz, Q={q:.1})"))
            }
            Command::StudioFadeOut => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| studio_fade_out(&mut ch[s0..s1]));
                self.push_undo("Studio Fade Out");
                Ok("Applied Studio Fade Out".into())
            }
            Command::DtmfTones {
                sequence,
                duration,
                duty_cycle,
                amplitude,
            } => {
                self.ensure_track();
                let samples =
                    generate_dtmf(&sequence, self.sample_rate, duration, duty_cycle, amplitude);
                let n = samples.len();
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate DTMF Tones");
                Ok(format!("Generated DTMF '{sequence}' ({n} samples)"))
            }
            Command::FindClipping {
                start_threshold,
                stop_threshold,
            } => {
                let (l, _) = self.mix_stereo();
                let regions = find_clipping(&l, start_threshold, stop_threshold);
                let count = regions.len();
                for (a, b) in regions.into_iter().take(64) {
                    let t0 = (a as f64) / self.sample_rate;
                    let t1 = (b as f64) / self.sample_rate;
                    self.labels
                        .labels
                        .push(Label::new(t0, t1, format!("Clip ({} smp)", b - a)));
                }
                if count > 0 {
                    self.push_undo("Find Clipping");
                }
                Ok(format!("Found {count} clipped region(s)"))
            }
            Command::ClickRemoval {
                threshold,
                max_click_width,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    click_removal(&mut ch[s0..s1], threshold, max_click_width);
                });
                self.push_undo("Click Removal");
                Ok("Applied Click Removal".into())
            }
            Command::GraphicEq { band_gains_db } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    graphic_eq(&mut ch[s0..s1], sr, &band_gains_db);
                });
                self.push_undo("Graphic EQ");
                Ok("Applied Graphic EQ".into())
            }
            Command::FilterCurveEq { points } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    filter_curve_eq(&mut ch[s0..s1], sr, &points);
                });
                self.push_undo("Filter Curve EQ");
                Ok("Applied Filter Curve EQ".into())
            }
            Command::GetNoiseProfile => {
                let (l, r) = self.mix_stereo();
                let mono: Vec<f32> = l
                    .iter()
                    .zip(r.iter())
                    .map(|(&a, &b)| 0.5 * (a + b))
                    .collect();
                let (s0, s1) = self.selection_sample_range(mono.len(), self.sample_rate);
                if s1 > s0 {
                    self.noise_profile =
                        Some(capture_noise_profile(&mono[s0..s1], self.sample_rate));
                    Ok("Captured Noise Profile".into())
                } else {
                    Err("Select noise audio first".into())
                }
            }
            Command::NoiseReduction { params } => {
                let Some(profile) = self.noise_profile.clone() else {
                    return Err("Capture Noise Profile first (Step 1)".into());
                };
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    noise_reduction(&mut ch[s0..s1], &profile, &params);
                });
                self.push_undo("Noise Reduction");
                Ok("Applied Noise Reduction".into())
            }
            Command::Paulstretch {
                stretch_factor,
                time_resolution_sec,
            } => {
                let sel = self.selection;
                for track in &mut self.tracks {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    let mut out_chs = Vec::with_capacity(flat.len());
                    for ch in flat {
                        let (s0, s1) = if sel.is_point() {
                            (0, ch.len())
                        } else {
                            let a = ((sel.t0() * sr).round().max(0.0) as usize).min(ch.len());
                            let b = ((sel.t1() * sr).round().max(0.0) as usize)
                                .min(ch.len())
                                .max(a);
                            (a, b)
                        };
                        let stretched =
                            paulstretch(&ch[s0..s1], sr, stretch_factor, time_resolution_sec);
                        let mut merged =
                            Vec::with_capacity(s0 + stretched.len() + ch.len().saturating_sub(s1));
                        merged.extend_from_slice(&ch[..s0]);
                        merged.extend_from_slice(&stretched);
                        merged.extend_from_slice(&ch[s1..]);
                        out_chs.push(merged);
                    }
                    let name = track.name.clone();
                    track.clips.clear();
                    track.clips.push(WaveClip::new(name, sr, out_chs));
                }
                self.push_undo("Paulstretch");
                Ok("Applied Paulstretch".into())
            }
            Command::ChangePitch { semitones } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = change_pitch(&ch[s0..s1], sr, semitones);
                    let len = out.len().min(s1 - s0);
                    ch[s0..s0 + len].copy_from_slice(&out[..len]);
                });
                self.push_undo("Change Pitch");
                Ok(format!("Applied Change Pitch ({semitones:+.2} st)"))
            }
            Command::ChangeTempo { percent_change } => {
                let sel = self.selection;
                for track in &mut self.tracks {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    let mut out_chs = Vec::with_capacity(flat.len());
                    for ch in flat {
                        let (s0, s1) = if sel.is_point() {
                            (0, ch.len())
                        } else {
                            let a = ((sel.t0() * sr).round().max(0.0) as usize).min(ch.len());
                            let b = ((sel.t1() * sr).round().max(0.0) as usize)
                                .min(ch.len())
                                .max(a);
                            (a, b)
                        };
                        let stretched = change_tempo(&ch[s0..s1], sr, percent_change);
                        let mut merged =
                            Vec::with_capacity(s0 + stretched.len() + ch.len().saturating_sub(s1));
                        merged.extend_from_slice(&ch[..s0]);
                        merged.extend_from_slice(&stretched);
                        merged.extend_from_slice(&ch[s1..]);
                        out_chs.push(merged);
                    }
                    let name = track.name.clone();
                    track.clips.clear();
                    track.clips.push(WaveClip::new(name, sr, out_chs));
                }
                self.push_undo("Change Tempo");
                Ok(format!("Applied Change Tempo ({percent_change:+.1}%)"))
            }
            Command::AutoDuck { params } => {
                if self.tracks.len() < 2 {
                    return Err(
                        "Auto Duck needs a control track placed below the target track.".into(),
                    );
                }
                let ctrl_flat = self.tracks[self.tracks.len() - 1].render_flat();
                let ctrl = ctrl_flat.first().cloned().unwrap_or_default();
                let last_idx = self.tracks.len() - 1;
                for track in &mut self.tracks[..last_idx] {
                    let sr = track.sample_rate;
                    let mut flat = track.render_flat();
                    for ch in &mut flat {
                        auto_duck(ch, &ctrl, sr, &params);
                    }
                    let name = track.name.clone();
                    track.clips.clear();
                    track.clips.push(WaveClip::new(name, sr, flat));
                }
                self.push_undo("Auto Duck");
                Ok("Applied Auto Duck".into())
            }
            Command::Delay { params } => {
                let sel = self.selection;
                for track in &mut self.tracks {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    let mut out_chs = Vec::with_capacity(flat.len());
                    for ch in flat {
                        let (s0, s1) = if sel.is_point() {
                            (0, ch.len())
                        } else {
                            let a = ((sel.t0() * sr).round().max(0.0) as usize).min(ch.len());
                            let b = ((sel.t1() * sr).round().max(0.0) as usize)
                                .min(ch.len())
                                .max(a);
                            (a, b)
                        };
                        let delayed = delay(&ch[s0..s1], sr, &params);
                        let mut merged = ch.clone();
                        if s0 + delayed.len() > merged.len() {
                            merged.resize(s0 + delayed.len(), 0.0);
                        }
                        merged[s0..s0 + delayed.len()].copy_from_slice(&delayed);
                        out_chs.push(merged);
                    }
                    let name = track.name.clone();
                    track.clips.clear();
                    track.clips.push(WaveClip::new(name, sr, out_chs));
                }
                self.push_undo("Delay");
                Ok("Applied Delay".into())
            }
            Command::AdjustableFade {
                start_gain,
                end_gain,
                mid_fade_adjust,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    adjustable_fade(&mut ch[s0..s1], start_gain, end_gain, mid_fade_adjust);
                });
                self.push_undo("Adjustable Fade");
                Ok("Applied Adjustable Fade".into())
            }
            Command::CrossfadeClips => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    let blended = crossfade_clips_vec(&ch[s0..s1]);
                    ch.splice(s0..s1, blended);
                });
                self.push_undo("Crossfade Clips");
                Ok("Applied Crossfade Clips".into())
            }
            Command::ClipFix {
                threshold_pct,
                reduce_amp_db,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, _| {
                    clip_fix(&mut ch[s0..s1], threshold_pct, reduce_amp_db);
                });
                self.push_undo("Clip Fix");
                Ok("Applied Clip Fix".into())
            }
            Command::Vocoder { num_bands } => {
                for track in &mut self.tracks {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    if flat.len() >= 2 {
                        let out = vocoder(&flat[0], &flat[1], sr, num_bands);
                        let name = track.name.clone();
                        track.clips.clear();
                        track
                            .clips
                            .push(WaveClip::new(name, sr, vec![out.clone(), out]));
                    }
                }
                self.push_undo("Vocoder");
                Ok("Applied Vocoder".into())
            }
            Command::Pluck {
                midi_pitch,
                gradual_fade,
                duration,
            } => {
                self.ensure_track();
                let samples = generate_pluck(midi_pitch, gradual_fade, duration, self.sample_rate);
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Pluck");
                Ok("Generated Pluck".into())
            }
            Command::RhythmTrack {
                tempo_bpm,
                beats_per_bar,
                num_bars,
            } => {
                self.ensure_track();
                let samples =
                    generate_rhythm_track(tempo_bpm, beats_per_bar, num_bars, self.sample_rate);
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Rhythm Track");
                Ok("Generated Rhythm Track".into())
            }
            Command::RissetDrum {
                freq_hz,
                decay_sec,
                noise_mix,
                gain_db,
            } => {
                self.ensure_track();
                let samples =
                    generate_risset_drum(freq_hz, decay_sec, noise_mix, gain_db, self.sample_rate);
                let track = self.tracks.last_mut().expect("ensured track");
                let channels = vec![samples; track.num_channels.max(1)];
                track.clips.clear();
                track.clips.push(WaveClip::new(
                    track.name.clone(),
                    self.sample_rate,
                    channels,
                ));
                self.push_undo("Generate Risset Drum");
                Ok("Generated Risset Drum".into())
            }
            Command::BeatFinder { threshold_pct } => {
                let (l, r) = self.mix_stereo();
                let mono: Vec<f32> = l
                    .iter()
                    .zip(r.iter())
                    .map(|(&a, &b)| 0.5 * (a + b))
                    .collect();
                let beats = analyze_beat_finder(&mono, self.sample_rate, threshold_pct);
                let count = beats.len();
                for t in beats {
                    self.labels.labels.push(Label::new(t, t, "B"));
                }
                if count > 0 {
                    self.push_undo("Beat Finder");
                }
                Ok(format!("Found {count} beats"))
            }
            Command::LabelSounds {
                threshold_db,
                min_silence_sec,
                min_sound_sec,
            } => {
                let (l, r) = self.mix_stereo();
                let mono: Vec<f32> = l
                    .iter()
                    .zip(r.iter())
                    .map(|(&a, &b)| 0.5 * (a + b))
                    .collect();
                let regions = analyze_label_sounds(
                    &mono,
                    self.sample_rate,
                    threshold_db,
                    min_silence_sec,
                    min_sound_sec,
                );
                let count = regions.len();
                for (i, (a, b)) in regions.into_iter().enumerate() {
                    self.labels
                        .labels
                        .push(Label::new(a, b, format!("Sound {}", i + 1)));
                }
                if count > 0 {
                    self.push_undo("Label Sounds");
                }
                Ok(format!("Labeled {count} sounds"))
            }
            Command::RegularIntervalLabels {
                interval_sec,
                prefix,
            } => {
                let dur = self.duration_sec().max(self.selection.t1());
                let step = interval_sec.max(0.05);
                let mut t = 0.0;
                let mut idx = 1_usize;
                while t <= dur && idx <= 500 {
                    self.labels
                        .labels
                        .push(Label::new(t, t, format!("{prefix}{idx}")));
                    t += step;
                    idx += 1;
                }
                self.push_undo("Regular Interval Labels");
                Ok(format!("Added {} labels", idx - 1))
            }
            Command::ShelfFilter {
                high_shelf,
                freq_hz,
                gain_db,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = shelf_filter(&ch[s0..s1], sr, high_shelf, freq_hz, gain_db, 1.0);
                    ch[s0..s1].copy_from_slice(&out);
                });
                self.push_undo("Shelf Filter");
                Ok("Applied Shelf Filter".into())
            }
            Command::LegacyCompressor { params } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = legacy_compressor(&ch[s0..s1], sr, &params);
                    ch[s0..s1].copy_from_slice(&out);
                });
                self.push_undo("Legacy Compressor");
                Ok("Applied Legacy Compressor".into())
            }
            Command::SlidingStretch { params } => {
                let sel = self.selection;
                for track in &mut self.tracks {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    let mut out_chs = Vec::with_capacity(flat.len());
                    for ch in flat {
                        let (s0, s1) = if sel.is_point() {
                            (0, ch.len())
                        } else {
                            let a = ((sel.t0() * sr).round().max(0.0) as usize).min(ch.len());
                            let b = ((sel.t1() * sr).round().max(0.0) as usize)
                                .min(ch.len())
                                .max(a);
                            (a, b)
                        };
                        let stretched = sliding_stretch(&ch[s0..s1], sr, &params);
                        let mut merged =
                            Vec::with_capacity(s0 + stretched.len() + ch.len().saturating_sub(s1));
                        merged.extend_from_slice(&ch[..s0]);
                        merged.extend_from_slice(&stretched);
                        merged.extend_from_slice(&ch[s1..]);
                        out_chs.push(merged);
                    }
                    let name = track.name.clone();
                    track.clips.clear();
                    track.clips.push(WaveClip::new(name, sr, out_chs));
                }
                self.push_undo("Sliding Stretch");
                Ok("Applied Sliding Stretch".into())
            }
            Command::SpectralDelete { f_low, f_high } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = spectral_delete(&ch[s0..s1], sr, f_low, f_high);
                    ch[s0..s1].copy_from_slice(&out);
                });
                self.push_undo("Spectral Delete");
                Ok("Applied Spectral Delete".into())
            }
            Command::SpectralEditMulti { f_low, f_high } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = spectral_edit_multi(&ch[s0..s1], sr, f_low, f_high);
                    ch[s0..s1].copy_from_slice(&out);
                });
                self.push_undo("Spectral Edit Multi Tool");
                Ok("Applied Spectral Edit Multi Tool".into())
            }
            Command::SpectralEditParametricEq {
                f_low,
                f_high,
                gain_db,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = spectral_edit_parametric_eq(&ch[s0..s1], sr, f_low, f_high, gain_db);
                    ch[s0..s1].copy_from_slice(&out);
                });
                self.push_undo("Spectral Edit Parametric EQ");
                Ok("Applied Spectral Edit Parametric EQ".into())
            }
            Command::SpectralEditShelves {
                f_low,
                f_high,
                gain_db,
            } => {
                self.mutate_tracks_in_selection(|ch, s0, s1, sr| {
                    let out = spectral_edit_shelves(&ch[s0..s1], sr, f_low, f_high, gain_db);
                    ch[s0..s1].copy_from_slice(&out);
                });
                self.push_undo("Spectral Edit Shelves");
                Ok("Applied Spectral Edit Shelves".into())
            }
            Command::CrossfadeTracks { constant_power } => {
                if self.tracks.len() < 2 {
                    return Err("Crossfade Tracks requires at least 2 tracks.".into());
                }
                let mut top = self.tracks[0].render_flat();
                let mut bot = self.tracks[1].render_flat();
                let nch = top.len().min(bot.len());
                for c in 0..nch {
                    crossfade_tracks(&mut top[c], &mut bot[c], constant_power);
                }
                let n0 = self.tracks[0].name.clone();
                let sr0 = self.tracks[0].sample_rate;
                self.tracks[0].clips.clear();
                self.tracks[0].clips.push(WaveClip::new(n0, sr0, top));
                let n1 = self.tracks[1].name.clone();
                let sr1 = self.tracks[1].sample_rate;
                self.tracks[1].clips.clear();
                self.tracks[1].clips.push(WaveClip::new(n1, sr1, bot));
                self.push_undo("Crossfade Tracks");
                Ok("Applied Crossfade Tracks".into())
            }
            Command::SampleDataExport {
                path,
                csv,
                max_samples,
            } => {
                let (l, _) = self.mix_stereo();
                let txt = sample_data_export_text(&l, self.sample_rate, csv, max_samples);
                std::fs::write(&path, txt).map_err(|e| format!("sample export failed: {e}"))?;
                Ok(format!("Exported sample data to {}", path.display()))
            }
            Command::SampleDataImport { path } => {
                let txt = std::fs::read_to_string(&path)
                    .map_err(|e| format!("sample import failed: {e}"))?;
                let samples = sample_data_import_text(&txt);
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Sample Data")
                    .to_owned();
                let tr = WaveTrack::from_mono(name, self.sample_rate, samples);
                self.tracks.push(tr);
                self.push_undo("Sample Data Import");
                Ok("Imported Sample Data".into())
            }
            Command::AddTimeTrack => {
                if self.time_track.is_none() {
                    self.time_track = Some(TimeTrack::default());
                }
                Ok("Added Time Track".into())
            }
            Command::RemoveTimeTrack => {
                self.time_track = None;
                Ok("Removed Time Track".into())
            }
            Command::AddNoteTrack { name } => {
                let n =
                    name.unwrap_or_else(|| format!("Note Track {}", self.note_tracks.len() + 1));
                self.note_tracks.push(NoteTrack::new(n));
                Ok("Added Note Track".into())
            }
            Command::RemoveNoteTrack { index } => {
                if index < self.note_tracks.len() {
                    self.note_tracks.remove(index);
                }
                Ok("Removed Note Track".into())
            }
            Command::ImportMidi { path } => {
                let bytes = std::fs::read(&path).map_err(|e| format!("MIDI read failed: {e}"))?;
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("MIDI")
                    .to_owned();
                let nt = NoteTrack::from_midi_bytes(name, &bytes)?;
                self.note_tracks.push(nt);
                Ok("Imported MIDI".into())
            }
            Command::Split => {
                let t0 = self.selection.t0();
                let t1 = self.selection.t1();
                for track in &mut self.tracks {
                    track.split_at(t0);
                    if t1 > t0 {
                        track.split_at(t1);
                    }
                }
                self.push_undo("Split");
                Ok("Split".into())
            }
            Command::SplitNew => {
                let sel = self.selection;
                let t0 = sel.t0();
                let t1 = sel.t1();
                let mut created = Vec::new();
                for track in &mut self.tracks {
                    let sr = track.sample_rate;
                    let mut flat = track.render_flat();
                    let mut moved = Vec::with_capacity(flat.len());
                    for ch in &mut flat {
                        let (s0, s1) = if sel.is_point() {
                            (0, ch.len())
                        } else {
                            let a = ((t0 * sr).round().max(0.0) as usize).min(ch.len());
                            let b = ((t1 * sr).round().max(0.0) as usize).min(ch.len()).max(a);
                            (a, b)
                        };
                        moved.push(ch[s0..s1].to_vec());
                        ch[s0..s1].fill(0.0);
                    }
                    let name = track.name.clone();
                    track.clips.clear();
                    if flat.first().map_or(0, Vec::len) > 0 {
                        track.clips.push(WaveClip::new(name.clone(), sr, flat));
                    }
                    if moved.first().map_or(0, Vec::len) > 0 {
                        let mut nt = WaveTrack::new(format!("{name} (Split)"), sr, moved.len());
                        let mut clip = WaveClip::new(name, sr, moved);
                        clip.offset = if t1 > t0 { t0 } else { 0.0 };
                        nt.add_clip(clip);
                        created.push(nt);
                    }
                }
                self.tracks.extend(created);
                self.push_undo("Split New");
                Ok("Split New".into())
            }
            Command::SplitCut => {
                if let Some(idx) = self.tracks.len().checked_sub(1) {
                    let sr = self.tracks[idx].sample_rate;
                    let mut flat = self.tracks[idx].render_flat();
                    self.clipboard.clear();
                    for ch in &mut flat {
                        let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                        self.clipboard.push(ch[s0..s1].to_vec());
                        ch[s0..s1].fill(0.0);
                    }
                    let name = self.tracks[idx].name.clone();
                    self.tracks[idx].clips.clear();
                    if flat.first().map_or(0, Vec::len) > 0 {
                        self.tracks[idx].clips.push(WaveClip::new(name, sr, flat));
                    }
                    self.push_undo("Split Cut");
                }
                Ok("Cut and leave gap".into())
            }
            Command::SplitDelete => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    seq.mutate_range_blocks(s0, s1, |blk, _| blk.fill(0.0));
                });
                self.push_undo("Split Delete");
                Ok("Delete and leave gap".into())
            }
            Command::Duplicate => {
                let t0 = self.selection.t0();
                let t1 = self.selection.t1();
                let mut dupes = Vec::new();
                for track in &self.tracks {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    let sliced: Vec<Vec<f32>> = flat
                        .into_iter()
                        .map(|ch| {
                            let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                            ch[s0..s1].to_vec()
                        })
                        .collect();
                    if sliced.first().map_or(0, Vec::len) > 0 {
                        let mut nt = WaveTrack::new(track.name.clone(), sr, sliced.len());
                        let mut clip = WaveClip::new(track.name.clone(), sr, sliced);
                        clip.offset = if t1 > t0 { t0 } else { 0.0 };
                        nt.add_clip(clip);
                        dupes.push(nt);
                    }
                }
                self.tracks.extend(dupes);
                self.push_undo("Duplicate");
                Ok("Duplicate".into())
            }
            Command::SnapSelectionZeroCrossings => {
                if let Some(track) = self.tracks.first() {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    if let Some(ch) = flat.first() {
                        let snap_zero = |t: f64| -> f64 {
                            let idx = (t * sr).round().max(0.0) as isize;
                            let n = ch.len() as isize;
                            let mut best = idx.clamp(0, n.saturating_sub(1));
                            let mut best_score = f32::INFINITY;
                            for delta in -200_isize..=200_isize {
                                let p = idx + delta;
                                if p > 0 && p < n {
                                    let prev = ch[(p - 1) as usize];
                                    let cur = ch[p as usize];
                                    // Prefer rising zero-crossing (prev <= 0 && cur >= 0) like Audacity's FindZeroCrossings
                                    let rising_bonus =
                                        if prev <= 0.0 && cur >= 0.0 { 0.0 } else { 1.0 };
                                    let score =
                                        cur.abs() + rising_bonus + (delta.abs() as f32) * 1e-4;
                                    if score < best_score {
                                        best_score = score;
                                        best = p;
                                    }
                                }
                            }
                            (best as f64) / sr
                        };
                        let t0 = snap_zero(self.selection.t0());
                        let t1 = if self.selection.is_point() {
                            t0
                        } else {
                            snap_zero(self.selection.t1())
                        };
                        self.selection = SelectedRegion::new(t0, t1);
                    }
                }
                Ok("At Zero Crossings".into())
            }
            Command::MuteAllTracks => {
                for t in &mut self.tracks {
                    t.muted = true;
                }
                self.push_undo("Mute All Tracks");
                Ok("Mute All Tracks".into())
            }
            Command::UnmuteAllTracks => {
                for t in &mut self.tracks {
                    t.muted = false;
                }
                self.push_undo("Unmute All Tracks");
                Ok("Unmute All Tracks".into())
            }
            Command::MixStereoToMono => {
                for track in &mut self.tracks {
                    if track.num_channels >= 2 {
                        let flat = track.render_flat();
                        let len = flat[0].len().min(flat[1].len());
                        let mono: Vec<f32> =
                            (0..len).map(|i| 0.5 * (flat[0][i] + flat[1][i])).collect();
                        track.num_channels = 1;
                        track.clips = vec![WaveClip::from_mono(
                            track.name.clone(),
                            track.sample_rate,
                            mono,
                        )];
                    }
                }
                self.push_undo("Mix Stereo Down to Mono");
                Ok("Mix Stereo Down to Mono".into())
            }
            Command::MixAndRenderToNewTrack => {
                let mixed = mix_and_render(&self.tracks, self.sample_rate, "Mix");
                self.tracks.push(mixed);
                self.push_undo("Mix and Render to New Track");
                Ok("Mix and Render to New Track".into())
            }
            Command::MoveTrackUp { index } => {
                if index > 0 && index < self.tracks.len() {
                    self.tracks.swap(index - 1, index);
                    self.push_undo("Move Track Up");
                }
                Ok("Move Track Up".into())
            }
            Command::MoveTrackDown { index } => {
                if index + 1 < self.tracks.len() {
                    self.tracks.swap(index, index + 1);
                    self.push_undo("Move Track Down");
                }
                Ok("Move Track Down".into())
            }
            Command::MoveTrackTop { index } => {
                if index > 0 && index < self.tracks.len() {
                    let t = self.tracks.remove(index);
                    self.tracks.insert(0, t);
                    self.push_undo("Move Track to Top");
                }
                Ok("Move Track to Top".into())
            }
            Command::MoveTrackBottom { index } => {
                if index + 1 < self.tracks.len() {
                    let t = self.tracks.remove(index);
                    self.tracks.push(t);
                    self.push_undo("Move Track to Bottom");
                }
                Ok("Move Track to Bottom".into())
            }
            Command::RenameTrack { index, name } => {
                if let Some(t) = self.tracks.get_mut(index) {
                    t.name = name;
                    self.push_undo("Name");
                }
                Ok("Renamed track".into())
            }
            Command::SetTrackRate { index, rate } => {
                if let Some(t) = self.tracks.get_mut(index) {
                    let r = rate.clamp(8000.0, 384_000.0);
                    t.sample_rate = r;
                    for c in &mut t.clips {
                        c.sample_rate = r;
                    }
                    self.push_undo("Rate Change");
                }
                Ok("Rate Change".into())
            }
            Command::SwapStereoChannels { index } => {
                if let Some(t) = self.tracks.get_mut(index) {
                    if t.num_channels >= 2 {
                        for c in &mut t.clips {
                            if c.channels.len() >= 2 {
                                c.channels.swap(0, 1);
                            }
                        }
                        self.push_undo("Swap Stereo Channels");
                    }
                }
                Ok("Swap Stereo Channels".into())
            }
            Command::SplitStereoTrack { index } => {
                if index < self.tracks.len() && self.tracks[index].num_channels >= 2 {
                    let t = self.tracks.remove(index);
                    let flat = t.render_flat();
                    let mut left =
                        WaveTrack::from_mono(t.name.clone(), t.sample_rate, flat[0].clone());
                    left.pan = -1.0;
                    left.gain = t.gain;
                    let mut right = WaveTrack::from_mono(t.name, t.sample_rate, flat[1].clone());
                    right.pan = 1.0;
                    right.gain = t.gain;
                    self.tracks.insert(index, right);
                    self.tracks.insert(index, left);
                    self.push_undo("Split Stereo Track");
                }
                Ok("Split Stereo Track".into())
            }
            Command::SplitStereoToMono { index } => {
                if index < self.tracks.len() && self.tracks[index].num_channels >= 2 {
                    let t = self.tracks.remove(index);
                    let flat = t.render_flat();
                    let mut left =
                        WaveTrack::from_mono(t.name.clone(), t.sample_rate, flat[0].clone());
                    left.gain = t.gain;
                    let mut right = WaveTrack::from_mono(t.name, t.sample_rate, flat[1].clone());
                    right.gain = t.gain;
                    self.tracks.insert(index, right);
                    self.tracks.insert(index, left);
                    self.push_undo("Split Stereo to Mono");
                }
                Ok("Split Stereo to Mono".into())
            }
            Command::MakeStereoTrack { index } => {
                if index + 1 < self.tracks.len()
                    && self.tracks[index].num_channels == 1
                    && self.tracks[index + 1].num_channels == 1
                {
                    let right = self.tracks.remove(index + 1);
                    let left = self.tracks.remove(index);
                    let fl = left.render_flat().into_iter().next().unwrap_or_default();
                    let fr = right.render_flat().into_iter().next().unwrap_or_default();
                    let len = fl.len().max(fr.len());
                    let mut l = fl;
                    l.resize(len, 0.0);
                    let mut r = fr;
                    r.resize(len, 0.0);
                    let stereo = WaveTrack::from_channels(left.name, left.sample_rate, vec![l, r]);
                    self.tracks.insert(index, stereo);
                    self.push_undo("Make Stereo Track");
                }
                Ok("Make Stereo Track".into())
            }
            Command::CommitHistory { description } => {
                self.push_undo(&description);
                Ok(description)
            }
            Command::JumpHistory { index } => {
                if let Some(snap) = self.undo.jump_to(index).cloned() {
                    self.restore(snap);
                }
                Ok("Undo History".into())
            }
            Command::Join => {
                for track in &mut self.tracks {
                    track.join();
                }
                self.push_undo("Join");
                Ok("Joined clips".into())
            }
            Command::SilenceAudio => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    seq.mutate_range_blocks(s0, s1, |blk, _| blk.fill(0.0));
                });
                self.push_undo("Silence Audio");
                Ok("Silenced selection".into())
            }
            Command::Delete => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    seq.splice_range(s0, s1, &[]);
                });
                let t0 = self.selection.t0();
                self.selection = SelectedRegion::new(t0, t0);
                self.push_undo("Delete");
                Ok("Deleted selection".into())
            }
            Command::Trim => {
                self.mutate_tracks_in_selection_cow(|seq, s0, s1, _| {
                    let mut right = seq.split_off(s0);
                    let _tail = right.split_off(s1.saturating_sub(s0));
                    *seq = right;
                });
                let dur = self.selection.duration();
                self.selection = SelectedRegion::new(0.0, dur);
                self.push_undo("Trim");
                Ok("Trimmed to selection".into())
            }
            Command::Copy => {
                if let Some(track) = self.tracks.last() {
                    let sr = track.sample_rate;
                    let flat = track.render_flat();
                    self.clipboard = flat
                        .into_iter()
                        .map(|ch| {
                            let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                            ch[s0..s1].to_vec()
                        })
                        .collect();
                }
                Ok("Copied selection".into())
            }
            Command::Cut => {
                if let Some(idx) = self.tracks.len().checked_sub(1) {
                    let sr = self.tracks[idx].sample_rate;
                    let mut flat = self.tracks[idx].render_flat();
                    self.clipboard.clear();
                    for ch in &mut flat {
                        let (s0, s1) = self.selection_sample_range(ch.len(), sr);
                        self.clipboard.push(ch[s0..s1].to_vec());
                        ch.drain(s0..s1);
                    }
                    let name = self.tracks[idx].name.clone();
                    self.tracks[idx].clips.clear();
                    if flat.first().map_or(0, Vec::len) > 0 {
                        self.tracks[idx].clips.push(WaveClip::new(name, sr, flat));
                    }
                    let t0 = self.selection.t0();
                    self.selection = SelectedRegion::new(t0, t0);
                    self.push_undo("Cut");
                }
                Ok("Cut selection".into())
            }
            Command::Paste => {
                if !self.tracks.is_empty() && !self.clipboard.is_empty() {
                    let idx = self.tracks.len() - 1;
                    let sr = self.tracks[idx].sample_rate;
                    let mut flat = self.tracks[idx].render_flat();
                    let pos = (self.selection.t0() * sr).round().max(0.0) as usize;
                    for (c, ch) in flat.iter_mut().enumerate() {
                        let src = &self.clipboard[c.min(self.clipboard.len() - 1)];
                        let p = pos.min(ch.len());
                        ch.splice(p..p, src.iter().copied());
                    }
                    let name = self.tracks[idx].name.clone();
                    self.tracks[idx].clips.clear();
                    if flat.first().map_or(0, Vec::len) > 0 {
                        self.tracks[idx].clips.push(WaveClip::new(name, sr, flat));
                    }
                    self.push_undo("Paste");
                }
                Ok("Pasted clipboard".into())
            }
            Command::AddLabel { start, end, text } => {
                let mut s0 = start;
                let mut s1 = end;
                if s1 < s0 {
                    std::mem::swap(&mut s0, &mut s1);
                }
                self.labels.labels.push(Label::new(s0, s1, text.clone()));
                self.push_undo("Add Label");
                Ok(format!("Added label '{text}'"))
            }
            Command::MixAndRender => {
                let mixed = mix_and_render(&self.tracks, self.sample_rate, "Mix");
                self.tracks.clear();
                self.tracks.push(mixed);
                self.push_undo("Mix and Render");
                Ok("Mixed and rendered tracks".into())
            }
            Command::Undo => {
                if let Some(snap) = self.undo.undo().cloned() {
                    self.restore(snap);
                    Ok("Undid last action".into())
                } else {
                    Ok("Nothing to undo".into())
                }
            }
            Command::Redo => {
                if let Some(snap) = self.undo.redo().cloned() {
                    self.restore(snap);
                    Ok("Redid action".into())
                } else {
                    Ok("Nothing to redo".into())
                }
            }
            Command::ImportAudio { path } => {
                let track = import_audio_file(&path)?;
                let name = track.name.clone();
                if self.tracks.is_empty() {
                    self.sample_rate = track.sample_rate;
                }
                self.tracks.push(track);
                self.push_undo("Import Audio");
                Ok(format!("Imported '{name}'"))
            }
            Command::ExportWav { path, format } => {
                let (l, r) = self.mix_stereo();
                export_wav_file(&path, &[l, r], self.sample_rate.round() as u32, format)
                    .map_err(|e| format!("export WAV failed: {e}"))?;
                Ok(format!("Exported WAV to {}", path.display()))
            }
            Command::ExportAiff { path } => {
                let (l, r) = self.mix_stereo();
                export_aiff_file(&path, &[l, r], self.sample_rate.round() as u32)
                    .map_err(|e| format!("export AIFF failed: {e}"))?;
                Ok(format!("Exported AIFF to {}", path.display()))
            }
            Command::ExportFlac {
                path,
                bits_per_sample,
            } => {
                let (l, r) = self.mix_stereo();
                export_flac_file(
                    &path,
                    &[l, r],
                    self.sample_rate.round() as u32,
                    bits_per_sample,
                )
                .map_err(|e| format!("export FLAC failed: {e}"))?;
                Ok(format!("Exported FLAC to {}", path.display()))
            }
            Command::SaveAup3 { path } => {
                save_session_aup3(
                    &path,
                    self.sample_rate,
                    &self.tracks,
                    &self.labels,
                    &self.tags,
                    self.time_track.as_ref(),
                )?;
                self.undo.mark_saved();
                Ok(format!("Saved .aup3 project to {}", path.display()))
            }
            Command::LoadAup3 { path } => {
                let loaded = load_session_aup3(&path)?;
                self.sample_rate = loaded.sample_rate;
                self.tracks = loaded.tracks;
                self.labels = loaded.labels;
                self.tags = loaded.tags;
                self.time_track = loaded.time_track;
                self.selection = SelectedRegion::default();
                self.undo = UndoManager::new();
                let init = self.snapshot();
                self.undo.push_state(init, "Load Project", "Load", false);
                self.undo.mark_saved();
                Ok(format!("Loaded .aup3 project from {}", path.display()))
            }
        }
    }

    /// Converts a parsed Audacity macro line into a `Command` and executes it.
    pub fn execute_parsed(&mut self, parsed: &ParsedMacroLine) -> Result<String, String> {
        if !parsed.valid {
            return Ok(String::new());
        }
        let cmd = match parsed.name.as_str() {
            "NewMonoTrack" => Command::NewMonoTrack {
                name: parsed.params.get("Name").cloned(),
            },
            "NewStereoTrack" => Command::NewStereoTrack {
                name: parsed.params.get("Name").cloned(),
            },
            "RemoveTracks" => Command::RemoveTracks,
            "Tone" => {
                let wf = match parsed.get_str("Waveform", "Sine") {
                    "Square" => Waveform::Square,
                    "Sawtooth" => Waveform::Sawtooth,
                    "Triangle" => Waveform::Triangle,
                    _ => Waveform::Sine,
                };
                Command::Tone {
                    waveform: wf,
                    frequency: parsed.get_f64("Frequency", 440.0),
                    amplitude: parsed.get_f64("Amplitude", 0.8),
                    duration: parsed.get_f64("Duration", 0.1),
                }
            }
            "Chirp" => Command::Chirp {
                start_freq: parsed.get_f64("StartFreq", 440.0),
                end_freq: parsed.get_f64("EndFreq", 1320.0),
                start_amp: parsed.get_f64("StartAmp", 0.8),
                end_amp: parsed.get_f64("EndAmp", 0.8),
                duration: parsed.get_f64("Duration", 0.1),
            },
            "Noise" => {
                let kind = match parsed.get_str("Type", "White") {
                    "Pink" => NoiseKind::Pink,
                    "Brownian" => NoiseKind::Brownian,
                    _ => NoiseKind::White,
                };
                Command::Noise {
                    kind,
                    amplitude: parsed.get_f64("Amplitude", 0.5) as f32,
                    duration: parsed.get_f64("Duration", 0.1),
                    seed: parsed.get_i32("Seed", 1) as u64,
                }
            }
            "Silence" => Command::Silence {
                duration: parsed.get_f64("Duration", 0.05),
            },
            "SelectTime" => Command::SelectTime {
                start: parsed.get_f64("Start", 0.0),
                end: parsed.get_f64("End", 0.0),
            },
            "SelectAll" => Command::SelectAll,
            "SelectNone" => Command::SelectNone,
            "Amplify" => Command::Amplify {
                db: parsed.get_f64("Ratio", 0.0),
            },
            "Normalize" => Command::Normalize {
                peak_db: parsed.get_f64("PeakLevel", -1.0),
                remove_dc: parsed.get_bool("RemoveDcOffset", true),
            },
            "LoudnessNormalize" => Command::LoudnessNormalize {
                target_lufs: parsed.get_f64("LUFSLevel", -23.0),
            },
            "FadeIn" => Command::FadeIn,
            "FadeOut" => Command::FadeOut,
            "Invert" => Command::Invert,
            "Reverse" => Command::Reverse,
            "Repeat" => Command::Repeat {
                count: parsed.get_i32("Count", 1).max(0) as usize,
            },
            "Echo" => Command::Echo {
                delay_sec: parsed.get_f64("Delay", 0.01),
                decay: parsed.get_f64("Decay", 0.5) as f32,
            },
            "BassAndTreble" => Command::BassAndTreble {
                params: BassTrebleParams {
                    bass_db: parsed.get_f64("Bass", 0.0),
                    treble_db: parsed.get_f64("Treble", 0.0),
                    gain_db: parsed.get_f64("Gain", 0.0),
                },
            },
            "Phaser" => Command::Phaser {
                params: PhaserParams {
                    stages: parsed.get_i32("Stages", 2).max(2) as usize,
                    dry_wet: parsed.get_i32("DryWet", 128),
                    freq_hz: parsed.get_f64("Freq", 0.4),
                    phase_deg: parsed.get_f64("Phase", 0.0),
                    depth: parsed.get_i32("Depth", 100),
                    feedback: parsed.get_i32("Feedback", 0),
                    out_gain_db: parsed.get_f64("Gain", -6.0),
                },
            },
            "Wahwah" => Command::Wahwah {
                params: WahwahParams {
                    freq_hz: parsed.get_f64("Freq", 1.5),
                    phase_deg: parsed.get_f64("Phase", 0.0),
                    depth_pct: parsed.get_i32("Depth", 70),
                    resonance: parsed.get_f64("Resonance", 2.5),
                    freq_offset_pct: parsed.get_i32("Offset", 30),
                    out_gain_db: parsed.get_f64("Gain", -6.0),
                },
            },
            "ChangeSpeed" | "ChangeSpeedAndPitch" => Command::ChangeSpeed {
                percent: parsed.get_f64("Percentage", 0.0),
            },
            "Distortion" => {
                let dtype = match parsed.get_str("Type", "Hard Clipping") {
                    "Soft Clipping" => DistortionType::SoftClipping,
                    "Soft Overdrive" => DistortionType::SoftOverdrive,
                    "Cubic Curve (odd harmonics)" => DistortionType::Cubic,
                    "Even Harmonics" => DistortionType::EvenHarmonics,
                    _ => DistortionType::HardClipping,
                };
                Command::Distortion {
                    params: DistortionParams {
                        kind: dtype,
                        threshold_db: parsed.get_f64("ThresholdDb", -6.0),
                        drive: parsed.get_f64("Param1", 50.0),
                        makeup_db: parsed.get_f64("Param2", 0.0),
                    },
                }
            }
            "DtmfTones" => Command::DtmfTones {
                sequence: parsed.get_str("Sequence", "audacity").to_owned(),
                duration: parsed.get_f64("Duration", 0.2),
                duty_cycle: parsed.get_f64("DutyCycle", 55.0) / 100.0,
                amplitude: parsed.get_f64("Amplitude", 0.8),
            },
            "ClickRemoval" => Command::ClickRemoval {
                threshold: parsed.get_i32("Threshold", 200),
                max_click_width: parsed.get_i32("Width", 20),
            },
            "TruncateSilence" => Command::TruncateSilence {
                threshold_db: parsed.get_f64("Threshold", -20.0),
                min_duration_sec: parsed.get_f64("Minimum", 0.5),
                truncate_to_sec: parsed.get_f64("Truncate", 0.5),
            },
            "HighPassFilter" | "High-passFilter" => Command::HighPass {
                cutoff_hz: parsed.get_f64("FREQUENCY", 1000.0),
                order: parsed.get_i32("Order", 2).max(1) as usize,
            },
            "LowPassFilter" | "Low-passFilter" => Command::LowPass {
                cutoff_hz: parsed.get_f64("FREQUENCY", 1000.0),
                order: parsed.get_i32("Order", 2).max(1) as usize,
            },
            "NotchFilter" => Command::NotchFilter {
                freq_hz: parsed.get_f64("FREQUENCY", 60.0),
                q: parsed.get_f64("Q", 1.0),
            },
            "Tremolo" => Command::Tremolo {
                freq_hz: parsed.get_f64("LFO", 4.0),
                wetness_pct: parsed.get_f64("WET", 40.0),
                phase_deg: parsed.get_f64("PHASE", 0.0),
            },
            "NoiseGate" => Command::NoiseGate {
                threshold_db: parsed.get_f64("THRESHOLD", -40.0),
                level_reduction_db: parsed.get_f64("LEVEL-REDUCTION", -24.0),
                attack_ms: parsed.get_f64("ATTACK", 10.0),
                hold_ms: parsed.get_f64("HOLD", 50.0),
                release_ms: parsed.get_f64("DECAY", 100.0),
            },
            "AutoDuck" => Command::AutoDuck {
                params: AutoDuckParams {
                    duck_amount_db: parsed.get_f64("DuckAmountDb", -12.0),
                    inner_fade_down_sec: parsed.get_f64("InnerFadeDownLen", 0.0),
                    inner_fade_up_sec: parsed.get_f64("InnerFadeUpLen", 0.0),
                    outer_fade_down_sec: parsed.get_f64("OuterFadeDownLen", 0.5),
                    outer_fade_up_sec: parsed.get_f64("OuterFadeUpLen", 0.5),
                    threshold_db: parsed.get_f64("ThresholdDb", -30.0),
                    maximum_pause_sec: parsed.get_f64("MaximumPause", 1.0),
                },
            },
            "ClipFix" => Command::ClipFix {
                threshold_pct: parsed.get_f64("THRESHOLD", 95.0),
                reduce_amp_db: parsed.get_f64("GAIN", -9.0),
            },
            "LoudnessNormalization" => Command::LoudnessNormalize {
                target_lufs: parsed.get_f64("LUFSLevel", -23.0),
            },
            "ShelfFilter" => Command::ShelfFilter {
                high_shelf: parsed.get_str("TYPE", "Low").eq_ignore_ascii_case("High"),
                freq_hz: parsed.get_f64("HZ", 1000.0),
                gain_db: parsed.get_f64("GAIN", -6.0),
            },
            "Reverb" => Command::Reverb {
                params: ReverbParams {
                    room_scale: parsed.get_f64("RoomSize", 75.0),
                    pre_delay_ms: parsed.get_f64("Delay", 10.0),
                    reverberance: parsed.get_f64("Reverberance", 50.0),
                    hf_damping: parsed.get_f64("HfDamping", 50.0),
                    tone_low: parsed.get_f64("ToneLow", 100.0),
                    tone_high: parsed.get_f64("ToneHigh", 100.0),
                    wet_gain_db: parsed.get_f64("WetGain", -1.0),
                    dry_gain_db: parsed.get_f64("DryGain", -1.0),
                    stereo_depth: parsed.get_f64("StereoWidth", 100.0),
                    wet_only: parsed.get_bool("WetOnly", false),
                },
            },
            "StereoToMono" => Command::MixStereoToMono,
            "AdjustableFade" => Command::AdjustableFade {
                start_gain: parsed.get_f64("StartGain", 0.0),
                end_gain: parsed.get_f64("EndGain", 1.0),
                mid_fade_adjust: parsed.get_f64("Curve", 0.0),
            },
            "Delay" => Command::Delay {
                params: DelayParams {
                    delay_type: audacity_effects::DelayType::Regular,
                    gain_db: parsed.get_f64("DecayDb", -6.0),
                    delay_sec: parsed.get_f64("DelaySec", 0.3),
                    pitch_change_semitones: parsed.get_f64("Shift", 0.0),
                    num_echoes: parsed.get_i32("Echoes", 5).max(1) as usize,
                },
            },
            "Limiter" => Command::Limiter {
                limit_db: parsed.get_f64("ThresholdDb", -3.0),
            },
            "LegacyLimiter" => Command::LegacyLimiterHardClip {
                thresh_db: parsed.get_f64("ThresholdDb", -3.0),
            },
            "CrossfadeClips" => Command::CrossfadeClips,
            "CrossfadeTracks" => Command::CrossfadeTracks {
                constant_power: !parsed
                    .get_str("TYPE", "ConstantGain")
                    .eq_ignore_ascii_case("ConstantGain"),
            },
            "SpectralEditMulti" => Command::SpectralEditMulti {
                f_low: parsed.params.get("Low").and_then(|s| s.parse::<f64>().ok()),
                f_high: parsed
                    .params
                    .get("High")
                    .and_then(|s| s.parse::<f64>().ok()),
            },
            "SpectralEditParametricEQ" => Command::SpectralEditParametricEq {
                f_low: parsed.get_f64("Low", 500.0),
                f_high: parsed.get_f64("High", 2000.0),
                gain_db: parsed.get_f64("Gain", -6.0),
            },
            "SpectralEditShelves" => Command::SpectralEditShelves {
                f_low: parsed.params.get("Low").and_then(|s| s.parse::<f64>().ok()),
                f_high: parsed
                    .params
                    .get("High")
                    .and_then(|s| s.parse::<f64>().ok()),
                gain_db: parsed.get_f64("Gain", -6.0),
            },
            "LegacyCompressor" => Command::LegacyCompressor {
                params: LegacyCompressorParams {
                    threshold_db: parsed.get_f64("Threshold", -12.0),
                    noise_floor_db: parsed.get_f64("NoiseFloor", -40.0),
                    ratio: parsed.get_f64("Ratio", 2.0),
                    attack_sec: parsed.get_f64("AttackTime", 0.2),
                    release_sec: parsed.get_f64("ReleaseTime", 1.0),
                    normalize_0db: parsed.get_bool("Normalize", true),
                    use_peak: parsed.get_bool("UsePeak", false),
                },
            },
            "Repair" => Command::Repair,
            "StudioFadeOut" => Command::StudioFadeOut,
            "Split" => Command::Split,
            "Join" => Command::Join,
            "SilenceAudio" => Command::SilenceAudio,
            "Delete" => Command::Delete,
            "Trim" => Command::Trim,
            "Copy" => Command::Copy,
            "Cut" => Command::Cut,
            "Paste" => Command::Paste,
            "SetTrack" => Command::SetTrack {
                track: parsed
                    .params
                    .get("Track")
                    .and_then(|s| s.parse::<usize>().ok()),
                name: parsed.params.get("Name").cloned(),
                mute: parsed
                    .params
                    .get("Mute")
                    .map(|_| parsed.get_bool("Mute", false)),
                solo: parsed
                    .params
                    .get("Solo")
                    .map(|_| parsed.get_bool("Solo", false)),
                gain: parsed
                    .params
                    .get("Gain")
                    .map(|_| parsed.get_f64("Gain", 1.0) as f32),
                pan: parsed
                    .params
                    .get("Pan")
                    .map(|_| parsed.get_f64("Pan", 0.0) as f32),
            },
            "AddLabel" => Command::AddLabel {
                start: parsed.get_f64("Start", self.selection.t0()),
                end: parsed.get_f64("End", self.selection.t1()),
                text: parsed.get_str("Text", "").to_owned(),
            },
            "MixAndRender" => Command::MixAndRender,
            "Undo" => Command::Undo,
            "Redo" => Command::Redo,
            "Import2" | "ImportAudio" => Command::ImportAudio {
                path: PathBuf::from(parsed.get_str("Filename", "")),
            },
            "Export2" | "ExportWav" => Command::ExportWav {
                path: PathBuf::from(parsed.get_str("Filename", "out.wav")),
                format: match parsed.get_str("Format", "Float32") {
                    "Int16" | "Pcm16" => WavFormat::Pcm16,
                    "Int24" | "Pcm24" => WavFormat::Pcm24,
                    _ => WavFormat::Float32,
                },
            },
            "ExportAiff" => Command::ExportAiff {
                path: PathBuf::from(parsed.get_str("Filename", "out.aiff")),
            },
            "ExportFlac" => Command::ExportFlac {
                path: PathBuf::from(parsed.get_str("Filename", "out.flac")),
                bits_per_sample: parsed.get_i32("Bits", 24).clamp(16, 24) as u8,
            },
            "SaveProject2" | "SaveAup3" => Command::SaveAup3 {
                path: PathBuf::from(parsed.get_str("Filename", "project.aup3")),
            },
            "OpenProject2" | "LoadAup3" => Command::LoadAup3 {
                path: PathBuf::from(parsed.get_str("Filename", "project.aup3")),
            },
            other => return Err(format!("Unknown macro command: {other}")),
        };
        self.execute(cmd)
    }

    /// Parses and executes a single Audacity macro line.
    pub fn execute_macro_line(&mut self, line: &str) -> Result<String, String> {
        let parsed = parse_macro_line(line);
        self.execute_parsed(&parsed)
    }

    /// Parses and executes a multi-line Audacity macro script.
    pub fn execute_macro_script(&mut self, script: &str) -> Result<Vec<String>, String> {
        let mut logs = Vec::new();
        for parsed in parse_macro_script(script) {
            logs.push(self.execute_parsed(&parsed)?);
        }
        Ok(logs)
    }
}
