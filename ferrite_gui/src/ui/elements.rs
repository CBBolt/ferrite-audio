use std::sync::{Arc, Mutex};

use crate::theme::app_theme;

fn snap_to_step(raw: f32, start: f32, end: f32, step: f32) -> f32 {
    if step <= 0.0 || !step.is_finite() {
        return raw.clamp(start, end);
    }
    let steps = ((raw - start) / step).round();
    (start + steps * step).clamp(start, end)
}

fn format_dial_value(val: f32) -> String {
    let abs = val.abs();
    if abs >= 1000.0 {
        let k = val / 1000.0;
        let rounded = (k * 10.0).round() / 10.0;
        if (rounded - rounded.round()).abs() < 0.05 {
            format!("{:.0}K", rounded.round())
        } else {
            format!("{:.1}K", rounded)
        }
    } else {
        format!("{:.1}", val)
    }
}

pub fn rotary_dial(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: Option<f32>,
    color: Option<egui::Color32>,
) -> egui::Response {
    let desired_size = egui::Vec2::splat(55.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::drag());

    let theme = app_theme(ui.ctx());
    let mut response = response.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);

    let accum_id = response.id.with("drag_accum");

    // Reset fractional accumulator when a drag starts
    if response.drag_started() {
        ui.data_mut(|d| d.insert_temp(accum_id, *value));
    }

    // Handle dragging interaction
    if response.dragged() {
        let delta = response.drag_delta().x;
        let span = *range.end() - *range.start();
        let raw_delta = delta * (span / 200.0);

        let prev_value = *value;
        let mut accum = ui.data_mut(|d| *d.get_temp_mut_or(accum_id, *value));
        accum = (accum + raw_delta).clamp(*range.start(), *range.end());
        ui.data_mut(|d| d.insert_temp(accum_id, accum));

        let next_value = match step {
            Some(s) if s > 0.0 => snap_to_step(accum, *range.start(), *range.end(), s),
            _ => accum,
        };

        if (next_value - prev_value).abs() > f32::EPSILON {
            *value = next_value;
            response.mark_changed();
        }
    }

    if response.drag_stopped() {
        ui.data_mut(|d| d.remove::<f32>(accum_id));
    }

    if ui.is_rect_visible(rect) {
        let center = rect.center();
        let radius = rect.width() / 2.0 - 10.0;
        let painter = ui.painter();

        // 1. Draw outer dial circle & track
        painter.circle_filled(center, radius, theme.card_fill);
        painter.circle_stroke(
            center,
            radius,
            egui::Stroke::new(2.0_f32, egui::Color32::from_gray(100)),
        );

        // 2. Calculate indicator line angle (from 135° to 405°)
        let span = *range.end() - *range.start();
        let normalized = if span == 0.0 {
            0.0
        } else {
            (*value - *range.start()) / span
        };
        let angle = std::f32::consts::PI * 0.75 + normalized * std::f32::consts::PI * 1.5;

        let tip = center + egui::Vec2::new(angle.cos(), angle.sin()) * radius;
        let line_color = color.unwrap_or(egui::Color32::LIGHT_BLUE);

        painter.line_segment([center, tip], egui::Stroke::new(2.5_f32, line_color));

        // 3. Draw current value in the center
        let val_text = format!("{:.1}", *value);
        let text_pos = center + egui::Vec2::new(0.0, 4.0);
        painter.text(
            text_pos,
            egui::Align2::CENTER_CENTER,
            val_text,
            egui::FontId::proportional(11.0),
            theme.text_primary,
        );

        // 4. Draw Min and Max values at the bottom corners
        let min_text = if range.end().abs() > 1000.0 {
            format_dial_value(*range.start())
        } else {
            format!("{:.1}", *range.start())
        };

        let max_text = if range.end().abs() > 1000.0 {
            format_dial_value(*range.end())
        } else {
            format!("{:.1}", *range.end())
        };

        painter.text(
            rect.left_bottom() + egui::Vec2::new(2.0, -2.0),
            egui::Align2::LEFT_BOTTOM,
            min_text,
            egui::FontId::proportional(9.0),
            egui::Color32::GRAY,
        );

        painter.text(
            rect.right_bottom() + egui::Vec2::new(-2.0, -2.0),
            egui::Align2::RIGHT_BOTTOM,
            max_text,
            egui::FontId::proportional(9.0),
            egui::Color32::GRAY,
        );
    }

    response
}

pub fn audio_meter(
    ui: &mut egui::Ui,
    viz_consumer: &Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    meter_state: &mut (f32, f32), // (active_level, peak_level)
    size: egui::Vec2,
    vertical: bool,
    border_color: egui::Color32,
) {
    let (active_level, peak_level) = meter_state;

    let theme = app_theme(ui.ctx());

    // 1. Drain the ring buffer and compute both RMS and Peak for this frame
    let mut frame_peak = 0.0f32;
    let mut sum_squares = 0.0f32;
    let mut sample_count = 0;

    if let Ok(mut guard) = viz_consumer.try_lock() {
        if let Some(ref mut cons) = *guard {
            while let Some(sample) = cons.pop() {
                let abs_s = sample.abs();
                frame_peak = frame_peak.max(abs_s);
                sum_squares += sample * sample;
                sample_count += 1;
            }
        }
    }

    let frame_rms = if sample_count > 0 {
        (sum_squares / sample_count as f32).sqrt()
    } else {
        0.0
    };

    let target_rms = (frame_rms * 2.0).clamp(0.0, 1.0);
    let target_peak = frame_peak.clamp(0.0, 1.0);

    // 2. Apply ballistics
    if target_rms > *active_level {
        *active_level = target_rms;
    } else {
        *active_level += (target_rms - *active_level) * 0.3;
    }

    if target_peak > *peak_level {
        *peak_level = target_peak;
    } else {
        *peak_level += (target_peak - *peak_level) * 0.15;
    }

    // 3. Allocate layout space and paint
    let (rect, _response) = ui.allocate_exact_size(size, egui::Sense::hover());

    if rect.is_positive() {
        let painter = ui.painter_at(rect);

        // Background track
        painter.rect_filled(rect, 3.0, theme.card_fill);

        let meter_color = if *active_level < 0.25 {
            egui::Color32::from_rgb(46, 204, 113) // Green
        } else if *active_level < 0.707 {
            egui::Color32::from_rgb(241, 196, 15) // Yellow
        } else {
            egui::Color32::from_rgb(231, 76, 60) // Red
        };

        if vertical {
            if *active_level > 0.001 {
                let fill_height = rect.height() * *active_level;
                let mut fill_rect = rect;
                fill_rect.min.y = rect.max.y - fill_height;
                painter.rect_filled(fill_rect, 3.0, meter_color);
            }

            if *peak_level > 0.01 {
                let peak_y = rect.max.y - (rect.height() * *peak_level).min(rect.height());
                painter.line_segment(
                    [egui::pos2(rect.min.x, peak_y), egui::pos2(rect.max.x, peak_y)],
                    egui::Stroke::new(1.5_f32, theme.text_primary),
                );
            }

            let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
            for (_, fraction) in db_ticks {
                let tick_y = rect.max.y - rect.height() * fraction;
                painter.line_segment(
                    [egui::pos2(rect.min.x, tick_y), egui::pos2(rect.min.x + 4.0, tick_y)],
                    egui::Stroke::new(1.0_f32, theme.text_muted),
                );
            }
        } else {
            if *active_level > 0.001 {
                let fill_width = rect.width() * *active_level;
                let mut fill_rect = rect;
                fill_rect.max.x = rect.min.x + fill_width;
                painter.rect_filled(fill_rect, 3.0, meter_color);
            }

            if *peak_level > 0.01 {
                let peak_x = rect.min.x + (rect.width() * *peak_level).min(rect.width());
                painter.line_segment(
                    [egui::pos2(peak_x, rect.min.y), egui::pos2(peak_x, rect.max.y)],
                    egui::Stroke::new(1.5_f32, theme.text_primary),
                );
            }

            let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
            for (_, fraction) in db_ticks {
                let tick_x = rect.min.x + rect.width() * fraction;
                painter.line_segment(
                    [egui::pos2(tick_x, rect.min.y), egui::pos2(tick_x, rect.min.y + 4.0)],
                    egui::Stroke::new(1.0_f32, theme.text_muted),
                );
            }
        }

        // Outer border frame uses the passed-in border_color
        painter.rect_stroke(rect.shrink(1.0), 3.0, egui::Stroke::new(1.5_f32, border_color));
    }
}

#[derive(Clone, Copy)]
pub struct SliderStyle {
    pub accent: egui::Color32,
    pub track_bg: egui::Color32,
    pub thumb_fill: egui::Color32,
    pub frame_fill: egui::Color32,
    pub frame_stroke: egui::Stroke,
    pub frame_rounding: f32,
    pub frame_margin: egui::Margin,
    pub track_height: f32,
    pub thumb_radius: f32,
    pub show_value: bool,
}

impl Default for SliderStyle {
    fn default() -> Self {
        Self {
            accent: egui::Color32::from_rgb(70, 130, 220),
            track_bg: egui::Color32::from_rgb(55, 58, 65),
            thumb_fill: egui::Color32::WHITE,
            frame_fill: egui::Color32::from_rgb(35, 37, 42),
            frame_stroke: egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(65, 68, 76)),
            frame_rounding: 6.0,
            frame_margin: egui::Margin::symmetric(8.0, 6.0),
            track_height: 6.0,
            thumb_radius: 7.0,
            show_value: true,
        }
    }
}

pub fn framed_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut usize,
    range: std::ops::RangeInclusive<usize>,
    style: SliderStyle,
) -> egui::Response {
    let min_val = *range.start();
    let max_val = (*range.end()).max(min_val);
    let span = (max_val - min_val).max(1) as f32;

    let mut slider_response: Option<egui::Response> = None;

    let frame_resp = egui::Frame::default()
        .fill(style.frame_fill)
        .stroke(style.frame_stroke)
        .rounding(style.frame_rounding)
        .inner_margin(style.frame_margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Top row: label on left, numeric value on right
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).small());
                if style.show_value {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(value.to_string())
                                .small()
                                .monospace()
                                .weak(),
                        );
                    });
                }
            });

            ui.add_space(4.0);

            // Track + thumb area
            let desired_height = (style.thumb_radius * 2.0 + 4.0).max(style.track_height + 4.0);
            let width = ui.available_width().max(40.0);
            let (rect, mut resp) =
                ui.allocate_exact_size(egui::vec2(width, desired_height), egui::Sense::click_and_drag());

            let usable_left = rect.left() + style.thumb_radius;
            let usable_right = rect.right() - style.thumb_radius;
            let usable_width = (usable_right - usable_left).max(1.0);

            if resp.dragged() || resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let t = ((pos.x - usable_left) / usable_width).clamp(0.0, 1.0);
                    let raw = min_val as f32 + t * span;
                    let next = (raw.round() as usize).clamp(min_val, max_val);
                    if *value != next {
                        *value = next;
                        resp.mark_changed();
                    }
                }
            }

            if ui.is_rect_visible(rect) {
                let clamped = (*value).clamp(min_val, max_val);
                let t = (clamped - min_val) as f32 / span;
                let thumb_x = usable_left + t * usable_width;
                let center_y = rect.center().y;

                let track_rect = egui::Rect::from_min_max(
                    egui::pos2(usable_left, center_y - style.track_height * 0.5),
                    egui::pos2(usable_right, center_y + style.track_height * 0.5),
                );
                let fill_rect = egui::Rect::from_min_max(
                    track_rect.min,
                    egui::pos2(thumb_x, track_rect.max.y),
                );

                let painter = ui.painter();
                painter.rect_filled(track_rect, style.track_height * 0.5, style.track_bg);
                painter.rect_filled(fill_rect, style.track_height * 0.5, style.accent);

                let radius = if resp.dragged() || resp.hovered() {
                    style.thumb_radius + 1.0
                } else {
                    style.thumb_radius
                };
                painter.circle_filled(egui::pos2(thumb_x, center_y), radius, style.thumb_fill);
                painter.circle_stroke(
                    egui::pos2(thumb_x, center_y),
                    radius,
                    egui::Stroke::new(1.5_f32, style.accent),
                );
            }

            slider_response = Some(resp);
        });

    let mut combined = slider_response.unwrap_or(frame_resp.response);
    if combined.changed() {
        combined.mark_changed();
    }
    combined
}
