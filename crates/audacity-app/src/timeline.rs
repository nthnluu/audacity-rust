//! Interactive multi-track timeline renderer: Audacity-aligned time ruler, vertical track panel,
//! waveforms, spectrograms, selection overlay & labels.

use std::collections::HashMap;

use audacity_geometry::{SelectedRegion, ZoomInfo};
use audacity_paint::{compute_waveform_columns, render_spectrogram_rgba};
use audacity_tracks::{LabelTrack, WaveTrack};
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

/// Visual display mode for an audio track lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackViewMode {
    Waveform,
    Spectrogram,
}

/// Interactive actions emitted by the timeline canvas back to `AudacityApp`.
#[derive(Default)]
pub struct TimelineEvents {
    pub seek_to: Option<f64>,
    pub new_selection: Option<(f64, f64)>,
    pub remove_track: Option<usize>,
    pub mix_dirty: bool,
}

/// Formats seconds into `MM:SS.ms` for status displays.
pub fn format_timecode(sec: f64) -> String {
    let s = sec.max(0.0);
    let mins = (s / 60.0).floor() as u64;
    let rem = s - (mins as f64) * 60.0;
    format!("{mins:02}:{rem:05.2}")
}

/// Formats seconds into crisp Audacity ruler labels (`0.0`, `1.0`, `2.5`, or `1:05`).
fn format_ruler_tick(sec: f64, step: f64) -> String {
    let s = sec.max(0.0);
    if s >= 60.0 {
        let mins = (s / 60.0).floor() as u64;
        let rem = s - (mins as f64) * 60.0;
        format!("{mins}:{rem:04.1}")
    } else if step < 0.1 {
        format!("{s:.2}")
    } else {
        format!("{s:.1}")
    }
}

/// Paints the Audacity-style top time ruler with exact pixel alignment to the track canvas.
pub fn draw_time_ruler(
    ui: &mut egui::Ui,
    zoom: &ZoomInfo,
    playhead: f64,
    panel_width: f32,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    let total_width = ui.available_width();
    let (full_rect, _) = ui.allocate_exact_size(Vec2::new(total_width, 26.0), Sense::hover());
    let ruler_rect = Rect::from_min_max(
        Pos2::new(full_rect.left() + panel_width, full_rect.top()),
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

    let (bg, border, tick_col, text_col) = if light_theme {
        (
            Color32::from_rgb(238, 240, 244),
            Color32::from_rgb(185, 190, 200),
            Color32::from_rgb(90, 96, 110),
            Color32::from_rgb(45, 50, 60),
        )
    } else {
        (
            Color32::from_rgb(30, 32, 38),
            Color32::from_rgb(65, 70, 82),
            Color32::from_rgb(160, 170, 190),
            Color32::from_rgb(195, 205, 220),
        )
    };

    let painter = ui.painter_at(full_rect);
    painter.rect_filled(full_rect, 0.0, bg);
    // Vertical divider separating track control column from timeline ruler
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

    let target_sec = 85.0 / zoom.zoom().max(1e-6);
    let nice_steps = [
        0.005, 0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0,
    ];
    let step = nice_steps
        .iter()
        .copied()
        .find(|&s| s >= target_sec)
        .unwrap_or(60.0);

    let t_start = zoom.hpos.max(0.0);
    let t_end = zoom.position_to_time(ruler_rect.width() as i64, 0);
    let mut t = (t_start / step).floor() * step;
    while t <= t_end {
        let x = ruler_rect.left() + zoom.time_to_position(t, 0) as f32;
        if x >= ruler_rect.left() && x <= ruler_rect.right() {
            painter.line_segment(
                [
                    Pos2::new(x, ruler_rect.bottom() - 8.0),
                    Pos2::new(x, ruler_rect.bottom()),
                ],
                Stroke::new(1.0_f32, tick_col),
            );
            painter.text(
                Pos2::new(x + 3.0, ruler_rect.top() + 5.0),
                egui::Align2::LEFT_TOP,
                format_ruler_tick(t, step),
                egui::FontId::monospace(10.5),
                text_col,
            );
        }
        t += step;
    }

    // Playhead indicator triangle aligned cleanly to ruler_rect.left()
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

/// Renders one `WaveTrack` lane (fixed-width vertical control panel + aligned waveform/spectrogram canvas).
#[allow(clippy::too_many_arguments)]
pub fn draw_track_lane(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    track_idx: usize,
    track: &mut WaveTrack,
    view_mode: &mut TrackViewMode,
    zoom: &ZoomInfo,
    selection: SelectedRegion,
    playhead: f64,
    drag_anchor: &mut Option<f64>,
    spec_cache: &mut HashMap<(usize, usize, u64, u64), TextureHandle>,
    panel_width: f32,
    light_theme: bool,
    events: &mut TimelineEvents,
) {
    let lane_height = if track.num_channels >= 2 {
        156.0
    } else {
        126.0
    };
    let (panel_bg, panel_border, meta_col, btn_idle, canvas_bg) = if light_theme {
        (
            Color32::from_rgb(230, 233, 240),
            Color32::from_rgb(178, 184, 196),
            Color32::from_rgb(80, 86, 100),
            Color32::from_rgb(212, 216, 226),
            Color32::from_rgb(244, 246, 250),
        )
    } else {
        (
            Color32::from_rgb(42, 46, 56),
            Color32::from_rgb(66, 72, 86),
            Color32::from_rgb(165, 175, 190),
            Color32::from_rgb(58, 63, 76),
            Color32::from_rgb(24, 27, 34),
        )
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Left Track Control Panel — strictly fixed `panel_width` with explicit VERTICAL layout!
        ui.allocate_ui_with_layout(
            Vec2::new(panel_width, lane_height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(7.0))
                    .show(ui, |ui| {
                        ui.set_width(panel_width - 16.0);
                        ui.set_height(lane_height - 16.0);

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;

                            ui.horizontal(|ui| {
                                ui.strong(&track.name);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button("X")
                                            .on_hover_text("Remove track")
                                            .clicked()
                                        {
                                            events.remove_track = Some(track_idx);
                                        }
                                    },
                                );
                            });

                            let ch_label = if track.num_channels >= 2 {
                                "Stereo"
                            } else {
                                "Mono"
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{ch_label}, {} Hz · {:.2}s",
                                    track.sample_rate as u32,
                                    track.total_duration()
                                ))
                                .size(10.5)
                                .color(meta_col),
                            );

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let mute_btn = egui::Button::new("Mute").fill(if track.muted {
                                    Color32::from_rgb(205, 70, 70)
                                } else {
                                    btn_idle
                                });
                                if ui.add(mute_btn).clicked() {
                                    track.muted = !track.muted;
                                    events.mix_dirty = true;
                                }
                                let solo_btn = egui::Button::new("Solo").fill(if track.solo {
                                    Color32::from_rgb(65, 145, 225)
                                } else {
                                    btn_idle
                                });
                                if ui.add(solo_btn).clicked() {
                                    track.solo = !track.solo;
                                    events.mix_dirty = true;
                                }
                                let mode_label = match view_mode {
                                    TrackViewMode::Waveform => "Wave",
                                    TrackViewMode::Spectrogram => "Spec",
                                };
                                if ui
                                    .add(egui::Button::new(mode_label).fill(btn_idle))
                                    .on_hover_text("Toggle Waveform / Spectrogram")
                                    .clicked()
                                {
                                    *view_mode = match view_mode {
                                        TrackViewMode::Waveform => TrackViewMode::Spectrogram,
                                        TrackViewMode::Spectrogram => TrackViewMode::Waveform,
                                    };
                                }
                            });

                            ui.spacing_mut().slider_width = panel_width - 96.0;
                            if ui
                                .add(
                                    egui::Slider::new(&mut track.gain, 0.0..=2.0)
                                        .fixed_decimals(2)
                                        .text("Gain"),
                                )
                                .changed()
                            {
                                events.mix_dirty = true;
                            }
                            if ui
                                .add(
                                    egui::Slider::new(&mut track.pan, -1.0..=1.0)
                                        .fixed_decimals(2)
                                        .text("Pan"),
                                )
                                .changed()
                            {
                                events.mix_dirty = true;
                            }
                        });
                    });
            },
        );

        // Right Waveform / Spectrogram Canvas — starts at EXACTLY `panel_width`, matching the ruler!
        let canvas_w = ui.available_width().max(120.0);
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(canvas_w, lane_height), Sense::click_and_drag());

        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);
                *drag_anchor = Some(t);
                events.new_selection = Some((t, t));
            }
        } else if resp.dragged() {
            if let (Some(anchor), Some(pos)) = (*drag_anchor, resp.interact_pointer_pos()) {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);
                events.new_selection = Some((anchor.min(t), anchor.max(t)));
            }
        } else if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = zoom
                    .position_to_time((pos.x - rect.left()) as i64, 0)
                    .max(0.0);
                events.new_selection = Some((t, t));
                events.seek_to = Some(t);
            }
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, canvas_bg);

        let flat = track.render_flat();
        let ch_count = flat.len().max(1);
        let ch_h = rect.height() / (ch_count as f32);

        for (ch_idx, ch_samples) in flat.iter().enumerate() {
            let ch_rect = Rect::from_min_max(
                Pos2::new(rect.left(), rect.top() + (ch_idx as f32) * ch_h),
                Pos2::new(rect.right(), rect.top() + ((ch_idx + 1) as f32) * ch_h),
            );

            match *view_mode {
                TrackViewMode::Waveform => {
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
                    let cols = compute_waveform_columns(
                        ch_samples,
                        track.sample_rate,
                        zoom.hpos,
                        zoom.zoom(),
                        w,
                    );
                    let peak_col = if track.muted {
                        Color32::from_rgb(145, 150, 162)
                    } else {
                        Color32::from_rgb(58, 108, 214)
                    };
                    let rms_col = if track.muted {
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
                        let stroke_color = if col.clipped {
                            Color32::from_rgb(235, 55, 55)
                        } else {
                            peak_col
                        };
                        painter.line_segment(
                            [Pos2::new(px, y_top), Pos2::new(px, y_bot.max(y_top + 1.0))],
                            Stroke::new(1.0_f32, stroke_color),
                        );
                        let rms_h = col.rms.clamp(0.0, 1.0) * half_h;
                        if rms_h > 0.5 {
                            painter.line_segment(
                                [Pos2::new(px, mid_y - rms_h), Pos2::new(px, mid_y + rms_h)],
                                Stroke::new(1.0_f32, rms_col),
                            );
                        }
                    }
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

        // Selection highlight overlay
        if !selection.is_point() {
            let x0 = (rect.left() + zoom.time_to_position(selection.t0(), 0) as f32)
                .clamp(rect.left(), rect.right());
            let x1 = (rect.left() + zoom.time_to_position(selection.t1(), 0) as f32)
                .clamp(rect.left(), rect.right());
            if x1 > x0 {
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom())),
                    0.0,
                    Color32::from_rgba_unmultiplied(80, 145, 240, 58),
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

        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, panel_border));
    });
}

/// Renders the project label track lane aligned with `panel_width`.
pub fn draw_label_track(
    ui: &mut egui::Ui,
    labels: &LabelTrack,
    zoom: &ZoomInfo,
    panel_width: f32,
    light_theme: bool,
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
            Vec2::new(panel_width, 40.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_width(panel_width - 14.0);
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
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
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
    panel_width: f32,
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
            Vec2::new(panel_width, lane_height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, panel_border))
                    .inner_margin(egui::Margin::same(7.0))
                    .show(ui, |ui| {
                        ui.set_width(panel_width - 16.0);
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
        let mid_y = rect.center().y;
        let half_h = rect.height() * 0.44;
        let axis_col = if light_theme {
            Color32::from_rgb(195, 200, 212)
        } else {
            Color32::from_rgb(55, 62, 78)
        };
        painter.line_segment(
            [
                Pos2::new(rect.left(), mid_y),
                Pos2::new(rect.right(), mid_y),
            ],
            Stroke::new(0.8_f32, axis_col),
        );
        let w = (rect.width().round() as usize).clamp(1, 2048);
        let cols = compute_waveform_columns(samples, sample_rate, zoom.hpos, zoom.zoom(), w);
        for (x, col) in cols.iter().enumerate() {
            if col.min == 0.0 && col.max == 0.0 {
                continue;
            }
            let px = rect.left() + (x as f32);
            let y_top = mid_y - col.max.clamp(-1.0, 1.0) * half_h;
            let y_bot = mid_y - col.min.clamp(-1.0, 1.0) * half_h;
            painter.line_segment(
                [Pos2::new(px, y_top), Pos2::new(px, y_bot.max(y_top + 1.0))],
                Stroke::new(1.0_f32, Color32::from_rgb(58, 108, 214)),
            );
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, panel_border));
    });
}
