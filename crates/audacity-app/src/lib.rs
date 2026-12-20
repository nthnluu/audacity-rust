//! # audacity-app
//!
//! Native Rust desktop audio editor (`egui` / `eframe`) built atop the differentially verified
//! `audacity-*` core library crates (Audacity 3.7.9 parity).

pub mod dialogs;
pub mod timeline;

use std::collections::HashMap;
use std::path::PathBuf;

use audacity_commands::{Command, ProjectSession};
use audacity_effects::{CompressorParams, NoiseKind, ReverbParams, Waveform};
use audacity_geometry::ZoomInfo;
use audacity_io::{measure_peak_rms, AudioPlayer, MeterReading, WavFormat};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::dialogs::{show_active_dialog, ActiveDialog, DialogOutcome};
use crate::timeline::{
    draw_label_track, draw_time_ruler, draw_track_lane, format_timecode, TimelineEvents,
    TrackViewMode,
};

const TRACK_PANEL_WIDTH: f32 = 210.0;

/// Main Audacity-RS desktop application state.
pub struct AudacityApp {
    pub session: ProjectSession,
    pub player: AudioPlayer,
    pub zoom: ZoomInfo,
    pub view_modes: Vec<TrackViewMode>,
    pub active_dialog: ActiveDialog,
    pub show_history: bool,
    pub looping: bool,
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
            zoom: ZoomInfo::new(0.0, 220.0),
            view_modes: Vec::new(),
            active_dialog: ActiveDialog::None,
            show_history: false,
            looping: false,
            status_message:
                "Ready — Generate a tone, import audio (WAV/FLAC/MP3/OGG), or open a .aup3 project."
                    .into(),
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

    fn zoom_fit(&mut self, viewport_width: f32) {
        let dur = self.session.duration_sec();
        if dur > 0.0 {
            let canvas_w = f64::from((viewport_width - TRACK_PANEL_WIDTH - 32.0).max(200.0));
            self.zoom.hpos = 0.0;
            self.zoom.set_zoom(canvas_w / dur);
            self.spec_cache.clear();
        }
    }

    fn draw_vu_meter(ui: &mut egui::Ui, label: &str, reading: MeterReading) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(label).monospace().size(11.0));
            let (rect, _) = ui.allocate_exact_size(Vec2::new(130.0, 12.0), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 2.0, Color32::from_rgb(20, 22, 28));

            let db_to_frac = |db: f64| (((db + 60.0) / 60.0).clamp(0.0, 1.0)) as f32;
            let peak_frac = db_to_frac(reading.peak_db);
            let rms_frac = db_to_frac(reading.rms_db);

            if peak_frac > 0.0 {
                let peak_color = if reading.peak >= 1.0 {
                    Color32::from_rgb(240, 60, 60)
                } else if reading.peak_db > -6.0 {
                    Color32::from_rgb(245, 195, 60)
                } else {
                    Color32::from_rgb(70, 210, 115)
                };
                p.rect_filled(
                    Rect::from_min_max(
                        rect.min,
                        Pos2::new(rect.left() + rect.width() * peak_frac, rect.bottom()),
                    ),
                    2.0,
                    peak_color,
                );
            }
            if rms_frac > 0.0 {
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(rect.left(), rect.top() + 3.0),
                        Pos2::new(rect.left() + rect.width() * rms_frac, rect.bottom() - 3.0),
                    ),
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 110),
                );
            }
            p.rect_stroke(
                rect,
                2.0,
                Stroke::new(1.0_f32, Color32::from_rgb(65, 70, 82)),
            );
            let db_text = if reading.peak_db <= -119.0 {
                "-inf".to_owned()
            } else {
                format!("{:+.1} dB", reading.peak_db)
            };
            ui.label(egui::RichText::new(db_text).monospace().size(10.5));
        });
    }

    fn draw_menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New Project").clicked() {
                    self.player.stop();
                    self.session = ProjectSession::new(44_100.0);
                    self.current_project_path = None;
                    self.sync_view_modes();
                    self.refresh_mix_and_meters();
                    self.status_message = "Created new project".into();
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
                if ui.button("Save .aup3 Project As...").clicked() {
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
                if ui.button("Import Audio (WAV/FLAC/MP3/OGG)...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audio", &["wav", "flac", "mp3", "ogg", "aiff"])
                        .pick_file()
                    {
                        self.dispatch(Command::ImportAudio { path });
                    }
                    ui.close_menu();
                }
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
                if ui.button("Silence Selection").clicked() {
                    self.dispatch(Command::SilenceAudio);
                    ui.close_menu();
                }
                if ui.button("Trim to Selection").clicked() {
                    self.dispatch(Command::Trim);
                    ui.close_menu();
                }
                if ui.button("Split Clip at Selection").clicked() {
                    self.dispatch(Command::Split);
                    ui.close_menu();
                }
                if ui.button("Join Clips").clicked() {
                    self.dispatch(Command::Join);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Select All").clicked() {
                    self.dispatch(Command::SelectAll);
                    ui.close_menu();
                }
                if ui.button("Add Label at Selection...").clicked() {
                    self.active_dialog = ActiveDialog::AddLabel {
                        text: "Marker".into(),
                    };
                    ui.close_menu();
                }
            });

            ui.menu_button("Generate", |ui| {
                if ui.button("Tone...").clicked() {
                    self.active_dialog = ActiveDialog::GenerateTone {
                        waveform: Waveform::Sine,
                        frequency: 440.0,
                        amplitude: 0.5,
                        duration: 2.0,
                    };
                    ui.close_menu();
                }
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
            });

            ui.menu_button("Effect", |ui| {
                if ui.button("Amplify...").clicked() {
                    self.active_dialog = ActiveDialog::Amplify { db: 3.0 };
                    ui.close_menu();
                }
                if ui.button("Normalize...").clicked() {
                    self.active_dialog = ActiveDialog::Normalize {
                        peak_db: -1.0,
                        remove_dc: true,
                    };
                    ui.close_menu();
                }
                if ui.button("Loudness Normalize (-23 LUFS)").clicked() {
                    self.dispatch(Command::LoudnessNormalize { target_lufs: -23.0 });
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Fade In").clicked() {
                    self.dispatch(Command::FadeIn);
                    ui.close_menu();
                }
                if ui.button("Fade Out").clicked() {
                    self.dispatch(Command::FadeOut);
                    ui.close_menu();
                }
                if ui.button("Invert").clicked() {
                    self.dispatch(Command::Invert);
                    ui.close_menu();
                }
                if ui.button("Reverse").clicked() {
                    self.dispatch(Command::Reverse);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Reverb (libSoX)...").clicked() {
                    self.active_dialog = ActiveDialog::Reverb {
                        params: ReverbParams::default(),
                    };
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
                if ui.button("Echo...").clicked() {
                    self.active_dialog = ActiveDialog::Echo {
                        delay_sec: 0.15,
                        decay: 0.45,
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
            });

            ui.menu_button("Tracks", |ui| {
                if ui.button("Add Mono Track").clicked() {
                    self.dispatch(Command::NewMonoTrack { name: None });
                    ui.close_menu();
                }
                if ui.button("Add Stereo Track").clicked() {
                    self.dispatch(Command::NewStereoTrack { name: None });
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Mix and Render").clicked() {
                    self.dispatch(Command::MixAndRender);
                    ui.close_menu();
                }
                if ui.button("Remove All Tracks").clicked() {
                    self.dispatch(Command::RemoveTracks);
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
                ui.checkbox(&mut self.show_history, "Show Undo History Panel");
            });

            ui.menu_button("View", |ui| {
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
        });
    }

    fn draw_transport_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("|< Start").clicked() {
                self.player.seek_seconds(0.0);
            }
            let play_label = if self.player.is_playing() {
                "Pause"
            } else {
                "Play"
            };
            if ui.button(play_label).clicked() {
                if self.player.is_playing() {
                    self.player.pause();
                } else {
                    self.refresh_mix_and_meters();
                    if let Err(e) = self.player.play() {
                        self.status_message = format!("Playback error: {e}");
                    }
                }
            }
            if ui.button("Stop").clicked() {
                self.player.stop();
            }
            if ui.checkbox(&mut self.looping, "Loop").changed() {
                self.player.set_looping(self.looping);
            }

            ui.separator();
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

            ui.separator();
            ui.vertical(|ui| {
                Self::draw_vu_meter(ui, "L", self.meter_left);
                Self::draw_vu_meter(ui, "R", self.meter_right);
            });
        });
    }

    /// Renders a complete UI frame into `ctx` (shared by live desktop app & headless UI tests).
    pub fn render_ui(&mut self, ctx: &egui::Context) {
        self.sync_view_modes();

        // Keyboard shortcuts
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z) && !i.modifiers.shift) {
            self.dispatch(Command::Undo);
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z)) {
            self.dispatch(Command::Redo);
        }

        // Top menu + transport bar
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            self.draw_menu_bar(ctx, ui);
            ui.separator();
            self.draw_transport_toolbar(ctx, ui);
        });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Rate: {} Hz", self.session.sample_rate as u32))
                        .monospace()
                        .size(11.0),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(format!(
                        "Selection: {} - {}",
                        format_timecode(self.session.selection.t0()),
                        format_timecode(self.session.selection.t1())
                    ))
                    .monospace()
                    .size(11.0),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(format!(
                        "Playhead: {}",
                        format_timecode(self.player.playhead_seconds())
                    ))
                    .monospace()
                    .size(11.0),
                );
                ui.separator();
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
                                .color(Color32::from_rgb(120, 210, 255))
                        } else {
                            egui::RichText::new(format!("  {idx}. {desc}"))
                        };
                        ui.label(text);
                    }
                });
        }

        // Central multi-track timeline
        let mut events = TimelineEvents::default();
        let playhead = self.player.playhead_seconds();

        egui::CentralPanel::default().show(ctx, |ui| {
            draw_time_ruler(ui, &self.zoom, playhead, TRACK_PANEL_WIDTH, &mut events);
            ui.add_space(4.0);

            if self.session.tracks.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(90.0);
                    ui.heading("Audacity-RS");
                    ui.label("Native Rust rewrite of Audacity 3.7.9 — 100% safe Rust core verified differentially against C++.");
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
                            &mut events,
                        );
                        ui.add_space(4.0);
                    }
                    draw_label_track(ui, &self.session.labels, &self.zoom, TRACK_PANEL_WIDTH);
                });
            }
        });

        // Apply timeline interactions
        if let Some(t) = events.seek_to {
            self.player.seek_seconds(t);
        }
        if let Some((a, b)) = events.new_selection {
            let _ = self
                .session
                .execute(Command::SelectTime { start: a, end: b });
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
        }

        if self.player.is_playing() {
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

        // Frame 1: Empty welcome state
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

        // Frame 2: Waveform view + labels + Undo history drawer
        let out_wave = ctx.run(egui::RawInput::default(), |c| app.render_ui(c));
        assert!(!out_wave.shapes.is_empty());

        // Frame 3: Spectrogram view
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
