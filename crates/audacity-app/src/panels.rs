//! UI-5 Audacity 3.7.9 multi-section dialogs & floating windows:
//! - `Preferences...` (`Cmd+,`): Audio Settings, Playback, Interface, Tracks, Shortcuts
//! - Unified `Export Audio...` (`Cmd+Shift+E`): WAV (16/24/32f), AIFF, RAW, Mono/Stereo, Range
//! - `Mixer Board` (`View -> Mixer Board...`): Vertical multi-track channel strips
//! - `Edit Labels` (`Edit -> Labels -> Edit Labels...`): Full label table editor

use std::path::PathBuf;

use audacity_io::{
    export_aiff_file, export_flac_file, export_raw_file, export_wav_file, list_input_devices,
    list_output_devices, measure_peak_rms, WavFormat,
};
use audacity_math::{db_to_linear, linear_to_db};
use audacity_tracks::{Label, LabelTrack, WaveTrack};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::timeline::{RulerMode, TrackViewMode};

/// Left-sidebar section inside `Preferences...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefsTab {
    AudioSettings,
    Playback,
    Interface,
    Tracks,
    Shortcuts,
}

/// Export container format in the unified `Export Audio` dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Wav,
    Flac,
    Aiff,
    Raw,
}

impl ExportFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wav => "WAV (Microsoft)",
            Self::Flac => "FLAC Files",
            Self::Aiff => "AIFF (Apple/SGI)",
            Self::Raw => "RAW (header-less)",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Aiff => "aiff",
            Self::Raw => "raw",
        }
    }
}

/// Export range mode in `Export Audio`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportRange {
    EntireProject,
    CurrentSelection,
}

/// Persistent state for the unified `Export Audio` dialog.
#[derive(Debug, Clone)]
pub struct ExportDialogState {
    pub open: bool,
    pub file_name: String,
    pub folder: PathBuf,
    pub format: ExportFormat,
    pub wav_format: WavFormat,
    pub stereo: bool,
    pub sample_rate: u32,
    pub range: ExportRange,
}

impl Default for ExportDialogState {
    fn default() -> Self {
        Self {
            open: false,
            file_name: "untitled".into(),
            folder: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            format: ExportFormat::Wav,
            wav_format: WavFormat::Float32,
            stereo: true,
            sample_rate: 44_100,
            range: ExportRange::EntireProject,
        }
    }
}

/// Persistent state for the `Preferences` dialog.
#[derive(Debug, Clone)]
pub struct PreferencesState {
    pub open: bool,
    pub tab: PrefsTab,
    pub preview_length_sec: f64,
    pub short_seek_sec: f64,
    pub default_view_mode: TrackViewMode,
    pub shortcut_filter: String,
}

impl Default for PreferencesState {
    fn default() -> Self {
        Self {
            open: false,
            tab: PrefsTab::AudioSettings,
            preview_length_sec: 6.0,
            short_seek_sec: 1.0,
            default_view_mode: TrackViewMode::Waveform,
            shortcut_filter: String::new(),
        }
    }
}

/// Outcome returned from `draw_export_dialog`.
pub enum ExportAction {
    None,
    OpenMetadata,
    Exported(String),
    Error(String),
}

/// Renders Audacity's unified `Export Audio` dialog.
#[allow(clippy::too_many_arguments)]
pub fn draw_export_dialog(
    ctx: &egui::Context,
    state: &mut ExportDialogState,
    mix_left: &[f32],
    mix_right: &[f32],
    project_sr: f64,
    sel_t0: f64,
    sel_t1: f64,
) -> ExportAction {
    if !state.open {
        return ExportAction::None;
    }
    let mut action = ExportAction::None;
    let mut keep_open = state.open;

    egui::Window::new("Export Audio")
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .default_width(440.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("File Name:");
                ui.text_edit_singleline(&mut state.file_name);
                ui.label(format!(".{}", state.format.ext()));
            });
            ui.horizontal(|ui| {
                ui.label("Folder:");
                let mut folder_str = state.folder.display().to_string();
                ui.add_enabled(false, egui::TextEdit::singleline(&mut folder_str));
                if ui.button("Browse...").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        state.folder = dir;
                    }
                }
            });
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("Format:");
                egui::ComboBox::from_id_salt("exp_fmt")
                    .selected_text(state.format.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.format,
                            ExportFormat::Wav,
                            ExportFormat::Wav.label(),
                        );
                        ui.selectable_value(
                            &mut state.format,
                            ExportFormat::Flac,
                            ExportFormat::Flac.label(),
                        );
                        ui.selectable_value(
                            &mut state.format,
                            ExportFormat::Aiff,
                            ExportFormat::Aiff.label(),
                        );
                        ui.selectable_value(
                            &mut state.format,
                            ExportFormat::Raw,
                            ExportFormat::Raw.label(),
                        );
                    });
            });

            if matches!(
                state.format,
                ExportFormat::Wav | ExportFormat::Flac | ExportFormat::Raw
            ) {
                ui.horizontal(|ui| {
                    ui.label("Encoding:");
                    let enc_lbl = match state.wav_format {
                        WavFormat::Pcm16 => "Signed 16-bit PCM",
                        WavFormat::Pcm24 => "Signed 24-bit PCM",
                        WavFormat::Float32 => "32-bit float",
                    };
                    egui::ComboBox::from_id_salt("exp_enc")
                        .selected_text(enc_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut state.wav_format,
                                WavFormat::Pcm16,
                                "Signed 16-bit PCM",
                            );
                            if matches!(state.format, ExportFormat::Wav | ExportFormat::Flac) {
                                ui.selectable_value(
                                    &mut state.wav_format,
                                    WavFormat::Pcm24,
                                    "Signed 24-bit PCM",
                                );
                            }
                            if state.format != ExportFormat::Flac {
                                ui.selectable_value(
                                    &mut state.wav_format,
                                    WavFormat::Float32,
                                    "32-bit float",
                                );
                            }
                        });
                });
            }

            ui.horizontal(|ui| {
                ui.label("Channels:");
                ui.radio_value(&mut state.stereo, false, "Mono");
                ui.radio_value(&mut state.stereo, true, "Stereo");
            });

            ui.horizontal(|ui| {
                ui.label("Sample Rate:");
                egui::ComboBox::from_id_salt("exp_sr")
                    .selected_text(format!("{} Hz", state.sample_rate))
                    .show_ui(ui, |ui| {
                        for sr in [22_050_u32, 44_100, 48_000, 88_200, 96_000] {
                            ui.selectable_value(&mut state.sample_rate, sr, format!("{sr} Hz"));
                        }
                    });
            });

            ui.horizontal(|ui| {
                ui.label("Export Range:");
                ui.radio_value(
                    &mut state.range,
                    ExportRange::EntireProject,
                    "Entire Project",
                );
                ui.radio_value(
                    &mut state.range,
                    ExportRange::CurrentSelection,
                    "Current Selection",
                );
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Edit Metadata...").clicked() {
                    action = ExportAction::OpenMetadata;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                    }
                    if ui.button("Export").clicked() {
                        let (s0, s1) =
                            if state.range == ExportRange::CurrentSelection && sel_t1 > sel_t0 {
                                let a = ((sel_t0 * project_sr).round().max(0.0) as usize)
                                    .min(mix_left.len());
                                let b = ((sel_t1 * project_sr).round().max(0.0) as usize)
                                    .min(mix_left.len())
                                    .max(a);
                                (a, b)
                            } else {
                                (0, mix_left.len())
                            };
                        let l_slice = &mix_left[s0..s1];
                        let r_slice = &mix_right[s0..s1.min(mix_right.len())];
                        let channels: Vec<Vec<f32>> = if state.stereo {
                            vec![l_slice.to_vec(), r_slice.to_vec()]
                        } else {
                            let mono: Vec<f32> = l_slice
                                .iter()
                                .zip(r_slice.iter())
                                .map(|(&a, &b)| 0.5 * (a + b))
                                .collect();
                            vec![mono]
                        };

                        let stem = if state.file_name.trim().is_empty() {
                            "untitled"
                        } else {
                            state.file_name.trim()
                        };
                        let out_path = state.folder.join(format!("{stem}.{}", state.format.ext()));
                        let res = match state.format {
                            ExportFormat::Wav => export_wav_file(
                                &out_path,
                                &channels,
                                state.sample_rate,
                                state.wav_format,
                            ),
                            ExportFormat::Flac => export_flac_file(
                                &out_path,
                                &channels,
                                state.sample_rate,
                                if state.wav_format == WavFormat::Pcm16 {
                                    16
                                } else {
                                    24
                                },
                            ),
                            ExportFormat::Aiff => {
                                export_aiff_file(&out_path, &channels, state.sample_rate)
                            }
                            ExportFormat::Raw => export_raw_file(
                                &out_path,
                                &channels,
                                state.wav_format == WavFormat::Float32,
                            ),
                        };
                        match res {
                            Ok(()) => {
                                state.open = false;
                                action = ExportAction::Exported(out_path.display().to_string());
                            }
                            Err(err) => {
                                action = ExportAction::Error(err.to_string());
                            }
                        }
                    }
                });
            });
        });

    if !keep_open {
        state.open = false;
    }
    action
}

/// Renders Audacity 3.7.9's multi-category `Preferences` window (`Cmd+,`).
#[allow(clippy::too_many_arguments)]
pub fn draw_preferences_window(
    ctx: &egui::Context,
    prefs: &mut PreferencesState,
    light_theme: &mut bool,
    show_clipping: &mut bool,
    show_rms: &mut bool,
    ruler_mode: &mut RulerMode,
    project_sr: &mut f64,
    selected_output: &mut Option<String>,
    selected_input: &mut Option<String>,
    devices_changed: &mut bool,
) {
    if !prefs.open {
        return;
    }
    let mut keep_open = prefs.open;

    egui::Window::new("Preferences")
        .open(&mut keep_open)
        .collapsible(false)
        .default_size(Vec2::new(620.0, 400.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Left navigation tree
                ui.vertical(|ui| {
                    ui.set_width(132.0);
                    for (tab, name) in [
                        (PrefsTab::AudioSettings, "Audio Settings"),
                        (PrefsTab::Playback, "Playback"),
                        (PrefsTab::Interface, "Interface"),
                        (PrefsTab::Tracks, "Tracks"),
                        (PrefsTab::Shortcuts, "Shortcuts"),
                    ] {
                        if ui.selectable_label(prefs.tab == tab, name).clicked() {
                            prefs.tab = tab;
                        }
                    }
                });
                ui.separator();

                // Right settings pane
                ui.vertical(|ui| match prefs.tab {
                    PrefsTab::AudioSettings => {
                        ui.heading("Audio Settings");
                        ui.separator();
                        let outputs = list_output_devices();
                        let inputs = list_input_devices();
                        ui.horizontal(|ui| {
                            ui.label("Playback Device:");
                            let cur = selected_output.as_deref().unwrap_or("Default");
                            egui::ComboBox::from_id_salt("pref_out")
                                .selected_text(cur)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(selected_output.is_none(), "Default")
                                        .clicked()
                                    {
                                        *selected_output = None;
                                        *devices_changed = true;
                                    }
                                    for d in &outputs {
                                        if ui
                                            .selectable_label(
                                                selected_output.as_deref() == Some(d.as_str()),
                                                d,
                                            )
                                            .clicked()
                                        {
                                            *selected_output = Some(d.clone());
                                            *devices_changed = true;
                                        }
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label("Recording Device:");
                            let cur = selected_input.as_deref().unwrap_or("Default");
                            egui::ComboBox::from_id_salt("pref_in")
                                .selected_text(cur)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(selected_input.is_none(), "Default")
                                        .clicked()
                                    {
                                        *selected_input = None;
                                        *devices_changed = true;
                                    }
                                    for d in &inputs {
                                        if ui
                                            .selectable_label(
                                                selected_input.as_deref() == Some(d.as_str()),
                                                d,
                                            )
                                            .clicked()
                                        {
                                            *selected_input = Some(d.clone());
                                            *devices_changed = true;
                                        }
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label("Default Sample Rate:");
                            egui::ComboBox::from_id_salt("pref_sr")
                                .selected_text(format!("{} Hz", *project_sr as u32))
                                .show_ui(ui, |ui| {
                                    for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0] {
                                        ui.selectable_value(
                                            project_sr,
                                            sr,
                                            format!("{} Hz", sr as u32),
                                        );
                                    }
                                });
                        });
                    }
                    PrefsTab::Playback => {
                        ui.heading("Playback");
                        ui.separator();
                        ui.add(
                            egui::Slider::new(&mut prefs.preview_length_sec, 1.0..=30.0)
                                .text("Length of preview (seconds)"),
                        );
                        ui.add(
                            egui::Slider::new(&mut prefs.short_seek_sec, 0.25..=10.0)
                                .text("Short period seek (seconds)"),
                        );
                    }
                    PrefsTab::Interface => {
                        ui.heading("Interface");
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Theme:");
                            ui.radio_value(light_theme, true, "Light");
                            ui.radio_value(light_theme, false, "Dark");
                        });
                        ui.checkbox(show_clipping, "Show Clipping in Waveform");
                        ui.checkbox(show_rms, "Show RMS in Waveform");
                    }
                    PrefsTab::Tracks => {
                        ui.heading("Tracks");
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Default view mode:");
                            ui.radio_value(
                                &mut prefs.default_view_mode,
                                TrackViewMode::Waveform,
                                "Waveform",
                            );
                            ui.radio_value(
                                &mut prefs.default_view_mode,
                                TrackViewMode::Spectrogram,
                                "Spectrogram",
                            );
                            ui.radio_value(
                                &mut prefs.default_view_mode,
                                TrackViewMode::MultiView,
                                "Multi-view",
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("Timeline:");
                            ui.radio_value(
                                ruler_mode,
                                RulerMode::MinutesAndSeconds,
                                "Minutes and Seconds",
                            );
                            ui.radio_value(
                                ruler_mode,
                                RulerMode::BeatsAndMeasures,
                                "Beats and Measures",
                            );
                        });
                    }
                    PrefsTab::Shortcuts => {
                        ui.heading("Keyboard");
                        ui.horizontal(|ui| {
                            ui.label("Search:");
                            ui.text_edit_singleline(&mut prefs.shortcut_filter);
                        });
                        ui.separator();
                        let needle = prefs.shortcut_filter.to_ascii_lowercase();
                        const TABLE: &[(&str, &str)] = &[
                            ("Play/Stop", "Space"),
                            ("Play/Stop and Set Cursor", "X"),
                            ("Pause", "P"),
                            ("Record", "R"),
                            ("Looping", "L"),
                            ("Repeat Last Effect", "Cmd+R"),
                            ("Undo / Redo", "Cmd+Z / Cmd+Shift+Z"),
                            ("Cut / Copy / Paste / Delete", "Cmd+X / C / V / K"),
                            ("Duplicate", "Cmd+D"),
                            ("Split / Split New / Join", "Cmd+I / Cmd+Alt+I / Cmd+J"),
                            ("Silence Audio / Trim Audio", "Cmd+L / Cmd+T"),
                            ("Select All / None", "Cmd+A / Cmd+Shift+A"),
                            ("At Zero Crossings", "Z"),
                            ("Zoom In / Normal / Out", "Cmd+1 / Cmd+2 / Cmd+3"),
                            ("Zoom to Selection / Fit to Width", "Cmd+E / Cmd+F"),
                            ("Zoom Toggle", "Shift+Z"),
                            ("Tools (Selection/Envelope/Draw/Multi)", "F1 / F2 / F3 / F6"),
                            ("Add Label at Selection", "Cmd+B"),
                            ("Export Audio...", "Cmd+Shift+E"),
                            ("Preferences...", "Cmd+,"),
                        ];
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                egui::Grid::new("shortcuts_grid")
                                    .striped(true)
                                    .min_col_width(210.0)
                                    .show(ui, |ui| {
                                        for &(cmd_name, key_combo) in TABLE {
                                            if needle.is_empty()
                                                || cmd_name.to_ascii_lowercase().contains(&needle)
                                                || key_combo.to_ascii_lowercase().contains(&needle)
                                            {
                                                ui.label(cmd_name);
                                                ui.monospace(key_combo);
                                                ui.end_row();
                                            }
                                        }
                                    });
                            });
                    }
                });
            });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("OK").clicked() {
                    prefs.open = false;
                }
            });
        });

    if !keep_open {
        prefs.open = false;
    }
}

/// Renders Audacity's floating `Mixer Board` window (`View -> Mixer Board...`).
/// Returns `true` if any track gain/pan/mute/solo changed.
pub fn draw_mixer_board(
    ctx: &egui::Context,
    open: &mut bool,
    tracks: &mut [WaveTrack],
    light_theme: bool,
) -> bool {
    if !*open {
        return false;
    }
    let mut dirty = false;
    let mut keep_open = *open;

    egui::Window::new("Mixer Board")
        .open(&mut keep_open)
        .default_size(Vec2::new(560.0, 320.0))
        .show(ctx, |ui| {
            if tracks.is_empty() {
                ui.label("No tracks in project.");
                return;
            }
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (idx, track) in tracks.iter_mut().enumerate() {
                        let bg = if light_theme {
                            Color32::from_rgb(232, 235, 242)
                        } else {
                            Color32::from_rgb(38, 42, 52)
                        };
                        egui::Frame::none()
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(120, 128, 145)))
                            .inner_margin(egui::Margin::same(8.0))
                            .rounding(3.0)
                            .show(ui, |ui| {
                                ui.set_width(102.0);
                                ui.vertical_centered(|ui| {
                                    ui.strong(&track.name);
                                    ui.horizontal(|ui| {
                                        if ui.selectable_label(track.muted, "Mute").clicked() {
                                            track.muted = !track.muted;
                                            dirty = true;
                                        }
                                        if ui.selectable_label(track.solo, "Solo").clicked() {
                                            track.solo = !track.solo;
                                            dirty = true;
                                        }
                                    });
                                    // Pan slider
                                    let pan_r = ui.add(
                                        egui::Slider::new(&mut track.pan, -1.0..=1.0)
                                            .show_value(false),
                                    );
                                    if pan_r.double_clicked() {
                                        track.pan = 0.0;
                                        dirty = true;
                                    } else if pan_r.changed() {
                                        dirty = true;
                                    }
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Pan: {:+.0}%",
                                            track.pan * 100.0
                                        ))
                                        .size(9.5),
                                    );

                                    // Vertical dB fader + level bar
                                    ui.horizontal(|ui| {
                                        let mut db = if track.gain <= 1e-4 {
                                            -36.0
                                        } else {
                                            linear_to_db(f64::from(track.gain)).clamp(-36.0, 36.0)
                                                as f32
                                        };
                                        let r = ui.add(
                                            egui::Slider::new(&mut db, -36.0..=36.0)
                                                .vertical()
                                                .show_value(false),
                                        );
                                        if r.double_clicked() {
                                            track.gain = 1.0;
                                            dirty = true;
                                        } else if r.changed() {
                                            track.gain = db_to_linear(f64::from(db)) as f32;
                                            dirty = true;
                                        }

                                        // Peak level bar for this track
                                        let flat = track.render_flat();
                                        let m = flat
                                            .first()
                                            .map(|c| measure_peak_rms(c))
                                            .unwrap_or_else(|| measure_peak_rms(&[]));
                                        let (mrect, _) = ui.allocate_exact_size(
                                            Vec2::new(14.0, 120.0),
                                            Sense::hover(),
                                        );
                                        let p = ui.painter_at(mrect);
                                        p.rect_filled(mrect, 1.0, Color32::from_rgb(24, 28, 36));
                                        let frac = if track.muted {
                                            0.0
                                        } else {
                                            (((m.peak_db + 60.0) / 60.0).clamp(0.0, 1.0)) as f32
                                        };
                                        let h = mrect.height() * frac;
                                        if h > 1.0 {
                                            p.rect_filled(
                                                Rect::from_min_max(
                                                    Pos2::new(
                                                        mrect.left() + 2.0,
                                                        mrect.bottom() - h,
                                                    ),
                                                    Pos2::new(mrect.right() - 2.0, mrect.bottom()),
                                                ),
                                                1.0,
                                                Color32::from_rgb(58, 196, 98),
                                            );
                                        }
                                    });

                                    let disp_db = if track.gain <= 1e-4 {
                                        -36.0
                                    } else {
                                        linear_to_db(f64::from(track.gain)).clamp(-36.0, 36.0)
                                    };
                                    ui.label(
                                        egui::RichText::new(format!("{disp_db:+.1} dB"))
                                            .monospace()
                                            .size(9.5),
                                    );
                                    let _ = idx;
                                });
                            });
                    }
                });
            });
        });

    if !keep_open {
        *open = false;
    }
    dirty
}

/// Renders Audacity's `Edit Labels` table editor dialog (`Edit -> Labels -> Edit Labels...`).
/// Returns `true` if labels were modified and committed.
pub fn draw_edit_labels_dialog(
    ctx: &egui::Context,
    open: &mut bool,
    labels: &mut LabelTrack,
    sel_start: f64,
    sel_end: f64,
) -> bool {
    if !*open {
        return false;
    }
    let mut committed = false;
    let mut keep_open = *open;

    egui::Window::new("Edit Labels")
        .open(&mut keep_open)
        .default_size(Vec2::new(500.0, 300.0))
        .show(ctx, |ui| {
            let mut remove_idx = None;
            egui::ScrollArea::vertical()
                .max_height(210.0)
                .show(ui, |ui| {
                    egui::Grid::new("edit_labels_grid")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("#");
                            ui.strong("Label");
                            ui.strong("Start Time (s)");
                            ui.strong("End Time (s)");
                            ui.strong("");
                            ui.end_row();

                            for (i, lbl) in labels.labels.iter_mut().enumerate() {
                                ui.label(format!("{}", i + 1));
                                ui.text_edit_singleline(&mut lbl.title);
                                ui.add(
                                    egui::DragValue::new(&mut lbl.t0)
                                        .range(0.0..=36000.0)
                                        .speed(0.01)
                                        .fixed_decimals(3),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut lbl.t1)
                                        .range(lbl.t0..=36000.0)
                                        .speed(0.01)
                                        .fixed_decimals(3),
                                );
                                if ui.small_button("Remove").clicked() {
                                    remove_idx = Some(i);
                                }
                                ui.end_row();
                            }
                        });
                });

            if let Some(rm) = remove_idx {
                labels.labels.remove(rm);
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Insert After").clicked() {
                    labels.labels.push(Label::new(
                        sel_start,
                        sel_end,
                        format!("Label {}", labels.labels.len() + 1),
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("OK").clicked() {
                        *open = false;
                        committed = true;
                    }
                });
            });
        });

    if !keep_open {
        *open = false;
    }
    committed
}
