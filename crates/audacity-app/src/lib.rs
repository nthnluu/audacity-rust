//! # audacity-app
//!
//! Native Rust desktop audio editor (`egui` / `eframe`) built atop the `audacity-*` core crates,
//! modeled after Audacity 3.7.9's layout, light/dark themes, vector transport icons, calibrated
//! dB meters, and categorized effect menus.

pub mod dialogs;
pub mod timeline;

use std::collections::HashMap;
use std::path::PathBuf;

use audacity_commands::{Command, ProjectSession};
use audacity_effects::{
    measure_contrast_rms_db, BassTrebleParams, CompressorParams, DistortionParams, NoiseKind,
    PhaserParams, ReverbParams, WahwahParams, Waveform,
};
use audacity_fft::WindowFunc;
use audacity_geometry::ZoomInfo;
use audacity_io::{
    list_input_devices, list_output_devices, measure_peak_rms, AudioPlayer, AudioRecorder,
    MeterReading, WavFormat,
};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::dialogs::{show_active_dialog, ActiveDialog, DialogOutcome};
use crate::timeline::{
    draw_label_track, draw_live_recording_lane, draw_time_ruler, draw_track_lane, format_timecode,
    TimelineEvents, TrackViewMode,
};

const TRACK_PANEL_WIDTH: f32 = 216.0;

/// Active Audacity editing tool from the 2x2 tools toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTool {
    Selection,
    Envelope,
    Draw,
    Multi,
}

/// Main Audacity-RS desktop application state.
pub struct AudacityApp {
    pub session: ProjectSession,
    pub player: AudioPlayer,
    pub recorder: AudioRecorder,
    pub zoom: ZoomInfo,
    pub view_modes: Vec<TrackViewMode>,
    pub active_tool: EditTool,
    pub active_dialog: ActiveDialog,
    pub light_theme: bool,
    pub show_history: bool,
    pub looping: bool,
    paused: bool,
    pub tempo_bpm: f32,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub snap_enabled: bool,
    pub status_message: String,
    pub current_project_path: Option<PathBuf>,
    drag_anchor: Option<f64>,
    meter_left: MeterReading,
    meter_right: MeterReading,
    spec_cache: HashMap<(usize, usize, u64, u64), TextureHandle>,
}

impl Default for AudacityApp {
    fn default() -> Self {
        Self::new()
    }
}

impl AudacityApp {
    pub fn new() -> Self {
        Self {
            session: ProjectSession::new(44_100.0),
            player: AudioPlayer::new(),
            recorder: AudioRecorder::new(),
            zoom: ZoomInfo::new(0.0, 220.0),
            view_modes: Vec::new(),
            active_tool: EditTool::Selection,
            active_dialog: ActiveDialog::None,
            light_theme: true,
            show_history: false,
            looping: false,
            paused: false,
            tempo_bpm: 120.0,
            time_sig_num: 4,
            time_sig_den: 4,
            snap_enabled: false,
            status_message: "Stopped.".into(),
            current_project_path: None,
            drag_anchor: None,
            meter_left: measure_peak_rms(&[]),
            meter_right: measure_peak_rms(&[]),
            spec_cache: HashMap::new(),
        }
    }

    /// Dispatches a typed `Command` through `ProjectSession`, syncs playback mix & meters, and updates status.
    pub fn dispatch(&mut self, cmd: Command) {
        match self.session.execute(cmd) {
            Ok(msg) => {
                self.status_message = msg;
                self.sync_view_modes();
                self.refresh_mix_and_meters();
                self.spec_cache.clear();
            }
            Err(err) => {
                self.status_message = format!("Error: {err}");
            }
        }
    }

    /// Executes a multi-line Audacity macro script inside the live session.
    pub fn run_macro_script(&mut self, script: &str) {
        match self.session.execute_macro_script(script) {
            Ok(logs) => {
                self.status_message = format!("Macro executed ({} commands)", logs.len());
                self.sync_view_modes();
                self.refresh_mix_and_meters();
                self.spec_cache.clear();
            }
            Err(err) => {
                self.status_message = format!("Macro error: {err}");
            }
        }
    }

    fn sync_view_modes(&mut self) {
        self.view_modes
            .resize(self.session.tracks.len(), TrackViewMode::Waveform);
    }

    /// Re-mixes tracks into the `AudioPlayer` playback buffer and updates stereo VU meter readings.
    pub fn refresh_mix_and_meters(&mut self) {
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
        self.paused = false;
        self.player.stop();
        self.player.seek_seconds(self.session.selection.t0());
        if self.recorder.is_recording() {
            if let Some((channels, sr)) = self.recorder.stop() {
                self.dispatch(Command::AddRecordedTrack {
                    name: None,
                    sample_rate: sr,
                    channels,
                });
                self.zoom_fit(viewport_width);
            } else {
                self.status_message = "Stopped (no audio captured).".into();
            }
        } else {
            self.status_message = "Stopped.".into();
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
        if !self.snap_enabled || self.tempo_bpm <= 0.0 {
            return t.max(0.0);
        }
        // Snap to eighth-note grid at current Tempo BPM
        let step = 30.0 / f64::from(self.tempo_bpm);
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

    fn zoom_fit(&mut self, viewport_width: f32) {
        let dur = self.session.duration_sec();
        if dur > 0.0 {
            let canvas_w = f64::from((viewport_width - TRACK_PANEL_WIDTH - 24.0).max(200.0));
            self.zoom.hpos = 0.0;
            self.zoom.set_zoom(canvas_w / dur);
            self.spec_cache.clear();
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

    /// Draws an Audacity-style calibrated `-54..0 dB` stereo VU meter bar with scale ticks.
    fn draw_calibrated_vu_meter(
        ui: &mut egui::Ui,
        left: MeterReading,
        right: MeterReading,
        light_theme: bool,
    ) {
        let width = 230.0_f32;
        let height = 34.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let p = ui.painter_at(rect);

        let (bg, tick_col, text_col, bar_bg) = if light_theme {
            (
                Color32::from_rgb(236, 238, 244),
                Color32::from_rgb(120, 126, 140),
                Color32::from_rgb(55, 60, 72),
                Color32::from_rgb(216, 220, 230),
            )
        } else {
            (
                Color32::from_rgb(32, 35, 42),
                Color32::from_rgb(130, 140, 160),
                Color32::from_rgb(190, 200, 215),
                Color32::from_rgb(22, 24, 30),
            )
        };

        p.rect_filled(rect, 3.0, bg);
        p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, tick_col));

        // dB ruler ticks (-54 to 0 dB) along top
        let bar_left = rect.left() + 18.0;
        let bar_w = width - 24.0;
        for db in [-54, -48, -42, -36, -30, -24, -18, -12, -6, 0] {
            let frac = ((db as f32) + 60.0) / 60.0;
            let x = bar_left + bar_w * frac;
            p.text(
                Pos2::new(x, rect.top() + 2.0),
                egui::Align2::CENTER_TOP,
                format!("{db}"),
                egui::FontId::monospace(8.5),
                text_col,
            );
        }

        for (idx, (lbl, r)) in [("L", left), ("R", right)].iter().enumerate() {
            let y0 = rect.top() + 14.0 + (idx as f32) * 9.0;
            p.text(
                Pos2::new(rect.left() + 6.0, y0 + 3.5),
                egui::Align2::LEFT_CENTER,
                *lbl,
                egui::FontId::monospace(8.5),
                text_col,
            );
            let bar_rect = Rect::from_min_max(
                Pos2::new(bar_left, y0),
                Pos2::new(bar_left + bar_w, y0 + 7.0),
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
                        Pos2::new(bar_rect.left(), bar_rect.top() + 1.5),
                        Pos2::new(bar_rect.left() + bar_w * rms_frac, bar_rect.bottom() - 1.5),
                    ),
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 95),
                );
            }
        }
    }

    fn draw_menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.player.stop();
                    self.session = ProjectSession::new(44_100.0);
                    self.current_project_path = None;
                    self.sync_view_modes();
                    self.refresh_mix_and_meters();
                    self.status_message = "Stopped.".into();
                    ui.close_menu();
                }
                if ui.button("Open .aup3 Project...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audacity Project", &["aup3"])
                        .pick_file()
                    {
                        self.current_project_path = Some(path.clone());
                        self.dispatch(Command::LoadAup3 { path });
                    }
                    ui.close_menu();
                }
                if ui.button("Save Project (.aup3)...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audacity Project", &["aup3"])
                        .set_file_name("project.aup3")
                        .save_file()
                    {
                        self.current_project_path = Some(path.clone());
                        self.dispatch(Command::SaveAup3 { path });
                    }
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Import", |ui| {
                    if ui.button("Audio (WAV/FLAC/MP3/OGG)...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Audio", &["wav", "flac", "mp3", "ogg", "aiff"])
                            .pick_file()
                        {
                            self.dispatch(Command::ImportAudio { path });
                        }
                        ui.close_menu();
                    }
                });
                ui.menu_button("Export Audio", |ui| {
                    if ui.button("Export WAV (32-bit Float)...").clicked() {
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
                    if ui.button("Export WAV (16-bit PCM)...").clicked() {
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
                if ui.button("Quit").clicked() {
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
                if ui.button("Copy").clicked() {
                    self.dispatch(Command::Copy);
                    ui.close_menu();
                }
                if ui.button("Paste").clicked() {
                    self.dispatch(Command::Paste);
                    ui.close_menu();
                }
                if ui.button("Delete").clicked() {
                    self.dispatch(Command::Delete);
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Remove Special", |ui| {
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
                    if ui.button("Join").clicked() {
                        self.dispatch(Command::Join);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Labels", |ui| {
                    if ui.button("Add Label at Selection...").clicked() {
                        self.active_dialog = ActiveDialog::AddLabel {
                            text: "Marker".into(),
                        };
                        ui.close_menu();
                    }
                });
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
            });

            ui.menu_button("View", |ui| {
                ui.menu_button("Zoom", |ui| {
                    if ui.button("Zoom In").clicked() {
                        self.zoom.zoom_by(1.5);
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                    if ui.button("Zoom Out").clicked() {
                        self.zoom.zoom_by(1.0 / 1.5);
                        self.spec_cache.clear();
                        ui.close_menu();
                    }
                    if ui.button("Fit Project in Window").clicked() {
                        let w = ctx.screen_rect().width();
                        self.zoom_fit(w);
                        ui.close_menu();
                    }
                });
                ui.separator();
                if ui
                    .checkbox(&mut self.light_theme, "Audacity Light Theme")
                    .changed()
                {
                    ui.close_menu();
                }
                ui.checkbox(&mut self.show_history, "History Panel");
            });

            ui.menu_button("Transport", |ui| {
                if ui.button("Play / Stop (Space)").clicked() {
                    if self.player.is_playing() || self.recorder.is_recording() {
                        self.stop_playback(ctx.screen_rect().width());
                    } else {
                        self.start_playback();
                    }
                    ui.close_menu();
                }
                if ui.button("Pause / Resume (P)").clicked() {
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
                    self.stop_playback(ctx.screen_rect().width());
                    ui.close_menu();
                }
                if ui.checkbox(&mut self.looping, "Looping").changed() {
                    self.player.set_looping(self.looping);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Audio Setup (Devices)...").clicked() {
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
                });
                ui.menu_button("Mix", |ui| {
                    if ui.button("Mix and Render").clicked() {
                        self.dispatch(Command::MixAndRender);
                        ui.close_menu();
                    }
                });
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
                if ui.button("Noise...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateNoise {
                        kind: NoiseKind::Pink,
                        amplitude: 0.35,
                        duration: 2.0,
                    };
                    ui.close_menu();
                }
                if ui.button("Silence (1.0s)").clicked() {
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
                if ui.button("DTMF Tones...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateDtmf {
                        sequence: "555-0199".into(),
                        duration: 2.0,
                        duty_cycle: 0.55,
                        amplitude: 0.6,
                    };
                    ui.close_menu();
                }
            });

            // Audacity 3.7.9 categorized Effect menu tree!
            ui.menu_button("Effect", |ui| {
                ui.menu_button("Volume and Compression", |ui| {
                    if ui.button("Amplify...").clicked() {
                        self.active_dialog = ActiveDialog::Amplify { db: 3.0 };
                        ui.close_menu();
                    }
                    if ui.button("Compressor...").clicked() {
                        self.active_dialog = ActiveDialog::Compressor {
                            params: CompressorParams::default(),
                        };
                        ui.close_menu();
                    }
                    if ui.button("Limiter (-1.0 dB)").clicked() {
                        self.dispatch(Command::Limiter { limit_db: -1.0 });
                        ui.close_menu();
                    }
                    if ui.button("Loudness Normalization (-23 LUFS)").clicked() {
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
                    if ui.button("Change Speed and Pitch...").clicked() {
                        self.active_dialog = ActiveDialog::ChangeSpeed { percent: 0.0 };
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
                });

                ui.menu_button("Noise Removal and Repair", |ui| {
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
                    if ui.button("Repair (up to 128 samples)").clicked() {
                        self.dispatch(Command::Repair);
                        ui.close_menu();
                    }
                });

                ui.menu_button("Delay and Reverb", |ui| {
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
                    if ui.button("Repeat (1x)").clicked() {
                        self.dispatch(Command::Repeat { count: 1 });
                        ui.close_menu();
                    }
                    if ui.button("Reverse").clicked() {
                        self.dispatch(Command::Reverse);
                        ui.close_menu();
                    }
                    if ui.button("Truncate Silence (-40 dB)").clicked() {
                        self.dispatch(Command::TruncateSilence {
                            threshold_db: -40.0,
                            min_duration_sec: 0.5,
                            truncate_to_sec: 0.1,
                        });
                        ui.close_menu();
                    }
                });
            });

            ui.menu_button("Analyze", |ui| {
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
                if ui.button("Contrast (RMS dB)...").clicked() {
                    let samples = self.selected_mono_samples();
                    let rms_db = measure_contrast_rms_db(&samples);
                    let duration_sec = (samples.len() as f64) / self.session.sample_rate.max(1.0);
                    self.active_dialog = ActiveDialog::ContrastResult {
                        rms_db,
                        duration_sec,
                    };
                    ui.close_menu();
                }
                if ui.button("Find Clipping").clicked() {
                    self.dispatch(Command::FindClipping {
                        start_threshold: 3,
                        stop_threshold: 3,
                    });
                    ui.close_menu();
                }
            });

            ui.menu_button("Tools", |ui| {
                if ui.button("Run Audacity Macro Script...").clicked() {
                    self.active_dialog = ActiveDialog::MacroRunner {
                        script: "NewStereoTrack: Name=\"Demo\"\nTone: Frequency=440 Amplitude=0.5 Waveform=\"Sine\" Duration=1.5\nSelectTime: Start=0.0 End=0.25\nFadeIn:\nSelectTime: Start=1.25 End=1.5\nFadeOut:\nSelectAll:".into(),
                    };
                    ui.close_menu();
                }
                ui.checkbox(&mut self.show_history, "Show Undo History");
            });
        });
    }

    fn draw_transport_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let icon_fg = if self.light_theme {
            Color32::from_rgb(42, 46, 56)
        } else {
            Color32::from_rgb(220, 226, 236)
        };
        let btn_sz = Vec2::new(36.0, 34.0);
        let light = self.light_theme;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            // Pause
            if Self::transport_icon_button(ui, btn_sz, self.paused, light, "Pause (P)", |p, r| {
                let c = r.center();
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x - 4.0, c.y), Vec2::new(3.5, 13.0)),
                    0.5,
                    icon_fg,
                );
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + 4.0, c.y), Vec2::new(3.5, 13.0)),
                    0.5,
                    icon_fg,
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
            if Self::transport_icon_button(
                ui,
                btn_sz,
                playing,
                light,
                "Play selection / cursor (Space)",
                |p, r| {
                    let c = r.center();
                    let tri = vec![
                        Pos2::new(c.x - 5.0, c.y - 7.0),
                        Pos2::new(c.x - 5.0, c.y + 7.0),
                        Pos2::new(c.x + 7.0, c.y),
                    ];
                    p.add(egui::Shape::convex_polygon(
                        tri,
                        Color32::from_rgb(46, 168, 86),
                        Stroke::NONE,
                    ));
                },
            ) {
                self.start_playback();
            }

            // Stop (stops playback OR finishes active microphone recording!)
            if Self::transport_icon_button(ui, btn_sz, false, light, "Stop (Space)", |p, r| {
                p.rect_filled(
                    Rect::from_center_size(r.center(), Vec2::splat(12.0)),
                    1.0,
                    icon_fg,
                );
            }) {
                self.stop_playback(ctx.screen_rect().width());
            }

            // Skip to Start
            if Self::transport_icon_button(ui, btn_sz, false, light, "Skip to Start", |p, r| {
                let c = r.center();
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x - 6.0, c.y), Vec2::new(2.5, 12.0)),
                    0.0,
                    icon_fg,
                );
                let tri = vec![
                    Pos2::new(c.x + 6.0, c.y - 6.0),
                    Pos2::new(c.x + 6.0, c.y + 6.0),
                    Pos2::new(c.x - 3.5, c.y),
                ];
                p.add(egui::Shape::convex_polygon(tri, icon_fg, Stroke::NONE));
            }) {
                self.player.seek_seconds(0.0);
            }

            // Skip to End
            if Self::transport_icon_button(ui, btn_sz, false, light, "Skip to End", |p, r| {
                let c = r.center();
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + 6.0, c.y), Vec2::new(2.5, 12.0)),
                    0.0,
                    icon_fg,
                );
                let tri = vec![
                    Pos2::new(c.x - 6.0, c.y - 6.0),
                    Pos2::new(c.x - 6.0, c.y + 6.0),
                    Pos2::new(c.x + 3.5, c.y),
                ];
                p.add(egui::Shape::convex_polygon(tri, icon_fg, Stroke::NONE));
            }) {
                let end = self.session.duration_sec();
                self.player.seek_seconds(end);
            }

            // Record (live cpal hardware input recording)
            let is_rec = self.recorder.is_recording();
            if Self::transport_icon_button(
                ui,
                btn_sz,
                is_rec,
                light,
                if is_rec {
                    "Stop Recording"
                } else {
                    "Record from Microphone / Audio Input"
                },
                |p, r| {
                    p.circle_filled(r.center(), 6.5, Color32::from_rgb(205, 48, 48));
                },
            ) {
                if is_rec {
                    if let Some((channels, sr)) = self.recorder.stop() {
                        self.dispatch(Command::AddRecordedTrack {
                            name: None,
                            sample_rate: sr,
                            channels,
                        });
                        self.zoom_fit(ctx.screen_rect().width());
                    } else {
                        self.status_message = "Stopped (no audio captured).".into();
                    }
                } else {
                    self.player.stop();
                    match self.recorder.start() {
                        Ok(sr) => {
                            self.status_message =
                                format!("Recording live audio @ {} Hz...", sr as u32);
                        }
                        Err(err) => {
                            self.status_message = format!("Recording error: {err}");
                        }
                    }
                }
            }

            // Loop toggle
            if Self::transport_icon_button(
                ui,
                btn_sz,
                self.looping,
                light,
                "Toggle Loop",
                |p, r| {
                    p.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "Loop",
                        egui::FontId::proportional(10.5),
                        icon_fg,
                    );
                },
            ) {
                self.looping = !self.looping;
                self.player.set_looping(self.looping);
            }

            ui.separator();

            // Audacity Tool selector (Selection / Envelope / Draw / Multi)
            for (tool, label, tip) in [
                (EditTool::Selection, "I", "Selection Tool"),
                (EditTool::Envelope, "Env", "Envelope Tool"),
                (EditTool::Draw, "Draw", "Draw Tool"),
                (EditTool::Multi, "*", "Multi-Tool"),
            ] {
                let active = self.active_tool == tool;
                if Self::transport_icon_button(
                    ui,
                    Vec2::new(34.0, 34.0),
                    active,
                    light,
                    tip,
                    |p, r| {
                        p.text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::monospace(11.0),
                            icon_fg,
                        );
                    },
                ) {
                    self.active_tool = tool;
                }
            }

            ui.separator();

            // Zoom buttons
            if ui.button("Zoom -").clicked() {
                self.zoom.zoom_by(1.0 / 1.5);
                self.spec_cache.clear();
            }
            if ui.button("Zoom +").clicked() {
                self.zoom.zoom_by(1.5);
                self.spec_cache.clear();
            }
            if ui.button("Fit").clicked() {
                self.zoom_fit(ctx.screen_rect().width());
            }
            if ui.button("Audio Setup").clicked() {
                self.active_dialog = ActiveDialog::AudioSetup {
                    outputs: list_output_devices(),
                    inputs: list_input_devices(),
                    selected_output: self.player.output_device_name().map(str::to_owned),
                    selected_input: self.recorder.input_device_name().map(str::to_owned),
                };
            }

            // Right-aligned calibrated -54..0 dB stereo VU meter (live mic when recording, live playhead audio when playing!)
            let (m_l, m_r) = if self.recorder.is_recording() {
                self.recorder.live_meters()
            } else if self.player.is_playing() {
                self.player.live_meters()
            } else {
                (self.meter_left, self.meter_right)
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Self::draw_calibrated_vu_meter(ui, m_l, m_r, light);
            });
        });
    }

    /// Renders a complete UI frame into `ctx` (shared by live desktop app & headless UI tests).
    pub fn render_ui(&mut self, ctx: &egui::Context) {
        ctx.set_visuals(if self.light_theme {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        });
        self.sync_view_modes();

        // Handle drag-and-drop audio / .aup3 files onto the window!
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

        // Keyboard shortcuts (guarded so typing in dialogs/text boxes works normally)
        if !ctx.wants_keyboard_input() {
            let cmd = ctx.input(|i| i.modifiers.command);
            let shift = ctx.input(|i| i.modifiers.shift);
            if cmd && ctx.input(|i| i.key_pressed(egui::Key::Z)) && !shift {
                self.dispatch(Command::Undo);
            } else if cmd && shift && ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                self.dispatch(Command::Redo);
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::A)) {
                self.dispatch(Command::SelectAll);
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::X)) {
                self.dispatch(Command::Cut);
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::C)) {
                self.dispatch(Command::Copy);
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::V)) {
                self.dispatch(Command::Paste);
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::S)) {
                if let Some(p) = self.current_project_path.clone() {
                    self.dispatch(Command::SaveAup3 { path: p });
                } else if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Audacity Project", &["aup3"])
                    .set_file_name("project.aup3")
                    .save_file()
                {
                    self.current_project_path = Some(path.clone());
                    self.dispatch(Command::SaveAup3 { path });
                }
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::O)) {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Audacity / Audio", &["aup3", "wav", "flac", "mp3", "ogg"])
                    .pick_file()
                {
                    self.open_path(path);
                }
            } else if cmd
                && ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals))
            {
                self.zoom.zoom_by(1.5);
                self.spec_cache.clear();
            } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
                self.zoom.zoom_by(1.0 / 1.5);
                self.spec_cache.clear();
            } else if ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && !self.session.selection.is_point()
            {
                self.dispatch(Command::Delete);
            } else if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                if self.player.is_playing() || self.recorder.is_recording() {
                    self.stop_playback(ctx.screen_rect().width());
                } else {
                    self.start_playback();
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::P)) {
                if self.player.is_playing() {
                    self.player.pause();
                    self.paused = true;
                    self.status_message = "Paused.".into();
                } else if self.paused {
                    self.start_playback();
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::R)) && !cmd {
                if self.recorder.is_recording() {
                    self.stop_playback(ctx.screen_rect().width());
                } else {
                    self.player.stop();
                    match self.recorder.start() {
                        Ok(sr) => {
                            self.status_message =
                                format!("Recording live audio @ {} Hz...", sr as u32);
                        }
                        Err(err) => self.status_message = format!("Recording error: {err}"),
                    }
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::Home)) {
                self.player.seek_seconds(0.0);
            } else if ctx.input(|i| i.key_pressed(egui::Key::End)) {
                self.player.seek_seconds(self.session.duration_sec());
            }
        }

        // Top menu + Audacity transport/tool/meter toolbar
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            self.draw_menu_bar(ctx, ui);
            ui.separator();
            self.draw_transport_toolbar(ctx, ui);
        });

        // Bottom Tempo / Time Signature / Snap bar + Audacity status bar
        egui::TopBottomPanel::bottom("bottom_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Tempo:");
                ui.add(
                    egui::DragValue::new(&mut self.tempo_bpm)
                        .range(30.0..=300.0)
                        .speed(0.5)
                        .fixed_decimals(0),
                );
                ui.separator();
                ui.label("Time Signature:");
                ui.add(egui::DragValue::new(&mut self.time_sig_num).range(1..=16));
                ui.label("/");
                ui.add(egui::DragValue::new(&mut self.time_sig_den).range(1..=16));
                ui.separator();
                ui.checkbox(&mut self.snap_enabled, "Snap");
                ui.separator();
                ui.label(
                    egui::RichText::new(format!(
                        "Rate: {} Hz  |  Selection: {} - {}  |  Playhead: {}",
                        self.session.sample_rate as u32,
                        format_timecode(self.session.selection.t0()),
                        format_timecode(self.session.selection.t1()),
                        format_timecode(self.player.playhead_seconds())
                    ))
                    .monospace()
                    .size(11.0),
                );
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(&self.status_message);
            });
        });

        // Optional right Undo History drawer
        if self.show_history {
            egui::SidePanel::right("history_panel")
                .default_width(210.0)
                .show(ctx, |ui| {
                    ui.heading("Undo History");
                    ui.separator();
                    let cur = self.session.undo.current_index().unwrap_or(0);
                    for (idx, desc) in self.session.undo.descriptions().iter().enumerate() {
                        let text = if idx == cur {
                            egui::RichText::new(format!("> {idx}. {desc}"))
                                .strong()
                                .color(Color32::from_rgb(45, 115, 225))
                        } else {
                            egui::RichText::new(format!("  {idx}. {desc}"))
                        };
                        ui.label(text);
                    }
                });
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
                draw_time_ruler(
                    ui,
                    &self.zoom,
                    playhead,
                    TRACK_PANEL_WIDTH,
                    self.light_theme,
                    &mut events,
                );

                if self.session.tracks.is_empty() && !self.recorder.is_recording() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(90.0);
                        ui.label(
                            egui::RichText::new("Audacity-RS")
                                .size(22.0)
                                .strong()
                                .color(Color32::from_rgb(235, 240, 248)),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Rust port of Audacity 3.7.9 — drag & drop audio/.aup3 files, hit Record (R), or generate a demo tone.",
                            )
                            .color(Color32::from_rgb(190, 198, 214)),
                        );
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if ui.button("Generate 440 Hz Demo Tone").clicked() {
                                self.dispatch(Command::NewStereoTrack {
                                    name: Some("Demo Synth".into()),
                                });
                                self.dispatch(Command::Tone {
                                    waveform: Waveform::Sine,
                                    frequency: 440.0,
                                    amplitude: 0.5,
                                    duration: 2.0,
                                });
                                self.zoom_fit(ctx.screen_rect().width());
                            }
                            if ui.button("Run Macro Script...").clicked() {
                                self.active_dialog = ActiveDialog::MacroRunner {
                                    script: "NewStereoTrack: Name=\"Demo\"\nTone: Frequency=440 Amplitude=0.5 Waveform=\"Sine\" Duration=1.5\nSelectTime: Start=0.0 End=0.25\nFadeIn:\nSelectAll:".into(),
                                };
                            }
                        });
                    });
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for (idx, track) in self.session.tracks.iter_mut().enumerate() {
                            draw_track_lane(
                                ui,
                                ctx,
                                idx,
                                track,
                                &mut self.view_modes[idx],
                                &self.zoom,
                                self.session.selection,
                                playhead,
                                &mut self.drag_anchor,
                                &mut self.spec_cache,
                                TRACK_PANEL_WIDTH,
                                self.light_theme,
                                &mut events,
                            );
                        }
                        if self.recorder.is_recording() {
                            let live = self.recorder.live_preview_samples();
                            draw_live_recording_lane(
                                ui,
                                &live,
                                self.recorder.sample_rate(),
                                &self.zoom,
                                TRACK_PANEL_WIDTH,
                                self.light_theme,
                            );
                        }
                        draw_label_track(
                            ui,
                            &self.session.labels,
                            &self.zoom,
                            TRACK_PANEL_WIDTH,
                            self.light_theme,
                        );
                    });

                    // Horizontal timeline pan scrollbar when project exceeds viewport
                    let dur = self.session.duration_sec();
                    if dur > 0.0 {
                        ui.horizontal(|ui| {
                            ui.add_space(TRACK_PANEL_WIDTH);
                            let mut hpos = self.zoom.hpos;
                            ui.spacing_mut().slider_width =
                                (ui.available_width() - 80.0).max(120.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut hpos, 0.0..=dur)
                                        .show_value(false)
                                        .text("Scroll"),
                                )
                                .changed()
                            {
                                self.zoom.hpos = hpos;
                                self.spec_cache.clear();
                            }
                        });
                    }
                }
            });

        // Apply timeline interactions (with optional beat-grid Snap!)
        if let Some(t) = events.seek_to {
            let snapped = self.snap_time(t);
            self.player.seek_seconds(snapped);
        }
        if let Some((a, b)) = events.new_selection {
            let sa = self.snap_time(a);
            let sb = self.snap_time(b);
            let _ = self
                .session
                .execute(Command::SelectTime { start: sa, end: sb });
            if !self.player.is_playing() {
                self.paused = false;
                self.player
                    .set_play_range(sa, if sb > sa { Some(sb) } else { None });
            }
        }
        if let Some(rm_idx) = events.remove_track {
            self.dispatch(Command::RemoveTrack { index: rm_idx });
        }
        if events.mix_dirty {
            self.refresh_mix_and_meters();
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
            DialogOutcome::Close => self.active_dialog = ActiveDialog::None,
            DialogOutcome::Execute(cmd) => {
                self.active_dialog = ActiveDialog::None;
                self.dispatch(cmd);
            }
            DialogOutcome::RunMacro(script) => {
                self.active_dialog = ActiveDialog::None;
                self.run_macro_script(&script);
            }
            DialogOutcome::ApplyAudioDevices { output, input } => {
                self.active_dialog = ActiveDialog::None;
                self.player.set_output_device(output.clone());
                self.recorder.set_input_device(input.clone());
                self.status_message = format!(
                    "Audio devices updated (Out: {}, In: {})",
                    output.as_deref().unwrap_or("Default"),
                    input.as_deref().unwrap_or("Default")
                );
            }
        }

        if self.player.is_playing() || self.recorder.is_recording() {
            if self.recorder.is_recording() {
                self.status_message =
                    format!("Recording... {:.2}s", self.recorder.recorded_seconds());
            }
            ctx.request_repaint();
        }
    }
}

impl eframe::App for AudacityApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_ui(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_gui_renders_all_views_and_dialogs() {
        let ctx = egui::Context::default();
        let mut app = AudacityApp::new();

        // Frame 1: Empty welcome state (light theme)
        let out = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out.shapes.is_empty());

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

        // Frame 2: Waveform view + labels + Undo history drawer (light theme)
        let out_wave = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_wave.shapes.is_empty());

        // Frame 3: Dark theme + Spectrogram view
        app.light_theme = false;
        app.view_modes[0] = TrackViewMode::Spectrogram;
        let out_spec = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_spec.shapes.is_empty());

        // Frame 4..N: Verify every modal dialog renders cleanly without panicking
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
            ActiveDialog::MacroRunner {
                script: "Invert:".into(),
            },
        ];
        for dlg in dialogs {
            app.active_dialog = dlg;
            let out_dlg = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
            assert!(!out_dlg.shapes.is_empty());
        }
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
        let expected_audio = app.session.tracks[0].render_flat();

        app.dispatch(Command::SaveAup3 { path: tmp.clone() });

        let mut app2 = AudacityApp::new();
        app2.dispatch(Command::LoadAup3 { path: tmp.clone() });
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(app2.session.tracks.len(), 1);
        assert_eq!(app2.session.tracks[0].render_flat(), expected_audio);
    }
}
