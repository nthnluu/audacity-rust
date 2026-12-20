//! Modal parameter dialogs for Generators, Effects, Labels, and Macro Scripts.

use audacity_commands::Command;
use audacity_effects::{
    BassTrebleParams, CompressorParams, DistortionParams, DistortionType, NoiseKind, PhaserParams,
    ReverbParams, WahwahParams, Waveform,
};
use audacity_fft::{compute_spectrum, WindowFunc};
use eframe::egui::{self, Color32, Pos2, Sense, Stroke, Vec2};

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
    GenerateDtmf {
        sequence: String,
        duration: f64,
        duty_cycle: f64,
        amplitude: f64,
    },
    Amplify {
        db: f64,
    },
    Normalize {
        peak_db: f64,
        remove_dc: bool,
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
    PlotSpectrum {
        samples: Vec<f32>,
        sample_rate: f64,
        fft_size: usize,
        window: WindowFunc,
    },
    ContrastResult {
        rms_db: f64,
        duration_sec: f64,
    },
    AudioSetup {
        outputs: Vec<String>,
        inputs: Vec<String>,
        selected_output: Option<String>,
        selected_input: Option<String>,
    },
    RenameTrack {
        index: usize,
        name: String,
    },
    MetadataEditor {
        title: String,
        artist: String,
        album: String,
        track_number: String,
        year: String,
        genre: String,
        comments: String,
    },
    AboutAudacity,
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
    Preview(Command),
    RunMacro(String),
    ApplyAudioDevices {
        output: Option<String>,
        input: Option<String>,
    },
    SaveMetadata {
        entries: Vec<(&'static str, String)>,
    },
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
            egui::Window::new("Tone")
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
            egui::Window::new("Chirp")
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
            egui::Window::new("Noise")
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
        ActiveDialog::GenerateDtmf {
            sequence,
            duration,
            duty_cycle,
            amplitude,
        } => {
            egui::Window::new("DTMF Tones")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Sequence (0-9 A-D * #):");
                        ui.text_edit_singleline(sequence);
                    });
                    ui.add(egui::Slider::new(duration, 0.1..=15.0).text("Duration (s)"));
                    ui.add(egui::Slider::new(duty_cycle, 0.1..=1.0).text("Duty Cycle"));
                    ui.add(egui::Slider::new(amplitude, 0.05..=1.0).text("Amplitude"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::DtmfTones {
                                sequence: sequence.clone(),
                                duration: *duration,
                                duty_cycle: *duty_cycle,
                                amplitude: *amplitude,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::BassAndTreble { params } => {
            egui::Window::new("Bass and Treble")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(&mut params.bass_db, -30.0..=30.0).text("Bass (dB)"));
                    ui.add(
                        egui::Slider::new(&mut params.treble_db, -30.0..=30.0).text("Treble (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.gain_db, -30.0..=30.0).text("Volume (dB)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome =
                                DialogOutcome::Preview(Command::BassAndTreble { params: *params });
                        }
                        if ui.button("Apply").clicked() {
                            outcome =
                                DialogOutcome::Execute(Command::BassAndTreble { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Phaser { params } => {
            egui::Window::new("Phaser")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(&mut params.stages, 2..=24).text("Stages"));
                    ui.add(egui::Slider::new(&mut params.dry_wet, 0..=255).text("Dry/Wet"));
                    ui.add(
                        egui::Slider::new(&mut params.freq_hz, 0.05..=4.0)
                            .text("LFO Frequency (Hz)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.phase_deg, 0.0..=360.0)
                            .text("LFO Start Phase (deg)"),
                    );
                    ui.add(egui::Slider::new(&mut params.depth, 0..=255).text("Depth"));
                    ui.add(
                        egui::Slider::new(&mut params.feedback, -100..=100).text("Feedback (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.out_gain_db, -30.0..=30.0)
                            .text("Output Gain (dB)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Phaser { params: *params });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Phaser { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Wahwah { params } => {
            egui::Window::new("Wahwah")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(&mut params.freq_hz, 0.1..=4.0)
                            .text("LFO Frequency (Hz)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.phase_deg, 0.0..=360.0)
                            .text("LFO Start Phase (deg)"),
                    );
                    ui.add(egui::Slider::new(&mut params.depth_pct, 0..=100).text("Depth (%)"));
                    ui.add(egui::Slider::new(&mut params.resonance, 0.1..=10.0).text("Resonance"));
                    ui.add(
                        egui::Slider::new(&mut params.freq_offset_pct, 0..=100)
                            .text("Wah Freq Offset (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.out_gain_db, -30.0..=30.0)
                            .text("Output Gain (dB)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Wahwah { params: *params });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Wahwah { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Distortion { params } => {
            egui::Window::new("Distortion")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Type:");
                        egui::ComboBox::from_id_salt("dist_kind")
                            .selected_text(format!("{:?}", params.kind))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut params.kind,
                                    DistortionType::HardClipping,
                                    "Hard Clipping",
                                );
                                ui.selectable_value(
                                    &mut params.kind,
                                    DistortionType::SoftClipping,
                                    "Soft Clipping",
                                );
                                ui.selectable_value(
                                    &mut params.kind,
                                    DistortionType::SoftOverdrive,
                                    "Soft Overdrive",
                                );
                                ui.selectable_value(
                                    &mut params.kind,
                                    DistortionType::Cubic,
                                    "Cubic",
                                );
                                ui.selectable_value(
                                    &mut params.kind,
                                    DistortionType::EvenHarmonics,
                                    "Even Harmonics",
                                );
                            });
                    });
                    ui.add(
                        egui::Slider::new(&mut params.threshold_db, -40.0..=0.0)
                            .text("Threshold (dB)"),
                    );
                    ui.add(egui::Slider::new(&mut params.drive, 0.0..=100.0).text("Drive (%)"));
                    ui.add(
                        egui::Slider::new(&mut params.makeup_db, -20.0..=20.0)
                            .text("Makeup Gain (dB)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome =
                                DialogOutcome::Preview(Command::Distortion { params: *params });
                        }
                        if ui.button("Apply").clicked() {
                            outcome =
                                DialogOutcome::Execute(Command::Distortion { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::ChangeSpeed { percent } => {
            egui::Window::new("Change Speed and Pitch")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(percent, -80.0..=200.0).text("Percent Change (%)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome =
                                DialogOutcome::Preview(Command::ChangeSpeed { percent: *percent });
                        }
                        if ui.button("Apply").clicked() {
                            outcome =
                                DialogOutcome::Execute(Command::ChangeSpeed { percent: *percent });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Tremolo {
            freq_hz,
            wetness_pct,
            phase_deg,
        } => {
            egui::Window::new("Tremolo")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(freq_hz, 0.1..=20.0).text("Frequency (Hz)"));
                    ui.add(egui::Slider::new(wetness_pct, 0.0..=100.0).text("Wetness (%)"));
                    ui.add(egui::Slider::new(phase_deg, -180.0..=180.0).text("Start Phase (deg)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Tremolo {
                                freq_hz: *freq_hz,
                                wetness_pct: *wetness_pct,
                                phase_deg: *phase_deg,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Tremolo {
                                freq_hz: *freq_hz,
                                wetness_pct: *wetness_pct,
                                phase_deg: *phase_deg,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::NoiseGate {
            threshold_db,
            level_reduction_db,
            attack_ms,
            hold_ms,
            release_ms,
        } => {
            egui::Window::new("Noise Gate")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(threshold_db, -80.0..=-6.0).text("Gate Threshold (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(level_reduction_db, -100.0..=0.0)
                            .text("Level Reduction (dB)"),
                    );
                    ui.add(egui::Slider::new(attack_ms, 1.0..=200.0).text("Attack (ms)"));
                    ui.add(egui::Slider::new(hold_ms, 0.0..=500.0).text("Hold (ms)"));
                    ui.add(egui::Slider::new(release_ms, 10.0..=1000.0).text("Release (ms)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::NoiseGate {
                                threshold_db: *threshold_db,
                                level_reduction_db: *level_reduction_db,
                                attack_ms: *attack_ms,
                                hold_ms: *hold_ms,
                                release_ms: *release_ms,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::NoiseGate {
                                threshold_db: *threshold_db,
                                level_reduction_db: *level_reduction_db,
                                attack_ms: *attack_ms,
                                hold_ms: *hold_ms,
                                release_ms: *release_ms,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::NotchFilter { freq_hz, q } => {
            egui::Window::new("Notch Filter")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(freq_hz, 20.0..=16_000.0)
                            .logarithmic(true)
                            .text("Frequency (Hz)"),
                    );
                    ui.add(egui::Slider::new(q, 0.5..=20.0).text("Q (Width)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::NotchFilter {
                                freq_hz: *freq_hz,
                                q: *q,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::NotchFilter {
                                freq_hz: *freq_hz,
                                q: *q,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::PlotSpectrum {
            samples,
            sample_rate,
            fft_size,
            window,
        } => {
            egui::Window::new("Frequency Analysis")
                .default_width(640.0)
                .default_height(360.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Size:");
                        egui::ComboBox::from_id_salt("spec_size")
                            .selected_text(format!("{fft_size}"))
                            .show_ui(ui, |ui| {
                                for sz in [256_usize, 512, 1024, 2048, 4096] {
                                    ui.selectable_value(fft_size, sz, format!("{sz}"));
                                }
                            });
                        ui.label("Window:");
                        egui::ComboBox::from_id_salt("spec_win")
                            .selected_text(format!("{window:?}"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(window, WindowFunc::Hann, "Hann");
                                ui.selectable_value(window, WindowFunc::Hamming, "Hamming");
                                ui.selectable_value(window, WindowFunc::Blackman, "Blackman");
                                ui.selectable_value(window, WindowFunc::Rectangular, "Rectangular");
                            });
                    });

                    let mut spec = vec![0.0_f32; *fft_size / 2];
                    let ok = if samples.len() >= *fft_size {
                        compute_spectrum(samples, *fft_size, &mut spec, false, *window)
                    } else {
                        false
                    };

                    let (rect, _) = ui.allocate_exact_size(Vec2::new(600.0, 240.0), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 3.0, Color32::from_rgb(24, 27, 36));

                    // Horizontal dB gridlines (-90..0 dB)
                    for db in [-90, -72, -54, -36, -18, 0] {
                        let frac = ((db as f32) + 90.0) / 90.0;
                        let y = rect.bottom() - frac * rect.height();
                        p.line_segment(
                            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                            Stroke::new(0.8_f32, Color32::from_rgb(54, 60, 76)),
                        );
                        p.text(
                            Pos2::new(rect.left() + 4.0, y - 1.0),
                            egui::Align2::LEFT_BOTTOM,
                            format!("{db} dB"),
                            egui::FontId::monospace(9.5),
                            Color32::from_rgb(165, 175, 195),
                        );
                    }

                    if ok && !spec.is_empty() {
                        let nyquist = (*sample_rate * 0.5).max(100.0);
                        let min_hz = 20.0_f64;
                        let log_min = min_hz.ln();
                        let log_span = (nyquist / min_hz).ln().max(1.0);
                        let mut pts: Vec<Pos2> = Vec::with_capacity(spec.len());
                        let mut peak_hz = 0.0_f64;
                        let mut peak_db = -120.0_f64;
                        for (bin, &val) in spec.iter().enumerate().skip(1) {
                            let hz = (bin as f64) * (*sample_rate) / (*fft_size as f64);
                            if hz < min_hz || hz > nyquist {
                                continue;
                            }
                            let db = f64::from(val).clamp(-90.0, 0.0);
                            if db > peak_db {
                                peak_db = db;
                                peak_hz = hz;
                            }
                            let x_frac = ((hz.ln() - log_min) / log_span).clamp(0.0, 1.0) as f32;
                            let y_frac = ((db + 90.0) / 90.0).clamp(0.0, 1.0) as f32;
                            pts.push(Pos2::new(
                                rect.left() + x_frac * rect.width(),
                                rect.bottom() - y_frac * rect.height(),
                            ));
                        }
                        if pts.len() >= 2 {
                            p.add(egui::Shape::line(
                                pts,
                                Stroke::new(1.5_f32, Color32::from_rgb(142, 108, 255)),
                            ));
                        }
                        ui.label(format!(
                            "Peak: {peak_hz:.1} Hz ({peak_db:.1} dB)  |  Nyquist: {nyquist:.0} Hz"
                        ));
                    } else {
                        p.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Select at least one FFT window of audio to plot spectrum.",
                            egui::FontId::proportional(13.0),
                            Color32::from_rgb(180, 190, 210),
                        );
                    }
                    p.rect_stroke(
                        rect,
                        3.0,
                        Stroke::new(1.0_f32, Color32::from_rgb(80, 88, 108)),
                    );

                    if ui.button("Close").clicked() {
                        outcome = DialogOutcome::Close;
                    }
                });
        }
        ActiveDialog::ContrastResult {
            rms_db,
            duration_sec,
        } => {
            egui::Window::new("Contrast Analysis")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("Measured Duration: {duration_sec:.3} s"));
                    ui.strong(format!("Average RMS Level: {rms_db:.2} dBFS"));
                    ui.separator();
                    if ui.button("Close").clicked() {
                        outcome = DialogOutcome::Close;
                    }
                });
        }
        ActiveDialog::AudioSetup {
            outputs,
            inputs,
            selected_output,
            selected_input,
        } => {
            egui::Window::new("Audio Setup")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Playback Device:");
                        egui::ComboBox::from_id_salt("audio_out_dev")
                            .selected_text(selected_output.as_deref().unwrap_or("System Default"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(selected_output, None, "System Default");
                                for name in outputs.iter() {
                                    ui.selectable_value(selected_output, Some(name.clone()), name);
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label("Recording Device:");
                        egui::ComboBox::from_id_salt("audio_in_dev")
                            .selected_text(selected_input.as_deref().unwrap_or("System Default"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(selected_input, None, "System Default");
                                for name in inputs.iter() {
                                    ui.selectable_value(selected_input, Some(name.clone()), name);
                                }
                            });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::ApplyAudioDevices {
                                output: selected_output.clone(),
                                input: selected_input.clone(),
                            };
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
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Amplify { db: *db });
                        }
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
                    ui.checkbox(remove_dc, "Remove DC offset (center on 0.0 vertically)");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Normalize {
                                peak_db: *peak_db,
                                remove_dc: *remove_dc,
                            });
                        }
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
            egui::Window::new("Reverb")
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
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Reverb { params: *params });
                        }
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
                        if ui.button("Preview").clicked() {
                            outcome =
                                DialogOutcome::Preview(Command::Compressor { params: *params });
                        }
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
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Echo {
                                delay_sec: *delay_sec,
                                decay: *decay,
                            });
                        }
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
                        let cmd = if *highpass {
                            Command::HighPass {
                                cutoff_hz: *cutoff_hz,
                                order: *order,
                            }
                        } else {
                            Command::LowPass {
                                cutoff_hz: *cutoff_hz,
                                order: *order,
                            }
                        };
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(cmd.clone());
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(cmd);
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::RenameTrack { index, name } => {
            egui::Window::new("Track Name")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(name);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            outcome = DialogOutcome::Execute(Command::RenameTrack {
                                index: *index,
                                name: name.clone(),
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::MetadataEditor {
            title,
            artist,
            album,
            track_number,
            year,
            genre,
            comments,
        } => {
            egui::Window::new("Edit Metadata Tags")
                .collapsible(false)
                .default_width(380.0)
                .show(ctx, |ui| {
                    egui::Grid::new("metadata_grid")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label("Artist Name:");
                            ui.text_edit_singleline(artist);
                            ui.end_row();
                            ui.label("Track Title:");
                            ui.text_edit_singleline(title);
                            ui.end_row();
                            ui.label("Album Title:");
                            ui.text_edit_singleline(album);
                            ui.end_row();
                            ui.label("Track Number:");
                            ui.text_edit_singleline(track_number);
                            ui.end_row();
                            ui.label("Year:");
                            ui.text_edit_singleline(year);
                            ui.end_row();
                            ui.label("Genre:");
                            ui.text_edit_singleline(genre);
                            ui.end_row();
                            ui.label("Comments:");
                            ui.text_edit_singleline(comments);
                            ui.end_row();
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            outcome = DialogOutcome::SaveMetadata {
                                entries: vec![
                                    ("ARTIST", artist.clone()),
                                    ("TITLE", title.clone()),
                                    ("ALBUM", album.clone()),
                                    ("TRACKNUMBER", track_number.clone()),
                                    ("YEAR", year.clone()),
                                    ("GENRE", genre.clone()),
                                    ("COMMENTS", comments.clone()),
                                ],
                            };
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::AboutAudacity => {
            egui::Window::new("About Audacity")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("Audacity 3.7.9 (Rust Port)");
                    ui.label("GPL-3.0-or-later");
                    ui.separator();
                    if ui.button("OK").clicked() {
                        outcome = DialogOutcome::Close;
                    }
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
                        if ui.button("OK").clicked() {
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
            egui::Window::new("Macro Manager")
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
