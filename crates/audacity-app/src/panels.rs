//! UI-5 Audacity 3.7.9 multi-section dialogs & floating windows:
//! - `Preferences...` (`Cmd+,`): Audio Settings, Playback, Interface, Tracks, Shortcuts
//! - Unified `Export Audio...` (`Cmd+Shift+E`): WAV (16/24/32f), AIFF, RAW, Mono/Stereo, Range
//! - `Mixer Board` (`View -> Mixer Board...`): Vertical multi-track channel strips
//! - `Edit Labels` (`Edit -> Labels -> Edit Labels...`): Full label table editor

use std::path::PathBuf;

use audacity_commands::{ProjectSession, RealtimeEffectKind, RealtimeEffectSlot};
use audacity_effects::{
    BassTrebleParams, CompressorParams, DistortionParams, PhaserParams, ReverbParams, WahwahParams,
};
use audacity_io::{
    export_aiff_file, export_flac_file, export_raw_file, export_wav_file, list_input_devices,
    list_output_devices, measure_peak_rms, WavFormat,
};
use audacity_math::{db_to_linear, linear_to_db};
use audacity_tracks::{Label, LabelTrack, WaveTrack};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::timeline::{RulerMode, TrackViewMode};

/// Left-sidebar section inside `Preferences...` (matching Audacity 3.7.9 categories).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefsTab {
    AudioSettings,
    Playback,
    Recording,
    Quality,
    Interface,
    Tracks,
    Spectrograms,
    ImportExport,
    Effects,
    Keyboard,
    Directories,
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
    MultipleFiles,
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
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(470.0, 290.0))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            egui::Grid::new("export_audio_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("File Name:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.file_name).desired_width(210.0),
                        );
                        ui.strong(format!(".{}", state.format.ext()));
                    });
                    ui.end_row();

                    ui.label("Folder:");
                    ui.horizontal(|ui| {
                        let folder_str = state.folder.display().to_string();
                        egui::Frame::none()
                            .fill(ui.visuals().extreme_bg_color)
                            .stroke(ui.visuals().widgets.inactive.bg_stroke)
                            .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                            .rounding(2.0)
                            .show(ui, |ui| {
                                ui.set_width(235.0);
                                ui.add(egui::Label::new(folder_str).truncate());
                            });
                        if ui.button("Browse...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                state.folder = dir;
                            }
                        }
                    });
                    ui.end_row();

                    ui.label("Format:");
                    egui::ComboBox::from_id_salt("exp_fmt")
                        .width(235.0)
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
                    ui.end_row();

                    if matches!(
                        state.format,
                        ExportFormat::Wav | ExportFormat::Flac | ExportFormat::Raw
                    ) {
                        ui.label("Encoding:");
                        let enc_lbl = match state.wav_format {
                            WavFormat::Pcm16 => "Signed 16-bit PCM",
                            WavFormat::Pcm24 => "Signed 24-bit PCM",
                            WavFormat::Float32 => "32-bit float",
                        };
                        egui::ComboBox::from_id_salt("exp_enc")
                            .width(235.0)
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
                        ui.end_row();
                    }

                    ui.label("Channels:");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut state.stereo, false, "Mono");
                        ui.radio_value(&mut state.stereo, true, "Stereo");
                    });
                    ui.end_row();

                    ui.label("Sample Rate:");
                    egui::ComboBox::from_id_salt("exp_sr")
                        .width(140.0)
                        .selected_text(format!("{} Hz", state.sample_rate))
                        .show_ui(ui, |ui| {
                            for sr in [22_050_u32, 44_100, 48_000, 88_200, 96_000] {
                                ui.selectable_value(&mut state.sample_rate, sr, format!("{sr} Hz"));
                            }
                        });
                    ui.end_row();

                    ui.label("Export Range:");
                    ui.horizontal(|ui| {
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
                        ui.radio_value(
                            &mut state.range,
                            ExportRange::MultipleFiles,
                            "Multiple Files",
                        );
                    });
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Edit Metadata...").clicked() {
                    action = ExportAction::OpenMetadata;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let export_btn = egui::Button::new(
                        egui::RichText::new("Export").color(Color32::WHITE).strong(),
                    )
                    .fill(Color32::from_rgb(54, 118, 214))
                    .min_size(Vec2::new(78.0, 24.0));
                    if ui.add(export_btn).clicked() {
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
                    if ui
                        .add(egui::Button::new("Cancel").min_size(Vec2::new(72.0, 24.0)))
                        .clicked()
                    {
                        state.open = false;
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
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(660.0, 420.0))
        .show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(644.0, 360.0),
                egui::Layout::left_to_right(egui::Align::TOP),
                |ui| {
                    // Left category tree (explicit vertical column inside left_to_right row!)
                    egui::Frame::none()
                        .fill(ui.visuals().extreme_bg_color)
                        .stroke(ui.visuals().widgets.inactive.bg_stroke)
                        .inner_margin(egui::Margin::same(6.0))
                        .rounding(2.0)
                        .show(ui, |ui| {
                            ui.set_width(142.0);
                            ui.set_height(344.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    for (tab, name) in [
                                        (PrefsTab::AudioSettings, "Audio Settings"),
                                        (PrefsTab::Playback, "Playback"),
                                        (PrefsTab::Recording, "Recording"),
                                        (PrefsTab::Quality, "Quality"),
                                        (PrefsTab::Interface, "Interface"),
                                        (PrefsTab::Tracks, "Tracks"),
                                        (PrefsTab::Spectrograms, "Spectrograms"),
                                        (PrefsTab::ImportExport, "Import / Export"),
                                        (PrefsTab::Effects, "Effects"),
                                        (PrefsTab::Keyboard, "Keyboard"),
                                        (PrefsTab::Directories, "Directories"),
                                    ] {
                                        if ui
                                            .add_sized(
                                                Vec2::new(136.0, 24.0),
                                                egui::SelectableLabel::new(prefs.tab == tab, name),
                                            )
                                            .clicked()
                                        {
                                            prefs.tab = tab;
                                        }
                                    }
                                });
                            });
                        });

                    ui.add_space(6.0);

                    // Right settings pane
                    ui.vertical(|ui| {
                        ui.set_width(476.0);
                        ui.set_height(354.0);
                        match prefs.tab {
                            PrefsTab::AudioSettings => {
                                ui.strong("Audio Settings");
                                ui.add_space(4.0);
                                let outputs = list_output_devices();
                                let inputs = list_input_devices();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.strong("Interface");
                                    ui.horizontal(|ui| {
                                        ui.label("Host:");
                                        ui.strong("Core Audio");
                                    });
                                });
                                ui.add_space(4.0);
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.strong("Playback");
                                    ui.horizontal(|ui| {
                                        ui.label("Device:");
                                        let cur = selected_output.as_deref().unwrap_or("Default");
                                        egui::ComboBox::from_id_salt("pref_out")
                                            .width(290.0)
                                            .selected_text(cur)
                                            .show_ui(ui, |ui| {
                                                if ui
                                                    .selectable_label(
                                                        selected_output.is_none(),
                                                        "Default",
                                                    )
                                                    .clicked()
                                                {
                                                    *selected_output = None;
                                                    *devices_changed = true;
                                                }
                                                for d in &outputs {
                                                    if ui
                                                        .selectable_label(
                                                            selected_output.as_deref()
                                                                == Some(d.as_str()),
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
                                });
                                ui.add_space(4.0);
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.strong("Recording");
                                    ui.horizontal(|ui| {
                                        ui.label("Device:");
                                        let cur = selected_input.as_deref().unwrap_or("Default");
                                        egui::ComboBox::from_id_salt("pref_in")
                                            .width(290.0)
                                            .selected_text(cur)
                                            .show_ui(ui, |ui| {
                                                if ui
                                                    .selectable_label(
                                                        selected_input.is_none(),
                                                        "Default",
                                                    )
                                                    .clicked()
                                                {
                                                    *selected_input = None;
                                                    *devices_changed = true;
                                                }
                                                for d in &inputs {
                                                    if ui
                                                        .selectable_label(
                                                            selected_input.as_deref()
                                                                == Some(d.as_str()),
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
                                        ui.label("Channels:");
                                        ui.label("2 (Stereo)");
                                    });
                                });
                                ui.add_space(4.0);
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.strong("Quality");
                                    ui.horizontal(|ui| {
                                        ui.label("Project Sample Rate:");
                                        egui::ComboBox::from_id_salt("pref_sr")
                                            .width(150.0)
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
                                    ui.horizontal(|ui| {
                                        ui.label("Default Sample Format:");
                                        ui.label("32-bit float");
                                    });
                                });
                            }
                            PrefsTab::Playback => {
                                ui.strong("Playback");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.add(
                                        egui::Slider::new(&mut prefs.preview_length_sec, 1.0..=30.0)
                                            .text("Length of preview (seconds)"),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut prefs.short_seek_sec, 0.25..=10.0)
                                            .text("Short period seek (seconds)"),
                                    );
                                });
                            }
                            PrefsTab::Recording => {
                                ui.strong("Recording");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.label("Play other tracks while recording (overdub): Enabled");
                                    ui.label("Detect dropouts: Enabled");
                                });
                            }
                            PrefsTab::Quality => {
                                ui.strong("Quality");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Default Sample Rate:");
                                        egui::ComboBox::from_id_salt("pref_sr_q")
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
                                    ui.label("Default Sample Format: 32-bit float");
                                    ui.label("High-quality Conversion Dither: Shaped (Lipshitz 5-tap)");
                                });
                            }
                            PrefsTab::Interface => {
                                ui.strong("Interface");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Theme:");
                                        ui.radio_value(light_theme, true, "Light");
                                        ui.radio_value(light_theme, false, "Dark");
                                    });
                                    ui.checkbox(show_clipping, "Show Clipping in Waveform");
                                    ui.checkbox(show_rms, "Show RMS in Waveform");
                                });
                            }
                            PrefsTab::Tracks => {
                                ui.strong("Tracks");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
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
                                });
                            }
                            PrefsTab::Spectrograms => {
                                ui.strong("Spectrograms");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.label("Scale: Linear (0 Hz - Nyquist)");
                                    ui.label("Window size: 256 (Hann)");
                                    ui.label("Gain: 20 dB   Range: 80 dB");
                                });
                            }
                            PrefsTab::ImportExport => {
                                ui.strong("Import / Export");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.label("Supported Import: WAV, FLAC, AIFF, MP3, OGG, MIDI (.mid), .aup3");
                                    ui.label("Supported Export: WAV (16/24/32f), FLAC (16/24), AIFF, RAW, .aup3");
                                });
                            }
                            PrefsTab::Effects => {
                                ui.strong("Effects");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.label("Built-in & Stock Effects: 65 native Rust DSP processors");
                                    ui.label("Real-Time Track & Master Rack: Enabled");
                                });
                            }
                            PrefsTab::Directories => {
                                ui.strong("Directories");
                                ui.separator();
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(458.0);
                                    ui.label("Config file: ~/.config/audacity-rs/audacity-rs.cfg");
                                });
                            }
                            PrefsTab::Keyboard => {
                                ui.strong("Keyboard");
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
                                    ("Add Realtime Effects", "E"),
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
                                    .max_height(265.0)
                                    .show(ui, |ui| {
                                        egui::Grid::new("shortcuts_grid")
                                            .striped(true)
                                            .min_col_width(220.0)
                                            .show(ui, |ui| {
                                                for &(cmd_name, key_combo) in TABLE {
                                                    if needle.is_empty()
                                                        || cmd_name
                                                            .to_ascii_lowercase()
                                                            .contains(&needle)
                                                        || key_combo
                                                            .to_ascii_lowercase()
                                                            .contains(&needle)
                                                    {
                                                        ui.label(cmd_name);
                                                        ui.monospace(key_combo);
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    });
                            }
                        }
                    });
                },
            );

            ui.separator();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok_btn = egui::Button::new(
                        egui::RichText::new("OK").color(Color32::WHITE).strong(),
                    )
                    .fill(Color32::from_rgb(54, 118, 214))
                    .min_size(Vec2::new(72.0, 24.0));
                    if ui.add(ok_btn).clicked() {
                        prefs.open = false;
                    }
                    if ui
                        .add(egui::Button::new("Cancel").min_size(Vec2::new(72.0, 24.0)))
                        .clicked()
                    {
                        prefs.open = false;
                    }
                });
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
    is_playing: bool,
    light_theme: bool,
) -> bool {
    if !*open {
        return false;
    }
    let mut dirty = false;
    let mut keep_open = *open;

    egui::Window::new("Mixer Board")
        .open(&mut keep_open)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .collapsible(false)
        .default_size(Vec2::new(560.0, 360.0))
        .show(ctx, |ui| {
            if tracks.is_empty() {
                ui.label("No tracks in project.");
                return;
            }
            let btn_idle = if light_theme {
                Color32::from_rgb(220, 224, 232)
            } else {
                Color32::from_rgb(56, 62, 74)
            };
            let btn_stroke = Stroke::new(
                1.0_f32,
                if light_theme {
                    Color32::from_rgb(148, 154, 166)
                } else {
                    Color32::from_rgb(90, 98, 114)
                },
            );
            let scale_col = if light_theme {
                Color32::from_rgb(65, 72, 86)
            } else {
                Color32::from_rgb(175, 185, 200)
            };

            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (idx, track) in tracks.iter_mut().enumerate() {
                        let bg = if light_theme {
                            Color32::from_rgb(234, 237, 243)
                        } else {
                            Color32::from_rgb(38, 42, 52)
                        };
                        egui::Frame::none()
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(138, 146, 162)))
                            .inner_margin(egui::Margin::same(10.0))
                            .rounding(3.0)
                            .show(ui, |ui| {
                                ui.set_width(136.0);
                                ui.vertical_centered(|ui| {
                                    ui.strong(&track.name);
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        let m_btn = egui::Button::new("Mute")
                                            .fill(if track.muted {
                                                Color32::from_rgb(210, 72, 72)
                                            } else {
                                                btn_idle
                                            })
                                            .stroke(btn_stroke);
                                        if ui.add_sized(Vec2::new(56.0, 22.0), m_btn).clicked() {
                                            track.muted = !track.muted;
                                            dirty = true;
                                        }
                                        let s_btn = egui::Button::new("Solo")
                                            .fill(if track.solo {
                                                Color32::from_rgb(62, 138, 224)
                                            } else {
                                                btn_idle
                                            })
                                            .stroke(btn_stroke);
                                        if ui.add_sized(Vec2::new(56.0, 22.0), s_btn).clicked() {
                                            track.solo = !track.solo;
                                            dirty = true;
                                        }
                                    });
                                    ui.add_space(4.0);

                                    // Horizontal Pan slider (neutral slot) with explicit L / R end labels
                                    ui.horizontal(|ui| {
                                        ui.visuals_mut().slider_trailing_fill = false;
                                        ui.label(egui::RichText::new("L").size(9.5).strong());
                                        ui.spacing_mut().slider_width = 86.0;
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
                                        ui.label(egui::RichText::new("R").size(9.5).strong());
                                    });
                                    let pan_pct = (track.pan * 100.0).round() as i32;
                                    let pan_lbl = if pan_pct == 0 {
                                        "Pan: Center".to_owned()
                                    } else {
                                        format!("Pan: {pan_pct:+}%")
                                    };
                                    ui.label(egui::RichText::new(pan_lbl).size(9.5));
                                    ui.add_space(4.0);

                                    // Vertical dB fader (neutral slot, no meter-like blue fill) + dB scale ticks + dual L/R stereo meter
                                    ui.horizontal(|ui| {
                                        ui.visuals_mut().slider_trailing_fill = false;
                                        let mut db = if track.gain <= 1e-4 {
                                            -36.0
                                        } else {
                                            linear_to_db(f64::from(track.gain)).clamp(-36.0, 36.0)
                                                as f32
                                        };
                                        ui.spacing_mut().slider_width = 140.0;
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

                                        // Shared dB scale with horizontal tick marks (-54..0)
                                        let (srect, _) = ui.allocate_exact_size(
                                            Vec2::new(30.0, 140.0),
                                            Sense::hover(),
                                        );
                                        let sp = ui.painter_at(srect);
                                        for tick_db in [0, -6, -12, -24, -36, -48] {
                                            let frac = 1.0 - ((tick_db + 54) as f32 / 54.0);
                                            let y =
                                                srect.top() + 5.0 + frac * (srect.height() - 18.0);
                                            sp.text(
                                                Pos2::new(srect.right() - 6.0, y),
                                                egui::Align2::RIGHT_CENTER,
                                                format!("{tick_db}"),
                                                egui::FontId::monospace(8.0),
                                                scale_col,
                                            );
                                            sp.line_segment(
                                                [
                                                    Pos2::new(srect.right() - 4.0, y),
                                                    Pos2::new(srect.right(), y),
                                                ],
                                                Stroke::new(1.0_f32, scale_col),
                                            );
                                        }

                                        // Split L / R stereo vertical peak meter with explicit channel divider & labels
                                        let (l_frac, r_frac) = if is_playing && !track.muted {
                                            let flat = track.render_flat();
                                            let ml = flat
                                                .first()
                                                .map(|c| measure_peak_rms(c))
                                                .unwrap_or_else(|| measure_peak_rms(&[]));
                                            let mr = flat
                                                .get(1)
                                                .or_else(|| flat.first())
                                                .map(|c| measure_peak_rms(c))
                                                .unwrap_or_else(|| measure_peak_rms(&[]));
                                            (
                                                (((ml.peak_db + 54.0) / 54.0).clamp(0.0, 1.0))
                                                    as f32,
                                                (((mr.peak_db + 54.0) / 54.0).clamp(0.0, 1.0))
                                                    as f32,
                                            )
                                        } else {
                                            (0.0, 0.0)
                                        };
                                        let (mrect, _) = ui.allocate_exact_size(
                                            Vec2::new(34.0, 140.0),
                                            Sense::hover(),
                                        );
                                        let mp = ui.painter_at(mrect);
                                        let meter_body = Rect::from_min_max(
                                            mrect.min,
                                            Pos2::new(mrect.right(), mrect.bottom() - 13.0),
                                        );
                                        mp.rect_filled(
                                            meter_body,
                                            2.0,
                                            Color32::from_rgb(20, 24, 30),
                                        );
                                        mp.rect_stroke(
                                            meter_body,
                                            2.0,
                                            Stroke::new(1.0_f32, Color32::from_rgb(100, 108, 122)),
                                        );
                                        // Crisp center separator between L and R stereo channels
                                        let mid_x = meter_body.center().x;
                                        mp.line_segment(
                                            [
                                                Pos2::new(mid_x, meter_body.top() + 2.0),
                                                Pos2::new(mid_x, meter_body.bottom() - 2.0),
                                            ],
                                            Stroke::new(1.5_f32, Color32::from_rgb(112, 120, 136)),
                                        );
                                        for (ch_i, (lbl, frac)) in
                                            [("L", l_frac), ("R", r_frac)].iter().enumerate()
                                        {
                                            let x0 = meter_body.left() + 3.0 + (ch_i as f32) * 15.0;
                                            let bar_bg = Rect::from_min_max(
                                                Pos2::new(x0, meter_body.top() + 3.0),
                                                Pos2::new(x0 + 12.0, meter_body.bottom() - 3.0),
                                            );
                                            mp.rect_filled(
                                                bar_bg,
                                                1.0,
                                                Color32::from_rgb(38, 44, 56),
                                            );
                                            mp.text(
                                                Pos2::new(bar_bg.center().x, mrect.bottom() - 6.0),
                                                egui::Align2::CENTER_CENTER,
                                                *lbl,
                                                egui::FontId::monospace(8.5),
                                                scale_col,
                                            );
                                            let fill_h = bar_bg.height() * frac;
                                            if fill_h > 1.0 {
                                                let col = if *frac > 0.92 {
                                                    Color32::from_rgb(228, 56, 56)
                                                } else if *frac > 0.78 {
                                                    Color32::from_rgb(235, 190, 48)
                                                } else {
                                                    Color32::from_rgb(58, 196, 98)
                                                };
                                                mp.rect_filled(
                                                    Rect::from_min_max(
                                                        Pos2::new(
                                                            bar_bg.left(),
                                                            bar_bg.bottom() - fill_h,
                                                        ),
                                                        bar_bg.max,
                                                    ),
                                                    1.0,
                                                    col,
                                                );
                                            }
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
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .collapsible(false)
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

/// Renders Audacity 3.7.9's non-destructive Real-Time Effects side rack (`lib-realtime-effects`).
/// Returns `true` if any real-time slot or parameter changed (requiring a live mix refresh).
pub fn draw_realtime_effects_panel(
    ctx: &egui::Context,
    open: &mut bool,
    focused_track: usize,
    use_master: &mut bool,
    session: &mut ProjectSession,
) -> bool {
    if !*open {
        return false;
    }
    session.sync_realtime_racks();
    let mut dirty = false;

    egui::SidePanel::left("realtime_effects_panel")
        .default_width(250.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Effects");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        *open = false;
                    }
                });
            });
            // Segmented Track / Master tabs (Audacity 3.7.9 style)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let tab_w = (ui.available_width() - 4.0) * 0.5;
                let track_btn = egui::Button::new("Track")
                    .selected(!*use_master)
                    .min_size(Vec2::new(tab_w, 24.0));
                if ui.add(track_btn).clicked() {
                    *use_master = false;
                }
                let master_btn = egui::Button::new("Master")
                    .selected(*use_master)
                    .min_size(Vec2::new(tab_w, 24.0));
                if ui.add(master_btn).clicked() {
                    *use_master = true;
                }
            });
            ui.separator();

            let (rack_name, rack_enabled, slots): (
                String,
                &mut bool,
                &mut Vec<RealtimeEffectSlot>,
            ) = if *use_master || session.tracks.is_empty() {
                (
                    "Master".to_owned(),
                    &mut session.master_effects_enabled,
                    &mut session.master_effects,
                )
            } else {
                let ti = focused_track.min(session.tracks.len() - 1);
                (
                    session.tracks[ti].name.clone(),
                    &mut session.track_effects_enabled[ti],
                    &mut session.track_effects[ti],
                )
            };

            ui.horizontal(|ui| {
                ui.strong(&rack_name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let pwr_fill = if *rack_enabled {
                        Color32::from_rgb(54, 152, 92)
                    } else {
                        Color32::from_rgb(160, 166, 178)
                    };
                    let pwr_lbl = if *rack_enabled {
                        "Power: On"
                    } else {
                        "Power: Off"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(pwr_lbl)
                                    .color(Color32::WHITE)
                                    .size(10.5),
                            )
                            .fill(pwr_fill),
                        )
                        .clicked()
                    {
                        *rack_enabled = !*rack_enabled;
                        dirty = true;
                    }
                });
            });
            ui.add_space(4.0);

            // Full-width bordered "+ Add effect" menu button (zero Unicode tofu glyphs!)
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 26.0),
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.menu_button("+ Add effect", |ui| {
                        let choices: &[(&str, RealtimeEffectKind)] = &[
                            (
                                "Bass and Treble",
                                RealtimeEffectKind::BassAndTreble(BassTrebleParams::default()),
                            ),
                            (
                                "High-Pass Filter",
                                RealtimeEffectKind::HighPass {
                                    cutoff_hz: 120.0,
                                    order: 2,
                                },
                            ),
                            (
                                "Low-Pass Filter",
                                RealtimeEffectKind::LowPass {
                                    cutoff_hz: 4000.0,
                                    order: 2,
                                },
                            ),
                            (
                                "Notch Filter",
                                RealtimeEffectKind::Notch {
                                    freq_hz: 60.0,
                                    q: 4.0,
                                },
                            ),
                            (
                                "Compressor",
                                RealtimeEffectKind::Compressor(CompressorParams::default()),
                            ),
                            ("Limiter", RealtimeEffectKind::Limiter { limit_db: -1.0 }),
                            (
                                "Reverb",
                                RealtimeEffectKind::Reverb(ReverbParams::default()),
                            ),
                            (
                                "Distortion",
                                RealtimeEffectKind::Distortion(DistortionParams::default()),
                            ),
                            (
                                "Phaser",
                                RealtimeEffectKind::Phaser(PhaserParams::default()),
                            ),
                            (
                                "Wahwah",
                                RealtimeEffectKind::Wahwah(WahwahParams::default()),
                            ),
                            (
                                "Tremolo",
                                RealtimeEffectKind::Tremolo {
                                    freq_hz: 4.0,
                                    wetness_pct: 40.0,
                                },
                            ),
                            (
                                "Noise Gate",
                                RealtimeEffectKind::NoiseGate {
                                    threshold_db: -40.0,
                                    level_reduction_db: -24.0,
                                },
                            ),
                        ];
                        for (label, kind) in choices {
                            if ui.button(*label).clicked() {
                                slots.push(RealtimeEffectSlot::new(kind.clone()));
                                dirty = true;
                                ui.close_menu();
                            }
                        }
                    });
                },
            );

            ui.separator();

            let mut remove_idx = None;
            let mut move_up = None;
            let mut move_down = None;
            let total = slots.len();

            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, slot) in slots.iter_mut().enumerate() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut slot.enabled, "").changed() {
                                dirty = true;
                            }
                            if ui
                                .selectable_label(slot.expanded, slot.kind.name())
                                .clicked()
                            {
                                slot.expanded = !slot.expanded;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").clicked() {
                                        remove_idx = Some(i);
                                    }
                                    if i + 1 < total && ui.small_button("↓").clicked() {
                                        move_down = Some(i);
                                    }
                                    if i > 0 && ui.small_button("↑").clicked() {
                                        move_up = Some(i);
                                    }
                                },
                            );
                        });
                        if slot.expanded {
                            match &mut slot.kind {
                                RealtimeEffectKind::BassAndTreble(p) => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.bass_db, -15.0..=15.0)
                                                .text("Bass"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.treble_db, -15.0..=15.0)
                                                .text("Treble"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.gain_db, -15.0..=15.0)
                                                .text("Gain"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::HighPass { cutoff_hz, order }
                                | RealtimeEffectKind::LowPass { cutoff_hz, order } => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(cutoff_hz, 20.0..=16000.0)
                                                .logarithmic(true)
                                                .text("Hz"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(order, 2..=8)
                                                .step_by(2.0)
                                                .text("Order"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::Notch { freq_hz, q } => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(freq_hz, 20.0..=16000.0)
                                                .logarithmic(true)
                                                .text("Hz"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(egui::Slider::new(q, 0.5..=20.0).text("Q"))
                                        .changed();
                                }
                                RealtimeEffectKind::Compressor(p) => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.threshold_db, -60.0..=0.0)
                                                .text("Thresh"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.ratio, 1.0..=20.0)
                                                .text("Ratio"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.makeup_db, 0.0..=24.0)
                                                .text("Makeup"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::Limiter { limit_db } => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(limit_db, -12.0..=0.0)
                                                .text("Limit dB"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::Reverb(p) => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.room_scale, 0.0..=100.0)
                                                .text("Room"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.reverberance, 0.0..=100.0)
                                                .text("Reverb"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.wet_gain_db, -20.0..=10.0)
                                                .text("Wet dB"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::Distortion(p) => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.threshold_db, -30.0..=0.0)
                                                .text("Thresh"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.drive, 0.0..=100.0)
                                                .text("Drive"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::Phaser(p) => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.freq_hz, 0.1..=4.0)
                                                .text("LFO Hz"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(egui::Slider::new(&mut p.depth, 0..=255).text("Depth"))
                                        .changed();
                                }
                                RealtimeEffectKind::Wahwah(p) => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.freq_hz, 0.1..=4.0)
                                                .text("LFO Hz"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(&mut p.depth_pct, 0..=100)
                                                .text("Depth"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::Tremolo {
                                    freq_hz,
                                    wetness_pct,
                                } => {
                                    dirty |= ui
                                        .add(egui::Slider::new(freq_hz, 0.2..=20.0).text("LFO Hz"))
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(wetness_pct, 0.0..=100.0)
                                                .text("Wet %"),
                                        )
                                        .changed();
                                }
                                RealtimeEffectKind::NoiseGate {
                                    threshold_db,
                                    level_reduction_db,
                                } => {
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(threshold_db, -80.0..=0.0)
                                                .text("Thresh"),
                                        )
                                        .changed();
                                    dirty |= ui
                                        .add(
                                            egui::Slider::new(level_reduction_db, -60.0..=0.0)
                                                .text("Reduce"),
                                        )
                                        .changed();
                                }
                            }
                        }
                    });
                }
            });

            if let Some(rm) = remove_idx {
                slots.remove(rm);
                dirty = true;
            } else if let Some(u) = move_up {
                slots.swap(u - 1, u);
                dirty = true;
            } else if let Some(d) = move_down {
                slots.swap(d, d + 1);
                dirty = true;
            }
        });

    dirty
}
