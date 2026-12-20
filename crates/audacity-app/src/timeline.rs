//! Interactive multi-track timeline renderer: time ruler, waveforms, spectrograms, selection & labels.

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

/// Formats seconds into `MM:SS.ms`.
pub fn format_timecode(sec: f64) -> String {
    let s = sec.max(0.0);
    let mins = (s / 60.0).floor() as u64;
    let rem = s - (mins as f64) * 60.0;
    format!("{mins:02}:{rem:05.2}")
}

/// Paints the top time ruler with dynamic ticks and click-to-seek behavior.
pub fn draw_time_ruler(
    ui: &mut egui::Ui,
    zoom: &ZoomInfo,
    playhead: f64,
    panel_width: f32,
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

    let painter = ui.painter_at(full_rect);
    painter.rect_filled(full_rect, 0.0, Color32::from_rgb(30, 32, 38));
    painter.line_segment(
        [
            Pos2::new(full_rect.left(), full_rect.bottom()),
            Pos2::new(full_rect.right(), full_rect.bottom()),
        ],
        Stroke::new(1.0_f32, Color32::from_rgb(65, 70, 82)),
    );

    // Choose a readable major tick step based on current zoom
    let target_sec = 90.0 / zoom.zoom().max(1e-6);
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
                Stroke::new(1.0_f32, Color32::from_rgb(160, 170, 190)),
            );
            painter.text(
                Pos2::new(x + 3.0, ruler_rect.top() + 4.0),
                egui::Align2::LEFT_TOP,
                format_timecode(t),
                egui::FontId::monospace(10.5),
                Color32::from_rgb(190, 200, 215),
            );
        }
        t += step;
    }

    // Playhead triangle
    let ph_x = ruler_rect.left() + zoom.time_to_position(playhead, 0) as f32;
    if ph_x >= ruler_rect.left() && ph_x <= ruler_rect.right() {
        painter.circle_filled(
            Pos2::new(ph_x, ruler_rect.bottom() - 5.0),
            4.5,
            Color32::from_rgb(80, 220, 120),
        );
    }
}

/// Renders one `WaveTrack` lane (left control panel + right waveform/spectrogram canvas).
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
    events: &mut TimelineEvents,
) {
    let lane_height = if track.num_channels >= 2 {
        150.0
    } else {
        112.0
    };
    ui.horizontal(|ui| {
        // Left Track Control Panel
        egui::Frame::none()
            .fill(Color32::from_rgb(38, 41, 49))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(58, 62, 74)))
            .inner_margin(egui::Margin::same(6.0))
            .show(ui, |ui| {
                ui.set_width(panel_width - 14.0);
                ui.set_min_height(lane_height - 14.0);

                ui.horizontal(|ui| {
                    ui.strong(&track.name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("X").on_hover_text("Remove track").clicked() {
                            events.remove_track = Some(track_idx);
                        }
                    });
                });
                let ch_label = if track.num_channels >= 2 {
                    "Stereo"
                } else {
                    "Mono"
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{ch_label}, {} Hz, {:.2}s",
                        track.sample_rate as u32,
                        track.total_duration()
                    ))
                    .size(10.5)
                    .color(Color32::from_rgb(165, 175, 190)),
                );

                ui.horizontal(|ui| {
                    let mute_btn = egui::Button::new("Mute").fill(if track.muted {
                        Color32::from_rgb(190, 65, 65)
                    } else {
                        Color32::from_rgb(55, 60, 72)
                    });
                    if ui.add(mute_btn).clicked() {
                        track.muted = !track.muted;
                        events.mix_dirty = true;
                    }
                    let solo_btn = egui::Button::new("Solo").fill(if track.solo {
                        Color32::from_rgb(60, 140, 210)
                    } else {
                        Color32::from_rgb(55, 60, 72)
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
                        .small_button(mode_label)
                        .on_hover_text("Toggle Waveform / Spectrogram")
                        .clicked()
                    {
                        *view_mode = match view_mode {
                            TrackViewMode::Waveform => TrackViewMode::Spectrogram,
                            TrackViewMode::Spectrogram => TrackViewMode::Waveform,
                        };
                    }
                });

                if ui
                    .add(egui::Slider::new(&mut track.gain, 0.0..=2.0).text("Gain"))
                    .changed()
                {
                    events.mix_dirty = true;
                }
                if ui
                    .add(egui::Slider::new(&mut track.pan, -1.0..=1.0).text("Pan"))
                    .changed()
                {
                    events.mix_dirty = true;
                }
            });

        // Right Waveform / Spectrogram Canvas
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
        painter.rect_filled(rect, 2.0, Color32::from_rgb(22, 24, 30));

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
                    let half_h = ch_rect.height() * 0.45;
                    painter.line_segment(
                        [
                            Pos2::new(ch_rect.left(), mid_y),
                            Pos2::new(ch_rect.right(), mid_y),
                        ],
                        Stroke::new(0.8_f32, Color32::from_rgb(55, 62, 78)),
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
                        Color32::from_rgb(95, 102, 118)
                    } else {
                        Color32::from_rgb(76, 138, 240)
                    };
                    let rms_col = if track.muted {
                        Color32::from_rgb(125, 132, 148)
                    } else {
                        Color32::from_rgb(138, 192, 255)
                    };

                    for (x, col) in cols.iter().enumerate() {
                        if col.min == 0.0 && col.max == 0.0 && col.rms == 0.0 {
                            continue;
                        }
                        let px = ch_rect.left() + (x as f32);
                        let y_top = mid_y - col.max.clamp(-1.0, 1.0) * half_h;
                        let y_bot = mid_y - col.min.clamp(-1.0, 1.0) * half_h;
                        let stroke_color = if col.clipped {
                            Color32::from_rgb(245, 70, 70)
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
                    Color32::from_rgba_unmultiplied(110, 180, 255, 55),
                );
            }
        }

        // Live playhead cursor
        let ph_x = rect.left() + zoom.time_to_position(playhead, 0) as f32;
        if ph_x >= rect.left() && ph_x <= rect.right() {
            painter.line_segment(
                [Pos2::new(ph_x, rect.top()), Pos2::new(ph_x, rect.bottom())],
                Stroke::new(1.5_f32, Color32::from_rgb(80, 230, 120)),
            );
        }

        painter.rect_stroke(
            rect,
            2.0,
            Stroke::new(1.0_f32, Color32::from_rgb(58, 62, 74)),
        );
    });
}

/// Renders the project label track lane below audio tracks.
pub fn draw_label_track(ui: &mut egui::Ui, labels: &LabelTrack, zoom: &ZoomInfo, panel_width: f32) {
    if labels.labels.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        egui::Frame::none()
            .fill(Color32::from_rgb(35, 38, 46))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(58, 62, 74)))
            .inner_margin(egui::Margin::same(6.0))
            .show(ui, |ui| {
                ui.set_width(panel_width - 14.0);
                ui.set_min_height(30.0);
                ui.label(
                    egui::RichText::new(format!("{} ({})", labels.name, labels.labels.len()))
                        .size(11.0),
                );
            });

        let w = ui.available_width().max(120.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, Color32::from_rgb(26, 28, 35));
        for lbl in &labels.labels {
            let x0 = (rect.left() + zoom.time_to_position(lbl.t0, 0) as f32)
                .clamp(rect.left(), rect.right());
            let x1 = (rect.left() + zoom.time_to_position(lbl.t1, 0) as f32)
                .clamp(x0 + 6.0, rect.right());
            let tag_rect = Rect::from_min_max(
                Pos2::new(x0, rect.top() + 8.0),
                Pos2::new(x1.max(x0 + 64.0).min(rect.right()), rect.bottom() - 8.0),
            );
            painter.rect_filled(tag_rect, 3.0, Color32::from_rgb(68, 92, 140));
            painter.text(
                Pos2::new(tag_rect.left() + 4.0, tag_rect.center().y),
                egui::Align2::LEFT_CENTER,
                &lbl.title,
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
        painter.rect_stroke(
            rect,
            2.0,
            Stroke::new(1.0_f32, Color32::from_rgb(58, 62, 74)),
        );
    });
}
