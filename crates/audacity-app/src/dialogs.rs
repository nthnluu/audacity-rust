//! Modal parameter dialogs for Generators, Effects, Labels, and Macro Scripts.

use audacity_commands::Command;
use audacity_effects::{
    AutoDuckParams, BassTrebleParams, CompressorParams, DelayParams, DelayType, DistortionParams,
    DistortionType, LegacyCompressorParams, NoiseKind, NoiseReductionParams, PhaserParams,
    ReverbParams, SlidingStretchParams, WahwahParams, Waveform, GRAPHIC_EQ_BANDS_HZ,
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
    NoiseReduction {
        params: NoiseReductionParams,
        has_profile: bool,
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
    ClipFix {
        threshold_pct: f64,
        reduce_amp_db: f64,
    },
    Vocoder {
        num_bands: usize,
    },
    GeneratePluck {
        midi_pitch: i32,
        gradual_fade: bool,
        duration: f64,
    },
    GenerateRhythmTrack {
        tempo_bpm: f64,
        beats_per_bar: usize,
        num_bars: usize,
    },
    GenerateRissetDrum {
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
    MeasureRmsResult {
        rms_db: f64,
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
    SpectralTool {
        mode: SpectralToolMode,
        f_low: f64,
        f_high: f64,
        gain_db: f64,
    },
    DetectTempoResult {
        bpm: Option<f64>,
    },
}

/// Which Spectral Tools dialog mode is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpectralToolMode {
    Delete,
    Multi,
    ParametricEq,
    Shelves,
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
            let mut open = true;
            egui::Window::new("Frequency Analysis")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .default_width(660.0)
                .show(ctx, |ui| {
                    let mut spec = vec![0.0_f32; *fft_size / 2];
                    let ok = if samples.len() >= *fft_size {
                        compute_spectrum(samples, *fft_size, &mut spec, false, *window)
                    } else {
                        false
                    };

                    // Full plot canvas with left Y-axis dB gutter (0..-90 dB) and bottom X-axis Hz ruler
                    let (outer, _) =
                        ui.allocate_exact_size(Vec2::new(636.0, 276.0), Sense::hover());
                    let p = ui.painter_at(outer);
                    let plot = egui::Rect::from_min_max(
                        Pos2::new(outer.left() + 46.0, outer.top() + 8.0),
                        Pos2::new(outer.right() - 10.0, outer.bottom() - 24.0),
                    );
                    p.rect_filled(outer, 3.0, Color32::from_rgb(240, 241, 245));
                    p.rect_filled(plot, 0.0, Color32::WHITE);

                    let grid_col = Color32::from_rgb(218, 222, 232);
                    let axis_col = Color32::from_rgb(56, 62, 76);

                    // Horizontal dB gridlines (0 dB at top down to -90 dB — zero peak clipping!)
                    for db in [0, -18, -36, -54, -72, -90] {
                        let frac = ((db as f32) + 90.0) / 90.0;
                        let y = plot.bottom() - frac * plot.height();
                        p.line_segment(
                            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
                            Stroke::new(0.8_f32, grid_col),
                        );
                        p.line_segment(
                            [Pos2::new(plot.left() - 4.0, y), Pos2::new(plot.left(), y)],
                            Stroke::new(1.0_f32, axis_col),
                        );
                        p.text(
                            Pos2::new(plot.left() - 6.0, y),
                            egui::Align2::RIGHT_CENTER,
                            format!("{db} dB"),
                            egui::FontId::monospace(9.0),
                            axis_col,
                        );
                    }

                    // Vertical log-frequency gridlines & X-axis Hz/kHz labels
                    let nyquist = (*sample_rate * 0.5).max(100.0);
                    let min_hz = 20.0_f64;
                    let log_min = min_hz.ln();
                    let log_span = (nyquist / min_hz).ln().max(1.0);
                    for &(hz, lbl) in &[
                        (50.0, "50"),
                        (100.0, "100"),
                        (200.0, "200"),
                        (500.0, "500"),
                        (1000.0, "1k"),
                        (2000.0, "2k"),
                        (5000.0, "5k"),
                        (10000.0, "10k"),
                        (20000.0, "20k"),
                    ] {
                        if hz <= nyquist {
                            let xf = ((hz.ln() - log_min) / log_span).clamp(0.0, 1.0) as f32;
                            let x = plot.left() + xf * plot.width();
                            p.line_segment(
                                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                                Stroke::new(0.8_f32, grid_col),
                            );
                            p.line_segment(
                                [
                                    Pos2::new(x, plot.bottom()),
                                    Pos2::new(x, plot.bottom() + 4.0),
                                ],
                                Stroke::new(1.0_f32, axis_col),
                            );
                            p.text(
                                Pos2::new(x, plot.bottom() + 6.0),
                                egui::Align2::CENTER_TOP,
                                lbl,
                                egui::FontId::monospace(9.0),
                                axis_col,
                            );
                        }
                    }

                    let mut peak_text = String::new();
                    if ok && !spec.is_empty() {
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
                                plot.left() + x_frac * plot.width(),
                                plot.bottom() - y_frac * plot.height(),
                            ));
                        }
                        if pts.len() >= 2 {
                            p.add(egui::Shape::line(
                                pts,
                                Stroke::new(1.5_f32, Color32::from_rgb(138, 68, 214)),
                            ));
                        }
                        peak_text = format!(
                            "Peak: {peak_hz:.1} Hz ({peak_db:.1} dB)   |   Axis: Log frequency (20 Hz - {nyquist:.0} Hz)"
                        );
                    } else {
                        p.text(
                            plot.center(),
                            egui::Align2::CENTER_CENTER,
                            "Select at least one FFT window of audio to plot spectrum.",
                            egui::FontId::proportional(13.0),
                            axis_col,
                        );
                    }
                    p.rect_stroke(plot, 0.0, Stroke::new(1.0_f32, axis_col));

                    if !peak_text.is_empty() {
                        ui.label(egui::RichText::new(peak_text).size(11.0));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Algorithm:");
                        ui.strong("Spectrum");
                        ui.separator();
                        ui.label("Size:");
                        egui::ComboBox::from_id_salt("spec_size")
                            .width(72.0)
                            .selected_text(format!("{fft_size}"))
                            .show_ui(ui, |ui| {
                                for sz in [256_usize, 512, 1024, 2048, 4096] {
                                    ui.selectable_value(fft_size, sz, format!("{sz}"));
                                }
                            });
                        ui.label("Function:");
                        egui::ComboBox::from_id_salt("spec_win")
                            .width(106.0)
                            .selected_text(format!("{window:?}"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(window, WindowFunc::Hann, "Hann");
                                ui.selectable_value(window, WindowFunc::Hamming, "Hamming");
                                ui.selectable_value(window, WindowFunc::Blackman, "Blackman");
                                ui.selectable_value(window, WindowFunc::Rectangular, "Rectangular");
                            });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Close").clicked() {
                                outcome = DialogOutcome::Close;
                            }
                            let _ = ui.button("Replot");
                        });
                    });
                });
            if !open {
                outcome = DialogOutcome::Close;
            }
        }
        ActiveDialog::ContrastResult {
            rms_db,
            duration_sec,
        } => {
            egui::Window::new("Contrast Analysis")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
            let mut open = true;
            egui::Window::new("Reverb")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("Presets & settings", |ui| {
                            if ui.button("Factory Defaults").clicked() {
                                *params = ReverbParams::default();
                                ui.close_menu();
                            }
                            if ui.button("Vocal I").clicked() {
                                *params = ReverbParams {
                                    room_scale: 70.0,
                                    pre_delay_ms: 20.0,
                                    reverberance: 40.0,
                                    hf_damping: 99.0,
                                    tone_low: 100.0,
                                    tone_high: 50.0,
                                    wet_gain_db: -12.0,
                                    dry_gain_db: 0.0,
                                    stereo_depth: 70.0,
                                    wet_only: false,
                                };
                                ui.close_menu();
                            }
                            if ui.button("Large Room").clicked() {
                                *params = ReverbParams {
                                    room_scale: 85.0,
                                    pre_delay_ms: 10.0,
                                    reverberance: 50.0,
                                    hf_damping: 50.0,
                                    tone_low: 100.0,
                                    tone_high: 100.0,
                                    wet_gain_db: -1.0,
                                    dry_gain_db: -1.0,
                                    stereo_depth: 100.0,
                                    wet_only: false,
                                };
                                ui.close_menu();
                            }
                        });
                    });
                    ui.separator();
                    ui.spacing_mut().slider_width = 210.0;
                    egui::Grid::new("reverb_params_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Room Size (%):");
                            ui.add(egui::Slider::new(&mut params.room_scale, 0.0..=100.0));
                            ui.end_row();
                            ui.label("Pre-delay (ms):");
                            ui.add(egui::Slider::new(&mut params.pre_delay_ms, 0.0..=200.0));
                            ui.end_row();
                            ui.label("Reverberance (%):");
                            ui.add(egui::Slider::new(&mut params.reverberance, 0.0..=100.0));
                            ui.end_row();
                            ui.label("Damping (%):");
                            ui.add(egui::Slider::new(&mut params.hf_damping, 0.0..=100.0));
                            ui.end_row();
                            ui.label("Tone Low (%):");
                            ui.add(egui::Slider::new(&mut params.tone_low, 0.0..=100.0));
                            ui.end_row();
                            ui.label("Tone High (%):");
                            ui.add(egui::Slider::new(&mut params.tone_high, 0.0..=100.0));
                            ui.end_row();
                            ui.label("Wet Gain (dB):");
                            ui.add(egui::Slider::new(&mut params.wet_gain_db, -20.0..=10.0));
                            ui.end_row();
                            ui.label("Dry Gain (dB):");
                            ui.add(egui::Slider::new(&mut params.dry_gain_db, -20.0..=10.0));
                            ui.end_row();
                            ui.label("Stereo Width (%):");
                            ui.add(egui::Slider::new(&mut params.stereo_depth, 0.0..=100.0));
                            ui.end_row();
                        });
                    ui.add_space(2.0);
                    ui.checkbox(&mut params.wet_only, "Wet Only");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Reverb { params: *params });
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let apply_btn = egui::Button::new(
                                egui::RichText::new("Apply")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(egui::Color32::from_rgb(54, 118, 214))
                            .min_size(egui::Vec2::new(72.0, 24.0));
                            if ui.add(apply_btn).clicked() {
                                outcome =
                                    DialogOutcome::Execute(Command::Reverb { params: *params });
                            }
                            if ui
                                .add(
                                    egui::Button::new("Cancel")
                                        .min_size(egui::Vec2::new(72.0, 24.0)),
                                )
                                .clicked()
                            {
                                outcome = DialogOutcome::Close;
                            }
                        });
                    });
                });
            if !open {
                outcome = DialogOutcome::Close;
            }
        }
        ActiveDialog::Compressor { params } => {
            let mut open = true;
            egui::Window::new("Compressor")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .default_width(400.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("Presets & settings", |ui| {
                            if ui.button("Factory Defaults").clicked() {
                                *params = CompressorParams::default();
                                ui.close_menu();
                            }
                        });
                    });
                    ui.separator();
                    ui.spacing_mut().slider_width = 210.0;
                    egui::Grid::new("compressor_params_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Threshold (dB):");
                            ui.add(egui::Slider::new(&mut params.threshold_db, -60.0..=0.0));
                            ui.end_row();
                            ui.label("Ratio (:1):");
                            ui.add(egui::Slider::new(&mut params.ratio, 1.0..=20.0));
                            ui.end_row();
                            ui.label("Attack (s):");
                            ui.add(egui::Slider::new(&mut params.attack_sec, 0.001..=1.0));
                            ui.end_row();
                            ui.label("Release (s):");
                            ui.add(egui::Slider::new(&mut params.release_sec, 0.01..=2.0));
                            ui.end_row();
                            ui.label("Makeup (dB):");
                            ui.add(egui::Slider::new(&mut params.makeup_db, 0.0..=24.0));
                            ui.end_row();
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome =
                                DialogOutcome::Preview(Command::Compressor { params: *params });
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let apply_btn = egui::Button::new(
                                egui::RichText::new("Apply")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(egui::Color32::from_rgb(54, 118, 214))
                            .min_size(egui::Vec2::new(72.0, 24.0));
                            if ui.add(apply_btn).clicked() {
                                outcome =
                                    DialogOutcome::Execute(Command::Compressor { params: *params });
                            }
                            if ui
                                .add(
                                    egui::Button::new("Cancel")
                                        .min_size(egui::Vec2::new(72.0, 24.0)),
                                )
                                .clicked()
                            {
                                outcome = DialogOutcome::Close;
                            }
                        });
                    });
                });
            if !open {
                outcome = DialogOutcome::Close;
            }
        }
        ActiveDialog::Echo { delay_sec, decay } => {
            egui::Window::new("Echo")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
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
        ActiveDialog::ClickRemoval {
            threshold,
            max_click_width,
        } => {
            egui::Window::new("Click Removal")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(threshold, 0..=900)
                            .text("Threshold (lower is more sensitive)"),
                    );
                    ui.add(
                        egui::Slider::new(max_click_width, 0..=40)
                            .text("Max Spike Width (higher is more sensitive)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *threshold = 200;
                            *max_click_width = 20;
                        }
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::ClickRemoval {
                                threshold: *threshold,
                                max_click_width: *max_click_width,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::ClickRemoval {
                                threshold: *threshold,
                                max_click_width: *max_click_width,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::GraphicEq { band_gains_db } => {
            egui::Window::new("Graphic EQ")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .default_width(680.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("Presets & settings ▾", |ui| {
                            if ui.button("Factory Defaults (Flat)").clicked() {
                                band_gains_db.fill(0.0);
                                ui.close_menu();
                            }
                            if ui.button("Bass Boost").clicked() {
                                band_gains_db.fill(0.0);
                                for g in band_gains_db.iter_mut().take(9) {
                                    *g = 9.0;
                                }
                                ui.close_menu();
                            }
                            if ui.button("Treble Boost").clicked() {
                                band_gains_db.fill(0.0);
                                for g in band_gains_db.iter_mut().skip(22) {
                                    *g = 9.0;
                                }
                                ui.close_menu();
                            }
                            if ui.button("Telephone").clicked() {
                                for (i, &hz) in GRAPHIC_EQ_BANDS_HZ.iter().enumerate() {
                                    band_gains_db[i] = if (300.0..=3400.0).contains(&hz) {
                                        0.0
                                    } else {
                                        -20.0
                                    };
                                }
                                ui.close_menu();
                            }
                        });
                        if ui.button("Flatten").clicked() {
                            band_gains_db.fill(0.0);
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, &hz) in GRAPHIC_EQ_BANDS_HZ.iter().enumerate() {
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Slider::new(&mut band_gains_db[i], -20.0..=20.0)
                                            .vertical()
                                            .show_value(false),
                                    );
                                    let lbl = if hz >= 1000.0 {
                                        format!("{:.0}k", hz / 1000.0)
                                    } else {
                                        format!("{hz:.0}")
                                    };
                                    ui.label(egui::RichText::new(lbl).monospace().size(8.5));
                                });
                            }
                        });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::GraphicEq {
                                band_gains_db: *band_gains_db,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::GraphicEq {
                                band_gains_db: *band_gains_db,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::FilterCurveEq { points } => {
            egui::Window::new("Filter Curve EQ")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .default_width(520.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("Presets & settings ▾", |ui| {
                            if ui.button("Factory Defaults (Flat)").clicked() {
                                *points = vec![
                                    (20.0, 0.0),
                                    (100.0, 0.0),
                                    (1000.0, 0.0),
                                    (5000.0, 0.0),
                                    (20000.0, 0.0),
                                ];
                                ui.close_menu();
                            }
                            if ui.button("100Hz Rumble").clicked() {
                                *points = vec![
                                    (20.0, -30.0),
                                    (80.0, -18.0),
                                    (120.0, 0.0),
                                    (1000.0, 0.0),
                                    (20000.0, 0.0),
                                ];
                                ui.close_menu();
                            }
                            if ui.button("AM Radio").clicked() {
                                *points = vec![
                                    (20.0, -30.0),
                                    (300.0, 0.0),
                                    (3000.0, 0.0),
                                    (5000.0, -30.0),
                                    (20000.0, -30.0),
                                ];
                                ui.close_menu();
                            }
                        });
                        if ui.button("Flatten").clicked() {
                            for p in points.iter_mut() {
                                p.1 = 0.0;
                            }
                        }
                    });
                    // Visual log-frequency EQ curve plot
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(480.0, 120.0), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 3.0, Color32::from_rgb(24, 28, 36));
                    let mid_y = rect.center().y;
                    p.line_segment(
                        [
                            Pos2::new(rect.left(), mid_y),
                            Pos2::new(rect.right(), mid_y),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgb(75, 82, 98)),
                    );
                    let mut poly = Vec::new();
                    let lmin = 20.0_f64.ln();
                    let lmax = 20000.0_f64.ln();
                    for &(hz, db) in points.iter() {
                        let fx =
                            ((hz.max(20.0).ln() - lmin) / (lmax - lmin)).clamp(0.0, 1.0) as f32;
                        let fy = ((30.0 - db.clamp(-30.0, 30.0)) / 60.0) as f32;
                        let pt = Pos2::new(
                            rect.left() + fx * rect.width(),
                            rect.top() + fy * rect.height(),
                        );
                        poly.push(pt);
                        p.circle_filled(pt, 3.5, Color32::from_rgb(95, 195, 255));
                    }
                    if poly.len() >= 2 {
                        p.add(egui::Shape::line(
                            poly,
                            Stroke::new(1.8_f32, Color32::from_rgb(80, 175, 250)),
                        ));
                    }
                    ui.separator();
                    for (i, (hz, db)) in points.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("Point {}:", i + 1));
                            ui.add(
                                egui::DragValue::new(hz)
                                    .range(20.0..=20000.0)
                                    .speed(10.0)
                                    .suffix(" Hz"),
                            );
                            ui.add(egui::Slider::new(db, -30.0..=30.0).suffix(" dB"));
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::FilterCurveEq {
                                points: points.clone(),
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::FilterCurveEq {
                                points: points.clone(),
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::NoiseReduction {
            params,
            has_profile,
        } => {
            egui::Window::new("Noise Reduction")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.strong("Step 1");
                    ui.label("Select a few seconds of just noise so Audacity knows what to filter out, then click Get Noise Profile:");
                    if ui.button("Get Noise Profile").clicked() {
                        outcome = DialogOutcome::Execute(Command::GetNoiseProfile);
                    }
                    ui.separator();
                    ui.strong("Step 2");
                    ui.add(
                        egui::Slider::new(&mut params.reduction_db, 0.0..=48.0)
                            .text("Noise reduction (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.sensitivity, 0.0..=24.0).text("Sensitivity"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.freq_smoothing_bands, 0..=12)
                            .text("Frequency smoothing (bands)"),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Noise:");
                        ui.radio_value(&mut params.residue, false, "Reduce");
                        ui.radio_value(&mut params.residue, true, "Residue");
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *params = NoiseReductionParams::default();
                        }
                        if ui
                            .add_enabled(*has_profile, egui::Button::new("Preview"))
                            .clicked()
                        {
                            outcome = DialogOutcome::Preview(Command::NoiseReduction {
                                params: *params,
                            });
                        }
                        if ui
                            .add_enabled(*has_profile, egui::Button::new("OK"))
                            .clicked()
                        {
                            outcome = DialogOutcome::Execute(Command::NoiseReduction {
                                params: *params,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Paulstretch {
            stretch_factor,
            time_resolution_sec,
        } => {
            egui::Window::new("Paulstretch")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(stretch_factor, 1.0..=50.0)
                            .logarithmic(true)
                            .text("Stretch Factor"),
                    );
                    ui.add(
                        egui::Slider::new(time_resolution_sec, 0.05..=2.0)
                            .text("Time Resolution (seconds)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *stretch_factor = 10.0;
                            *time_resolution_sec = 0.25;
                        }
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Paulstretch {
                                stretch_factor: *stretch_factor,
                                time_resolution_sec: *time_resolution_sec,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Paulstretch {
                                stretch_factor: *stretch_factor,
                                time_resolution_sec: *time_resolution_sec,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::ChangePitch { semitones } => {
            egui::Window::new("Change Pitch")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(semitones, -24.0..=24.0).text("Semitones (half-steps)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *semitones = 0.0;
                        }
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::ChangePitch {
                                semitones: *semitones,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::ChangePitch {
                                semitones: *semitones,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::ChangeTempo { percent_change } => {
            egui::Window::new("Change Tempo")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(percent_change, -80.0..=200.0).text("Percent Change (%)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *percent_change = 0.0;
                        }
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::ChangeTempo {
                                percent_change: *percent_change,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::ChangeTempo {
                                percent_change: *percent_change,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::AutoDuck { params } => {
            egui::Window::new("Auto Duck")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(&mut params.duck_amount_db, -24.0..=0.0)
                            .text("Duck amount (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.threshold_db, -60.0..=0.0)
                            .text("Threshold (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.outer_fade_down_sec, 0.0..=3.0)
                            .text("Outer fade down length (s)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.outer_fade_up_sec, 0.0..=3.0)
                            .text("Outer fade up length (s)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.maximum_pause_sec, 0.0..=3.0)
                            .text("Maximum pause (s)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *params = AutoDuckParams::default();
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::AutoDuck { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Delay { params } => {
            egui::Window::new("Delay")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Delay type:");
                        egui::ComboBox::from_id_salt("delay_type")
                            .selected_text(format!("{:?}", params.delay_type))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut params.delay_type,
                                    DelayType::Regular,
                                    "Regular",
                                );
                                ui.selectable_value(
                                    &mut params.delay_type,
                                    DelayType::BouncingBall,
                                    "Bouncing Ball",
                                );
                                ui.selectable_value(
                                    &mut params.delay_type,
                                    DelayType::ReverseBouncingBall,
                                    "Reverse Bouncing Ball",
                                );
                            });
                    });
                    ui.add(
                        egui::Slider::new(&mut params.gain_db, -30.0..=0.0)
                            .text("Delay level per echo (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.delay_sec, 0.01..=5.0)
                            .text("Delay time (seconds)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.pitch_change_semitones, -12.0..=12.0)
                            .text("Pitch change per echo (semitones)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.num_echoes, 1..=30).text("Number of echoes"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Defaults").clicked() {
                            *params = DelayParams::default();
                        }
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Delay { params: *params });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Delay { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::AdjustableFade {
            start_gain,
            end_gain,
            mid_fade_adjust,
        } => {
            egui::Window::new("Adjustable Fade")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(start_gain, 0.0..=2.0).text("Start Gain"));
                    ui.add(egui::Slider::new(end_gain, 0.0..=2.0).text("End Gain"));
                    ui.add(
                        egui::Slider::new(mid_fade_adjust, -100.0..=100.0)
                            .text("Mid-fade Adjust (%)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::AdjustableFade {
                                start_gain: *start_gain,
                                end_gain: *end_gain,
                                mid_fade_adjust: *mid_fade_adjust,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::AdjustableFade {
                                start_gain: *start_gain,
                                end_gain: *end_gain,
                                mid_fade_adjust: *mid_fade_adjust,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::ClipFix {
            threshold_pct,
            reduce_amp_db,
        } => {
            egui::Window::new("Clip Fix")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(threshold_pct, 50.0..=100.0)
                            .text("Threshold of clipping (%)"),
                    );
                    ui.add(
                        egui::Slider::new(reduce_amp_db, -30.0..=0.0)
                            .text("Reduce amplitude to allow for restored peaks (dB)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::ClipFix {
                                threshold_pct: *threshold_pct,
                                reduce_amp_db: *reduce_amp_db,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::ClipFix {
                                threshold_pct: *threshold_pct,
                                reduce_amp_db: *reduce_amp_db,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::Vocoder { num_bands } => {
            egui::Window::new("Vocoder")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Requires a stereo track (Left = Modulator, Right = Carrier).");
                    ui.add(egui::Slider::new(num_bands, 10..=120).text("Number of vocoder bands"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::Vocoder {
                                num_bands: *num_bands,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::Vocoder {
                                num_bands: *num_bands,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::GeneratePluck {
            midi_pitch,
            gradual_fade,
            duration,
        } => {
            egui::Window::new("Pluck")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(midi_pitch, 1..=120).text("Pluck MIDI pitch"));
                    ui.horizontal(|ui| {
                        ui.label("Fade-out type:");
                        ui.radio_value(gradual_fade, false, "Abrupt");
                        ui.radio_value(gradual_fade, true, "Gradual");
                    });
                    ui.add(egui::Slider::new(duration, 0.1..=10.0).text("Duration (s)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::Pluck {
                                midi_pitch: *midi_pitch,
                                gradual_fade: *gradual_fade,
                                duration: *duration,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::GenerateRhythmTrack {
            tempo_bpm,
            beats_per_bar,
            num_bars,
        } => {
            egui::Window::new("Rhythm Track")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(tempo_bpm, 30.0..=300.0).text("Tempo (bpm)"));
                    ui.add(egui::Slider::new(beats_per_bar, 1..=20).text("Beats per bar"));
                    ui.add(egui::Slider::new(num_bars, 1..=64).text("Number of bars"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::RhythmTrack {
                                tempo_bpm: *tempo_bpm,
                                beats_per_bar: *beats_per_bar,
                                num_bars: *num_bars,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::GenerateRissetDrum {
            freq_hz,
            decay_sec,
            noise_mix,
            gain_db,
        } => {
            egui::Window::new("Risset Drum")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(freq_hz, 50.0..=2000.0)
                            .logarithmic(true)
                            .text("Frequency (Hz)"),
                    );
                    ui.add(egui::Slider::new(decay_sec, 0.1..=5.0).text("Decay (seconds)"));
                    ui.add(egui::Slider::new(noise_mix, 0.0..=1.0).text("Noise Mix"));
                    ui.add(egui::Slider::new(gain_db, -24.0..=0.0).text("Gain (dB)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Generate").clicked() {
                            outcome = DialogOutcome::Execute(Command::RissetDrum {
                                freq_hz: *freq_hz,
                                decay_sec: *decay_sec,
                                noise_mix: *noise_mix,
                                gain_db: *gain_db,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::BeatFinder { threshold_pct } => {
            egui::Window::new("Beat Finder")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(threshold_pct, 5.0..=100.0)
                            .text("Threshold Percentage (%)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            outcome = DialogOutcome::Execute(Command::BeatFinder {
                                threshold_pct: *threshold_pct,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::LabelSounds {
            threshold_db,
            min_silence_sec,
            min_sound_sec,
        } => {
            egui::Window::new("Label Sounds")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(threshold_db, -60.0..=0.0).text("Threshold level (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(min_silence_sec, 0.05..=5.0)
                            .text("Minimum silence duration (s)"),
                    );
                    ui.add(
                        egui::Slider::new(min_sound_sec, 0.05..=5.0)
                            .text("Minimum label interval (s)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            outcome = DialogOutcome::Execute(Command::LabelSounds {
                                threshold_db: *threshold_db,
                                min_silence_sec: *min_silence_sec,
                                min_sound_sec: *min_sound_sec,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::RegularIntervalLabels {
            interval_sec,
            prefix,
        } => {
            egui::Window::new("Regular Interval Labels")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(interval_sec, 0.1..=60.0).text("Label interval (s)"));
                    ui.horizontal(|ui| {
                        ui.label("Label text:");
                        ui.text_edit_singleline(prefix);
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            outcome = DialogOutcome::Execute(Command::RegularIntervalLabels {
                                interval_sec: *interval_sec,
                                prefix: prefix.clone(),
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::MeasureRmsResult { rms_db } => {
            egui::Window::new("Measure RMS")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("RMS level: {rms_db:.2} dB"));
                    ui.separator();
                    if ui.button("OK").clicked() {
                        outcome = DialogOutcome::Close;
                    }
                });
        }
        ActiveDialog::ShelfFilter {
            high_shelf,
            freq_hz,
            gain_db,
        } => {
            egui::Window::new("Shelf Filter")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Filter type:");
                        ui.radio_value(high_shelf, false, "Low-shelf");
                        ui.radio_value(high_shelf, true, "High-shelf");
                    });
                    ui.add(
                        egui::Slider::new(freq_hz, 10.0..=10000.0)
                            .logarithmic(true)
                            .text("Frequency (Hz)"),
                    );
                    ui.add(egui::Slider::new(gain_db, -36.0..=36.0).text("Amount (dB)"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::ShelfFilter {
                                high_shelf: *high_shelf,
                                freq_hz: *freq_hz,
                                gain_db: *gain_db,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::ShelfFilter {
                                high_shelf: *high_shelf,
                                freq_hz: *freq_hz,
                                gain_db: *gain_db,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::LegacyCompressor { params } => {
            egui::Window::new("Legacy Compressor")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(&mut params.threshold_db, -60.0..=-1.0)
                            .text("Threshold (dB)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.noise_floor_db, -80.0..=-20.0)
                            .text("Noise Floor (dB)"),
                    );
                    ui.add(egui::Slider::new(&mut params.ratio, 1.1..=10.0).text("Ratio"));
                    ui.add(
                        egui::Slider::new(&mut params.attack_sec, 0.1..=5.0)
                            .text("Attack Time (s)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.release_sec, 1.0..=30.0)
                            .text("Release Time (s)"),
                    );
                    ui.checkbox(
                        &mut params.normalize_0db,
                        "Make-up gain for 0 dB after compressing",
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(Command::LegacyCompressor {
                                params: *params,
                            });
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(Command::LegacyCompressor {
                                params: *params,
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::SlidingStretch { params } => {
            egui::Window::new("Sliding Stretch")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(&mut params.initial_tempo_pct, -50.0..=100.0)
                            .text("Initial Tempo Change (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.final_tempo_pct, -50.0..=100.0)
                            .text("Final Tempo Change (%)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.initial_pitch_semitones, -12.0..=12.0)
                            .text("Initial Pitch Shift (semitones)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut params.final_pitch_semitones, -12.0..=12.0)
                            .text("Final Pitch Shift (semitones)"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome =
                                DialogOutcome::Preview(Command::SlidingStretch { params: *params });
                        }
                        if ui.button("Apply").clicked() {
                            outcome =
                                DialogOutcome::Execute(Command::SlidingStretch { params: *params });
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::SpectralTool {
            mode,
            f_low,
            f_high,
            gain_db,
        } => {
            let title = match mode {
                SpectralToolMode::Delete => "Spectral Delete",
                SpectralToolMode::Multi => "Spectral Edit Multi Tool",
                SpectralToolMode::ParametricEq => "Spectral Edit Parametric EQ",
                SpectralToolMode::Shelves => "Spectral Edit Shelves",
            };
            egui::Window::new(title)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Slider::new(f_low, 20.0..=18000.0)
                            .logarithmic(true)
                            .text("Low Frequency (Hz)"),
                    );
                    ui.add(
                        egui::Slider::new(f_high, 40.0..=20000.0)
                            .logarithmic(true)
                            .text("High Frequency (Hz)"),
                    );
                    if matches!(
                        mode,
                        SpectralToolMode::ParametricEq | SpectralToolMode::Shelves
                    ) {
                        ui.add(egui::Slider::new(gain_db, -24.0..=24.0).text("Gain (dB)"));
                    }
                    let build_cmd = || match mode {
                        SpectralToolMode::Delete => Command::SpectralDelete {
                            f_low: *f_low,
                            f_high: (*f_high).max(*f_low + 1.0),
                        },
                        SpectralToolMode::Multi => Command::SpectralEditMulti {
                            f_low: Some(*f_low),
                            f_high: Some((*f_high).max(*f_low + 1.0)),
                        },
                        SpectralToolMode::ParametricEq => Command::SpectralEditParametricEq {
                            f_low: *f_low,
                            f_high: (*f_high).max(*f_low + 1.0),
                            gain_db: *gain_db,
                        },
                        SpectralToolMode::Shelves => Command::SpectralEditShelves {
                            f_low: Some(*f_low),
                            f_high: Some((*f_high).max(*f_low + 1.0)),
                            gain_db: *gain_db,
                        },
                    };
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Preview").clicked() {
                            outcome = DialogOutcome::Preview(build_cmd());
                        }
                        if ui.button("Apply").clicked() {
                            outcome = DialogOutcome::Execute(build_cmd());
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DialogOutcome::Close;
                        }
                    });
                });
        }
        ActiveDialog::DetectTempoResult { bpm } => {
            egui::Window::new("Detect Tempo")
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    match bpm {
                        Some(v) => ui.label(format!("Estimated Tempo: {v:.1} BPM")),
                        None => ui.label("Unable to detect tempo (selection too short or silent)."),
                    };
                    ui.separator();
                    if ui.button("OK").clicked() {
                        outcome = DialogOutcome::Close;
                    }
                });
        }
    }

    outcome
}
