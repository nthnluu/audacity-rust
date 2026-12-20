//! # audacity-app
//!
//! Native Rust desktop audio editor (`egui` / `eframe`) built atop the `audacity-*` core crates,
//! matching Audacity 3.7.9's layout, verbatim UI strings, keyboard shortcuts, light/dark themes,
//! dual calibrated dB meters, Track Control Panel, vertical amplitude/frequency ruler, and direct
//! timeline interactions.

pub mod dialogs;
pub mod panels;
pub mod prefs_io;
pub mod timeline;

use std::collections::HashMap;
use std::path::PathBuf;

use audacity_commands::{Command, ProjectSession};
use audacity_effects::{
    analyze_measure_rms, detect_tempo_bpm, measure_contrast_rms_db, AutoDuckParams,
    BassTrebleParams, CompressorParams, DelayParams, DistortionParams, LegacyCompressorParams,
    NoiseKind, NoiseReductionParams, PhaserParams, ReverbParams, SlidingStretchParams,
    WahwahParams, Waveform,
};
use audacity_fft::WindowFunc;
use audacity_geometry::ZoomInfo;
use audacity_io::{
    list_input_devices, list_output_devices, measure_peak_rms, AudioPlayer, AudioRecorder,
    MeterReading, WavFormat,
};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::dialogs::{show_active_dialog, ActiveDialog, DialogOutcome, SpectralToolMode};
use crate::panels::{
    draw_edit_labels_dialog, draw_export_dialog, draw_mixer_board, draw_preferences_window,
    draw_realtime_effects_panel, ExportAction, ExportDialogState, PreferencesState,
};
use crate::prefs_io::SavedPrefs;
use crate::timeline::{
    draw_label_track, draw_live_recording_lane, draw_note_track, draw_time_ruler, draw_time_track,
    draw_track_lane, format_timecode, DragState, EditTool, RulerMode, TimelineEvents,
    TrackViewMode, LEFT_GUTTER_WIDTH,
};

/// Snap-to grid granularity shown in the bottom Time Signature / Snap toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapUnit {
    Quarter,
    Eighth,
    Sixteenth,
    Seconds,
    Milliseconds,
    Samples,
}

impl SnapUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::Seconds => "seconds",
            Self::Milliseconds => "milliseconds",
            Self::Samples => "samples",
        }
    }
}

/// Main Audacity-RS desktop application state.
pub struct AudacityApp {
    pub session: ProjectSession,
    pub player: AudioPlayer,
    pub recorder: AudioRecorder,
    pub zoom: ZoomInfo,
    pub view_modes: Vec<TrackViewMode>,
    pub collapsed_tracks: Vec<bool>,
    pub focused_track: usize,
    pub active_tool: EditTool,
    pub active_dialog: ActiveDialog,
    pub export_dialog: ExportDialogState,
    pub preferences: PreferencesState,
    pub show_mixer_board: bool,
    pub show_edit_labels: bool,
    pub show_realtime_effects: bool,
    pub realtime_rack_master: bool,
    pub light_theme: bool,
    pub show_history: bool,
    pub show_clipping: bool,
    pub show_rms: bool,
    pub ruler_mode: RulerMode,
    pub looping: bool,
    paused: bool,
    previewing: bool,
    pub tempo_bpm: f32,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub snap_enabled: bool,
    pub snap_unit: SnapUnit,
    pub status_message: String,
    pub current_project_path: Option<PathBuf>,
    pub last_effect: Option<Command>,
    stored_selection: Option<(f64, f64)>,
    prev_zoom_toggle: Option<f64>,
    drag_state: DragState,
    meter_left: MeterReading,
    meter_right: MeterReading,
    spec_cache: HashMap<(usize, usize, u64, u64), TextureHandle>,
    screenshot_out: Option<PathBuf>,
    screenshot_frame_counter: u8,
    screenshot_requested: bool,
}

impl Default for AudacityApp {
    fn default() -> Self {
        Self::new()
    }
}

impl AudacityApp {
    pub fn new() -> Self {
        let saved = SavedPrefs::load();
        let mut player = AudioPlayer::new();
        let mut recorder = AudioRecorder::new();
        player.set_output_device(saved.output_device.clone());
        recorder.set_input_device(saved.input_device.clone());
        let preferences = PreferencesState {
            preview_length_sec: saved.preview_length_sec,
            short_seek_sec: saved.short_seek_sec,
            ..Default::default()
        };
        Self {
            session: ProjectSession::new(saved.sample_rate),
            player,
            recorder,
            zoom: ZoomInfo::new(0.0, 220.0),
            view_modes: Vec::new(),
            collapsed_tracks: Vec::new(),
            focused_track: 0,
            active_tool: EditTool::Selection,
            active_dialog: ActiveDialog::None,
            export_dialog: ExportDialogState::default(),
            preferences,
            show_mixer_board: false,
            show_edit_labels: false,
            show_realtime_effects: false,
            realtime_rack_master: false,
            light_theme: saved.light_theme,
            show_history: false,
            show_clipping: saved.show_clipping,
            show_rms: saved.show_rms,
            ruler_mode: if saved.beats_ruler {
                RulerMode::BeatsAndMeasures
            } else {
                RulerMode::MinutesAndSeconds
            },
            looping: false,
            paused: false,
            previewing: false,
            tempo_bpm: 120.0,
            time_sig_num: 4,
            time_sig_den: 4,
            snap_enabled: false,
            snap_unit: SnapUnit::Eighth,
            status_message: "Stopped.".into(),
            current_project_path: None,
            last_effect: None,
            stored_selection: None,
            prev_zoom_toggle: None,
            drag_state: DragState::None,
            meter_left: measure_peak_rms(&[]),
            meter_right: measure_peak_rms(&[]),
            spec_cache: HashMap::new(),
            screenshot_out: None,
            screenshot_frame_counter: 0,
            screenshot_requested: false,
        }
    }

    /// Configures automatic one-shot framebuffer capture to a P6 `.ppm` file and clean exit.
    pub fn set_screenshot_capture(&mut self, out_path: PathBuf) {
        self.screenshot_out = Some(out_path);
        self.screenshot_frame_counter = 0;
        self.screenshot_requested = false;
    }

    /// Applies a scripted UI + audio journey specification (`UI:` directives + macro lines).
    pub fn apply_journey_script(&mut self, script: &str) {
        let mut macro_lines = Vec::new();
        let mut ui_lines = Vec::new();
        for raw in script.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("UI:") {
                ui_lines.push(rest.trim().to_owned());
            } else {
                macro_lines.push(line.to_owned());
            }
        }
        if !macro_lines.is_empty() {
            self.run_macro_script(&macro_lines.join("\n"));
        }
        for directive in ui_lines {
            match directive.as_str() {
                "Theme=Light" => self.light_theme = true,
                "Theme=Dark" => self.light_theme = false,
                "Ruler=Minutes" => self.ruler_mode = RulerMode::MinutesAndSeconds,
                "Ruler=Beats" => self.ruler_mode = RulerMode::BeatsAndMeasures,
                "View=Waveform" => self.view_modes.fill(TrackViewMode::Waveform),
                "View=Spectrogram" => self.view_modes.fill(TrackViewMode::Spectrogram),
                "View=MultiView" => self.view_modes.fill(TrackViewMode::MultiView),
                "Tool=Selection" => self.active_tool = EditTool::Selection,
                "Tool=Envelope" => self.active_tool = EditTool::Envelope,
                "Tool=Draw" => self.active_tool = EditTool::Draw,
                "Tool=Multi" => self.active_tool = EditTool::Multi,
                "Panel=RealtimeEffects" => self.show_realtime_effects = true,
                "Panel=MixerBoard" => self.show_mixer_board = true,
                "Panel=EditLabels" => self.show_edit_labels = true,
                "Panel=Preferences" => self.preferences.open = true,
                "Panel=Export" => self.export_dialog.open = true,
                "Panel=History" => self.show_history = true,
                "Dialog=Reverb" => {
                    self.active_dialog = ActiveDialog::Reverb {
                        params: ReverbParams::default(),
                    };
                }
                "Dialog=Compressor" => {
                    self.active_dialog = ActiveDialog::Compressor {
                        params: CompressorParams::default(),
                    };
                }
                "Dialog=Amplify" => {
                    self.active_dialog = ActiveDialog::Amplify { db: -3.0 };
                }
                "Dialog=NoiseReduction" => {
                    self.active_dialog = ActiveDialog::NoiseReduction {
                        params: NoiseReductionParams::default(),
                        has_profile: self.session.noise_profile.is_some(),
                    };
                }
                "Dialog=PlotSpectrum" => {
                    let samples = self
                        .session
                        .tracks
                        .first()
                        .and_then(|t| t.render_flat().into_iter().next())
                        .unwrap_or_default();
                    self.active_dialog = ActiveDialog::PlotSpectrum {
                        samples,
                        sample_rate: self.session.sample_rate,
                        fft_size: 2048,
                        window: WindowFunc::Hann,
                    };
                }
                "Dialog=GenerateTone" => {
                    self.active_dialog = ActiveDialog::GenerateTone {
                        waveform: Waveform::Sine,
                        frequency: 440.0,
                        amplitude: 0.8,
                        duration: 1.0,
                    };
                }
                "ZoomFit" => {
                    let dur = self.session.duration_sec().max(0.5);
                    self.zoom.hpos = 0.0;
                    self.zoom.set_zoom((960.0 / dur).clamp(2.0, 200_000.0));
                }
                _ => {}
            }
        }
    }

    fn handle_screenshot_capture(&mut self, ctx: &egui::Context) {
        let Some(out_path) = self.screenshot_out.clone() else {
            return;
        };
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(img) = captured {
            let [w, h] = img.size;
            let mut buf = Vec::with_capacity(32 + w * h * 3);
            buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
            for px in &img.pixels {
                buf.push(px.r());
                buf.push(px.g());
                buf.push(px.b());
            }
            if let Some(parent) = out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&out_path, &buf);
            self.screenshot_out = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.screenshot_frame_counter = self.screenshot_frame_counter.saturating_add(1);
        if self.screenshot_frame_counter >= 4 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }

    /// Persists user preferences to `~/.config/audacity-rs/audacity-rs.cfg`.
    pub fn persist_preferences(&self) {
        SavedPrefs {
            light_theme: self.light_theme,
            sample_rate: self.session.sample_rate,
            preview_length_sec: self.preferences.preview_length_sec,
            short_seek_sec: self.preferences.short_seek_sec,
            show_clipping: self.show_clipping,
            show_rms: self.show_rms,
            beats_ruler: self.ruler_mode == RulerMode::BeatsAndMeasures,
            output_device: self.player.output_device_name().map(str::to_owned),
            input_device: self.recorder.input_device_name().map(str::to_owned),
        }
        .save();
    }

    fn is_repeatable_effect(cmd: &Command) -> bool {
        matches!(
            cmd,
            Command::Amplify { .. }
                | Command::Normalize { .. }
                | Command::LoudnessNormalize { .. }
                | Command::FadeIn
                | Command::FadeOut
                | Command::StudioFadeOut
                | Command::Invert
                | Command::Reverse
                | Command::Repeat { .. }
                | Command::Echo { .. }
                | Command::Compressor { .. }
                | Command::Limiter { .. }
                | Command::Reverb { .. }
                | Command::HighPass { .. }
                | Command::LowPass { .. }
                | Command::TruncateSilence { .. }
                | Command::BassAndTreble { .. }
                | Command::Phaser { .. }
                | Command::Wahwah { .. }
                | Command::Distortion { .. }
                | Command::ChangeSpeed { .. }
                | Command::Repair
                | Command::Tremolo { .. }
                | Command::NoiseGate { .. }
                | Command::NotchFilter { .. }
                | Command::ClickRemoval { .. }
                | Command::GraphicEq { .. }
                | Command::FilterCurveEq { .. }
                | Command::NoiseReduction { .. }
                | Command::Paulstretch { .. }
                | Command::ChangePitch { .. }
                | Command::ChangeTempo { .. }
                | Command::AutoDuck { .. }
                | Command::Delay { .. }
                | Command::AdjustableFade { .. }
                | Command::CrossfadeClips
                | Command::ClipFix { .. }
                | Command::Vocoder { .. }
        )
    }

    fn effect_display_name(cmd: &Command) -> &'static str {
        match cmd {
            Command::Amplify { .. } => "Amplify",
            Command::Normalize { .. } => "Normalize",
            Command::LoudnessNormalize { .. } => "Loudness Normalization",
            Command::FadeIn => "Fade In",
            Command::FadeOut => "Fade Out",
            Command::StudioFadeOut => "Studio Fade Out",
            Command::Invert => "Invert",
            Command::Reverse => "Reverse",
            Command::Repeat { .. } => "Repeat",
            Command::Echo { .. } => "Echo",
            Command::Compressor { .. } => "Compressor",
            Command::Limiter { .. } => "Limiter",
            Command::Reverb { .. } => "Reverb",
            Command::HighPass { .. } => "High-Pass Filter",
            Command::LowPass { .. } => "Low-Pass Filter",
            Command::TruncateSilence { .. } => "Truncate Silence",
            Command::BassAndTreble { .. } => "Bass and Treble",
            Command::Phaser { .. } => "Phaser",
            Command::Wahwah { .. } => "Wahwah",
            Command::Distortion { .. } => "Distortion",
            Command::ChangeSpeed { .. } => "Change Speed and Pitch",
            Command::Repair => "Repair",
            Command::Tremolo { .. } => "Tremolo",
            Command::NoiseGate { .. } => "Noise Gate",
            Command::NotchFilter { .. } => "Notch Filter",
            Command::ClickRemoval { .. } => "Click Removal",
            Command::GraphicEq { .. } => "Graphic EQ",
            Command::FilterCurveEq { .. } => "Filter Curve EQ",
            Command::NoiseReduction { .. } => "Noise Reduction",
            Command::Paulstretch { .. } => "Paulstretch",
            Command::ChangePitch { .. } => "Change Pitch",
            Command::ChangeTempo { .. } => "Change Tempo",
            Command::AutoDuck { .. } => "Auto Duck",
            Command::Delay { .. } => "Delay",
            Command::AdjustableFade { .. } => "Adjustable Fade",
            Command::CrossfadeClips => "Crossfade Clips",
            Command::ClipFix { .. } => "Clip Fix",
            Command::Vocoder { .. } => "Vocoder",
            _ => "Last Effect",
        }
    }

    /// Dispatches a typed `Command` through `ProjectSession`, syncs playback mix & meters, and updates status.
    pub fn dispatch(&mut self, cmd: Command) {
        if Self::is_repeatable_effect(&cmd) {
            self.last_effect = Some(cmd.clone());
        }
        let is_commit_only = matches!(cmd, Command::CommitHistory { .. });
        match self.session.execute(cmd) {
            Ok(_msg) => {
                if !is_commit_only && !self.player.is_playing() && !self.recorder.is_recording() {
                    self.status_message = "Stopped.".into();
                }
                self.sync_track_ui_state();
                self.refresh_mix_and_meters();
                self.spec_cache.clear();
            }
            Err(err) => {
                self.status_message = format!("Error: {err}");
            }
        }
    }

    /// Runs a live non-destructive effect preview (up to 6 seconds) without modifying `self.session`.
    pub fn preview_effect(&mut self, cmd: Command) {
        if self.session.tracks.is_empty() {
            return;
        }
        let mut preview_session = self.session.clone();
        if let Err(err) = preview_session.execute(cmd) {
            self.status_message = format!("Error: {err}");
            return;
        }
        let (l, r) = preview_session.mix_stereo();
        let sr = preview_session.sample_rate.round().max(1.0) as u32;
        self.player.stop();
        self.player.load_stereo(l, r, sr);
        let t0 = self.session.selection.t0();
        let raw_end = if self.session.selection.is_point() {
            preview_session.duration_sec()
        } else {
            self.session.selection.t1()
        };
        let t1 = raw_end
            .min(t0 + self.preferences.preview_length_sec.max(0.5))
            .max(t0 + 0.05);
        self.paused = false;
        self.previewing = true;
        match self.player.play_range(t0, Some(t1)) {
            Ok(()) => self.status_message = "Playing.".into(),
            Err(e) => {
                self.previewing = false;
                self.status_message = format!("Playback error: {e}");
            }
        }
    }

    /// Executes a multi-line Audacity macro script inside the live session.
    pub fn run_macro_script(&mut self, script: &str) {
        match self.session.execute_macro_script(script) {
            Ok(_) => {
                self.status_message = "Stopped.".into();
                self.sync_track_ui_state();
                self.refresh_mix_and_meters();
                self.spec_cache.clear();
            }
            Err(err) => {
                self.status_message = format!("Macro error: {err}");
            }
        }
    }

    fn sync_track_ui_state(&mut self) {
        let n = self.session.tracks.len();
        self.view_modes.resize(n, TrackViewMode::Waveform);
        self.collapsed_tracks.resize(n, false);
        if n == 0 {
            self.focused_track = 0;
        } else if self.focused_track >= n {
            self.focused_track = n - 1;
        }
    }

    /// Re-mixes tracks into the `AudioPlayer` playback buffer and updates stereo VU meter readings.
    pub fn refresh_mix_and_meters(&mut self) {
        self.previewing = false;
        let (l, r) = self.session.mix_stereo();
        self.meter_left = measure_peak_rms(&l);
        self.meter_right = measure_peak_rms(&r);
        self.player
            .load_stereo(l, r, self.session.sample_rate.round() as u32);
    }

    /// Starts (or resumes) Audacity-style playback: plays only the selected region `[t0, t1]`
    /// when a range is selected, or plays from cursor `t0` to the end of the project.
    pub fn start_playback(&mut self) {
        self.refresh_mix_and_meters();
        let res = if self.paused {
            self.paused = false;
            self.player.play()
        } else {
            let sel = self.session.selection;
            let end = if sel.is_point() { None } else { Some(sel.t1()) };
            self.player.play_range(sel.t0(), end)
        };
        match res {
            Ok(()) => self.status_message = "Playing.".into(),
            Err(e) => self.status_message = format!("Playback error: {e}"),
        }
    }

    /// Stops playback (returning playhead to selection start) or finalizes an active recording.
    pub fn stop_playback(&mut self, viewport_width: f32) {
        let was_preview = self.previewing;
        self.paused = false;
        self.previewing = false;
        self.player.stop();
        if was_preview {
            self.refresh_mix_and_meters();
        }
        self.player.seek_seconds(self.session.selection.t0());
        if self.recorder.is_recording() {
            if let Some((channels, sr)) = self.recorder.stop() {
                let n = format!("Audio {}", self.session.tracks.len() + 1);
                self.dispatch(Command::AddRecordedTrack {
                    name: Some(n),
                    sample_rate: sr,
                    channels,
                });
                self.zoom_fit(viewport_width);
            }
        }
        self.status_message = "Stopped.".into();
    }

    /// Audacity `X` shortcut: Play/Stop and Set Cursor at the current playback position.
    pub fn play_stop_and_set_cursor(&mut self, viewport_width: f32) {
        if self.player.is_playing() {
            let pos = self.player.playhead_seconds();
            self.stop_playback(viewport_width);
            let _ = self.session.execute(Command::SelectTime {
                start: pos,
                end: pos,
            });
            self.player.seek_seconds(pos);
        } else {
            self.start_playback();
        }
    }

    /// Returns the audio slice corresponding to the active selection (or full mix if point cursor).
    fn selected_mono_samples(&self) -> Vec<f32> {
        let (l, r) = self.session.mix_stereo();
        let mono: Vec<f32> = l
            .iter()
            .zip(r.iter())
            .map(|(&a, &b)| 0.5 * (a + b))
            .collect();
        if self.session.selection.is_point() || mono.is_empty() {
            return mono;
        }
        let sr = self.session.sample_rate;
        let s0 = ((self.session.selection.t0() * sr).round().max(0.0) as usize).min(mono.len());
        let s1 = ((self.session.selection.t1() * sr).round().max(0.0) as usize)
            .min(mono.len())
            .max(s0);
        if s1 > s0 {
            mono[s0..s1].to_vec()
        } else {
            mono
        }
    }

    fn snap_time(&self, t: f64) -> f64 {
        if !self.snap_enabled {
            return t.max(0.0);
        }
        let bpm = f64::from(self.tempo_bpm.max(20.0));
        let step = match self.snap_unit {
            SnapUnit::Quarter => 60.0 / bpm,
            SnapUnit::Eighth => 30.0 / bpm,
            SnapUnit::Sixteenth => 15.0 / bpm,
            SnapUnit::Seconds => 1.0,
            SnapUnit::Milliseconds => 0.001,
            SnapUnit::Samples => 1.0 / self.session.sample_rate.max(1.0),
        };
        ((t / step).round() * step).max(0.0)
    }

    fn open_path(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "aup3" {
            self.current_project_path = Some(path.clone());
            self.dispatch(Command::LoadAup3 { path });
        } else {
            self.dispatch(Command::ImportAudio { path });
        }
    }

    fn save_project(&mut self, save_as: bool) {
        if !save_as {
            if let Some(p) = self.current_project_path.clone() {
                self.dispatch(Command::SaveAup3 { path: p });
                return;
            }
        }
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Audacity Project", &["aup3"])
            .set_file_name("project.aup3")
            .save_file()
        {
            self.current_project_path = Some(path.clone());
            self.dispatch(Command::SaveAup3 { path });
        }
    }

    fn new_project(&mut self) {
        self.player.stop();
        self.recorder.stop();
        self.session = ProjectSession::new(44_100.0);
        self.current_project_path = None;
        self.last_effect = None;
        self.stored_selection = None;
        self.sync_track_ui_state();
        self.refresh_mix_and_meters();
        self.spec_cache.clear();
        self.status_message = "Stopped.".into();
    }

    fn open_metadata_dialog(&mut self) {
        let get = |k: &str| self.session.tags.get(k).unwrap_or("").to_owned();
        self.active_dialog = ActiveDialog::MetadataEditor {
            title: get("TITLE"),
            artist: get("ARTIST"),
            album: get("ALBUM"),
            track_number: get("TRACKNUMBER"),
            year: get("YEAR"),
            genre: get("GENRE"),
            comments: get("COMMENTS"),
        };
    }

    fn zoom_fit(&mut self, viewport_width: f32) {
        let dur = self.session.duration_sec();
        if dur > 0.0 {
            let canvas_w = f64::from((viewport_width - LEFT_GUTTER_WIDTH - 24.0).max(200.0));
            self.zoom.hpos = 0.0;
            self.zoom.set_zoom(canvas_w / dur);
            self.spec_cache.clear();
        }
    }

    fn zoom_to_selection(&mut self, viewport_width: f32) {
        let sel = self.session.selection;
        let span = sel.t1() - sel.t0();
        if span > 1e-6 {
            let canvas_w = f64::from((viewport_width - LEFT_GUTTER_WIDTH - 24.0).max(200.0));
            self.zoom.hpos = sel.t0();
            self.zoom.set_zoom(canvas_w / span);
            self.spec_cache.clear();
        }
    }

    fn zoom_toggle(&mut self) {
        if let Some(prev) = self.prev_zoom_toggle.take() {
            self.zoom.set_zoom(prev);
        } else {
            self.prev_zoom_toggle = Some(self.zoom.zoom());
            self.zoom.set_zoom((self.zoom.zoom() * 4.0).min(100_000.0));
        }
        self.spec_cache.clear();
    }

    fn set_selection(&mut self, start: f64, end: f64) {
        let a = start.min(end).max(0.0);
        let b = start.max(end).max(0.0);
        let _ = self
            .session
            .execute(Command::SelectTime { start: a, end: b });
        if !self.player.is_playing() {
            self.paused = false;
            self.player
                .set_play_range(a, if b > a { Some(b) } else { None });
        }
    }

    fn toggle_record(&mut self, viewport_width: f32) {
        if self.recorder.is_recording() {
            self.stop_playback(viewport_width);
        } else {
            self.player.stop();
            match self.recorder.start() {
                Ok(_) => self.status_message = "Recording.".into(),
                Err(err) => self.status_message = format!("Error: {err}"),
            }
        }
    }

    /// Draws an Audacity-style square icon button with a custom vector icon callback.
    fn transport_icon_button<F>(
        ui: &mut egui::Ui,
        size: Vec2,
        active: bool,
        light_theme: bool,
        tooltip: &str,
        draw_icon: F,
    ) -> bool
    where
        F: FnOnce(&egui::Painter, Rect),
    {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let bg = if active {
            if light_theme {
                Color32::from_rgb(194, 212, 240)
            } else {
                Color32::from_rgb(65, 95, 140)
            }
        } else if resp.hovered() {
            if light_theme {
                Color32::from_rgb(218, 222, 232)
            } else {
                Color32::from_rgb(68, 74, 88)
            }
        } else if light_theme {
            Color32::from_rgb(232, 234, 240)
        } else {
            Color32::from_rgb(48, 52, 62)
        };
        let border = if light_theme {
            Color32::from_rgb(186, 192, 204)
        } else {
            Color32::from_rgb(76, 82, 96)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 3.0, bg);
        painter.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, border));
        draw_icon(painter, rect);
        resp.on_hover_text(tooltip).clicked()
    }

    /// Draws a subtle Audacity 6-dot vertical toolbar drag grabber.
    fn draw_toolbar_grabber(ui: &mut egui::Ui, height: f32, light_theme: bool) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(8.0, height), Sense::hover());
        let p = ui.painter();
        let col = if light_theme {
            Color32::from_rgb(164, 170, 182)
        } else {
            Color32::from_rgb(86, 92, 108)
        };
        let cx = rect.center().x;
        let cy = rect.center().y;
        for row in -1..=1 {
            for col_i in [-1.5_f32, 1.5] {
                p.circle_filled(Pos2::new(cx + col_i, cy + (row as f32) * 5.0), 1.1, col);
            }
        }
    }

    /// Draws a single calibrated `-54..0 dB` meter row (Recording or Playback) that expands to
    /// `width`, matching Audacity 3.7.9's dual-channel meter with ticks, spaced L/R labels & thumb.
    fn draw_single_meter_row(
        ui: &mut egui::Ui,
        width: f32,
        is_mic: bool,
        left: MeterReading,
        right: MeterReading,
        light_theme: bool,
    ) {
        let height = 27.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let p = ui.painter_at(rect);

        let (bg, border, icon_col, text_col, bar_bg, tick_col) = if light_theme {
            (
                Color32::from_rgb(240, 241, 245),
                Color32::from_rgb(174, 180, 192),
                Color32::from_rgb(48, 54, 66),
                Color32::from_rgb(56, 62, 74),
                Color32::from_rgb(218, 222, 232),
                Color32::from_rgb(126, 132, 146),
            )
        } else {
            (
                Color32::from_rgb(32, 35, 42),
                Color32::from_rgb(76, 82, 96),
                Color32::from_rgb(210, 218, 230),
                Color32::from_rgb(185, 195, 212),
                Color32::from_rgb(20, 22, 28),
                Color32::from_rgb(110, 118, 134),
            )
        };

        p.rect_filled(rect, 2.0, bg);
        p.rect_stroke(rect, 2.0, Stroke::new(1.0_f32, border));

        // Left icon: Mic (recording) or Speaker (playback)
        let ic = Pos2::new(rect.left() + 11.0, rect.center().y);
        if is_mic {
            p.rect_filled(
                Rect::from_center_size(Pos2::new(ic.x, ic.y - 2.0), Vec2::new(5.0, 8.0)),
                2.2,
                icon_col,
            );
            p.line_segment(
                [Pos2::new(ic.x, ic.y + 3.0), Pos2::new(ic.x, ic.y + 6.5)],
                Stroke::new(1.3_f32, icon_col),
            );
            p.line_segment(
                [
                    Pos2::new(ic.x - 3.5, ic.y + 6.5),
                    Pos2::new(ic.x + 3.5, ic.y + 6.5),
                ],
                Stroke::new(1.3_f32, icon_col),
            );
        } else {
            p.rect_filled(
                Rect::from_center_size(Pos2::new(ic.x - 2.5, ic.y), Vec2::new(3.5, 5.5)),
                0.5,
                icon_col,
            );
            let cone = vec![
                Pos2::new(ic.x - 1.0, ic.y - 2.5),
                Pos2::new(ic.x + 3.5, ic.y - 5.5),
                Pos2::new(ic.x + 3.5, ic.y + 5.5),
                Pos2::new(ic.x - 1.0, ic.y + 2.5),
            ];
            p.add(egui::Shape::convex_polygon(cone, icon_col, Stroke::NONE));
        }

        // L/R labels (cleanly separated vertically) + calibrated -54..0 dB scale + ticks
        let bar_left = rect.left() + 34.0;
        let bar_w = (width - 44.0).max(120.0);
        for db in [-54, -48, -42, -36, -30, -24, -18, -12, -6, 0] {
            let frac = ((db as f32) + 60.0) / 60.0;
            let x = bar_left + bar_w * frac;
            p.text(
                Pos2::new(x, rect.top() + 1.0),
                egui::Align2::CENTER_TOP,
                format!("{db}"),
                egui::FontId::monospace(8.0),
                text_col,
            );
            p.line_segment(
                [
                    Pos2::new(x, rect.top() + 9.5),
                    Pos2::new(x, rect.top() + 12.0),
                ],
                Stroke::new(1.0_f32, tick_col),
            );
        }

        for (idx, (lbl, r)) in [("L", left), ("R", right)].iter().enumerate() {
            let y0 = rect.top() + 12.0 + (idx as f32) * 7.2;
            p.text(
                Pos2::new(rect.left() + 22.0, y0 + 2.8),
                egui::Align2::LEFT_CENTER,
                *lbl,
                egui::FontId::monospace(7.5),
                text_col,
            );
            let bar_rect = Rect::from_min_max(
                Pos2::new(bar_left, y0),
                Pos2::new(bar_left + bar_w, y0 + 5.6),
            );
            p.rect_filled(bar_rect, 1.0, bar_bg);

            let db_to_frac = |db: f64| (((db + 60.0) / 60.0).clamp(0.0, 1.0)) as f32;
            let peak_frac = db_to_frac(r.peak_db);
            let rms_frac = db_to_frac(r.rms_db);
            if peak_frac > 0.0 {
                let col = if r.peak >= 1.0 {
                    Color32::from_rgb(230, 52, 52)
                } else if r.peak_db > -6.0 {
                    Color32::from_rgb(235, 185, 45)
                } else {
                    Color32::from_rgb(58, 196, 98)
                };
                p.rect_filled(
                    Rect::from_min_max(
                        bar_rect.min,
                        Pos2::new(bar_rect.left() + bar_w * peak_frac, bar_rect.bottom()),
                    ),
                    1.0,
                    col,
                );
            }
            if rms_frac > 0.0 {
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(bar_rect.left(), bar_rect.top() + 1.0),
                        Pos2::new(bar_rect.left() + bar_w * rms_frac, bar_rect.bottom() - 1.0),
                    ),
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 95),
                );
            }
        }
        // Inline Audacity 3.7.9 volume slider thumb dot at right edge (100% level)
        let thumb_c = Pos2::new(bar_left + bar_w - 1.0, rect.top() + 18.5);
        p.circle(
            thumb_c,
            4.0,
            if light_theme {
                Color32::WHITE
            } else {
                Color32::from_rgb(66, 72, 86)
            },
            Stroke::new(1.2_f32, icon_col),
        );
    }

    /// High-contrast Audacity 3.7.9 Light / Dark `egui::Visuals` so checkboxes, radio buttons,
    /// slider grooves, and button borders remain sharp and legible in Light Mode.
    fn audacity_visuals(light: bool) -> egui::Visuals {
        let mut v = if light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        v.slider_trailing_fill = true;
        if light {
            v.panel_fill = Color32::from_rgb(240, 241, 244);
            v.window_fill = Color32::from_rgb(244, 245, 248);
            v.extreme_bg_color = Color32::WHITE;
            v.faint_bg_color = Color32::from_rgb(232, 234, 240);
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(240, 241, 244);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(180, 185, 196));
            v.widgets.inactive.bg_fill = Color32::from_rgb(228, 231, 238);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(232, 235, 242);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(138, 144, 158));
            v.widgets.inactive.fg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(38, 42, 52));
            v.widgets.hovered.bg_fill = Color32::from_rgb(214, 224, 240);
            v.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(66, 122, 212));
            v.widgets.active.bg_fill = Color32::from_rgb(192, 212, 242);
            v.widgets.active.bg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(46, 102, 198));
            v.selection.bg_fill = Color32::from_rgb(54, 118, 214);
            v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        }
        v
    }

    fn draw_menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let screen_w = ctx.screen_rect().width();
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.new_project();
                    ui.close_menu();
                }
                if ui.button("Open...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audacity Project", &["aup3"])
                        .pick_file()
                    {
                        self.current_project_path = Some(path.clone());
                        self.dispatch(Command::LoadAup3 { path });
                    }
                    ui.close_menu();
                }
                if ui.button("Save Project").clicked() {
                    self.save_project(false);
                    ui.close_menu();
                }
                if ui.button("Save Project As...").clicked() {
                    self.save_project(true);
                    ui.close_menu();
                }
                if ui.button("Backup Project...").clicked() {
                    self.save_project(true);
                    ui.close_menu();
                }
                if ui.button("Close Project").clicked() {
                    self.new_project();
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Import", |ui| {
                    if ui.button("Audio...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Audio", &["wav", "flac", "mp3", "ogg", "aiff"])
                            .pick_file()
                        {
                            self.dispatch(Command::ImportAudio { path });
                        }
                        ui.close_menu();
                    }
                    if ui.button("MIDI...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("MIDI", &["mid", "midi"])
                            .pick_file()
                        {
                            self.dispatch(Command::ImportMidi { path });
                        }
                        ui.close_menu();
                    }
                    if ui.button("Raw Data...").clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            self.dispatch(Command::SampleDataImport { path });
                        }
                        ui.close_menu();
                    }
                });
                if ui.button("Export Audio...").clicked() {
                    self.export_dialog.sample_rate = self.session.sample_rate.round() as u32;
                    self.export_dialog.open = true;
                    ui.close_menu();
                }
                ui.menu_button("Export Other", |ui| {
                    if ui.button("Export Labels...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Label Text", &["txt"])
                            .set_file_name("labels.txt")
                            .save_file()
                        {
                            let mut text = String::new();
                            for lbl in &self.session.labels.labels {
                                text.push_str(&format!(
                                    "{:.6}\t{:.6}\t{}\n",
                                    lbl.t0, lbl.t1, lbl.title
                                ));
                            }
                            let _ = std::fs::write(&path, text);
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("WAV (32-bit Float)...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("WAV Audio", &["wav"])
                            .set_file_name("export.wav")
                            .save_file()
                        {
                            self.dispatch(Command::ExportWav {
                                path,
                                format: WavFormat::Float32,
                            });
                        }
                        ui.close_menu();
                    }
                    if ui.button("WAV (16-bit PCM)...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("WAV Audio", &["wav"])
                            .set_file_name("export_16bit.wav")
                            .save_file()
                        {
                            self.dispatch(Command::ExportWav {
                                path,
                                format: WavFormat::Pcm16,
                            });
                        }
                        ui.close_menu();
                    }
                });
                ui.separator();
                if ui.button("Quit Audacity").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(self.session.undo.can_undo(), egui::Button::new("Undo"))
                    .clicked()
                {
                    self.dispatch(Command::Undo);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(self.session.undo.can_redo(), egui::Button::new("Redo"))
                    .clicked()
                {
                    self.dispatch(Command::Redo);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Cut").clicked() {
                    self.dispatch(Command::Cut);
                    ui.close_menu();
                }
                if ui.button("Delete").clicked() {
                    self.dispatch(Command::Delete);
                    ui.close_menu();
                }
                if ui.button("Copy").clicked() {
                    self.dispatch(Command::Copy);
                    ui.close_menu();
                }
                if ui.button("Paste").clicked() {
                    self.dispatch(Command::Paste);
                    ui.close_menu();
                }
                if ui.button("Duplicate").clicked() {
                    self.dispatch(Command::Duplicate);
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Remove Special", |ui| {
                    if ui.button("Cut and leave gap").clicked() {
                        self.dispatch(Command::SplitCut);
                        ui.close_menu();
                    }
                    if ui.button("Delete and leave gap").clicked() {
                        self.dispatch(Command::SplitDelete);
                        ui.close_menu();
                    }
                    if ui.button("Silence Audio").clicked() {
                        self.dispatch(Command::SilenceAudio);
                        ui.close_menu();
                    }
                    if ui.button("Trim Audio").clicked() {
                        self.dispatch(Command::Trim);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Audio Clips", |ui| {
                    if ui.button("Split").clicked() {
                        self.dispatch(Command::Split);
                        ui.close_menu();
                    }
                    if ui.button("Split New").clicked() {
                        self.dispatch(Command::SplitNew);
                        ui.close_menu();
                    }
                    if ui.button("Join").clicked() {
                        self.dispatch(Command::Join);
                        ui.close_menu();
                    }
                    if ui.button("Detach at Silences").clicked() {
                        self.dispatch(Command::Split);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Labels", |ui| {
                    if ui.button("Label Editor").clicked() {
                        self.show_edit_labels = true;
                        ui.close_menu();
                    }
                    if ui.button("Edit Labels...").clicked() {
                        self.show_edit_labels = true;
                        ui.close_menu();
                    }
                    if ui.button("Add Label at Selection").clicked() {
                        self.active_dialog = ActiveDialog::AddLabel {
                            text: String::new(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Add Label at Playback Position").clicked() {
                        let t = self.player.playhead_seconds();
                        self.dispatch(Command::AddLabel {
                            start: t,
                            end: t,
                            text: String::new(),
                        });
                        ui.close_menu();
                    }
                });
                ui.separator();
                if ui.button("Metadata...").clicked() {
                    self.open_metadata_dialog();
                    ui.close_menu();
                }
                if ui.button("Preferences...").clicked() {
                    self.preferences.open = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Select", |ui| {
                if ui.button("All").clicked() {
                    self.dispatch(Command::SelectAll);
                    ui.close_menu();
                }
                if ui.button("None").clicked() {
                    self.dispatch(Command::SelectNone);
                    ui.close_menu();
                }
                ui.menu_button("Tracks", |ui| {
                    if ui.button("In All Tracks").clicked() {
                        self.dispatch(Command::SelectAll);
                        ui.close_menu();
                    }
                    if ui.button("In All Sync-Locked Tracks").clicked() {
                        self.dispatch(Command::SelectAll);
                        ui.close_menu();
                    }
                });
                ui.separator();
                ui.menu_button("Region", |ui| {
                    if ui.button("Left at Playback Position").clicked() {
                        let t = self.player.playhead_seconds();
                        let end = self.session.selection.t1().max(t);
                        self.set_selection(t, end);
                        ui.close_menu();
                    }
                    if ui.button("Right at Playback Position").clicked() {
                        let t = self.player.playhead_seconds();
                        let start = self.session.selection.t0().min(t);
                        self.set_selection(start, t);
                        ui.close_menu();
                    }
                    if ui.button("Track Start to Cursor").clicked() {
                        let end = self.session.selection.t0();
                        self.set_selection(0.0, end);
                        ui.close_menu();
                    }
                    if ui.button("Cursor to Track End").clicked() {
                        let start = self.session.selection.t0();
                        let end = self.session.duration_sec();
                        self.set_selection(start, end);
                        ui.close_menu();
                    }
                    if ui.button("Track Start to End").clicked() {
                        self.set_selection(0.0, self.session.duration_sec());
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Store Cursor Position").clicked() {
                        let t = self.session.selection.t0();
                        self.stored_selection = Some((t, t));
                        ui.close_menu();
                    }
                    if ui.button("Cursor to Stored Cursor Position").clicked() {
                        if let Some((a, _)) = self.stored_selection {
                            let cur = self.session.selection.t0();
                            self.set_selection(cur.min(a), cur.max(a));
                        }
                        ui.close_menu();
                    }
                    if ui.button("Store Selection").clicked() {
                        self.stored_selection =
                            Some((self.session.selection.t0(), self.session.selection.t1()));
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            self.stored_selection.is_some(),
                            egui::Button::new("Retrieve Selection"),
                        )
                        .clicked()
                    {
                        if let Some((a, b)) = self.stored_selection {
                            self.set_selection(a, b);
                        }
                        ui.close_menu();
                    }
                });
                if ui.button("At Zero Crossings").clicked() {
                    self.dispatch(Command::SnapSelectionZeroCrossings);
                    ui.close_menu();
                }
            });

            ui.menu_button("View", |ui| {
                ui.menu_button("Zoom", |ui| {
                    if ui.button("Zoom In").clicked() {
                        self.zoom.zoom_by(1.5);
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                    if ui.button("Zoom Normal").clicked() {
                        self.zoom.set_zoom(86.1328125);
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                    if ui.button("Zoom Out").clicked() {
                        self.zoom.zoom_by(1.0 / 1.5);
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                    if ui.button("Zoom to Selection").clicked() {
                        self.zoom_to_selection(screen_w);
                        ui.close_menu();
                    }
                    if ui.button("Zoom Toggle").clicked() {
                        self.zoom_toggle();
                        ui.close_menu();
                    }
                });
                ui.menu_button("Track Size", |ui| {
                    if ui.button("Fit to Width").clicked() {
                        self.zoom_fit(screen_w);
                        ui.close_menu();
                    }
                    if ui.button("Fit to Height").clicked() {
                        self.collapsed_tracks.fill(false);
                        ui.close_menu();
                    }
                    if ui.button("Collapse All Tracks").clicked() {
                        self.collapsed_tracks.fill(true);
                        ui.close_menu();
                    }
                    if ui.button("Expand Collapsed Tracks").clicked() {
                        self.collapsed_tracks.fill(false);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Skip to", |ui| {
                    if ui.button("Selection Start").clicked() {
                        self.zoom.hpos = self.session.selection.t0();
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                    if ui.button("Selection End").clicked() {
                        self.zoom.hpos = self.session.selection.t1();
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                });
                ui.separator();
                if ui.checkbox(&mut self.show_history, "History...").changed() {
                    ui.close_menu();
                }
                if ui
                    .checkbox(&mut self.show_mixer_board, "Mixer Board...")
                    .changed()
                {
                    ui.close_menu();
                }
                ui.menu_button("Timeline", |ui| {
                    if ui
                        .selectable_label(
                            self.ruler_mode == RulerMode::MinutesAndSeconds,
                            "Minutes and Seconds",
                        )
                        .clicked()
                    {
                        self.ruler_mode = RulerMode::MinutesAndSeconds;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(
                            self.ruler_mode == RulerMode::BeatsAndMeasures,
                            "Beats and Measures",
                        )
                        .clicked()
                    {
                        self.ruler_mode = RulerMode::BeatsAndMeasures;
                        ui.close_menu();
                    }
                });
                ui.checkbox(&mut self.show_clipping, "Show Clipping in Waveform");
                ui.checkbox(&mut self.show_rms, "Show RMS in Waveform");
                ui.separator();
                ui.menu_button("Theme", |ui| {
                    if ui.selectable_label(self.light_theme, "Light").clicked() {
                        self.light_theme = true;
                        ui.close_menu();
                    }
                    if ui.selectable_label(!self.light_theme, "Dark").clicked() {
                        self.light_theme = false;
                        ui.close_menu();
                    }
                });
            });

            ui.menu_button("Transport", |ui| {
                if ui.button("Play/Stop").clicked() {
                    if self.player.is_playing() || self.recorder.is_recording() {
                        self.stop_playback(screen_w);
                    } else {
                        self.start_playback();
                    }
                    ui.close_menu();
                }
                if ui.button("Play/Stop and Set Cursor").clicked() {
                    self.play_stop_and_set_cursor(screen_w);
                    ui.close_menu();
                }
                if ui.button("Play Once/Stop").clicked() {
                    self.looping = false;
                    self.player.set_looping(false);
                    if self.player.is_playing() {
                        self.stop_playback(screen_w);
                    } else {
                        self.start_playback();
                    }
                    ui.close_menu();
                }
                if ui.button("Pause").clicked() {
                    if self.player.is_playing() {
                        self.player.pause();
                        self.paused = true;
                        self.status_message = "Paused.".into();
                    } else if self.paused {
                        self.start_playback();
                    }
                    ui.close_menu();
                }
                if ui.button("Stop").clicked() {
                    self.stop_playback(screen_w);
                    ui.close_menu();
                }
                if ui.button("Record").clicked() {
                    self.toggle_record(screen_w);
                    ui.close_menu();
                }
                if ui.button("Punch and Roll Record").clicked() {
                    self.toggle_record(screen_w);
                    ui.close_menu();
                }
                ui.menu_button("Looping", |ui| {
                    if ui.checkbox(&mut self.looping, "Looping").changed() {
                        self.player.set_looping(self.looping);
                        ui.close_menu();
                    }
                    if ui.button("Set Loop to Selection").clicked() {
                        self.looping = true;
                        self.player.set_looping(true);
                        ui.close_menu();
                    }
                    if ui.button("Clear Loop").clicked() {
                        self.looping = false;
                        self.player.set_looping(false);
                        ui.close_menu();
                    }
                });
                ui.separator();
                if ui.button("Rescan Audio Devices").clicked() {
                    let _ = list_output_devices();
                    let _ = list_input_devices();
                    self.status_message = "Stopped.".into();
                    ui.close_menu();
                }
                if ui.button("Audio Setup...").clicked() {
                    self.active_dialog = ActiveDialog::AudioSetup {
                        outputs: list_output_devices(),
                        inputs: list_input_devices(),
                        selected_output: self.player.output_device_name().map(str::to_owned),
                        selected_input: self.recorder.input_device_name().map(str::to_owned),
                    };
                    ui.close_menu();
                }
            });

            ui.menu_button("Tracks", |ui| {
                ui.menu_button("Add New", |ui| {
                    if ui.button("Mono Track").clicked() {
                        self.dispatch(Command::NewMonoTrack { name: None });
                        ui.close_menu();
                    }
                    if ui.button("Stereo Track").clicked() {
                        self.dispatch(Command::NewStereoTrack { name: None });
                        ui.close_menu();
                    }
                    if ui.button("Time Track").clicked() {
                        self.dispatch(Command::AddTimeTrack);
                        ui.close_menu();
                    }
                    if ui.button("Note Track").clicked() {
                        self.dispatch(Command::AddNoteTrack { name: None });
                        ui.close_menu();
                    }
                });
                ui.menu_button("Mix", |ui| {
                    if ui.button("Mix Stereo Down to Mono").clicked() {
                        self.dispatch(Command::MixStereoToMono);
                        ui.close_menu();
                    }
                    if ui.button("Mix and Render").clicked() {
                        self.dispatch(Command::MixAndRender);
                        ui.close_menu();
                    }
                    if ui.button("Mix and Render to New Track").clicked() {
                        self.dispatch(Command::MixAndRenderToNewTrack);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Mute/Unmute", |ui| {
                    if ui.button("Mute Tracks").clicked() {
                        if let Some(tr) = self.session.tracks.get_mut(self.focused_track) {
                            tr.muted = true;
                            self.refresh_mix_and_meters();
                        }
                        ui.close_menu();
                    }
                    if ui.button("Unmute Tracks").clicked() {
                        if let Some(tr) = self.session.tracks.get_mut(self.focused_track) {
                            tr.muted = false;
                            self.refresh_mix_and_meters();
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Mute All Tracks").clicked() {
                        self.dispatch(Command::MuteAllTracks);
                        ui.close_menu();
                    }
                    if ui.button("Unmute All Tracks").clicked() {
                        self.dispatch(Command::UnmuteAllTracks);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Sort Tracks", |ui| {
                    if ui.button("By Start Time").clicked() {
                        self.session.tracks.sort_by(|a, b| {
                            let ta = a.clips.first().map_or(0.0, |c| c.offset);
                            let tb = b.clips.first().map_or(0.0, |c| c.offset);
                            ta.total_cmp(&tb)
                        });
                        ui.close_menu();
                    }
                    if ui.button("By Name").clicked() {
                        self.session.tracks.sort_by_key(|a| a.name.to_lowercase());
                        ui.close_menu();
                    }
                });
                if ui.button("Resample...").clicked() {
                    self.preferences.tab = crate::panels::PrefsTab::Quality;
                    self.preferences.open = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Remove Tracks").clicked() {
                    self.dispatch(Command::RemoveTracks);
                    ui.close_menu();
                }
            });

            ui.menu_button("Generate", |ui| {
                if ui.button("Chirp...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateChirp {
                        start_freq: 220.0,
                        end_freq: 1320.0,
                        start_amp: 0.5,
                        end_amp: 0.5,
                        duration: 2.0,
                    };
                    ui.close_menu();
                }
                if ui.button("DTMF Tones...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateDtmf {
                        sequence: "555-0199".into(),
                        duration: 2.0,
                        duty_cycle: 0.55,
                        amplitude: 0.6,
                    };
                    ui.close_menu();
                }
                if ui.button("Noise...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateNoise {
                        kind: NoiseKind::Pink,
                        amplitude: 0.35,
                        duration: 2.0,
                    };
                    ui.close_menu();
                }
                if ui.button("Pluck...").clicked() {
                    self.active_dialog = ActiveDialog::GeneratePluck {
                        midi_pitch: 60,
                        gradual_fade: false,
                        duration: 1.0,
                    };
                    ui.close_menu();
                }
                if ui.button("Rhythm Track...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateRhythmTrack {
                        tempo_bpm: f64::from(self.tempo_bpm),
                        beats_per_bar: usize::from(self.time_sig_num),
                        num_bars: 4,
                    };
                    ui.close_menu();
                }
                if ui.button("Risset Drum...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateRissetDrum {
                        freq_hz: 100.0,
                        decay_sec: 1.0,
                        noise_mix: 0.25,
                        gain_db: -3.0,
                    };
                    ui.close_menu();
                }
                if ui.button("Silence...").clicked() {
                    self.dispatch(Command::Silence { duration: 1.0 });
                    ui.close_menu();
                }
                if ui.button("Tone...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateTone {
                        waveform: Waveform::Sine,
                        frequency: 440.0,
                        amplitude: 0.5,
                        duration: 2.0,
                    };
                    ui.close_menu();
                }
            });

            // Audacity 3.7.9 categorized Effect menu tree
            ui.menu_button("Effect", |ui| {
                if ui.button("Add Realtime Effects").clicked() {
                    self.show_realtime_effects = !self.show_realtime_effects;
                    ui.close_menu();
                }
                ui.separator();
                let repeat_lbl = match &self.last_effect {
                    Some(cmd) => format!("Repeat {}", Self::effect_display_name(cmd)),
                    None => "Repeat Last Effect".to_owned(),
                };
                if ui
                    .add_enabled(self.last_effect.is_some(), egui::Button::new(repeat_lbl))
                    .clicked()
                {
                    if let Some(cmd) = self.last_effect.clone() {
                        self.dispatch(cmd);
                    }
                    ui.close_menu();
                }
                ui.separator();

                ui.menu_button("Volume and Compression", |ui| {
                    if ui.button("Amplify...").clicked() {
                        self.active_dialog = ActiveDialog::Amplify { db: 3.0 };
                        ui.close_menu();
                    }
                    if ui.button("Auto Duck...").clicked() {
                        self.active_dialog = ActiveDialog::AutoDuck {
                            params: AutoDuckParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Compressor...").clicked() {
                        self.active_dialog = ActiveDialog::Compressor {
                            params: CompressorParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Limiter...").clicked() {
                        self.dispatch(Command::Limiter { limit_db: -1.0 });
                        ui.close_menu();
                    }
                    if ui.button("Loudness Normalization...").clicked() {
                        self.dispatch(Command::LoudnessNormalize { target_lufs: -23.0 });
                        ui.close_menu();
                    }
                    if ui.button("Normalize...").clicked() {
                        self.active_dialog = ActiveDialog::Normalize {
                            peak_db: -1.0,
                            remove_dc: true,
                        };
                        ui.close_menu();
                    }
                });

                ui.menu_button("Fading", |ui| {
                    if ui.button("Adjustable Fade...").clicked() {
                        self.active_dialog = ActiveDialog::AdjustableFade {
                            start_gain: 1.0,
                            end_gain: 0.0,
                            mid_fade_adjust: 0.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Crossfade Clips").clicked() {
                        self.dispatch(Command::CrossfadeClips);
                        ui.close_menu();
                    }
                    if ui.button("Crossfade Tracks").clicked() {
                        self.dispatch(Command::CrossfadeTracks {
                            constant_power: true,
                        });
                        ui.close_menu();
                    }
                    if ui.button("Fade In").clicked() {
                        self.dispatch(Command::FadeIn);
                        ui.close_menu();
                    }
                    if ui.button("Fade Out").clicked() {
                        self.dispatch(Command::FadeOut);
                        ui.close_menu();
                    }
                    if ui.button("Studio Fade Out").clicked() {
                        self.dispatch(Command::StudioFadeOut);
                        ui.close_menu();
                    }
                });

                ui.menu_button("Pitch and Tempo", |ui| {
                    if ui.button("Change Pitch...").clicked() {
                        self.active_dialog = ActiveDialog::ChangePitch { semitones: 0.0 };
                        ui.close_menu();
                    }
                    if ui.button("Change Speed and Pitch...").clicked() {
                        self.active_dialog = ActiveDialog::ChangeSpeed { percent: 0.0 };
                        ui.close_menu();
                    }
                    if ui.button("Change Tempo...").clicked() {
                        self.active_dialog = ActiveDialog::ChangeTempo {
                            percent_change: 0.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Sliding Stretch...").clicked() {
                        self.active_dialog = ActiveDialog::SlidingStretch {
                            params: SlidingStretchParams::default(),
                        };
                        ui.close_menu();
                    }
                });

                ui.menu_button("EQ and Filters", |ui| {
                    if ui.button("Bass and Treble...").clicked() {
                        self.active_dialog = ActiveDialog::BassAndTreble {
                            params: BassTrebleParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Filter Curve EQ...").clicked() {
                        self.active_dialog = ActiveDialog::FilterCurveEq {
                            points: vec![
                                (20.0, 0.0),
                                (100.0, 0.0),
                                (1000.0, 0.0),
                                (5000.0, 0.0),
                                (20000.0, 0.0),
                            ],
                        };
                        ui.close_menu();
                    }
                    if ui.button("Graphic EQ...").clicked() {
                        self.active_dialog = ActiveDialog::GraphicEq {
                            band_gains_db: [0.0; 31],
                        };
                        ui.close_menu();
                    }
                    if ui.button("High-Pass Filter...").clicked() {
                        self.active_dialog = ActiveDialog::Filter {
                            highpass: true,
                            cutoff_hz: 120.0,
                            order: 2,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Low-Pass Filter...").clicked() {
                        self.active_dialog = ActiveDialog::Filter {
                            highpass: false,
                            cutoff_hz: 4000.0,
                            order: 2,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Notch Filter...").clicked() {
                        self.active_dialog = ActiveDialog::NotchFilter {
                            freq_hz: 60.0,
                            q: 4.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Shelf Filter...").clicked() {
                        self.active_dialog = ActiveDialog::ShelfFilter {
                            high_shelf: false,
                            freq_hz: 1000.0,
                            gain_db: -6.0,
                        };
                        ui.close_menu();
                    }
                });

                ui.menu_button("Noise Removal and Repair", |ui| {
                    if ui.button("Click Removal...").clicked() {
                        self.active_dialog = ActiveDialog::ClickRemoval {
                            threshold: 200,
                            max_click_width: 20,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Clip Fix...").clicked() {
                        self.active_dialog = ActiveDialog::ClipFix {
                            threshold_pct: 95.0,
                            reduce_amp_db: -9.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Noise Gate...").clicked() {
                        self.active_dialog = ActiveDialog::NoiseGate {
                            threshold_db: -40.0,
                            level_reduction_db: -24.0,
                            attack_ms: 10.0,
                            hold_ms: 50.0,
                            release_ms: 100.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Noise Reduction...").clicked() {
                        self.active_dialog = ActiveDialog::NoiseReduction {
                            params: NoiseReductionParams::default(),
                            has_profile: self.session.noise_profile.is_some(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Repair").clicked() {
                        self.dispatch(Command::Repair);
                        ui.close_menu();
                    }
                });

                ui.menu_button("Delay and Reverb", |ui| {
                    if ui.button("Delay...").clicked() {
                        self.active_dialog = ActiveDialog::Delay {
                            params: DelayParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Echo...").clicked() {
                        self.active_dialog = ActiveDialog::Echo {
                            delay_sec: 0.15,
                            decay: 0.45,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Reverb...").clicked() {
                        self.active_dialog = ActiveDialog::Reverb {
                            params: ReverbParams::default(),
                        };
                        ui.close_menu();
                    }
                });

                ui.menu_button("Distortion and Modulation", |ui| {
                    if ui.button("Distortion...").clicked() {
                        self.active_dialog = ActiveDialog::Distortion {
                            params: DistortionParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Phaser...").clicked() {
                        self.active_dialog = ActiveDialog::Phaser {
                            params: PhaserParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Tremolo...").clicked() {
                        self.active_dialog = ActiveDialog::Tremolo {
                            freq_hz: 4.0,
                            wetness_pct: 40.0,
                            phase_deg: 0.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Vocoder...").clicked() {
                        self.active_dialog = ActiveDialog::Vocoder { num_bands: 40 };
                        ui.close_menu();
                    }
                    if ui.button("Wahwah...").clicked() {
                        self.active_dialog = ActiveDialog::Wahwah {
                            params: WahwahParams::default(),
                        };
                        ui.close_menu();
                    }
                });

                ui.menu_button("Special", |ui| {
                    if ui.button("Invert").clicked() {
                        self.dispatch(Command::Invert);
                        ui.close_menu();
                    }
                    if ui.button("Paulstretch...").clicked() {
                        self.active_dialog = ActiveDialog::Paulstretch {
                            stretch_factor: 10.0,
                            time_resolution_sec: 0.25,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Repeat...").clicked() {
                        self.dispatch(Command::Repeat { count: 1 });
                        ui.close_menu();
                    }
                    if ui.button("Reverse").clicked() {
                        self.dispatch(Command::Reverse);
                        ui.close_menu();
                    }
                    if ui.button("Truncate Silence...").clicked() {
                        self.dispatch(Command::TruncateSilence {
                            threshold_db: -40.0,
                            min_duration_sec: 0.5,
                            truncate_to_sec: 0.1,
                        });
                        ui.close_menu();
                    }
                });

                ui.menu_button("Spectral Tools", |ui| {
                    if ui.button("Spectral Delete...").clicked() {
                        self.active_dialog = ActiveDialog::SpectralTool {
                            mode: SpectralToolMode::Delete,
                            f_low: 500.0,
                            f_high: 2000.0,
                            gain_db: 0.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Spectral Edit Multi Tool...").clicked() {
                        self.active_dialog = ActiveDialog::SpectralTool {
                            mode: SpectralToolMode::Multi,
                            f_low: 500.0,
                            f_high: 2000.0,
                            gain_db: 0.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Spectral Edit Parametric EQ...").clicked() {
                        self.active_dialog = ActiveDialog::SpectralTool {
                            mode: SpectralToolMode::ParametricEq,
                            f_low: 500.0,
                            f_high: 2000.0,
                            gain_db: -6.0,
                        };
                        ui.close_menu();
                    }
                    if ui.button("Spectral Edit Shelves...").clicked() {
                        self.active_dialog = ActiveDialog::SpectralTool {
                            mode: SpectralToolMode::Shelves,
                            f_low: 500.0,
                            f_high: 4000.0,
                            gain_db: -6.0,
                        };
                        ui.close_menu();
                    }
                });

                ui.menu_button("Legacy", |ui| {
                    if ui.button("Legacy Compressor...").clicked() {
                        self.active_dialog = ActiveDialog::LegacyCompressor {
                            params: LegacyCompressorParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Legacy Limiter...").clicked() {
                        self.dispatch(Command::Limiter { limit_db: -1.0 });
                        ui.close_menu();
                    }
                });
            });

            ui.menu_button("Analyze", |ui| {
                if ui.button("Beat Finder...").clicked() {
                    self.active_dialog = ActiveDialog::BeatFinder {
                        threshold_pct: 65.0,
                    };
                    ui.close_menu();
                }
                if ui.button("Detect Tempo").clicked() {
                    let samples = self.selected_mono_samples();
                    let bpm = detect_tempo_bpm(&samples, self.session.sample_rate);
                    if let Some(v) = bpm {
                        self.tempo_bpm = (v as f32).clamp(30.0, 300.0);
                    }
                    self.active_dialog = ActiveDialog::DetectTempoResult { bpm };
                    ui.close_menu();
                }
                if ui.button("Contrast...").clicked() {
                    let samples = self.selected_mono_samples();
                    let rms_db = measure_contrast_rms_db(&samples);
                    let duration_sec = (samples.len() as f64) / self.session.sample_rate.max(1.0);
                    self.active_dialog = ActiveDialog::ContrastResult {
                        rms_db,
                        duration_sec,
                    };
                    ui.close_menu();
                }
                if ui.button("Find Clipping...").clicked() {
                    self.dispatch(Command::FindClipping {
                        start_threshold: 3,
                        stop_threshold: 3,
                    });
                    ui.close_menu();
                }
                if ui.button("Label Sounds...").clicked() {
                    self.active_dialog = ActiveDialog::LabelSounds {
                        threshold_db: -30.0,
                        min_silence_sec: 0.5,
                        min_sound_sec: 0.2,
                    };
                    ui.close_menu();
                }
                if ui.button("Measure RMS").clicked() {
                    let samples = self.selected_mono_samples();
                    self.active_dialog = ActiveDialog::MeasureRmsResult {
                        rms_db: analyze_measure_rms(&samples),
                    };
                    ui.close_menu();
                }
                if ui.button("Plot Spectrum...").clicked() {
                    let samples = self.selected_mono_samples();
                    self.active_dialog = ActiveDialog::PlotSpectrum {
                        samples,
                        sample_rate: self.session.sample_rate,
                        fft_size: 1024,
                        window: WindowFunc::Hann,
                    };
                    ui.close_menu();
                }
            });

            ui.menu_button("Tools", |ui| {
                if ui.button("Macro Manager...").clicked() {
                    self.active_dialog = ActiveDialog::MacroRunner {
                        script: "NewStereoTrack: Name=\"Demo\"\nTone: Frequency=440 Amplitude=0.5 Waveform=\"Sine\" Duration=1.5\nSelectTime: Start=0.0 End=0.25\nFadeIn:\nSelectTime: Start=1.25 End=1.5\nFadeOut:\nSelectAll:".into(),
                    };
                    ui.close_menu();
                }
                if ui.button("Regular Interval Labels...").clicked() {
                    self.active_dialog = ActiveDialog::RegularIntervalLabels {
                        interval_sec: 1.0,
                        prefix: "Label ".into(),
                    };
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Sample Data Export...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("CSV / Text", &["csv", "txt"])
                        .set_file_name("samples.csv")
                        .save_file()
                    {
                        self.dispatch(Command::SampleDataExport {
                            path,
                            csv: true,
                            max_samples: 100_000,
                        });
                    }
                    ui.close_menu();
                }
                if ui.button("Sample Data Import...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Text / CSV", &["txt", "csv"])
                        .pick_file()
                    {
                        self.dispatch(Command::SampleDataImport { path });
                    }
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("About Audacity").clicked() {
                    self.active_dialog = ActiveDialog::AboutAudacity;
                    ui.close_menu();
                }
            });
        });
    }

    fn draw_transport_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let icon_fg = if self.light_theme {
            Color32::from_rgb(42, 46, 56)
        } else {
            Color32::from_rgb(220, 226, 236)
        };
        let muted_fg = if self.light_theme {
            Color32::from_rgb(164, 170, 182)
        } else {
            Color32::from_rgb(92, 98, 112)
        };
        let has_audio = !self.session.tracks.is_empty();
        let can_stop = self.player.is_playing() || self.recorder.is_recording() || self.paused;
        let btn_sz = Vec2::new(42.0, 44.0);
        let small_sz = Vec2::new(24.0, 22.0);
        let light = self.light_theme;
        let screen_w = ctx.screen_rect().width();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            Self::draw_toolbar_grabber(ui, 44.0, light);

            // Pause
            if Self::transport_icon_button(ui, btn_sz, self.paused, light, "Pause", |p, r| {
                let c = r.center();
                let col = if has_audio || can_stop {
                    icon_fg
                } else {
                    muted_fg
                };
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x - 4.0, c.y), Vec2::new(3.5, 13.0)),
                    0.5,
                    col,
                );
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + 4.0, c.y), Vec2::new(3.5, 13.0)),
                    0.5,
                    col,
                );
            }) {
                if self.player.is_playing() {
                    self.player.pause();
                    self.paused = true;
                    self.status_message = "Paused.".into();
                } else if self.paused {
                    self.start_playback();
                }
            }

            // Play
            let playing = self.player.is_playing();
            if Self::transport_icon_button(ui, btn_sz, playing, light, "Play", |p, r| {
                let c = r.center();
                let tri = vec![
                    Pos2::new(c.x - 5.0, c.y - 7.0),
                    Pos2::new(c.x - 5.0, c.y + 7.0),
                    Pos2::new(c.x + 7.0, c.y),
                ];
                let play_col = if has_audio {
                    Color32::from_rgb(46, 168, 86)
                } else if light {
                    Color32::from_rgb(168, 192, 184)
                } else {
                    Color32::from_rgb(76, 102, 92)
                };
                p.add(egui::Shape::convex_polygon(tri, play_col, Stroke::NONE));
            }) {
                self.start_playback();
            }

            // Stop
            if Self::transport_icon_button(ui, btn_sz, false, light, "Stop", |p, r| {
                let col = if can_stop { icon_fg } else { muted_fg };
                p.rect_filled(
                    Rect::from_center_size(r.center(), Vec2::splat(12.0)),
                    1.0,
                    col,
                );
            }) {
                self.stop_playback(screen_w);
            }

            // Skip to Start
            if Self::transport_icon_button(ui, btn_sz, false, light, "Skip to Start", |p, r| {
                let c = r.center();
                let col = if has_audio { icon_fg } else { muted_fg };
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x - 6.0, c.y), Vec2::new(2.5, 12.0)),
                    0.0,
                    col,
                );
                let tri = vec![
                    Pos2::new(c.x + 6.0, c.y - 6.0),
                    Pos2::new(c.x + 6.0, c.y + 6.0),
                    Pos2::new(c.x - 3.5, c.y),
                ];
                p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
            }) {
                self.player.seek_seconds(0.0);
                self.set_selection(0.0, 0.0);
            }

            // Skip to End
            if Self::transport_icon_button(ui, btn_sz, false, light, "Skip to End", |p, r| {
                let c = r.center();
                let col = if has_audio { icon_fg } else { muted_fg };
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + 6.0, c.y), Vec2::new(2.5, 12.0)),
                    0.0,
                    col,
                );
                let tri = vec![
                    Pos2::new(c.x - 6.0, c.y - 6.0),
                    Pos2::new(c.x - 6.0, c.y + 6.0),
                    Pos2::new(c.x + 3.5, c.y),
                ];
                p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
            }) {
                let end = self.session.duration_sec();
                self.player.seek_seconds(end);
                self.set_selection(end, end);
            }

            // Record
            let is_rec = self.recorder.is_recording();
            if Self::transport_icon_button(ui, btn_sz, is_rec, light, "Record", |p, r| {
                p.circle_filled(r.center(), 6.5, Color32::from_rgb(205, 48, 48));
            }) {
                self.toggle_record(screen_w);
            }

            // Loop toggle (vector repeat arrows matching Audacity 3.7.9!)
            if Self::transport_icon_button(ui, btn_sz, self.looping, light, "Loop", |p, r| {
                let c = r.center();
                let s = Stroke::new(1.6_f32, icon_fg);
                // Top right-pointing arrow
                p.line_segment(
                    [
                        Pos2::new(c.x - 6.0, c.y - 4.0),
                        Pos2::new(c.x + 6.0, c.y - 4.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        Pos2::new(c.x + 3.0, c.y - 7.0),
                        Pos2::new(c.x + 6.0, c.y - 4.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        Pos2::new(c.x + 3.0, c.y - 1.0),
                        Pos2::new(c.x + 6.0, c.y - 4.0),
                    ],
                    s,
                );
                // Bottom left-pointing arrow
                p.line_segment(
                    [
                        Pos2::new(c.x + 6.0, c.y + 4.0),
                        Pos2::new(c.x - 6.0, c.y + 4.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        Pos2::new(c.x - 3.0, c.y + 1.0),
                        Pos2::new(c.x - 6.0, c.y + 4.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        Pos2::new(c.x - 3.0, c.y + 7.0),
                        Pos2::new(c.x - 6.0, c.y + 4.0),
                    ],
                    s,
                );
            }) {
                self.looping = !self.looping;
                self.player.set_looping(self.looping);
            }

            ui.separator();

            // 2x2 Audacity Tools Grid (Selection / Envelope / Draw / Multi-Tool)
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                ui.horizontal(|ui| {
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        self.active_tool == EditTool::Selection,
                        light,
                        "Selection Tool",
                        |p, r| {
                            let c = r.center();
                            let s = Stroke::new(1.4_f32, icon_fg);
                            p.line_segment(
                                [Pos2::new(c.x, c.y - 6.0), Pos2::new(c.x, c.y + 6.0)],
                                s,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 3.0, c.y - 6.0),
                                    Pos2::new(c.x + 3.0, c.y - 6.0),
                                ],
                                s,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 3.0, c.y + 6.0),
                                    Pos2::new(c.x + 3.0, c.y + 6.0),
                                ],
                                s,
                            );
                        },
                    ) {
                        self.active_tool = EditTool::Selection;
                    }
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        self.active_tool == EditTool::Envelope,
                        light,
                        "Envelope Tool",
                        |p, r| {
                            let c = r.center();
                            let s = Stroke::new(1.3_f32, icon_fg);
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 5.0, c.y + 3.0),
                                    Pos2::new(c.x + 5.0, c.y - 3.0),
                                ],
                                s,
                            );
                            p.circle_filled(Pos2::new(c.x - 5.0, c.y + 3.0), 2.0, icon_fg);
                            p.circle_filled(Pos2::new(c.x + 5.0, c.y - 3.0), 2.0, icon_fg);
                        },
                    ) {
                        self.active_tool = EditTool::Envelope;
                    }
                });
                ui.horizontal(|ui| {
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        self.active_tool == EditTool::Draw,
                        light,
                        "Draw Tool",
                        |p, r| {
                            let c = r.center();
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 4.0, c.y + 5.0),
                                    Pos2::new(c.x + 4.0, c.y - 5.0),
                                ],
                                Stroke::new(2.0_f32, icon_fg),
                            );
                        },
                    ) {
                        self.active_tool = EditTool::Draw;
                    }
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        self.active_tool == EditTool::Multi,
                        light,
                        "Multi-Tool",
                        |p, r| {
                            p.text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                "*",
                                egui::FontId::monospace(14.0),
                                icon_fg,
                            );
                        },
                    ) {
                        self.active_tool = EditTool::Multi;
                    }
                });
            });

            Self::draw_toolbar_grabber(ui, 44.0, light);

            // Symmetric 2x6 Audacity Edit & Zoom Vector Icon Toolbar (zero ASCII letters, zero gaps)
            let s_ico = Stroke::new(1.3_f32, icon_fg);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                ui.horizontal(|ui| {
                    // Cut (vector scissors)
                    if Self::transport_icon_button(ui, small_sz, false, light, "Cut", |p, r| {
                        let c = r.center();
                        p.circle_stroke(Pos2::new(c.x - 4.0, c.y + 4.0), 2.2, s_ico);
                        p.circle_stroke(Pos2::new(c.x + 4.0, c.y + 4.0), 2.2, s_ico);
                        p.line_segment(
                            [
                                Pos2::new(c.x - 3.0, c.y + 2.0),
                                Pos2::new(c.x + 4.0, c.y - 5.0),
                            ],
                            s_ico,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x + 3.0, c.y + 2.0),
                                Pos2::new(c.x - 4.0, c.y - 5.0),
                            ],
                            s_ico,
                        );
                    }) {
                        self.dispatch(Command::Cut);
                    }
                    // Copy (overlapping pages)
                    if Self::transport_icon_button(ui, small_sz, false, light, "Copy", |p, r| {
                        let c = r.center();
                        p.rect_stroke(
                            Rect::from_center_size(
                                Pos2::new(c.x - 2.0, c.y - 1.5),
                                Vec2::new(7.0, 9.0),
                            ),
                            1.0,
                            s_ico,
                        );
                        p.rect_stroke(
                            Rect::from_center_size(
                                Pos2::new(c.x + 2.0, c.y + 1.5),
                                Vec2::new(7.0, 9.0),
                            ),
                            1.0,
                            s_ico,
                        );
                    }) {
                        self.dispatch(Command::Copy);
                    }
                    // Paste (clipboard)
                    if Self::transport_icon_button(ui, small_sz, false, light, "Paste", |p, r| {
                        let c = r.center();
                        p.rect_stroke(
                            Rect::from_center_size(Pos2::new(c.x, c.y + 1.0), Vec2::new(9.0, 10.0)),
                            1.0,
                            s_ico,
                        );
                        p.rect_filled(
                            Rect::from_center_size(Pos2::new(c.x, c.y - 4.5), Vec2::new(5.0, 2.5)),
                            0.5,
                            icon_fg,
                        );
                    }) {
                        self.dispatch(Command::Paste);
                    }
                    // Trim Audio (bracketed waveform)
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        false,
                        light,
                        "Trim Audio",
                        |p, r| {
                            let c = r.center();
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 6.0, c.y - 5.0),
                                    Pos2::new(c.x - 6.0, c.y + 5.0),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x + 6.0, c.y - 5.0),
                                    Pos2::new(c.x + 6.0, c.y + 5.0),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x - 3.0, c.y), Pos2::new(c.x - 1.0, c.y - 4.0)],
                                s_ico,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 1.0, c.y - 4.0),
                                    Pos2::new(c.x + 1.0, c.y + 4.0),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x + 1.0, c.y + 4.0), Pos2::new(c.x + 3.0, c.y)],
                                s_ico,
                            );
                        },
                    ) {
                        self.dispatch(Command::Trim);
                    }
                    // Silence Audio (flat center gap between waveform edges)
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        false,
                        light,
                        "Silence Audio",
                        |p, r| {
                            let c = r.center();
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 7.0, c.y - 3.5),
                                    Pos2::new(c.x - 7.0, c.y + 3.5),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x + 4.0, c.y)],
                                s_ico,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x + 7.0, c.y - 3.5),
                                    Pos2::new(c.x + 7.0, c.y + 3.5),
                                ],
                                s_ico,
                            );
                        },
                    ) {
                        self.dispatch(Command::SilenceAudio);
                    }
                    // Undo (left curved arrow)
                    if Self::transport_icon_button(ui, small_sz, false, light, "Undo", |p, r| {
                        let c = r.center();
                        let col = if self.session.undo.can_undo() {
                            icon_fg
                        } else {
                            muted_fg
                        };
                        let st = Stroke::new(1.5_f32, col);
                        p.line_segment(
                            [
                                Pos2::new(c.x - 5.0, c.y - 1.0),
                                Pos2::new(c.x + 4.0, c.y - 1.0),
                            ],
                            st,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x + 4.0, c.y - 1.0),
                                Pos2::new(c.x + 4.0, c.y + 4.0),
                            ],
                            st,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x - 5.0, c.y - 1.0),
                                Pos2::new(c.x - 1.5, c.y - 4.5),
                            ],
                            st,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x - 5.0, c.y - 1.0),
                                Pos2::new(c.x - 1.5, c.y + 2.5),
                            ],
                            st,
                        );
                    }) {
                        self.dispatch(Command::Undo);
                    }
                });
                ui.horizontal(|ui| {
                    // Zoom In (magnifying glass +)
                    if Self::transport_icon_button(ui, small_sz, false, light, "Zoom In", |p, r| {
                        let c = r.center();
                        let lens = Pos2::new(c.x - 1.5, c.y - 1.5);
                        p.circle_stroke(lens, 4.5, s_ico);
                        p.line_segment(
                            [
                                Pos2::new(lens.x + 3.2, lens.y + 3.2),
                                Pos2::new(c.x + 6.0, c.y + 6.0),
                            ],
                            s_ico,
                        );
                        p.line_segment(
                            [
                                Pos2::new(lens.x - 2.2, lens.y),
                                Pos2::new(lens.x + 2.2, lens.y),
                            ],
                            s_ico,
                        );
                        p.line_segment(
                            [
                                Pos2::new(lens.x, lens.y - 2.2),
                                Pos2::new(lens.x, lens.y + 2.2),
                            ],
                            s_ico,
                        );
                    }) {
                        self.zoom.zoom_by(1.5);
                        self.spec_cache.clear();
                    }
                    // Zoom Out (magnifying glass -)
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        false,
                        light,
                        "Zoom Out",
                        |p, r| {
                            let c = r.center();
                            let lens = Pos2::new(c.x - 1.5, c.y - 1.5);
                            p.circle_stroke(lens, 4.5, s_ico);
                            p.line_segment(
                                [
                                    Pos2::new(lens.x + 3.2, lens.y + 3.2),
                                    Pos2::new(c.x + 6.0, c.y + 6.0),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(lens.x - 2.2, lens.y),
                                    Pos2::new(lens.x + 2.2, lens.y),
                                ],
                                s_ico,
                            );
                        },
                    ) {
                        self.zoom.zoom_by(1.0 / 1.5);
                        self.spec_cache.clear();
                    }
                    // Fit Selection to Width (inward brackets + arrows)
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        false,
                        light,
                        "Fit Selection to Width",
                        |p, r| {
                            let c = r.center();
                            p.line_segment(
                                [
                                    Pos2::new(c.x - 6.0, c.y - 4.0),
                                    Pos2::new(c.x - 6.0, c.y + 4.0),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x + 6.0, c.y - 4.0),
                                    Pos2::new(c.x + 6.0, c.y + 4.0),
                                ],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x + 4.0, c.y)],
                                s_ico,
                            );
                            p.circle_filled(c, 1.5, icon_fg);
                        },
                    ) {
                        self.zoom_to_selection(screen_w);
                    }
                    // Fit Project to Width (double arrow)
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        false,
                        light,
                        "Fit Project to Width",
                        |p, r| {
                            let c = r.center();
                            p.line_segment(
                                [Pos2::new(c.x - 6.5, c.y), Pos2::new(c.x + 6.5, c.y)],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x - 6.5, c.y), Pos2::new(c.x - 3.5, c.y - 3.0)],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x - 6.5, c.y), Pos2::new(c.x - 3.5, c.y + 3.0)],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x + 6.5, c.y), Pos2::new(c.x + 3.5, c.y - 3.0)],
                                s_ico,
                            );
                            p.line_segment(
                                [Pos2::new(c.x + 6.5, c.y), Pos2::new(c.x + 3.5, c.y + 3.0)],
                                s_ico,
                            );
                        },
                    ) {
                        self.zoom_fit(screen_w);
                    }
                    // Zoom Toggle (magnifying glass dot)
                    if Self::transport_icon_button(
                        ui,
                        small_sz,
                        false,
                        light,
                        "Zoom Toggle",
                        |p, r| {
                            let c = r.center();
                            let lens = Pos2::new(c.x - 1.5, c.y - 1.5);
                            p.circle_stroke(lens, 4.5, s_ico);
                            p.line_segment(
                                [
                                    Pos2::new(lens.x + 3.2, lens.y + 3.2),
                                    Pos2::new(c.x + 6.0, c.y + 6.0),
                                ],
                                s_ico,
                            );
                            p.circle_filled(lens, 1.4, icon_fg);
                        },
                    ) {
                        self.zoom_toggle();
                    }
                    // Redo (right curved arrow)
                    if Self::transport_icon_button(ui, small_sz, false, light, "Redo", |p, r| {
                        let c = r.center();
                        let col = if self.session.undo.can_redo() {
                            icon_fg
                        } else {
                            muted_fg
                        };
                        let st = Stroke::new(1.5_f32, col);
                        p.line_segment(
                            [
                                Pos2::new(c.x - 4.0, c.y - 1.0),
                                Pos2::new(c.x + 5.0, c.y - 1.0),
                            ],
                            st,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x - 4.0, c.y - 1.0),
                                Pos2::new(c.x - 4.0, c.y + 4.0),
                            ],
                            st,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x + 5.0, c.y - 1.0),
                                Pos2::new(c.x + 1.5, c.y - 4.5),
                            ],
                            st,
                        );
                        p.line_segment(
                            [
                                Pos2::new(c.x + 5.0, c.y - 1.0),
                                Pos2::new(c.x + 1.5, c.y + 2.5),
                            ],
                            st,
                        );
                    }) {
                        self.dispatch(Command::Redo);
                    }
                });
            });

            Self::draw_toolbar_grabber(ui, 44.0, light);

            // Audio Setup toolbar dropdown (zero Unicode tofu glyphs!)
            ui.menu_button("Audio Setup", |ui| {
                ui.menu_button("Playback Device", |ui| {
                    let cur = self.player.output_device_name().map(str::to_owned);
                    if ui.selectable_label(cur.is_none(), "Default").clicked() {
                        self.player.set_output_device(None);
                        ui.close_menu();
                    }
                    for dev in list_output_devices() {
                        if ui
                            .selectable_label(cur.as_deref() == Some(dev.as_str()), &dev)
                            .clicked()
                        {
                            self.player.set_output_device(Some(dev));
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Recording Device", |ui| {
                    let cur = self.recorder.input_device_name().map(str::to_owned);
                    if ui.selectable_label(cur.is_none(), "Default").clicked() {
                        self.recorder.set_input_device(None);
                        ui.close_menu();
                    }
                    for dev in list_input_devices() {
                        if ui
                            .selectable_label(cur.as_deref() == Some(dev.as_str()), &dev)
                            .clicked()
                        {
                            self.recorder.set_input_device(Some(dev));
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                if ui.button("Audio Settings...").clicked() {
                    self.active_dialog = ActiveDialog::AudioSetup {
                        outputs: list_output_devices(),
                        inputs: list_input_devices(),
                        selected_output: self.player.output_device_name().map(str::to_owned),
                        selected_input: self.recorder.input_device_name().map(str::to_owned),
                    };
                    ui.close_menu();
                }
            });

            // Full-width dual stacked Audacity 3.7.9 meters: Recording (Mic) above Playback (Speaker)!
            let rec_meters = if self.recorder.is_recording() {
                self.recorder.live_meters()
            } else {
                (measure_peak_rms(&[]), measure_peak_rms(&[]))
            };
            let play_meters = if self.player.is_playing() {
                self.player.live_meters()
            } else {
                (measure_peak_rms(&[]), measure_peak_rms(&[]))
            };
            Self::draw_toolbar_grabber(ui, 44.0, light);
            let meter_w = (ui.available_width() - 6.0).max(260.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                Self::draw_single_meter_row(ui, meter_w, true, rec_meters.0, rec_meters.1, light);
                Self::draw_single_meter_row(
                    ui,
                    meter_w,
                    false,
                    play_meters.0,
                    play_meters.1,
                    light,
                );
            });
        });
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let screen_w = ctx.screen_rect().width();
        let (cmd, shift, alt) =
            ctx.input(|i| (i.modifiers.command, i.modifiers.shift, i.modifiers.alt));
        let key = |k: egui::Key| ctx.input(|i| i.key_pressed(k));

        // Command-modified shortcuts
        if cmd {
            if shift && key(egui::Key::Z) {
                self.dispatch(Command::Redo);
            } else if key(egui::Key::Z) {
                self.dispatch(Command::Undo);
            } else if alt && key(egui::Key::X) {
                self.dispatch(Command::SplitCut);
            } else if alt && key(egui::Key::K) {
                self.dispatch(Command::SplitDelete);
            } else if alt && key(egui::Key::I) {
                self.dispatch(Command::SplitNew);
            } else if shift && key(egui::Key::A) {
                self.dispatch(Command::SelectNone);
            } else if key(egui::Key::A) {
                self.dispatch(Command::SelectAll);
            } else if key(egui::Key::X) {
                self.dispatch(Command::Cut);
            } else if key(egui::Key::C) {
                self.dispatch(Command::Copy);
            } else if key(egui::Key::V) {
                self.dispatch(Command::Paste);
            } else if key(egui::Key::K) {
                self.dispatch(Command::Delete);
            } else if key(egui::Key::D) {
                self.dispatch(Command::Duplicate);
            } else if key(egui::Key::L) {
                self.dispatch(Command::SilenceAudio);
            } else if key(egui::Key::T) {
                self.dispatch(Command::Trim);
            } else if key(egui::Key::I) {
                self.dispatch(Command::Split);
            } else if key(egui::Key::J) {
                self.dispatch(Command::Join);
            } else if key(egui::Key::B) {
                self.active_dialog = ActiveDialog::AddLabel {
                    text: String::new(),
                };
            } else if key(egui::Key::R) {
                if let Some(last) = self.last_effect.clone() {
                    self.dispatch(last);
                }
            } else if shift && key(egui::Key::U) {
                self.dispatch(Command::UnmuteAllTracks);
            } else if key(egui::Key::U) {
                self.dispatch(Command::MuteAllTracks);
            } else if shift && key(egui::Key::M) {
                self.dispatch(Command::MixAndRenderToNewTrack);
            } else if key(egui::Key::N) || key(egui::Key::W) {
                self.new_project();
            } else if key(egui::Key::Q) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if key(egui::Key::S) {
                self.save_project(shift);
            } else if key(egui::Key::O) {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Audacity / Audio", &["aup3", "wav", "flac", "mp3", "ogg"])
                    .pick_file()
                {
                    self.open_path(path);
                }
            } else if key(egui::Key::Num1) || key(egui::Key::Plus) || key(egui::Key::Equals) {
                self.zoom.zoom_by(1.5);
                self.spec_cache.clear();
            } else if key(egui::Key::Num2) {
                self.zoom.set_zoom(86.1328125);
                self.spec_cache.clear();
            } else if key(egui::Key::Num3) || key(egui::Key::Minus) {
                self.zoom.zoom_by(1.0 / 1.5);
                self.spec_cache.clear();
            } else if shift && key(egui::Key::E) {
                self.export_dialog.sample_rate = self.session.sample_rate.round() as u32;
                self.export_dialog.open = true;
            } else if key(egui::Key::Comma) {
                self.preferences.open = true;
            } else if key(egui::Key::E) {
                self.zoom_to_selection(screen_w);
            } else if key(egui::Key::F) {
                self.zoom_fit(screen_w);
            } else if key(egui::Key::OpenBracket) {
                self.zoom.hpos = self.session.selection.t0();
                self.spec_cache.clear();
            } else if key(egui::Key::CloseBracket) {
                self.zoom.hpos = self.session.selection.t1();
                self.spec_cache.clear();
            }
            return;
        }

        // Unmodified / Shift-only shortcuts
        if (key(egui::Key::Delete) || key(egui::Key::Backspace))
            && !self.session.selection.is_point()
        {
            self.dispatch(Command::Delete);
        } else if key(egui::Key::Space) {
            if self.player.is_playing() || self.recorder.is_recording() {
                self.stop_playback(screen_w);
            } else {
                self.start_playback();
            }
        } else if key(egui::Key::X) {
            self.play_stop_and_set_cursor(screen_w);
        } else if key(egui::Key::P) {
            if self.player.is_playing() {
                self.player.pause();
                self.paused = true;
                self.status_message = "Paused.".into();
            } else if self.paused {
                self.start_playback();
            }
        } else if key(egui::Key::R) {
            self.toggle_record(screen_w);
        } else if key(egui::Key::E) {
            self.show_realtime_effects = !self.show_realtime_effects;
        } else if key(egui::Key::L) {
            self.looping = !self.looping;
            self.player.set_looping(self.looping);
        } else if shift && key(egui::Key::Z) {
            self.zoom_toggle();
        } else if key(egui::Key::Z) {
            self.dispatch(Command::SnapSelectionZeroCrossings);
        } else if shift && key(egui::Key::J) {
            let end = self.session.selection.t0();
            self.set_selection(0.0, end);
        } else if shift && key(egui::Key::K) {
            let start = self.session.selection.t0();
            let end = self.session.duration_sec();
            self.set_selection(start, end);
        } else if key(egui::Key::J) || key(egui::Key::Home) {
            self.player.seek_seconds(0.0);
            self.set_selection(0.0, 0.0);
        } else if key(egui::Key::K) || key(egui::Key::End) {
            let end = self.session.duration_sec();
            self.player.seek_seconds(end);
            self.set_selection(end, end);
        } else if key(egui::Key::OpenBracket) {
            let t = self.player.playhead_seconds();
            let end = self.session.selection.t1().max(t);
            self.set_selection(t, end);
        } else if key(egui::Key::CloseBracket) {
            let t = self.player.playhead_seconds();
            let start = self.session.selection.t0().min(t);
            self.set_selection(start, t);
        } else if key(egui::Key::Comma) {
            let t = (self.player.playhead_seconds() - self.preferences.short_seek_sec).max(0.0);
            self.player.seek_seconds(t);
            self.set_selection(t, t);
        } else if key(egui::Key::Period) {
            let t = (self.player.playhead_seconds() + self.preferences.short_seek_sec)
                .min(self.session.duration_sec());
            self.player.seek_seconds(t);
            self.set_selection(t, t);
        } else if key(egui::Key::ArrowLeft) {
            let step = (15.0 / self.zoom.zoom().max(1.0)).clamp(0.005, 1.0);
            let t = (self.session.selection.t0() - step).max(0.0);
            self.set_selection(t, t);
            self.player.seek_seconds(t);
        } else if key(egui::Key::ArrowRight) {
            let step = (15.0 / self.zoom.zoom().max(1.0)).clamp(0.005, 1.0);
            let t = (self.session.selection.t0() + step).min(self.session.duration_sec());
            self.set_selection(t, t);
            self.player.seek_seconds(t);
        } else if key(egui::Key::F1) {
            self.active_tool = EditTool::Selection;
        } else if key(egui::Key::F2) {
            self.active_tool = EditTool::Envelope;
        } else if key(egui::Key::F3) {
            self.active_tool = EditTool::Draw;
        } else if key(egui::Key::F6) {
            self.active_tool = EditTool::Multi;
        } else if key(egui::Key::ArrowUp) && self.focused_track > 0 {
            self.focused_track -= 1;
        } else if key(egui::Key::ArrowDown) && self.focused_track + 1 < self.session.tracks.len() {
            self.focused_track += 1;
        } else if shift && key(egui::Key::U) {
            if let Some(tr) = self.session.tracks.get(self.focused_track) {
                let muted = !tr.muted;
                self.dispatch(Command::SetTrack {
                    track: Some(self.focused_track),
                    name: None,
                    mute: Some(muted),
                    solo: None,
                    gain: None,
                    pan: None,
                });
            }
        } else if shift && key(egui::Key::S) {
            if let Some(tr) = self.session.tracks.get(self.focused_track) {
                let solo = !tr.solo;
                self.dispatch(Command::SetTrack {
                    track: Some(self.focused_track),
                    name: None,
                    mute: None,
                    solo: Some(solo),
                    gain: None,
                    pan: None,
                });
            }
        } else if shift && key(egui::Key::C) && self.focused_track < self.session.tracks.len() {
            let idx = self.focused_track;
            self.dispatch(Command::RemoveTrack { index: idx });
        }
    }

    /// Renders a complete UI frame into `ctx` (shared by live desktop app & headless UI tests).
    pub fn render_ui(&mut self, ctx: &egui::Context) {
        ctx.set_visuals(Self::audacity_visuals(self.light_theme));
        self.sync_track_ui_state();

        // Handle drag-and-drop audio / .aup3 files onto the window
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.open_path(path);
        }

        // Scroll-wheel / trackpad zoom (Cmd+Scroll or Pinch) & horizontal scroll panning
        let (zoom_delta, scroll_x) = ctx.input(|i| {
            let z = if i.modifiers.command && i.raw_scroll_delta.y.abs() > 0.1 {
                (1.0 + i.raw_scroll_delta.y * 0.005).clamp(0.5, 2.0)
            } else {
                i.zoom_delta()
            };
            (z, i.raw_scroll_delta.x)
        });
        if (zoom_delta - 1.0).abs() > 1e-3 {
            self.zoom.zoom_by(f64::from(zoom_delta));
            self.spec_cache.clear();
        }
        if scroll_x.abs() > 0.5 && !self.session.tracks.is_empty() {
            let dt = -f64::from(scroll_x) / self.zoom.zoom().max(1.0);
            let max_hpos = self.session.duration_sec().max(0.0);
            self.zoom.hpos = (self.zoom.hpos + dt).clamp(0.0, max_hpos);
            self.spec_cache.clear();
        }

        self.handle_keyboard_shortcuts(ctx);

        // Top menu + Audacity transport/tool/edit/dual-meter toolbar
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            self.draw_menu_bar(ctx, ui);
            ui.separator();
            self.draw_transport_toolbar(ctx, ui);
        });

        // Bottom Tempo / Time Signature / Snap / Selection Toolbar (2-row stacked Audacity 3.7.9 layout) + Verbatim Status Bar
        egui::TopBottomPanel::bottom("bottom_panel").show(ctx, |ui| {
            // Docked slim horizontal timeline scrollbar gutter right above the bottom toolbar
            let dur = self.session.duration_sec();
            let sb_bg = if self.light_theme {
                Color32::from_rgb(226, 229, 236)
            } else {
                Color32::from_rgb(28, 31, 38)
            };
            let sb_thumb = if self.light_theme {
                Color32::from_rgb(162, 168, 180)
            } else {
                Color32::from_rgb(86, 94, 110)
            };
            let (sb_rect, sb_resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 12.0),
                Sense::click_and_drag(),
            );
            let sbp = ui.painter_at(sb_rect);
            sbp.rect_filled(sb_rect, 0.0, sb_bg);
            if dur > 0.0 {
                let track_left = sb_rect.left() + LEFT_GUTTER_WIDTH;
                let track_w = (sb_rect.right() - track_left).max(40.0);
                let vis_sec = f64::from(track_w) / self.zoom.zoom().max(1.0);
                let thumb_frac = (vis_sec / dur).clamp(0.12, 1.0) as f32;
                let thumb_w = (track_w * thumb_frac).max(28.0);
                let pos_frac = (self.zoom.hpos / dur.max(1e-6)).clamp(0.0, 1.0) as f32;
                let tx0 = track_left + pos_frac * (track_w - thumb_w);
                sbp.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(tx0, sb_rect.top() + 2.0),
                        Pos2::new(tx0 + thumb_w, sb_rect.bottom() - 2.0),
                    ),
                    4.0,
                    sb_thumb,
                );
                if sb_resp.dragged() || sb_resp.clicked() {
                    if let Some(pos) = sb_resp.interact_pointer_pos() {
                        let f = ((pos.x - track_left) / track_w).clamp(0.0, 1.0);
                        self.zoom.hpos = f64::from(f) * dur;
                        self.spec_cache.clear();
                    }
                }
            }

            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                Self::draw_toolbar_grabber(ui, 38.0, self.light_theme);

                // Tempo column (label stacked above stepper input)
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("Tempo").size(10.5));
                    ui.add(
                        egui::DragValue::new(&mut self.tempo_bpm)
                            .range(30.0..=300.0)
                            .speed(0.5)
                            .fixed_decimals(0),
                    );
                });

                // Time Signature column
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("Time Signature").size(10.5));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.add(egui::DragValue::new(&mut self.time_sig_num).range(1..=16));
                        ui.label("/");
                        egui::ComboBox::from_id_salt("time_sig_den")
                            .width(44.0)
                            .selected_text(format!("{}", self.time_sig_den))
                            .show_ui(ui, |ui| {
                                for d in [2_u8, 4, 8, 16] {
                                    ui.selectable_value(&mut self.time_sig_den, d, format!("{d}"));
                                }
                            });
                    });
                });

                ui.separator();
                Self::draw_toolbar_grabber(ui, 38.0, self.light_theme);

                // Snap column (checkbox over unit dropdown, dimmed when Snap is off)
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.checkbox(&mut self.snap_enabled, "Snap");
                    ui.add_enabled_ui(self.snap_enabled, |ui| {
                        egui::ComboBox::from_id_salt("snap_unit")
                            .width(88.0)
                            .selected_text(self.snap_unit.label())
                            .show_ui(ui, |ui| {
                                for unit in [
                                    SnapUnit::Quarter,
                                    SnapUnit::Eighth,
                                    SnapUnit::Sixteenth,
                                    SnapUnit::Seconds,
                                    SnapUnit::Milliseconds,
                                    SnapUnit::Samples,
                                ] {
                                    ui.selectable_value(&mut self.snap_unit, unit, unit.label());
                                }
                            });
                    });
                });

                ui.separator();
                Self::draw_toolbar_grabber(ui, 38.0, self.light_theme);

                // Audacity Selection Toolbar columns: Start / End / Length + Audio Position
                let mut sel_start = self.session.selection.t0();
                let mut sel_end = self.session.selection.t1();
                let mut sel_len = (sel_end - sel_start).max(0.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("Start").size(10.5));
                    if ui
                        .add(
                            egui::DragValue::new(&mut sel_start)
                                .range(0.0..=36000.0)
                                .speed(0.01)
                                .suffix(" s")
                                .fixed_decimals(3),
                        )
                        .changed()
                    {
                        self.set_selection(sel_start, sel_end.max(sel_start));
                    }
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("End").size(10.5));
                    if ui
                        .add(
                            egui::DragValue::new(&mut sel_end)
                                .range(0.0..=36000.0)
                                .speed(0.01)
                                .suffix(" s")
                                .fixed_decimals(3),
                        )
                        .changed()
                    {
                        self.set_selection(sel_start.min(sel_end), sel_end);
                    }
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("Length").size(10.5));
                    if ui
                        .add(
                            egui::DragValue::new(&mut sel_len)
                                .range(0.0..=36000.0)
                                .speed(0.01)
                                .suffix(" s")
                                .fixed_decimals(3),
                        )
                        .changed()
                    {
                        self.set_selection(sel_start, sel_start + sel_len);
                    }
                });

                ui.separator();

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new("Audio Position").size(10.5));
                    egui::Frame::none()
                        .fill(ui.visuals().extreme_bg_color)
                        .stroke(ui.visuals().widgets.inactive.bg_stroke)
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .rounding(2.0)
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format_timecode(
                                    self.player.playhead_seconds(),
                                ))
                                .monospace()
                                .size(11.0),
                            );
                        });
                });
            });
            ui.add_space(2.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(&self.status_message);
            });
        });

        // Real-Time Effects side rack (left dock, matching Audacity 3.7.9)
        if draw_realtime_effects_panel(
            ctx,
            &mut self.show_realtime_effects,
            self.focused_track,
            &mut self.realtime_rack_master,
            &mut self.session,
        ) {
            self.refresh_mix_and_meters();
        }

        // Optional right History drawer (interactive clickable Undo History!)
        if self.show_history {
            let mut jump_target = None;
            egui::SidePanel::right("history_panel")
                .default_width(220.0)
                .show(ctx, |ui| {
                    ui.heading("History");
                    ui.separator();
                    let cur = self.session.undo.current_index().unwrap_or(0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (idx, desc) in self.session.undo.descriptions().iter().enumerate() {
                            let selected = idx == cur;
                            let lbl = format!("{}. {desc}", idx + 1);
                            if ui.selectable_label(selected, lbl).clicked() {
                                jump_target = Some(idx);
                            }
                        }
                    });
                });
            if let Some(index) = jump_target {
                self.dispatch(Command::JumpHistory { index });
            }
        }

        // Central multi-track workspace (Audacity 3.7.9 signature dark slate-blue background)
        let mut events = TimelineEvents::default();
        let playhead = self.player.playhead_seconds();
        let workspace_bg = if self.light_theme {
            Color32::from_rgb(47, 52, 67)
        } else {
            Color32::from_rgb(24, 27, 34)
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(workspace_bg))
            .show(ctx, |ui| {
                let has_any_tracks = !self.session.tracks.is_empty()
                    || self.session.time_track.is_some()
                    || !self.session.note_tracks.is_empty()
                    || self.recorder.is_recording();
                draw_time_ruler(
                    ui,
                    &self.zoom,
                    playhead,
                    self.session.selection,
                    self.looping,
                    has_any_tracks,
                    self.ruler_mode,
                    self.tempo_bpm,
                    self.time_sig_num,
                    self.light_theme,
                    &mut events,
                );

                if has_any_tracks {
                    let total_tracks = self.session.tracks.len();
                    let mono_flags: Vec<bool> = self
                        .session
                        .tracks
                        .iter()
                        .map(|t| t.num_channels == 1)
                        .collect();

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        if let Some(tt) = &mut self.session.time_track {
                            draw_time_track(ui, tt, &self.zoom, self.light_theme, &mut events);
                        }
                        for (idx, track) in self.session.tracks.iter_mut().enumerate() {
                            let next_is_mono = mono_flags.get(idx + 1).copied().unwrap_or(false);
                            draw_track_lane(
                                ui,
                                ctx,
                                idx,
                                total_tracks,
                                next_is_mono,
                                track,
                                &mut self.view_modes[idx],
                                self.collapsed_tracks[idx],
                                idx == self.focused_track,
                                self.show_realtime_effects,
                                self.active_tool,
                                self.show_clipping,
                                self.show_rms,
                                &self.zoom,
                                self.session.selection,
                                playhead,
                                &mut self.drag_state,
                                &mut self.spec_cache,
                                self.light_theme,
                                &mut events,
                            );
                        }
                        if self.recorder.is_recording() {
                            let live = self.recorder.live_preview_samples();
                            draw_live_recording_lane(
                                ui,
                                self.session.tracks.len() + 1,
                                &live,
                                self.recorder.sample_rate(),
                                &self.zoom,
                                self.light_theme,
                            );
                        }
                        for (n_idx, nt) in self.session.note_tracks.iter_mut().enumerate() {
                            draw_note_track(
                                ui,
                                n_idx,
                                nt,
                                &self.zoom,
                                self.light_theme,
                                &mut events,
                            );
                        }
                        draw_label_track(
                            ui,
                            &self.session.labels,
                            &self.zoom,
                            self.light_theme,
                            &mut events,
                        );
                    });
                }
            });

        // Apply timeline interactions (with optional grid Snap)
        if let Some(t) = events.seek_to {
            let snapped = self.snap_time(t);
            self.player.seek_seconds(snapped);
        }
        if let Some((a, b)) = events.new_selection {
            let sa = self.snap_time(a);
            let sb = self.snap_time(b);
            self.set_selection(sa, sb);
        }
        if let Some(fidx) = events.focus_track {
            self.focused_track = fidx;
        }
        if let Some((ridx, cur_name)) = events.rename_track {
            self.active_dialog = ActiveDialog::RenameTrack {
                index: ridx,
                name: cur_name,
            };
        }
        if let Some(cidx) = events.toggle_collapse {
            if let Some(c) = self.collapsed_tracks.get_mut(cidx) {
                *c = !*c;
            }
        }
        if let Some(rmode) = events.set_ruler_mode {
            self.ruler_mode = rmode;
        }
        if events.toggle_looping {
            self.looping = !self.looping;
            self.player.set_looping(self.looping);
        }
        if events.open_edit_labels {
            self.show_edit_labels = true;
        }
        if let Some(ti) = events.open_effects_rack {
            self.focused_track = ti;
            self.realtime_rack_master = false;
            self.show_realtime_effects = true;
        }
        for cmd in events.commands {
            self.dispatch(cmd);
        }
        if events.mix_dirty {
            self.refresh_mix_and_meters();
        }

        // UI-5 floating panels & dialogs: Preferences, Unified Export Audio, Mixer Board, Edit Labels
        let prefs_was_open = self.preferences.open;
        let mut sel_out = self.player.output_device_name().map(str::to_owned);
        let mut sel_in = self.recorder.input_device_name().map(str::to_owned);
        let mut devices_changed = false;
        draw_preferences_window(
            ctx,
            &mut self.preferences,
            &mut self.light_theme,
            &mut self.show_clipping,
            &mut self.show_rms,
            &mut self.ruler_mode,
            &mut self.session.sample_rate,
            &mut sel_out,
            &mut sel_in,
            &mut devices_changed,
        );
        if devices_changed {
            self.player.set_output_device(sel_out);
            self.recorder.set_input_device(sel_in);
            self.persist_preferences();
        } else if prefs_was_open && !self.preferences.open {
            self.persist_preferences();
        }

        if self.export_dialog.open {
            let (mix_l, mix_r) = self.session.mix_stereo();
            match draw_export_dialog(
                ctx,
                &mut self.export_dialog,
                &mix_l,
                &mix_r,
                self.session.sample_rate,
                self.session.selection.t0(),
                self.session.selection.t1(),
            ) {
                ExportAction::None => {}
                ExportAction::OpenMetadata => self.open_metadata_dialog(),
                ExportAction::Exported(_) => self.status_message = "Stopped.".into(),
                ExportAction::Error(err) => self.status_message = format!("Error: {err}"),
            }
        }

        if draw_mixer_board(
            ctx,
            &mut self.show_mixer_board,
            &mut self.session.tracks,
            self.player.is_playing(),
            self.light_theme,
        ) {
            self.refresh_mix_and_meters();
        }

        if draw_edit_labels_dialog(
            ctx,
            &mut self.show_edit_labels,
            &mut self.session.labels,
            self.session.selection.t0(),
            self.session.selection.t1(),
        ) {
            self.dispatch(Command::CommitHistory {
                description: "Edit Labels".into(),
            });
        }

        // Active modal dialog
        let outcome = show_active_dialog(
            ctx,
            &mut self.active_dialog,
            self.session.selection.t0(),
            self.session.selection.t1(),
        );
        match outcome {
            DialogOutcome::KeepOpen => {}
            DialogOutcome::Close => {
                if self.previewing {
                    self.stop_playback(ctx.screen_rect().width());
                }
                self.active_dialog = ActiveDialog::None;
            }
            DialogOutcome::Execute(cmd) => {
                if self.previewing {
                    self.player.stop();
                    self.previewing = false;
                }
                self.active_dialog = ActiveDialog::None;
                self.dispatch(cmd);
            }
            DialogOutcome::Preview(cmd) => {
                self.preview_effect(cmd);
            }
            DialogOutcome::RunMacro(script) => {
                self.active_dialog = ActiveDialog::None;
                self.run_macro_script(&script);
            }
            DialogOutcome::ApplyAudioDevices { output, input } => {
                self.active_dialog = ActiveDialog::None;
                self.player.set_output_device(output);
                self.recorder.set_input_device(input);
                self.status_message = "Stopped.".into();
            }
            DialogOutcome::SaveMetadata { entries } => {
                self.active_dialog = ActiveDialog::None;
                for (k, v) in entries {
                    self.session.tags.set(k, v);
                }
                self.dispatch(Command::CommitHistory {
                    description: "Edit Metadata".into(),
                });
            }
        }

        if self.player.is_playing() || self.recorder.is_recording() {
            if self.recorder.is_recording() {
                self.status_message = "Recording.".into();
            } else {
                self.status_message = "Playing.".into();
            }
            ctx.request_repaint();
        } else {
            if self.previewing {
                self.refresh_mix_and_meters();
            }
            if self.status_message == "Playing." || self.status_message == "Recording." {
                self.status_message = "Stopped.".into();
            }
        }
    }
}

impl eframe::App for AudacityApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_ui(ctx);
        self.handle_screenshot_capture(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_gui_renders_all_views_and_dialogs() {
        let ctx = egui::Context::default();
        let mut app = AudacityApp::new();

        // Frame 1: Empty canvas (light theme, verbatim status "Stopped.")
        let out = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out.shapes.is_empty());
        assert_eq!(app.status_message, "Stopped.");

        // Populate a stereo track, label, and selection
        app.dispatch(Command::NewStereoTrack {
            name: Some("Lead".into()),
        });
        app.dispatch(Command::Tone {
            waveform: Waveform::Sine,
            frequency: 440.0,
            amplitude: 0.5,
            duration: 0.25,
        });
        app.dispatch(Command::SelectTime {
            start: 0.05,
            end: 0.15,
        });
        app.dispatch(Command::AddLabel {
            start: 0.05,
            end: 0.15,
            text: "Chorus".into(),
        });
        app.show_history = true;

        // Frame 2: Waveform view + labels + History drawer (light theme)
        let out_wave = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_wave.shapes.is_empty());

        // Frame 3: Dark theme + Spectrogram + Beats & Measures ruler
        app.light_theme = false;
        app.ruler_mode = RulerMode::BeatsAndMeasures;
        app.view_modes[0] = TrackViewMode::Spectrogram;
        let out_spec = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_spec.shapes.is_empty());

        // Frame 4: Multi-View + Envelope Tool
        app.view_modes[0] = TrackViewMode::MultiView;
        app.active_tool = EditTool::Envelope;
        let out_mv = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_mv.shapes.is_empty());

        // Frame 5..N: Verify modal dialogs render cleanly without panicking
        let dialogs = [
            ActiveDialog::GenerateTone {
                waveform: Waveform::Triangle,
                frequency: 330.0,
                amplitude: 0.5,
                duration: 1.0,
            },
            ActiveDialog::Amplify { db: -3.0 },
            ActiveDialog::Normalize {
                peak_db: -1.0,
                remove_dc: true,
            },
            ActiveDialog::Reverb {
                params: ReverbParams::default(),
            },
            ActiveDialog::Compressor {
                params: CompressorParams::default(),
            },
            ActiveDialog::RenameTrack {
                index: 0,
                name: "Vocals".into(),
            },
            ActiveDialog::MetadataEditor {
                title: "Song".into(),
                artist: "Artist".into(),
                album: String::new(),
                track_number: "1".into(),
                year: "2026".into(),
                genre: String::new(),
                comments: String::new(),
            },
            ActiveDialog::AboutAudacity,
            ActiveDialog::MacroRunner {
                script: "Invert:".into(),
            },
        ];
        for dlg in dialogs {
            app.active_dialog = dlg;
            let out_dlg = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
            assert!(!out_dlg.shapes.is_empty());
        }

        // Frame N+1: Verify UI-5 Preferences, Export Audio, Mixer Board, and Edit Labels render cleanly
        app.active_dialog = ActiveDialog::None;
        app.preferences.open = true;
        app.export_dialog.open = true;
        app.show_mixer_board = true;
        app.show_edit_labels = true;
        let out_ui5 = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_ui5.shapes.is_empty());
    }

    #[test]
    fn gui_command_dispatch_undo_redo_and_aup3_roundtrip() {
        let tmp = std::env::temp_dir().join("audacity_rs_app_e2e.aup3");
        let mut app = AudacityApp::new();
        app.run_macro_script(
            r#"
            NewStereoTrack: Name="Master"
            Tone: Frequency=440 Amplitude=0.5 Waveform="Sine" Duration=0.1
            SelectTime: Start=0.0 End=0.04
            FadeIn:
            Undo:
            Redo:
        "#,
        );
        app.dispatch(Command::Reverb {
            params: ReverbParams::default(),
        });
        assert!(matches!(app.last_effect, Some(Command::Reverb { .. })));

        // Exercise interactive history jump + track commands
        app.dispatch(Command::Duplicate);
        assert_eq!(app.session.tracks.len(), 2);
        app.dispatch(Command::MoveTrackDown { index: 0 });
        app.dispatch(Command::Undo);
        app.dispatch(Command::Undo);
        assert_eq!(app.session.tracks.len(), 1);

        let expected_audio = app.session.tracks[0].render_flat();

        app.dispatch(Command::SaveAup3 { path: tmp.clone() });

        let mut app2 = AudacityApp::new();
        app2.dispatch(Command::LoadAup3 { path: tmp.clone() });
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(app2.session.tracks.len(), 1);
        assert_eq!(app2.session.tracks[0].render_flat(), expected_audio);
    }

    #[test]
    fn ui_shortcuts_effect_preview_and_verbatim_status_parity() {
        let ctx = egui::Context::default();
        let mut app = AudacityApp::new();
        assert_eq!(app.status_message, "Stopped.");

        app.dispatch(Command::NewMonoTrack {
            name: Some("Audio 1".into()),
        });
        app.dispatch(Command::Tone {
            waveform: Waveform::Sine,
            frequency: 440.0,
            amplitude: 0.5,
            duration: 0.2,
        });
        let before_preview = app.session.tracks[0].render_flat();

        // Non-destructive Effect Preview must NEVER mutate the underlying session audio
        app.preview_effect(Command::Invert);
        app.player.stop();
        assert_eq!(app.session.tracks[0].render_flat(), before_preview);

        // Repeat Last Effect tracks applied effects
        app.dispatch(Command::Invert);
        assert!(matches!(app.last_effect, Some(Command::Invert)));

        // Keyboard shortcuts: F2 -> Envelope, F3 -> Draw, F6 -> Multi, L -> Looping, Cmd+, -> Preferences
        for (key, mods) in [
            (egui::Key::F2, egui::Modifiers::NONE),
            (egui::Key::L, egui::Modifiers::NONE),
            (egui::Key::Comma, egui::Modifiers::COMMAND),
        ] {
            let input = egui::RawInput {
                modifiers: mods,
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: mods,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |c| app.render_ui(c));
        }
        assert_eq!(app.active_tool, EditTool::Envelope);
        assert!(app.looping);
        assert!(app.preferences.open);
    }
}
