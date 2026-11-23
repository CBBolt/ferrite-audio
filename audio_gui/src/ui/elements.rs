use std::sync::{Arc, Mutex};

use crate::theme::{app_theme};

pub fn rotary_dial(
    ui: &mut egui::Ui, 
    value: &mut f32, 
    range: std::ops::RangeInclusive<f32>,
    color: Option<egui::Color32>,
) -> egui::Response {
    let desired_size = egui::Vec2::splat(55.0); // Slightly increased size to fit text comfortably
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::drag());
    
    let theme = app_theme(ui.ctx());

    // Change cursor icon to left/right resize on hover
    let mut response = response.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);

    // Handle dragging interaction
    if response.dragged() {
        let delta = response.drag_delta().x;
        let span = *range.end() - *range.start();
        *value = (*value + delta * (span / 200.0)).clamp(*range.start(), *range.end());
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let center = rect.center();
        let radius = rect.width() / 2.0 - 10.0;
        let painter = ui.painter();

        // 1. Draw outer dial circle & track
        painter.circle_filled(center, radius, theme.card_fill);
        painter.circle_stroke(center, radius, egui::Stroke::new(2.0_f32, egui::Color32::from_gray(100)));

        // 2. Calculate indicator line angle (from 135° to 405°)
        let span = *range.end() - *range.start();
        let normalized = if span == 0.0 { 0.0 } else { (*value - *range.start()) / span };
        let angle = std::f32::consts::PI * 0.75 + normalized * std::f32::consts::PI * 1.5;

        // Draw indicator line pointing to current position
        let tip = center + egui::Vec2::new(angle.cos(), angle.sin()) * radius;
     
        let line_color = match color {
            Some(c) => c,
            None => egui::Color32::LIGHT_BLUE,
        };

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
        let min_text = format!("{:.1}", *range.start());
        let max_text = format!("{:.1}", *range.end());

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
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(2.0_f32, border_color));
    }
}