//! Modal parameter dialogs for Generators, Effects, Labels, and Macro Scripts.

use audacity_commands::Command;
use audacity_effects::{CompressorParams, NoiseKind, ReverbParams, Waveform};
use eframe::egui;

/// Active modal dialog state.
#[derive(Debug, Clone)]
pub enum ActiveDialog {
    None,
    GenerateTone {
        waveform: Waveform,
        frequency: f64,
        amplitude: f64,
        duration: f64,
    },
    GenerateChirp {
        start_freq: f64,
        end_freq: f64,
        start_amp: f64,
        end_amp: f64,
        duration: f64,
    },
    GenerateNoise {
        kind: NoiseKind,
        amplitude: f32,
        duration: f64,
    },
    Amplify {
        db: f64,
    },
    Normalize {
        peak_db: f64,
        remove_dc: bool,
    },
    Reverb {
        params: ReverbParams,
    },
    Compressor {
        params: CompressorParams,
    },
    Echo {
        delay_sec: f64,
        decay: f32,
    },
    Filter {
        highpass: bool,
        cutoff_hz: f64,
        order: usize,
    },
    AddLabel {
        text: String,
    },
    MacroRunner {
        script: String,
    },
}

/// Outcome returned from rendering the currently open modal dialog.
pub enum DialogOutcome {
    KeepOpen,
    Close,
    Execute(Command),
    RunMacro(String),
}

/// Renders the active modal dialog (if any) and returns the user's action.
pub fn show_active_dialog(
    ctx: &egui::Context,
    dialog: &mut ActiveDialog,
    sel_start: f64,
    sel_end: f64,
) -> DialogOutcome {
    let mut outcome = DialogOutcome::KeepOpen;

    match dialog {
        ActiveDialog::None => {}
        ActiveDialog::GenerateTone {
            waveform,
            frequency,
            amplitude,
            duration,
        } => {
            egui::Window::new("Generate Tone")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Waveform:");
                        egui::ComboBox::from_id_salt("tone_wf")
                            .selected_text(format!("{waveform:?}"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(waveform, Waveform::Sine, "Sine");
                                ui.selectable_value(waveform, Waveform::Square, "Square");
                                ui.selectable_value(waveform, Waveform::Sawtooth, "Sawtooth");
                                ui.selectable_value(waveform, Waveform::Triangle, "Triangle");
                            });
                    });
                    ui.add(
                        egui::Slider::new(frequency, 20.0..=8000.0)
                            .logarithmic(true)
                            .text("Frequency (Hz)"),
                    );
                    ui.add(egui::Slider::new(amplitude, 0.01..=1.0).text("Amplitude"));
                    ui.add(egui::Slider::new(duration, 0.1..=30.0).text("Duration (s)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::Tone {
                                waveform: *waveform,
                                frequency: *frequency,
                                amplitude: *amplitude,
                                duration: *duration,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::GenerateChirp {
            start_freq,
            end_freq,
            start_amp,
            end_amp,
            duration,
        } => {
            egui::Window::new("Generate Chirp")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(start_freq, 20.0..=8000.0)
                            .logarithmic(true)
                            .text("Start Freq (Hz)"),
                    );
                    ui.add(
                        egui::Slider::new(end_freq, 20.0..=8000.0)
                            .logarithmic(true)
                            .text("End Freq (Hz)"),
                    );
                    ui.add(egui::Slider::new(start_amp, 0.01..=1.0).text("Start Amp"));
                    ui.add(egui::Slider::new(end_amp, 0.01..=1.0).text("End Amp"));
                    ui.add(egui::Slider::new(duration, 0.1..=30.0).text("Duration (s)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::Chirp {
                                start_freq: *start_freq,
                                end_freq: *end_freq,
                                start_amp: *start_amp,
                                end_amp: *end_amp,
                                duration: *duration,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::GenerateNoise {
            kind,
            amplitude,
            duration,
        } => {
            egui::Window::new("Generate Noise")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Noise Color:");
                        egui::ComboBox::from_id_salt("noise_kind")
                            .selected_text(format!("{kind:?}"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(kind, NoiseKind::White, "White");
                                ui.selectable_value(kind, NoiseKind::Pink, "Pink");
                                ui.selectable_value(kind, NoiseKind::Brownian, "Brownian");
                            });
                    });
                    ui.add(egui::Slider::new(amplitude, 0.01..=1.0).text("Amplitude"));
                    ui.add(egui::Slider::new(duration, 0.1..=30.0).text("Duration (s)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::Noise {
                                kind: *kind,
                                amplitude: *amplitude,
                                duration: *duration,
                                seed: 42,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Amplify { db } => {
            egui::Window::new("Amplify")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(db, -36.0..=36.0).text("Amplification (dB)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Amplify { db: *db });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Normalize { peak_db, remove_dc } => {
            egui::Window::new("Normalize")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(peak_db, -24.0..=0.0).text("Peak Amplitude (dB)"));
                    ui.checkbox(remove_dc, "Remove DC offset (center vertically on 0.0)");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Normalize {
                                peak_db: *peak_db,
                                remove_dc: *remove_dc,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Reverb { params } => {
            egui::Window::new("Reverb (libSoX)")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(&mut params.room_scale, 0.0..=100.0)
                            .text("Room Size (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.pre_delay_ms, 0.0..=200.0)
                            .text("Pre-delay (ms)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.reverberance, 0.0..=100.0)
                            .text("Reverberance (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.hf_damping, 0.0..=100.0).text("Damping (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.wet_gain_db, -20.0..=10.0)
                            .text("Wet Gain (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.dry_gain_db, -20.0..=10.0)
                            .text("Dry Gain (dB)"),
                    );
                    ui.checkbox(&mut params.wet_only, "Wet Only");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Reverb { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Compressor { params } => {
            egui::Window::new("Compressor")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(&mut params.threshold_db, -60.0..=0.0)
                            .text("Threshold (dB)"),
                    );
                    ui.add(egui::Slider::new(&mut params.ratio, 1.0..=20.0).text("Ratio (:1)"));
                    ui.add(
                        egui::Slider::new(&mut params.attack_sec, 0.001..=1.0).text("Attack (s)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.release_sec, 0.01..=2.0).text("Release (s)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.makeup_db, 0.0..=24.0).text("Makeup (dB)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome =
                                DialogOutcome::Execute(Command::Compressor { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Echo { delay_sec, decay } => {
            egui::Window::new("Echo")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(delay_sec, 0.01..=2.0).text("Delay time (s)"));
                    ui.add(egui::Slider::new(decay, 0.05..=0.95).text("Decay factor"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Echo {
                                delay_sec: *delay_sec,
                                decay: *decay,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Filter {
            highpass,
            cutoff_hz,
            order,
        } => {
            let title = if *highpass {
                "High-Pass Filter"
            } else {
                "Low-Pass Filter"
            };
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(cutoff_hz, 20.0..=18_000.0)
                            .logarithmic(true)
                            .text("Cutoff (Hz)"),
                    );
                    ui.add(egui::Slider::new(order, 1..=8).text("Butterworth Order"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(if *highpass {
                                Command::HighPass {
                                    cutoff_hz: *cutoff_hz,
                                    order: *order,
                                }
                            } else {
                                Command::LowPass {
                                    cutoff_hz: *cutoff_hz,
                                    order: *order,
                                }
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::AddLabel { text } => {
            egui::Window::new("Add Label at Selection")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("Range: {sel_start:.3}s - {sel_end:.3}s"));
                    ui.text_edit_singleline(text);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Add").clicked() {
                            outcome = DialogOutcome::Execute(Command::AddLabel {
                                start: sel_start,
                                end: sel_end,
                                text: text.clone(),
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::MacroRunner { script } => {
            egui::Window::new("Run Audacity Macro Script")
                .default_width(480.0)
                .show(ctx, |ui| {
                    ui.label("Enter Audacity macro commands (one per line):");
                    ui.add(
                        egui::TextEdit::multiline(script)
                            .code_editor()
                            .desired_rows(10)
                            .desired_width(f32::INFINITY),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Execute Script").clicked() {
                            outcome = DialogOutcome::RunMacro(script.clone());
                        }
                        if ui.button("Close").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
    }

    outcome
}
