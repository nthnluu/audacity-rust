//! Interactive Audacity 3.7.9 multi-track timeline renderer:
//! - Minutes & Seconds / Beats & Measures ruler with right-click menu & loop bar
//! - Authentic Track Control Panel (dB Volume, L/R Pan, Track Dropdown Menu, focus & collapse)
//! - Dedicated Vertical Amplitude / Frequency Ruler aligned pixel-for-pixel with the time ruler
//! - Waveform, Spectrogram, and Multi-view modes
//! - Direct canvas interactions: Selection edge-resize, Shift+Click, Double-click, Clip header drag,
//!   Envelope Tool (`F2`) control points, Draw Tool (`F3`) sample editing, and Right-click menu.

use std::collections::HashMap;

use audacity_commands::Command;
use audacity_geometry::{SelectedRegion, ZoomInfo};
use audacity_math::{db_to_linear, linear_to_db};
use audacity_paint::{compute_waveform_columns, render_spectrogram_rgba};
use audacity_tracks::{LabelTrack, NoteTrack, TimeTrack, WaveTrack};
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

/// Width of the left Track Control Panel.
pub const TCP_WIDTH: f32 = 176.0;
/// Width of the Vertical Amplitude / Frequency Ruler between TCP and waveform.
pub const VRULER_WIDTH: f32 = 44.0;
/// Total left gutter width (`TCP_WIDTH + VRULER_WIDTH`), matching the Time Ruler start X.
pub const LEFT_GUTTER_WIDTH: f32 = TCP_WIDTH + VRULER_WIDTH;

/// Visual display mode for an audio track lane (matches Audacity's Track Dropdown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackViewMode {
    Waveform,
    Spectrogram,
    MultiView,
}

/// Timeline ruler display format (`View -> Timeline`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulerMode {
    MinutesAndSeconds,
    BeatsAndMeasures,
}

/// Active Audacity editing tool from the 2x2 Tools Toolbar (`F1/F2/F3/F6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTool {
    Selection,
    Envelope,
    Draw,
    Multi,
}

/// Active drag state for selection edge resize vs new drag vs clip header shift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragState {
    None,
    NewSelection(f64),
    ResizeLeft,
    ResizeRight,
    MoveClip {
        track_idx: usize,
        clip_idx: usize,
        start_time: f64,
        orig_offset: f64,
    },
    StretchClip {
        track_idx: usize,
        clip_idx: usize,
        orig_raw_dur: f64,
    },
    EnvelopeEdit {
        track_idx: usize,
    },
    DrawEdit {
        track_idx: usize,
    },
}

/// Interactive actions emitted by the timeline canvas back to `AudacityApp`.
#[derive(Default)]
pub struct TimelineEvents {
    pub seek_to: Option<f64>,
    pub new_selection: Option<(f64, f64)>,
    pub focus_track: Option<usize>,
    pub rename_track: Option<(usize, String)>,
    pub toggle_collapse: Option<usize>,
    pub commands: Vec<Command>,
    pub set_ruler_mode: Option<RulerMode>,
    pub toggle_looping: bool,
    pub open_edit_labels: bool,
    pub open_effects_rack: Option<usize>,
    pub mix_dirty: bool,
}

/// Formats seconds into `MM:SS.ms` for status displays.
pub fn format_timecode(sec: f64) -> String {
    let s = sec.max(0.0);
    let mins = (s / 60.0).floor() as u64;
    let rem = s - (mins as f64) * 60.0;
    format!("{mins:02}:{rem:05.2}")
}

fn format_ruler_tick(sec: f64, step: f64) -> String {
    let s = sec.max(0.0);
    if s >= 60.0 {
        let mins = (s / 60.0).floor() as u64;
        let rem = s - (mins as f64) * 60.0;
        format!("{mins}:{rem:04.1}")
    } else if step < 0.1 || (step * 10.0 - (step * 10.0).round()).abs() > 1e-4 {
        format!("{s:.2}")
    } else {
        format!("{s:.1}")
    }
}

/// Paints the Audacity-style top time ruler (`Minutes and Seconds` or `Beats and Measures`)
/// aligned pixel-for-pixel with `LEFT_GUTTER_WIDTH`.
#[allow(clippy::too_many_arguments)]
pub fn draw_time_ruler(
    ui: &mut egui::Ui,
    zoom: &ZoomInfo,
    playhead: f64,
    selection: SelectedRegion,
    looping: bool,
    has_tracks: bool,
    ruler_mode: RulerMode,
    tempo_bpm: f32,
    time_sig_num: u8,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    let total_width = ui.available_width();
    let (full_rect, _) = ui.allocate_exact_size(Vec2::new(total_width, 26.0), Sense::hover());
    let ruler_rect = Rect::from_min_max(
        Pos2::new(full_rect.left() + LEFT_GUTTER_WIDTH, full_rect.top()),
        full_rect.max,
    );
    let resp = ui.interact(
        ruler_rect,
        ui.id().with("time_ruler"),
        Sense::click_and_drag(),
    );
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let x = (pos.x - ruler_rect.left()) as i64;
            let t = zoom.position_to_time(x, 0).max(0.0);
            events.seek_to = Some(t);
        }
    }
    resp.context_menu(|ui| {
        if ui
            .selectable_label(
                ruler_mode == RulerMode::MinutesAndSeconds,
                "Minutes and Seconds",
            )
            .clicked()
        {
            events.set_ruler_mode = Some(RulerMode::MinutesAndSeconds);
            ui.close_menu();
        }
        if ui
            .selectable_label(
                ruler_mode == RulerMode::BeatsAndMeasures,
                "Beats and Measures",
            )
            .clicked()
        {
            events.set_ruler_mode = Some(RulerMode::BeatsAndMeasures);
            ui.close_menu();
        }
        ui.separator();
        if ui.selectable_label(looping, "Looping").clicked() {
            events.toggle_looping = true;
            ui.close_menu();
        }
    });

    let (bg, border, tick_col, minor_col, text_col) = if light_theme {
        (
            Color32::from_rgb(235, 236, 240),
            Color32::from_rgb(188, 192, 200),
            Color32::from_rgb(76, 82, 96),
            Color32::from_rgb(156, 162, 174),
            Color32::from_rgb(40, 44, 54),
        )
    } else {
        (
            Color32::from_rgb(30, 32, 38),
            Color32::from_rgb(65, 70, 82),
            Color32::from_rgb(160, 170, 190),
            Color32::from_rgb(90, 96, 112),
            Color32::from_rgb(195, 205, 220),
        )
    };

    let painter = ui.painter_at(full_rect);
    painter.rect_filled(full_rect, 0.0, bg);
    painter.line_segment(
        [
            Pos2::new(full_rect.left(), full_rect.top()),
            Pos2::new(full_rect.right(), full_rect.top()),
        ],
        Stroke::new(1.0_f32, border),
    );
    painter.line_segment(
        [
            Pos2::new(ruler_rect.left(), full_rect.top()),
            Pos2::new(ruler_rect.left(), full_rect.bottom()),
        ],
        Stroke::new(1.0_f32, border),
    );
    painter.line_segment(
        [
            Pos2::new(full_rect.left(), full_rect.bottom()),
            Pos2::new(full_rect.right(), full_rect.bottom()),
        ],
        Stroke::new(1.0_f32, border),
    );

    // Far-left Timeline Options gear button (matching Audacity 3.7.9 ruler gutter)
    let gear_center = Pos2::new(full_rect.left() + 14.0, full_rect.center().y);
    let gear_rect = Rect::from_center_size(gear_center, Vec2::splat(18.0));
    let gear_resp = ui
        .interact(gear_rect, ui.id().with("ruler_gear"), Sense::click())
        .on_hover_text("Timeline Options");
    if gear_resp.clicked() {
        events.set_ruler_mode = Some(if ruler_mode == RulerMode::MinutesAndSeconds {
            RulerMode::BeatsAndMeasures
        } else {
            RulerMode::MinutesAndSeconds
        });
    }
    painter.circle_stroke(gear_center, 4.2, Stroke::new(1.4_f32, tick_col));
    painter.circle_filled(gear_center, 1.4, tick_col);
    for tooth in 0..6 {
        let ang = (tooth as f32) * std::f32::consts::TAU / 6.0;
        let p0 = Pos2::new(
            gear_center.x + ang.cos() * 4.2,
            gear_center.y + ang.sin() * 4.2,
        );
        let p1 = Pos2::new(
            gear_center.x + ang.cos() * 6.2,
            gear_center.y + ang.sin() * 6.2,
        );
        painter.line_segment([p0, p1], Stroke::new(1.3_f32, tick_col));
    }

    // Active time-selection band highlighted directly on the ruler
    if !selection.is_point() {
        let sx0 = (ruler_rect.left() + zoom.time_to_position(selection.t0(), 0) as f32)
            .clamp(ruler_rect.left(), ruler_rect.right());
        let sx1 = (ruler_rect.left() + zoom.time_to_position(selection.t1(), 0) as f32)
            .clamp(ruler_rect.left(), ruler_rect.right());
        if sx1 > sx0 {
            let sel_fill = if light_theme {
                Color32::from_rgba_unmultiplied(88, 142, 224, 54)
            } else {
                Color32::from_rgba_unmultiplied(90, 150, 235, 68)
            };
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(sx0, ruler_rect.top() + 1.0),
                    Pos2::new(sx1, ruler_rect.bottom() - 1.0),
                ),
                0.0,
                sel_fill,
            );
            let edge_col = Color32::from_rgb(66, 122, 212);
            painter.line_segment(
                [
                    Pos2::new(sx0, ruler_rect.top()),
                    Pos2::new(sx0, ruler_rect.bottom()),
                ],
                Stroke::new(1.0_f32, edge_col),
            );
            painter.line_segment(
                [
                    Pos2::new(sx1, ruler_rect.top()),
                    Pos2::new(sx1, ruler_rect.bottom()),
                ],
                Stroke::new(1.0_f32, edge_col),
            );
        }
    }

    // Loop region indicator bar on the ruler
    if looping && !selection.is_point() {
        let lx0 = (ruler_rect.left() + zoom.time_to_position(selection.t0(), 0) as f32)
            .clamp(ruler_rect.left(), ruler_rect.right());
        let lx1 = (ruler_rect.left() + zoom.time_to_position(selection.t1(), 0) as f32)
            .clamp(ruler_rect.left(), ruler_rect.right());
        if lx1 > lx0 {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(lx0, ruler_rect.top() + 1.0),
                    Pos2::new(lx1, ruler_rect.top() + 6.0),
                ),
                1.0,
                Color32::from_rgb(70, 145, 235),
            );
        }
    }

    let t_start = zoom.hpos.max(0.0);
    let t_end = zoom.position_to_time(ruler_rect.width() as i64, 0);

    match ruler_mode {
        RulerMode::MinutesAndSeconds => {
            let target_sec = 92.0 / zoom.zoom().max(1e-6);
            let nice_steps = [
                0.005, 0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0,
            ];
            let step = nice_steps
                .iter()
                .copied()
                .find(|&s| s >= target_sec)
                .unwrap_or(60.0);
            let minor_step = step * 0.25;
            let mut t = (t_start / step).floor() * step;
            while t <= t_end + step {
                let x = ruler_rect.left() + zoom.time_to_position(t, 0) as f32;
                if x >= ruler_rect.left() && x <= ruler_rect.right() {
                    painter.line_segment(
                        [
                            Pos2::new(x, ruler_rect.bottom() - 8.0),
                            Pos2::new(x, ruler_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, tick_col),
                    );
                    let align = if x - ruler_rect.left() < 16.0 {
                        egui::Align2::LEFT_TOP
                    } else {
                        egui::Align2::CENTER_TOP
                    };
                    let lx = if x - ruler_rect.left() < 16.0 {
                        x + 2.0
                    } else {
                        x
                    };
                    painter.text(
                        Pos2::new(lx, ruler_rect.top() + 4.0),
                        align,
                        format_ruler_tick(t, step),
                        egui::FontId::monospace(10.0),
                        text_col,
                    );
                }
                // Minor sub-ticks between major graduations
                for sub in 1..4 {
                    let mt = t + (sub as f64) * minor_step;
                    let mx = ruler_rect.left() + zoom.time_to_position(mt, 0) as f32;
                    if mx > ruler_rect.left() && mx <= ruler_rect.right() {
                        let th = if sub == 2 { 5.5 } else { 3.5 };
                        painter.line_segment(
                            [
                                Pos2::new(mx, ruler_rect.bottom() - th),
                                Pos2::new(mx, ruler_rect.bottom()),
                            ],
                            Stroke::new(1.0_f32, minor_col),
                        );
                    }
                }
                t += step;
            }
        }
        RulerMode::BeatsAndMeasures => {
            let beat_sec = 60.0 / f64::from(tempo_bpm.max(20.0));
            let beats_per_bar = usize::from(time_sig_num.max(1));
            let first_beat = (t_start / beat_sec).floor().max(0.0) as usize;
            let last_beat = (t_end / beat_sec).ceil().max(0.0) as usize;
            for b in first_beat..=last_beat.min(first_beat + 400) {
                let t = (b as f64) * beat_sec;
                let x = ruler_rect.left() + zoom.time_to_position(t, 0) as f32;
                if x < ruler_rect.left() || x > ruler_rect.right() {
                    continue;
                }
                let bar = b / beats_per_bar + 1;
                let beat_in_bar = b % beats_per_bar + 1;
                let is_bar = beat_in_bar == 1;
                painter.line_segment(
                    [
                        Pos2::new(x, ruler_rect.bottom() - if is_bar { 10.0 } else { 5.0 }),
                        Pos2::new(x, ruler_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, tick_col),
                );
                if is_bar || zoom.zoom() * beat_sec >= 48.0 {
                    let lbl = if is_bar {
                        format!("{bar}")
                    } else {
                        format!("{bar}.{beat_in_bar}")
                    };
                    painter.text(
                        Pos2::new(x + 3.0, ruler_rect.top() + 6.0),
                        egui::Align2::LEFT_TOP,
                        lbl,
                        egui::FontId::monospace(10.5),
                        text_col,
                    );
                }
            }
        }
    }

    // Playhead indicator triangle (hidden on empty stopped project, matching Audacity 3.7.9)
    if has_tracks {
        let ph_x = ruler_rect.left() + zoom.time_to_position(playhead, 0) as f32;
        if ph_x >= ruler_rect.left() && ph_x <= ruler_rect.right() {
            let tri = vec![
                Pos2::new(ph_x - 5.0, ruler_rect.bottom() - 9.0),
                Pos2::new(ph_x + 5.0, ruler_rect.bottom() - 9.0),
                Pos2::new(ph_x, ruler_rect.bottom() - 1.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                tri,
                Color32::from_rgb(46, 184, 92),
                Stroke::NONE,
            ));
        }
    }
}

/// Helper to draw waveform samples in a given channel rect (used by Waveform & Multi-view).
#[allow(clippy::too_many_arguments)]
fn paint_waveform_channel(
    painter: &egui::Painter,
    ch_rect: Rect,
    ch_samples: &[f32],
    sample_rate: f64,
    muted: bool,
    zoom: &ZoomInfo,
    show_clipping: bool,
    show_rms: bool,
    light_theme: bool,
) {
    let mid_y = ch_rect.center().y;
    let half_h = ch_rect.height() * 0.44;
    let axis_col = if light_theme {
        Color32::from_rgb(195, 200, 212)
    } else {
        Color32::from_rgb(55, 62, 78)
    };
    painter.line_segment(
        [
            Pos2::new(ch_rect.left(), mid_y),
            Pos2::new(ch_rect.right(), mid_y),
        ],
        Stroke::new(0.8_f32, axis_col),
    );

    let w = (ch_rect.width().round() as usize).clamp(1, 2048);
    let cols = compute_waveform_columns(ch_samples, sample_rate, zoom.hpos, zoom.zoom(), w);
    let peak_col = if muted {
        Color32::from_rgb(145, 150, 162)
    } else {
        Color32::from_rgb(58, 108, 214)
    };
    let rms_col = if muted {
        Color32::from_rgb(172, 178, 190)
    } else {
        Color32::from_rgb(112, 168, 255)
    };

    for (x, col) in cols.iter().enumerate() {
        if col.min == 0.0 && col.max == 0.0 && col.rms == 0.0 {
            continue;
        }
        let px = ch_rect.left() + (x as f32);
        let y_top = mid_y - col.max.clamp(-1.0, 1.0) * half_h;
        let y_bot = mid_y - col.min.clamp(-1.0, 1.0) * half_h;
        let stroke_color = if show_clipping && col.clipped {
            Color32::from_rgb(235, 55, 55)
        } else {
            peak_col
        };
        painter.line_segment(
            [Pos2::new(px, y_top), Pos2::new(px, y_bot.max(y_top + 1.0))],
            Stroke::new(1.0_f32, stroke_color),
        );
        if show_rms {
            let rms_h = col.rms.clamp(0.0, 1.0) * half_h;
            if rms_h > 0.5 {
                painter.line_segment(
                    [Pos2::new(px, mid_y - rms_h), Pos2::new(px, mid_y + rms_h)],
                    Stroke::new(1.0_f32, rms_col),
                );
            }
        }
    }

    // Draw individual sample dots when zoomed in tightly (Audacity Draw Tool level)
    if zoom.zoom() >= 2500.0 && !ch_samples.is_empty() {
        let i0 = (zoom.hpos.max(0.0) * sample_rate).floor() as usize;
        let t_end = zoom.position_to_time(ch_rect.width() as i64, 0);
        let i1 = ((t_end.max(0.0) * sample_rate).ceil() as usize).min(ch_samples.len());
        for (idx, &v) in ch_samples.iter().enumerate().take(i1).skip(i0).take(400) {
            let t = (idx as f64) / sample_rate;
            let px = ch_rect.left() + zoom.time_to_position(t, 0) as f32;
            let py = mid_y - v.clamp(-1.0, 1.0) * half_h;
            if px >= ch_rect.left() && px <= ch_rect.right() {
                painter.circle_filled(Pos2::new(px, py), 2.2, Color32::from_rgb(35, 72, 168));
            }
        }
    }
}

/// Renders one `WaveTrack` lane:
///   [Track Control Panel (176px)] [Vertical Ruler (44px)] [Interactive Canvas]
#[allow(clippy::too_many_arguments)]
pub fn draw_track_lane(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    track_idx: usize,
    total_tracks: usize,
    next_is_mono: bool,
    track: &mut WaveTrack,
    view_mode: &mut TrackViewMode,
    collapsed: bool,
    focused: bool,
    rack_open: bool,
    active_tool: EditTool,
    show_clipping: bool,
    show_rms: bool,
    zoom: &ZoomInfo,
    selection: SelectedRegion,
    playhead: f64,
    drag_state: &mut DragState,
    spec_cache: &mut HashMap<(usize, usize, u64, u64), TextureHandle>,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    let lane_height = if collapsed {
        44.0
    } else if track.num_channels >= 2 {
        176.0
    } else {
        150.0
    };
    let (panel_bg, panel_border, meta_col, btn_idle, canvas_bg, vruler_bg) = if light_theme {
        (
            Color32::from_rgb(230, 233, 240),
            Color32::from_rgb(178, 184, 196),
            Color32::from_rgb(76, 82, 96),
            Color32::from_rgb(212, 216, 226),
            Color32::from_rgb(244, 246, 250),
            Color32::from_rgb(236, 238, 244),
        )
    } else {
        (
            Color32::from_rgb(42, 46, 56),
            Color32::from_rgb(66, 72, 86),
            Color32::from_rgb(165, 175, 190),
            Color32::from_rgb(58, 63, 76),
            Color32::from_rgb(24, 27, 34),
            Color32::from_rgb(32, 36, 44),
        )
    };
    let focus_border = if focused {
        Color32::from_rgb(230, 190, 45)
    } else {
        panel_border
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // 1. Left Track Control Panel (exact TCP_WIDTH = 176px)
        ui.allocate_ui_with_layout(
            Vec2::new(TCP_WIDTH, lane_height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(
                        if focused { 1.5_f32 } else { 1.0_f32 },
                        focus_border,
                    ))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_width(TCP_WIDTH - 14.0);
                        ui.set_height(lane_height - 14.0);

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.5;

                            // Track header: Close (x), Name + Track Dropdown Menu (v), Collapse
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                if ui.small_button("×").on_hover_text("Close").clicked() {
                                    events
                                        .commands
                                        .push(Command::RemoveTrack { index: track_idx });
                                }
                                ui.menu_button(format!("{} v", track.name), |ui| {
                                    if ui.button("Name...").clicked() {
                                        events.rename_track = Some((track_idx, track.name.clone()));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui
                                        .add_enabled(
                                            track_idx > 0,
                                            egui::Button::new("Move Track Up"),
                                        )
                                        .clicked()
                                    {
                                        events
                                            .commands
                                            .push(Command::MoveTrackUp { index: track_idx });
                                        ui.close_menu();
                                    }
                                    if ui
                                        .add_enabled(
                                            track_idx + 1 < total_tracks,
                                            egui::Button::new("Move Track Down"),
                                        )
                                        .clicked()
                                    {
                                        events
                                            .commands
                                            .push(Command::MoveTrackDown { index: track_idx });
                                        ui.close_menu();
                                    }
                                    if ui
                                        .add_enabled(
                                            track_idx > 0,
                                            egui::Button::new("Move Track to Top"),
                                        )
                                        .clicked()
                                    {
                                        events
                                            .commands
                                            .push(Command::MoveTrackTop { index: track_idx });
                                        ui.close_menu();
                                    }
                                    if ui
                                        .add_enabled(
                                            track_idx + 1 < total_tracks,
                                            egui::Button::new("Move Track to Bottom"),
                                        )
                                        .clicked()
                                    {
                                        events
                                            .commands
                                            .push(Command::MoveTrackBottom { index: track_idx });
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui
                                        .selectable_label(
                                            *view_mode == TrackViewMode::Waveform,
                                            "Waveform",
                                        )
                                        .clicked()
                                    {
                                        *view_mode = TrackViewMode::Waveform;
                                        ui.close_menu();
                                    }
                                    if ui
                                        .selectable_label(
                                            *view_mode == TrackViewMode::Spectrogram,
                                            "Spectrogram",
                                        )
                                        .clicked()
                                    {
                                        *view_mode = TrackViewMode::Spectrogram;
                                        ui.close_menu();
                                    }
                                    if ui
                                        .selectable_label(
                                            *view_mode == TrackViewMode::MultiView,
                                            "Multi-view",
                                        )
                                        .clicked()
                                    {
                                        *view_mode = TrackViewMode::MultiView;
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    ui.menu_button("Rate", |ui| {
                                        for &hz in &[
                                            8000.0, 11025.0, 16000.0, 22050.0, 44100.0, 48000.0,
                                            88200.0, 96000.0, 192000.0,
                                        ] {
                                            if ui
                                                .selectable_label(
                                                    (track.sample_rate - hz).abs() < 0.5,
                                                    format!("{} Hz", hz as u32),
                                                )
                                                .clicked()
                                            {
                                                events.commands.push(Command::SetTrackRate {
                                                    index: track_idx,
                                                    rate: hz,
                                                });
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                    ui.separator();
                                    if track.num_channels == 1
                                        && next_is_mono
                                        && ui.button("Make Stereo Track").clicked()
                                    {
                                        events
                                            .commands
                                            .push(Command::MakeStereoTrack { index: track_idx });
                                        ui.close_menu();
                                    }
                                    if track.num_channels >= 2 {
                                        if ui.button("Swap Stereo Channels").clicked() {
                                            events.commands.push(Command::SwapStereoChannels {
                                                index: track_idx,
                                            });
                                            ui.close_menu();
                                        }
                                        if ui.button("Split Stereo Track").clicked() {
                                            events.commands.push(Command::SplitStereoTrack {
                                                index: track_idx,
                                            });
                                            ui.close_menu();
                                        }
                                        if ui.button("Split Stereo to Mono").clicked() {
                                            events.commands.push(Command::SplitStereoToMono {
                                                index: track_idx,
                                            });
                                            ui.close_menu();
                                        }
                                    }
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (crect, cresp) = ui
                                            .allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                        let cp = ui.painter();
                                        let cc = crect.center();
                                        let tri = if collapsed {
                                            vec![
                                                Pos2::new(cc.x - 4.0, cc.y - 2.0),
                                                Pos2::new(cc.x + 4.0, cc.y - 2.0),
                                                Pos2::new(cc.x, cc.y + 3.0),
                                            ]
                                        } else {
                                            vec![
                                                Pos2::new(cc.x - 4.0, cc.y + 2.0),
                                                Pos2::new(cc.x + 4.0, cc.y + 2.0),
                                                Pos2::new(cc.x, cc.y - 3.0),
                                            ]
                                        };
                                        cp.add(egui::Shape::convex_polygon(
                                            tri,
                                            meta_col,
                                            Stroke::NONE,
                                        ));
                                        if cresp.clicked() {
                                            events.toggle_collapse = Some(track_idx);
                                        }
                                    },
                                );
                            });

                            if !collapsed {
                                let ch_label = if track.num_channels >= 2 {
                                    "Stereo"
                                } else {
                                    "Mono"
                                };
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{ch_label}, {}Hz",
                                        track.sample_rate as u32
                                    ))
                                    .size(10.0)
                                    .color(meta_col),
                                );

                                // Mute / Solo / Effects row with crisp borders (verbatim Audacity 3.7.9)
                                let btn_stroke = Stroke::new(1.0_f32, panel_border);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    let mute_btn = egui::Button::new("Mute")
                                        .fill(if track.muted {
                                            Color32::from_rgb(205, 70, 70)
                                        } else {
                                            btn_idle
                                        })
                                        .stroke(btn_stroke);
                                    if ui.add(mute_btn).clicked() {
                                        track.muted = !track.muted;
                                        events.mix_dirty = true;
                                    }
                                    let solo_btn = egui::Button::new("Solo")
                                        .fill(if track.solo {
                                            Color32::from_rgb(65, 145, 225)
                                        } else {
                                            btn_idle
                                        })
                                        .stroke(btn_stroke);
                                    if ui.add(solo_btn).clicked() {
                                        track.solo = !track.solo;
                                        events.mix_dirty = true;
                                    }
                                    let fx_active = rack_open && focused;
                                    let fx_btn = egui::Button::new("Effects")
                                        .fill(if fx_active {
                                            Color32::from_rgb(176, 206, 245)
                                        } else {
                                            btn_idle
                                        })
                                        .stroke(if fx_active {
                                            Stroke::new(1.2_f32, Color32::from_rgb(54, 118, 214))
                                        } else {
                                            btn_stroke
                                        });
                                    if ui.add(fx_btn).clicked() {
                                        events.focus_track = Some(track_idx);
                                        events.open_effects_rack = Some(track_idx);
                                    }
                                });

                                // Volume in dB (-36..+36 dB, double-click resets to 0.0 dB!)
                                let mut vol_db = if track.gain > 1e-4 {
                                    linear_to_db(f64::from(track.gain)).clamp(-36.0, 36.0) as f32
                                } else {
                                    -36.0
                                };
                                ui.horizontal(|ui| {
                                    ui.visuals_mut().slider_trailing_fill = false;
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    ui.label(egui::RichText::new("-").size(9.5).color(meta_col));
                                    ui.spacing_mut().slider_width = TCP_WIDTH - 92.0;
                                    let vol_resp = ui
                                        .add(
                                            egui::Slider::new(&mut vol_db, -36.0..=36.0)
                                                .fixed_decimals(1)
                                                .suffix(" dB"),
                                        )
                                        .on_hover_text("Volume (double-click to reset to 0 dB)");
                                    if vol_resp.double_clicked() {
                                        track.gain = 1.0;
                                        events.mix_dirty = true;
                                    } else if vol_resp.changed() {
                                        track.gain = db_to_linear(f64::from(vol_db)) as f32;
                                        events.mix_dirty = true;
                                    }
                                    ui.label(egui::RichText::new("+").size(9.5).color(meta_col));
                                });

                                // Pan (-1..+1 L..R, double-click resets to Center!)
                                ui.horizontal(|ui| {
                                    ui.visuals_mut().slider_trailing_fill = false;
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    ui.label(egui::RichText::new("L").size(9.5).color(meta_col));
                                    ui.spacing_mut().slider_width = TCP_WIDTH - 92.0;
                                    let pan_resp = ui
                                        .add(
                                            egui::Slider::new(&mut track.pan, -1.0..=1.0)
                                                .fixed_decimals(2),
                                        )
                                        .on_hover_text("Pan (double-click to center)");
                                    if pan_resp.double_clicked() {
                                        track.pan = 0.0;
                                        events.mix_dirty = true;
                                    } else if pan_resp.changed() {
                                        events.mix_dirty = true;
                                    }
                                    ui.label(egui::RichText::new("R").size(9.5).color(meta_col));
                                });

                                // Select button (Audacity TCP bottom affordance)
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new("Select").size(10.0))
                                            .fill(btn_idle)
                                            .stroke(btn_stroke),
                                    )
                                    .clicked()
                                {
                                    events.focus_track = Some(track_idx);
                                    events.new_selection = Some((0.0, track.total_duration()));
                                }
                            }
                        });
                    });
            },
        );

        // 2. Vertical Amplitude / Frequency Ruler (exact VRULER_WIDTH = 44px)
        let (vr_rect, vr_resp) =
            ui.allocate_exact_size(Vec2::new(VRULER_WIDTH, lane_height), Sense::click());
        if vr_resp.clicked() {
            events.focus_track = Some(track_idx);
        }
        let vr_p = ui.painter_at(vr_rect);
        vr_p.rect_filled(vr_rect, 0.0, vruler_bg);
        vr_p.rect_stroke(vr_rect, 0.0, Stroke::new(1.0_f32, panel_border));
        if !collapsed {
            let clip_bar_h = 16.0_f32;
            let body_top = vr_rect.top() + clip_bar_h;
            let body_h = (vr_rect.height() - clip_bar_h).max(20.0);
            let ch_count = track.num_channels.max(1);
            let ch_h = body_h / (ch_count as f32);
            let nyq_khz = (track.sample_rate * 0.0005).round() as i32;
            for c in 0..ch_count {
                let top = body_top + (c as f32) * ch_h;
                let bot = top + ch_h;
                let mid = 0.5 * (top + bot);
                match *view_mode {
                    TrackViewMode::Waveform => {
                        for (lbl, y) in [
                            ("1.0", top + 8.0),
                            ("0.5", top + ch_h * 0.27),
                            ("0.0", mid),
                            ("-0.5", bot - ch_h * 0.27),
                            ("-1.0", bot - 8.0),
                        ] {
                            if ch_h < 68.0 && (lbl == "0.5" || lbl == "-0.5") {
                                continue;
                            }
                            vr_p.text(
                                Pos2::new(vr_rect.right() - 4.0, y),
                                egui::Align2::RIGHT_CENTER,
                                lbl,
                                egui::FontId::monospace(8.5),
                                meta_col,
                            );
                        }
                    }
                    TrackViewMode::Spectrogram => {
                        for (lbl, y) in [
                            (format!("{nyq_khz}k"), top + 8.0),
                            (format!("{}k", nyq_khz / 2), mid),
                            ("0".to_owned(), bot - 8.0),
                        ] {
                            vr_p.text(
                                Pos2::new(vr_rect.right() - 4.0, y),
                                egui::Align2::RIGHT_CENTER,
                                lbl,
                                egui::FontId::monospace(8.5),
                                meta_col,
                            );
                        }
                    }
                    TrackViewMode::MultiView => {
                        // Separate vertical Frequency ruler for top Spectrogram pane and
                        // Amplitude ruler for bottom Waveform pane (matching Audacity 3.7.9!)
                        vr_p.line_segment(
                            [
                                Pos2::new(vr_rect.left(), mid),
                                Pos2::new(vr_rect.right(), mid),
                            ],
                            Stroke::new(1.0_f32, panel_border),
                        );
                        for (lbl, y) in [
                            (format!("{nyq_khz}k"), top + 7.0),
                            (format!("{}k", nyq_khz / 2), 0.5 * (top + mid)),
                            ("0".to_owned(), mid - 6.0),
                        ] {
                            vr_p.text(
                                Pos2::new(vr_rect.right() - 4.0, y),
                                egui::Align2::RIGHT_CENTER,
                                lbl,
                                egui::FontId::monospace(8.0),
                                meta_col,
                            );
                        }
                        for (lbl, y) in [
                            ("1.0", mid + 7.0),
                            ("0.0", 0.5 * (mid + bot)),
                            ("-1.0", bot - 7.0),
                        ] {
                            vr_p.text(
                                Pos2::new(vr_rect.right() - 4.0, y),
                                egui::Align2::RIGHT_CENTER,
                                lbl,
                                egui::FontId::monospace(8.0),
                                meta_col,
                            );
                        }
                    }
                }
                if c + 1 < ch_count {
                    vr_p.line_segment(
                        [
                            Pos2::new(vr_rect.left(), bot),
                            Pos2::new(vr_rect.right(), bot),
                        ],
                        Stroke::new(1.0_f32, panel_border),
                    );
                }
            }
        }

        // 3. Interactive Multi-Channel Waveform / Spectrogram / Multi-view Canvas
        let canvas_w = ui.available_width().max(120.0);
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(canvas_w, lane_height), Sense::click_and_drag());

        // Right-click waveform context menu
        resp.context_menu(|ui| {
            if ui.button("Cut").clicked() {
                events.commands.push(Command::Cut);
                ui.close_menu();
            }
            if ui.button("Copy").clicked() {
                events.commands.push(Command::Copy);
                ui.close_menu();
            }
            if ui.button("Paste").clicked() {
                events.commands.push(Command::Paste);
                ui.close_menu();
            }
            if ui.button("Delete").clicked() {
                events.commands.push(Command::Delete);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Split").clicked() {
                events.commands.push(Command::Split);
                ui.close_menu();
            }
            if ui.button("Duplicate").clicked() {
                events.commands.push(Command::Duplicate);
                ui.close_menu();
            }
        });

        // Tool-aware mouse interaction (Selection edge-resize, Shift+Click, Double-click,
        // Clip header drag, Envelope Tool, Draw Tool!)
        let clip_bar_h = if collapsed { 0.0 } else { 16.0 };
        let shift_held = ctx.input(|i| i.modifiers.shift);

        if resp.double_clicked() && matches!(active_tool, EditTool::Selection | EditTool::Multi) {
            events.focus_track = Some(track_idx);
            let dur = track.total_duration();
            events.new_selection = Some((0.0, dur));
        } else if resp.drag_started() {
            events.focus_track = Some(track_idx);
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);

                // Check Alt+Drag on a Clip's right edge for non-destructive Clip Time-Stretching
                let alt_held = ctx.input(|i| i.modifiers.alt);
                let hit_stretch = if alt_held && !collapsed {
                    track.clips.iter().enumerate().find_map(|(ci, c)| {
                        let ex = rect.left() + zoom.time_to_position(c.end_time(), 0) as f32;
                        if (pos.x - ex).abs() <= 10.0 {
                            let raw_dur = (c.num_frames() as f64) / c.sample_rate.max(1.0);
                            Some((ci, raw_dur.max(0.001)))
                        } else {
                            None
                        }
                    })
                } else {
                    None
                };

                // Check if dragging a Clip Title Bar (top 16px)
                let in_clip_bar = !collapsed && (pos.y - rect.top()) <= clip_bar_h;
                let hit_clip = if in_clip_bar {
                    track
                        .clips
                        .iter()
                        .enumerate()
                        .find(|(_, c)| t >= c.offset && t <= c.end_time())
                        .map(|(ci, c)| (ci, c.offset))
                } else {
                    None
                };

                if let Some((ci, orig_raw_dur)) = hit_stretch {
                    *drag_state = DragState::StretchClip {
                        track_idx,
                        clip_idx: ci,
                        orig_raw_dur,
                    };
                } else if let Some((ci, orig_offset)) = hit_clip {
                    *drag_state = DragState::MoveClip {
                        track_idx,
                        clip_idx: ci,
                        start_time: t,
                        orig_offset,
                    };
                } else if active_tool == EditTool::Envelope {
                    *drag_state = DragState::EnvelopeEdit { track_idx };
                } else if active_tool == EditTool::Draw {
                    *drag_state = DragState::DrawEdit { track_idx };
                } else {
                    // Selection or Multi-Tool: check if grabbing selection edge (±7px)
                    let x0 = rect.left() + zoom.time_to_position(selection.t0(), 0) as f32;
                    let x1 = rect.left() + zoom.time_to_position(selection.t1(), 0) as f32;
                    if !selection.is_point() && (pos.x - x0).abs() <= 7.0 {
                        *drag_state = DragState::ResizeLeft;
                    } else if !selection.is_point() && (pos.x - x1).abs() <= 7.0 {
                        *drag_state = DragState::ResizeRight;
                    } else if shift_held {
                        let mid = 0.5 * (selection.t0() + selection.t1());
                        if t < mid {
                            *drag_state = DragState::ResizeLeft;
                            events.new_selection = Some((t, selection.t1().max(t)));
                        } else {
                            *drag_state = DragState::ResizeRight;
                            events.new_selection = Some((selection.t0().min(t), t));
                        }
                    } else {
                        *drag_state = DragState::NewSelection(t);
                        events.new_selection = Some((t, t));
                    }
                }
            }
        } else if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);
                match *drag_state {
                    DragState::NewSelection(anchor) => {
                        events.new_selection = Some((anchor.min(t), anchor.max(t)));
                    }
                    DragState::ResizeLeft => {
                        let end = selection.t1();
                        events.new_selection = Some((t.min(end), t.max(end)));
                    }
                    DragState::ResizeRight => {
                        let start = selection.t0();
                        events.new_selection = Some((start.min(t), start.max(t)));
                    }
                    DragState::MoveClip {
                        track_idx: ti,
                        clip_idx: ci,
                        start_time,
                        orig_offset,
                    } if ti == track_idx => {
                        if let Some(clip) = track.clips.get_mut(ci) {
                            clip.offset = (orig_offset + (t - start_time)).max(0.0);
                            events.mix_dirty = true;
                        }
                    }
                    DragState::StretchClip {
                        track_idx: ti,
                        clip_idx: ci,
                        orig_raw_dur,
                    } if ti == track_idx => {
                        if let Some(clip) = track.clips.get_mut(ci) {
                            let new_dur = (t - clip.offset).max(0.01);
                            clip.stretch_ratio = (new_dur / orig_raw_dur).clamp(0.25, 4.0);
                            events.mix_dirty = true;
                        }
                    }
                    DragState::EnvelopeEdit { track_idx: ti } if ti == track_idx => {
                        // Map vertical pointer distance from channel center to envelope gain [0.0..2.0]
                        let rel_y = ((pos.y - (rect.top() + clip_bar_h))
                            / (rect.height() - clip_bar_h).max(1.0))
                        .clamp(0.0, 1.0);
                        let env_val =
                            f64::from(((1.0 - (rel_y - 0.5).abs() * 2.0) * 1.5).clamp(0.0, 2.0));
                        let tol = (8.0 / zoom.zoom().max(1.0)).clamp(0.005, 0.25);
                        if let Some(clip) = track.clips.first_mut() {
                            clip.envelope.insert_or_update(t, env_val, tol);
                            events.mix_dirty = true;
                        }
                    }
                    DragState::DrawEdit { track_idx: ti }
                        if ti == track_idx && zoom.zoom() >= 1200.0 =>
                    {
                        let body_top = rect.top() + clip_bar_h;
                        let body_h = (rect.height() - clip_bar_h).max(1.0);
                        let mid_y = body_top + body_h * 0.5;
                        let val = ((mid_y - pos.y) / (body_h * 0.44)).clamp(-1.0, 1.0);
                        if let Some(clip) = track.clips.first_mut() {
                            let s_idx =
                                ((t - clip.offset).max(0.0) * clip.sample_rate).round() as usize;
                            for ch in &mut clip.channels {
                                if s_idx < ch.len() {
                                    ch.set(s_idx, val);
                                }
                            }
                            events.mix_dirty = true;
                        }
                    }
                    _ => {}
                }
            }
        } else if resp.drag_stopped() {
            match *drag_state {
                DragState::MoveClip { track_idx: ti, .. } if ti == track_idx => {
                    events.commands.push(Command::CommitHistory {
                        description: "Time Shift".into(),
                    });
                }
                DragState::StretchClip { track_idx: ti, .. } if ti == track_idx => {
                    events.commands.push(Command::CommitHistory {
                        description: "Stretch Clip".into(),
                    });
                }
                DragState::EnvelopeEdit { track_idx: ti } if ti == track_idx => {
                    events.commands.push(Command::CommitHistory {
                        description: "Envelope".into(),
                    });
                }
                DragState::DrawEdit { track_idx: ti } if ti == track_idx => {
                    events.commands.push(Command::CommitHistory {
                        description: "Draw".into(),
                    });
                }
                _ => {}
            }
            *drag_state = DragState::None;
        } else if resp.clicked() {
            events.focus_track = Some(track_idx);
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);
                if shift_held {
                    let mid = 0.5 * (selection.t0() + selection.t1());
                    if t < mid {
                        events.new_selection = Some((t, selection.t1().max(t)));
                    } else {
                        events.new_selection = Some((selection.t0().min(t), t));
                    }
                } else {
                    events.new_selection = Some((t, t));
                    events.seek_to = Some(t);
                }
            }
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, canvas_bg);

        // Draw clip header bars at top of track (Audacity 3.x clip affordance!)
        if !collapsed {
            let hdr_bg = if light_theme {
                Color32::from_rgb(212, 222, 240)
            } else {
                Color32::from_rgb(56, 66, 88)
            };
            let hdr_fg = if light_theme {
                Color32::from_rgb(35, 42, 56)
            } else {
                Color32::from_rgb(220, 226, 238)
            };
            for clip in &track.clips {
                let cx0 = (rect.left() + zoom.time_to_position(clip.offset, 0) as f32)
                    .clamp(rect.left(), rect.right());
                let cx1 = (rect.left() + zoom.time_to_position(clip.end_time(), 0) as f32)
                    .clamp(rect.left(), rect.right());
                if cx1 > cx0 + 2.0 {
                    let bar = Rect::from_min_max(
                        Pos2::new(cx0, rect.top()),
                        Pos2::new(cx1, rect.top() + clip_bar_h),
                    );
                    painter.rect_filled(bar, 0.0, hdr_bg);
                    painter.rect_stroke(bar, 0.0, Stroke::new(0.8_f32, panel_border));
                    painter.text(
                        Pos2::new(bar.left() + 4.0, bar.center().y),
                        egui::Align2::LEFT_CENTER,
                        &clip.name,
                        egui::FontId::proportional(10.0),
                        hdr_fg,
                    );
                    // Right-side 3-dot clip menu affordance matching Audacity 3.7.9
                    if bar.width() > 36.0 {
                        let dx = bar.right() - 8.0;
                        for dy in [-3.5_f32, 0.0, 3.5] {
                            painter.circle_filled(Pos2::new(dx, bar.center().y + dy), 1.1, hdr_fg);
                        }
                    }
                }
            }
        }

        let body_rect =
            Rect::from_min_max(Pos2::new(rect.left(), rect.top() + clip_bar_h), rect.max);
        let flat = track.render_flat();
        let ch_count = flat.len().max(1);
        let ch_h = body_rect.height() / (ch_count as f32);

        for (ch_idx, ch_samples) in flat.iter().enumerate() {
            let ch_rect = Rect::from_min_max(
                Pos2::new(body_rect.left(), body_rect.top() + (ch_idx as f32) * ch_h),
                Pos2::new(
                    body_rect.right(),
                    body_rect.top() + ((ch_idx + 1) as f32) * ch_h,
                ),
            );

            match *view_mode {
                TrackViewMode::Waveform => {
                    paint_waveform_channel(
                        &painter,
                        ch_rect,
                        ch_samples,
                        track.sample_rate,
                        track.muted,
                        zoom,
                        show_clipping,
                        show_rms,
                        light_theme,
                    );
                }
                TrackViewMode::Spectrogram => {
                    let w = ((ch_rect.width() * 0.5).round() as usize).clamp(32, 320);
                    let h = 48_usize;
                    let key = (
                        track_idx * 8 + ch_idx,
                        ch_samples.len(),
                        zoom.hpos.to_bits(),
                        zoom.zoom().to_bits(),
                    );
                    let tex = spec_cache.entry(key).or_insert_with(|| {
                        let rgba = render_spectrogram_rgba(
                            ch_samples,
                            track.sample_rate,
                            zoom.hpos,
                            zoom.zoom(),
                            w,
                            h,
                            256,
                        );
                        let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                        ctx.load_texture(
                            format!("spec_{track_idx}_{ch_idx}"),
                            img,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    painter.image(
                        tex.id(),
                        ch_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                TrackViewMode::MultiView => {
                    let mid = ch_rect.center().y;
                    let top_spec = Rect::from_min_max(ch_rect.min, Pos2::new(ch_rect.right(), mid));
                    let bot_wave = Rect::from_min_max(Pos2::new(ch_rect.left(), mid), ch_rect.max);
                    let w = ((top_spec.width() * 0.5).round() as usize).clamp(32, 320);
                    let h = 32_usize;
                    let key = (
                        track_idx * 8 + ch_idx + 1000,
                        ch_samples.len(),
                        zoom.hpos.to_bits(),
                        zoom.zoom().to_bits(),
                    );
                    let tex = spec_cache.entry(key).or_insert_with(|| {
                        let rgba = render_spectrogram_rgba(
                            ch_samples,
                            track.sample_rate,
                            zoom.hpos,
                            zoom.zoom(),
                            w,
                            h,
                            256,
                        );
                        let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                        ctx.load_texture(
                            format!("mv_spec_{track_idx}_{ch_idx}"),
                            img,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    painter.image(
                        tex.id(),
                        top_spec,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    paint_waveform_channel(
                        &painter,
                        bot_wave,
                        ch_samples,
                        track.sample_rate,
                        track.muted,
                        zoom,
                        show_clipping,
                        show_rms,
                        light_theme,
                    );
                }
            }

            if ch_idx + 1 < ch_count {
                painter.line_segment(
                    [
                        Pos2::new(ch_rect.left(), ch_rect.bottom()),
                        Pos2::new(ch_rect.right(), ch_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, panel_border),
                );
            }
        }

        // Envelope overlay when Envelope Tool or Multi-Tool is active (or points exist)
        if !collapsed
            && (matches!(active_tool, EditTool::Envelope | EditTool::Multi)
                || track.clips.iter().any(|c| !c.envelope.points().is_empty()))
        {
            let env_col = Color32::from_rgb(45, 95, 220);
            let env_rect = if *view_mode == TrackViewMode::MultiView {
                Rect::from_min_max(
                    Pos2::new(body_rect.left(), body_rect.center().y),
                    body_rect.max,
                )
            } else {
                body_rect
            };
            let mid_y = env_rect.center().y;
            let half_h = env_rect.height() * 0.44;
            for clip in &track.clips {
                let cx0 = (env_rect.left() + zoom.time_to_position(clip.offset, 0) as f32)
                    .clamp(env_rect.left(), env_rect.right());
                let cx1 = (env_rect.left() + zoom.time_to_position(clip.end_time(), 0) as f32)
                    .clamp(env_rect.left(), env_rect.right());
                if clip.envelope.points().is_empty() {
                    if matches!(active_tool, EditTool::Envelope | EditTool::Multi) && cx1 > cx0 {
                        // Draw Audacity's blue top & bottom 0 dB envelope boundaries
                        let top_y = env_rect.top() + 3.0;
                        let bot_y = env_rect.bottom() - 3.0;
                        painter.line_segment(
                            [Pos2::new(cx0, top_y), Pos2::new(cx1, top_y)],
                            Stroke::new(1.5_f32, env_col),
                        );
                        painter.line_segment(
                            [Pos2::new(cx0, bot_y), Pos2::new(cx1, bot_y)],
                            Stroke::new(1.5_f32, env_col),
                        );
                    }
                    continue;
                }
                let mut upper_pts = Vec::new();
                for pt in clip.envelope.points() {
                    let abs_t = pt.t + clip.envelope.offset();
                    let px = env_rect.left() + zoom.time_to_position(abs_t, 0) as f32;
                    let gain_frac = (pt.val.clamp(0.0, 1.5) / 1.5) as f32;
                    let py = mid_y - gain_frac * half_h;
                    upper_pts.push(Pos2::new(px, py));
                    painter.circle(
                        Pos2::new(px, py),
                        3.5,
                        Color32::WHITE,
                        Stroke::new(1.2_f32, env_col),
                    );
                }
                if upper_pts.len() >= 2 {
                    painter.add(egui::Shape::line(upper_pts, Stroke::new(1.5_f32, env_col)));
                }
            }
        }

        // Selection highlight overlay (soft Audacity blue tint preserving waveform/spectrogram readability)
        if !selection.is_point() {
            let x0 = (rect.left() + zoom.time_to_position(selection.t0(), 0) as f32)
                .clamp(rect.left(), rect.right());
            let x1 = (rect.left() + zoom.time_to_position(selection.t1(), 0) as f32)
                .clamp(rect.left(), rect.right());
            if x1 > x0 {
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom())),
                    0.0,
                    Color32::from_rgba_unmultiplied(92, 138, 218, 44),
                );
            }
        }

        // Live playhead cursor (exact same x as ruler!)
        let ph_x = rect.left() + zoom.time_to_position(playhead, 0) as f32;
        if ph_x >= rect.left() && ph_x <= rect.right() {
            painter.line_segment(
                [Pos2::new(ph_x, rect.top()), Pos2::new(ph_x, rect.bottom())],
                Stroke::new(1.5_f32, Color32::from_rgb(46, 184, 92)),
            );
        }

        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(if focused { 1.5_f32 } else { 1.0_f32 }, focus_border),
        );
    });
}

/// Renders the project label track lane aligned with `LEFT_GUTTER_WIDTH`.
pub fn draw_label_track(
    ui: &mut egui::Ui,
    labels: &LabelTrack,
    zoom: &ZoomInfo,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    if labels.labels.is_empty() {
        return;
    }
    let (panel_bg, panel_border, canvas_bg) = if light_theme {
        (
            Color32::from_rgb(230, 233, 240),
            Color32::from_rgb(178, 184, 196),
            Color32::from_rgb(240, 242, 247),
        )
    } else {
        (
            Color32::from_rgb(35, 38, 46),
            Color32::from_rgb(58, 62, 74),
            Color32::from_rgb(26, 28, 35),
        )
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(LEFT_GUTTER_WIDTH, 40.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_width(LEFT_GUTTER_WIDTH - 14.0);
                        ui.set_height(26.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} ({})",
                                labels.name,
                                labels.labels.len()
                            ))
                            .size(11.0),
                        );
                    });
            },
        );

        let w = ui.available_width().max(120.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::click());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, canvas_bg);
        for lbl in &labels.labels {
            let x0 = (rect.left() + zoom.time_to_position(lbl.t0, 0) as f32)
                .clamp(rect.left(), rect.right());
            let x1 = (rect.left() + zoom.time_to_position(lbl.t1, 0) as f32)
                .clamp(x0 + 6.0, rect.right());
            let tag_rect = Rect::from_min_max(
                Pos2::new(x0, rect.top() + 7.0),
                Pos2::new(x1.max(x0 + 64.0).min(rect.right()), rect.bottom() - 7.0),
            );
            painter.rect_filled(tag_rect, 3.0, Color32::from_rgb(68, 102, 175));
            painter.text(
                Pos2::new(tag_rect.left() + 5.0, tag_rect.center().y),
                egui::Align2::LEFT_CENTER,
                &lbl.title,
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    if tag_rect.contains(pos) {
                        events.new_selection = Some((lbl.t0, lbl.t1));
                        events.seek_to = Some(lbl.t0);
                    }
                }
            }
            if resp.double_clicked() {
                events.open_edit_labels = true;
            }
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, panel_border));
    });
}

/// Renders a live growing waveform lane while recording, matching Audacity's standard Audio track look.
pub fn draw_live_recording_lane(
    ui: &mut egui::Ui,
    track_number: usize,
    samples: &[f32],
    sample_rate: f64,
    zoom: &ZoomInfo,
    light_theme: bool,
) {
    let lane_height = 126.0_f32;
    let (panel_bg, panel_border, meta_col, canvas_bg) = if light_theme {
        (
            Color32::from_rgb(230, 233, 240),
            Color32::from_rgb(178, 184, 196),
            Color32::from_rgb(80, 86, 100),
            Color32::from_rgb(244, 246, 250),
        )
    } else {
        (
            Color32::from_rgb(42, 46, 56),
            Color32::from_rgb(66, 72, 86),
            Color32::from_rgb(165, 175, 190),
            Color32::from_rgb(24, 27, 34),
        )
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(LEFT_GUTTER_WIDTH, lane_height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(7.0))
                    .show(ui, |ui| {
                        ui.set_width(LEFT_GUTTER_WIDTH - 16.0);
                        ui.set_height(lane_height - 16.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.strong(format!("Audio {track_number}"));
                            ui.label(
                                egui::RichText::new(format!(
                                    "Mono, {}Hz\n32-bit float",
                                    sample_rate as u32
                                ))
                                .size(10.5)
                                .color(meta_col),
                            );
                        });
                    });
            },
        );
        let canvas_w = ui.available_width().max(120.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(canvas_w, lane_height), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, canvas_bg);
        paint_waveform_channel(
            &painter,
            rect,
            samples,
            sample_rate,
            false,
            zoom,
            true,
            true,
            light_theme,
        );
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, panel_border));
    });
}

/// Renders an interactive `TimeTrack` lane (50%..200% speed envelope) aligned with `LEFT_GUTTER_WIDTH`.
pub fn draw_time_track(
    ui: &mut egui::Ui,
    time_track: &mut TimeTrack,
    zoom: &ZoomInfo,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    let lane_h = 74.0_f32;
    let (panel_bg, panel_border, canvas_bg) = if light_theme {
        (
            Color32::from_rgb(230, 233, 240),
            Color32::from_rgb(178, 184, 196),
            Color32::from_rgb(244, 246, 250),
        )
    } else {
        (
            Color32::from_rgb(42, 46, 56),
            Color32::from_rgb(66, 72, 86),
            Color32::from_rgb(24, 27, 34),
        )
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(LEFT_GUTTER_WIDTH, lane_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_width(LEFT_GUTTER_WIDTH - 14.0);
                        ui.set_height(lane_h - 14.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("×").clicked() {
                                events.commands.push(Command::RemoveTimeTrack);
                            }
                            ui.strong(&time_track.name);
                        });
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.0}% - {:.0}%",
                                time_track.range_lower * 100.0,
                                time_track.range_upper * 100.0
                            ))
                            .size(10.0),
                        );
                    });
            },
        );
        let w = ui.available_width().max(120.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, lane_h), Sense::click_and_drag());
        if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);
                let frac = (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                let speed = time_track.range_lower
                    + f64::from(frac) * (time_track.range_upper - time_track.range_lower);
                let tol = (8.0 / zoom.zoom().max(1.0)).clamp(0.005, 0.25);
                time_track.envelope.insert_or_update(t, speed, tol);
                events.mix_dirty = true;
            }
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, canvas_bg);
        let unity_frac = ((1.0 - time_track.range_lower)
            / (time_track.range_upper - time_track.range_lower).max(1e-6))
            as f32;
        let unity_y = rect.bottom() - unity_frac * rect.height();
        painter.line_segment(
            [
                Pos2::new(rect.left(), unity_y),
                Pos2::new(rect.right(), unity_y),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(150, 156, 170)),
        );
        let mut pts = Vec::new();
        for x in (0..=(w as usize)).step_by(6) {
            let t = zoom.position_to_time(x as i64, 0).max(0.0);
            let sp = time_track.speed_at(t);
            let f = ((sp - time_track.range_lower)
                / (time_track.range_upper - time_track.range_lower).max(1e-6))
                as f32;
            pts.push(Pos2::new(
                rect.left() + (x as f32),
                rect.bottom() - f * rect.height(),
            ));
        }
        if pts.len() >= 2 {
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(1.8_f32, Color32::from_rgb(165, 75, 220)),
            ));
        }
        for pt in time_track.envelope.points() {
            let px = rect.left() + zoom.time_to_position(pt.t, 0) as f32;
            let f = ((pt.val - time_track.range_lower)
                / (time_track.range_upper - time_track.range_lower).max(1e-6))
                as f32;
            let py = rect.bottom() - f * rect.height();
            painter.circle(
                Pos2::new(px, py),
                3.5,
                Color32::WHITE,
                Stroke::new(1.2_f32, Color32::from_rgb(165, 75, 220)),
            );
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, panel_border));
    });
}

/// Renders a MIDI `NoteTrack` Piano Roll lane aligned with `LEFT_GUTTER_WIDTH`.
pub fn draw_note_track(
    ui: &mut egui::Ui,
    track_idx: usize,
    note_track: &mut NoteTrack,
    zoom: &ZoomInfo,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    let lane_h = 92.0_f32;
    let (panel_bg, panel_border, canvas_bg) = if light_theme {
        (
            Color32::from_rgb(230, 233, 240),
            Color32::from_rgb(178, 184, 196),
            Color32::from_rgb(244, 246, 250),
        )
    } else {
        (
            Color32::from_rgb(42, 46, 56),
            Color32::from_rgb(66, 72, 86),
            Color32::from_rgb(24, 27, 34),
        )
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(LEFT_GUTTER_WIDTH, lane_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_width(LEFT_GUTTER_WIDTH - 14.0);
                        ui.set_height(lane_h - 14.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("×").clicked() {
                                events
                                    .commands
                                    .push(Command::RemoveNoteTrack { index: track_idx });
                            }
                            ui.strong(&note_track.name);
                        });
                        ui.label(
                            egui::RichText::new(format!("MIDI ({} notes)", note_track.notes.len()))
                                .size(10.0),
                        );
                        if ui.selectable_label(note_track.muted, "Mute").clicked() {
                            note_track.muted = !note_track.muted;
                            events.mix_dirty = true;
                        }
                    });
            },
        );
        let w = ui.available_width().max(120.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, lane_h), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, canvas_bg);
        for n in &note_track.notes {
            let x0 = (rect.left() + zoom.time_to_position(n.start_sec, 0) as f32)
                .clamp(rect.left(), rect.right());
            let x1 = (rect.left() + zoom.time_to_position(n.end_sec, 0) as f32)
                .clamp(x0 + 3.0, rect.right());
            let pitch_frac = ((f32::from(n.pitch).clamp(36.0, 96.0) - 36.0) / 60.0).clamp(0.0, 1.0);
            let y = rect.bottom() - 4.0 - pitch_frac * (rect.height() - 8.0);
            let note_rect = Rect::from_min_max(Pos2::new(x0, y - 3.0), Pos2::new(x1, y + 3.0));
            let col = if note_track.muted {
                Color32::from_rgb(135, 140, 152)
            } else {
                Color32::from_rgb(48, 152, 118)
            };
            painter.rect_filled(note_rect, 1.5, col);
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, panel_border));
    });
}
