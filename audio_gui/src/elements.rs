use std::sync::{Arc, Mutex};
use ringbuf::{HeapConsumer};

pub fn rotary_dial(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Response {
    let desired_size = egui::Vec2::splat(55.0); // Slightly increased size to fit text comfortably
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::drag());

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
        painter.circle_filled(center, radius, egui::Color32::from_gray(40));
        painter.circle_stroke(center, radius, egui::Stroke::new(2.0, egui::Color32::from_gray(100)));

        // 2. Calculate indicator line angle (from 135° to 405°)
        let span = *range.end() - *range.start();
        let normalized = if span == 0.0 { 0.0 } else { (*value - *range.start()) / span };
        let angle = std::f32::consts::PI * 0.75 + normalized * std::f32::consts::PI * 1.5;

        // Draw indicator line pointing to current position
        let tip = center + egui::Vec2::new(angle.cos(), angle.sin()) * radius;
        painter.line_segment([center, tip], egui::Stroke::new(2.5, egui::Color32::LIGHT_BLUE));

        // 3. Draw current value in the center
        let val_text = format!("{:.1}", *value);
        let text_pos = center + egui::Vec2::new(0.0, 4.0);
        painter.text(
            text_pos,
            egui::Align2::CENTER_CENTER,
            val_text,
            egui::FontId::proportional(11.0),
            egui::Color32::WHITE,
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

pub struct EffectParam<'a> {
    pub name: &'a str,
    pub value: &'a mut f32,
    pub range: std::ops::RangeInclusive<f32>,
}

/// Renders a rounded effect card with a title, a row of dials, and an action button.
/// Returns true if the "Add to Chain" button was clicked.
pub fn effect_card(
    ui: &mut egui::Ui,
    title: &str,
    params: &mut [EffectParam<'_>],
    button_text: &str,
) -> bool {
    let mut clicked = false;

    // Create a styled rounded box frame
    egui::Frame::group(ui.style())
        .rounding(8.0)
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(60)))
        .fill(ui.visuals().faint_bg_color)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.strong(title);
                ui.add_space(8.0);

                // Lay out all parameter dials horizontally inside the card
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    for param in params {
                        ui.vertical(|ui| {
                            ui.label(param.name);
                            ui.add_space(2.0);
                            rotary_dial(ui, param.value, param.range.clone());
                        });
                    }
                });

                ui.add_space(10.0);
                if ui.button(button_text).clicked() {
                    clicked = true;
                }
                ui.add_space(4.0);
            });
        });

    clicked
}

pub fn audio_meter(
    ui: &mut egui::Ui,
    viz_consumer: &Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    meter_state: &mut (f32, f32), // (active_level, peak_level)
    size: egui::Vec2,
) {
    let (active_level, peak_level) = meter_state;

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

    let target_rms = (frame_rms * 2.0).clamp(0.0, 1.0); // Boost RMS slightly for visual weight
    let target_peak = frame_peak.clamp(0.0, 1.0);

    // 2. Apply ballistics (Active body decays smoothly; Peak hangs briefly then falls)
    if target_rms > *active_level {
        *active_level = target_rms; // Instant attack for active sound
    } else {
        *active_level += (target_rms - *active_level) * 0.3; // Smooth decay for body
    }

    if target_peak > *peak_level {
        *peak_level = target_peak; // Instant snap to new peaks
    } else {
        *peak_level += (target_peak - *peak_level) * 0.15; // Slower, floating decay for peaks
    }

    // 3. Allocate layout space and paint
    let (rect, _response) = ui.allocate_exact_size(size, egui::Sense::hover());

    if rect.is_positive() {
        let painter = ui.painter_at(rect);

        // Background track (Dark console charcoal)
        painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(25, 25, 30));

        // Draw the Solid Active Audio Body (RMS Fill)
        if *active_level > 0.001 {
            let fill_width = rect.width() * *active_level;
            let mut fill_rect = rect;
            fill_rect.max.x = rect.min.x + fill_width;

            let color = if *active_level < 0.25 {
                egui::Color32::from_rgb(46, 204, 113) // Green
            } else if *active_level < 0.707 {
                egui::Color32::from_rgb(241, 196, 15) // Yellow
            } else {
                egui::Color32::from_rgb(231, 76, 60)  // Red
            };

            painter.rect_filled(fill_rect, 3.0, color);
        }

        // Draw the Crisp Peak Indicator Line (Floating ahead of or at the edge of the fill)
        if *peak_level > 0.01 {
            let peak_x = rect.min.x + (rect.width() * *peak_level).min(rect.width());
            let top_pt = egui::pos2(peak_x, rect.min.y);
            let bot_pt = egui::pos2(peak_x, rect.max.y);

            painter.line_segment(
                [top_pt, bot_pt],
                egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 255, 255)) // Bright white peak marker
            );
        }

        // Studio dB Tick Marks (-20dB, -12dB, -6dB, -3dB, 0dB)
        let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
        for (_, fraction) in db_ticks {
            let tick_x = rect.min.x + rect.width() * fraction;
            painter.line_segment(
                [egui::pos2(tick_x, rect.min.y), egui::pos2(tick_x, rect.min.y + 4.0)],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 100))
            );
        }

        // Outer border frame
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 60, 70)));
    }
}