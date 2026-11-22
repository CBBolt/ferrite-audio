use std::sync::{Arc, Mutex};
use ringbuf::{HeapConsumer};
use audio_core::{ChannelSlot, ChannelStrip, GainEffect, LimiterEffect, LowPassFilter, HighPassFilter,
    DcOffsetRemover, DelayEffect, VarispeedEffect, RingModulator, DistortionEffect,
    BitcrusherEffect, TremoloEffect, EffectConfigState, EffectTypeSelection, AudioEffect,
};

use crate::theme::{app_theme};
use crate::ui::{PopoutConfig, render_popout, horizontal_line, vertical_line, icon_button, icon_toggle_button};

fn render_color_picker_popup(
    ui: &mut egui::Ui,
    index: usize,
    accent_color: &mut egui::Color32,
) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(4.0, 18.0),
        egui::Sense::click(),
    );

    ui.painter().rect_filled(rect, 2.0, *accent_color);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.clone().on_hover_text("Change Channel Color");

    let config = PopoutConfig {
        width: Some(110.0),
        ..Default::default()
    };

    render_popout(ui, ("color_popup", index), &response, config, |popup_ui| {
        popup_ui.add_space(4.0);
        egui::color_picker::color_picker_color32(
            popup_ui,
            accent_color,
            egui::color_picker::Alpha::Opaque,
        );
        popup_ui.add_space(4.0);
    });
}

pub fn rotary_dial(
    ui: &mut egui::Ui, 
    value: &mut f32, 
    range: std::ops::RangeInclusive<f32>,
    color: Option<egui::Color32>,
) -> egui::Response {
    let desired_size = egui::Vec2::splat(55.0); // Slightly increased size to fit text comfortably
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::drag());
    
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
        painter.circle_stroke(center, radius, egui::Stroke::new(2.0, egui::Color32::from_gray(100)));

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

        painter.line_segment([center, tip], egui::Stroke::new(2.5, line_color));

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
                    egui::Stroke::new(1.5, theme.text_primary),
                );
            }

            let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
            for (_, fraction) in db_ticks {
                let tick_y = rect.max.y - rect.height() * fraction;
                painter.line_segment(
                    [egui::pos2(rect.min.x, tick_y), egui::pos2(rect.min.x + 4.0, tick_y)],
                    egui::Stroke::new(1.0, theme.text_muted),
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
                    egui::Stroke::new(1.5, theme.text_primary),
                );
            }

            let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
            for (_, fraction) in db_ticks {
                let tick_x = rect.min.x + rect.width() * fraction;
                painter.line_segment(
                    [egui::pos2(tick_x, rect.min.y), egui::pos2(tick_x, rect.min.y + 4.0)],
                    egui::Stroke::new(1.0, theme.text_muted),
                );
            }
        }

        // Outer border frame uses the passed-in border_color
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(2.0, border_color));
    }
}

// Define a reusable struct or just a clean function signature
pub fn channel_strip_ui<FStop, FStart, FEnable, FDisable>(
    ui: &mut egui::Ui,
    name: &mut String,                 // Changed from &str to &mut String
    accent_color: &mut egui::Color32,  // Changed to a mutable reference
    index: usize,
    config: &mut EffectConfigState,
    slot: &ChannelSlot,
    meter_level: &mut (f32, f32),
    is_aux: bool,
    input_devices: Option<Vec<String>>,
    mut on_stop: FStop,           
    mut on_start: FStart,
    mut on_enable: FEnable,
    mut on_disable: FDisable,
) where
    FStop: FnMut(),
    FStart: FnMut(String),
    FEnable: FnMut(),
    FDisable: FnMut(),
{
    let theme = app_theme(ui.ctx());

    // Custom Frame styling for the card
    egui::Frame::default()
        .fill(theme.card_fill) // Zinc 900
        .rounding(8.0)
        .stroke(egui::Stroke::new(2.5, *accent_color)) // Zinc 700
        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
        .shadow(egui::Shadow {
            offset: egui::vec2(0.0, 4.0),
            blur: 8.0,
            spread: 0.0,
            color: egui::Color32::from_black_alpha(100),
        })
        .show(ui, |ui| {
            // Fix the width of each channel strip card
            ui.set_width(150.0);
            ui.set_height(275.0);
            
            let is_active = slot.strip.is_enabled();
            let has_stream = slot.stream.is_some();

            ui.vertical(|ui| {
                // 1. Header with interactive accent strip and text input
                ui.horizontal(|ui| {
                    render_color_picker_popup(ui, index, accent_color);

                    ui.add_space(4.0);

                    let image_asset = if is_aux {
                        if has_stream {
                            egui::Image::new(egui::include_image!("../assets/speaker.svg"))
                        } else {
                            egui::Image::new(egui::include_image!("../assets/speaker-none.svg"))
                        }
                    } else {
                        egui::Image::new(egui::include_image!("../assets/microphone.svg"))
                    };

                    if is_aux {
                        let response = icon_button(ui, 
                            image_asset, 
                            egui::vec2(20.0, 20.0), 
                            4.0,
                            0.0,
                             Some(*accent_color)
                        );

                        // Optional: Add a helpful tooltip showing the effect name on hover
                        let response = response.on_hover_text("Change Device");

                        // Notice `set_min_width(110.0)` so multi-slider popouts (like Delay) can expand
                        let config = PopoutConfig {
                            width: None,
                            ..Default::default()
                        };

                        render_popout(ui, ("device_popup", index), &response, config, |popup_ui| {
                            popup_ui.set_min_width(110.0);
                            popup_ui.add_space(4.0);

                            if let Some(devices) = &input_devices {
                                let (active_name, has_stream) = {
                                    let name_guard = slot.strip.name.lock().unwrap();
                                    (name_guard.as_ref().trim().to_string(), slot.stream.is_some())
                                };

                                let mut pending_start: Option<String> = None;
                                let mut pending_stop = false;

                                // Optional header showing active device & Stop button
                                popup_ui.horizontal(|ui| {
                                    let status_text = if has_stream {
                                        if active_name.is_empty() {
                                            "Active Device".to_string()
                                        } else {
                                            active_name.clone()
                                        }
                                    } else {
                                        "No Device...".to_string()
                                    };

                                    ui.label(
                                        egui::RichText::new(status_text)
                                            .size(12.0)
                                            .strong()
                                            .color(theme.text_primary),
                                    );

                                    if has_stream {
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let stop_icon =
                                                egui::Image::new(egui::include_image!("../assets/stop.svg"));
                                            let stop_resp =
                                                icon_button(ui, stop_icon, egui::vec2(24.0, 24.0), 4.0, 6.0, None);
                                            stop_resp.clone().on_hover_text("Stop Channel");
                                            if stop_resp.clicked() {
                                                pending_stop = true;
                                            }
                                        });
                                    }
                                });

                                popup_ui.separator();

                                egui::ScrollArea::vertical()
                                    .max_height(200.0)
                                    .show(popup_ui, |scroll_ui| {
                                        if devices.is_empty() {
                                            let row_size = egui::vec2(scroll_ui.available_width(), 26.0);
                                            let (rect, _) =
                                                scroll_ui.allocate_exact_size(row_size, egui::Sense::hover());
                                            scroll_ui.painter().text(
                                                rect.left_center() + egui::vec2(10.0, 0.0),
                                                egui::Align2::LEFT_CENTER,
                                                "No input devices found",
                                                egui::FontId::proportional(13.0),
                                                theme.text_muted,
                                            );
                                        } else {
                                            for dev in devices {
                                                let row_size = egui::vec2(scroll_ui.available_width(), 26.0);
                                                let (rect, row_resp) =
                                                    scroll_ui.allocate_exact_size(row_size, egui::Sense::click());
                                                let row_resp = row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                                                let is_hovered = row_resp.hovered();
                                                let is_selected = has_stream && dev.trim() == active_name;

                                                let (fill_color, text_color) = if is_hovered {
                                                    (
                                                        theme.row_hover_fill, // Zinc 700 hover fill
                                                        theme.text_primary,
                                                    )
                                                } else if is_selected {
                                                    (
                                                        theme.row_selected_fill, // Zinc 800 selected fill
                                                        theme.text_primary,
                                                    )
                                                } else {
                                                    (
                                                        egui::Color32::TRANSPARENT,
                                                        theme.text_muted, // Zinc 400 default text
                                                    )
                                                };

                                                scroll_ui.painter().rect_filled(rect, 6.0, fill_color);

                                                scroll_ui.painter().text(
                                                    rect.left_center() + egui::vec2(10.0, 0.0),
                                                    egui::Align2::LEFT_CENTER,
                                                    dev,
                                                    egui::FontId::proportional(13.0),
                                                    text_color,
                                                );

                                                if row_resp.clicked() {
                                                    pending_start = Some(dev.to_string());
                                                    scroll_ui.ctx().memory_mut(|mem| mem.close_popup());
                                                }
                                            }
                                        }
                                    });

                                if pending_stop {
                                    on_stop();
                                }
                                if let Some(dev_name) = pending_start {
                                    on_start(dev_name);
                                }
                            }
                        });
                    } else {
                        let tinted_image = image_asset
                            .tint(*accent_color)
                            .max_size(egui::vec2(16.0, 16.0));

                        ui.add(tinted_image);
                    }                

                    ui.add_space(4.0);

                    // Safe text input for channel name
                    ui.add(
                        egui::TextEdit::singleline(name)
                            .desired_width(40.0)
                            .frame(false)
                    );
                    
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_aux {
                            ui.horizontal(|ui| {
                                let circle_icon = egui::Image::new(egui::include_image!("../assets/circle.svg"));

                                let color = if is_active { egui::Color32::from_rgb(52, 235, 91) } else { egui::Color32::from_rgb(239, 68, 68) };

                                let response = icon_button(ui, circle_icon, egui::vec2(20.0, 20.0), 4.0, 3.0, Some(color));

                                let hover_text = if is_active { "Disable Channel" } else { "Enable Channel" };

                                response.clone().on_hover_text(hover_text);

                                if response.clicked() {
                                    if is_active {
                                        on_disable();
                                    } else {
                                        on_enable();
                                    }
                                }

                                if has_stream {
                                    let stop_icon = egui::Image::new(egui::include_image!("../assets/stop.svg"));
                                    let stop_resp = icon_button(ui, stop_icon, egui::vec2(20.0, 20.0), 4.0, 3.0, None);
                                    stop_resp.clone().on_hover_text("Stop Channel");
                                    if stop_resp.clicked() {
                                        on_stop();
                                    }
                                }
                            });
                        }
                    });
                });

                if is_active {
                    ui.add_space(4.0);
                    
                    horizontal_line(ui, *accent_color, 2.0, None, 1.0);

                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        let strip = &slot.strip;
                        effect_rack_ui(ui, index, accent_color, strip, config);

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {

                            ui.add_space(10.0);

                            let viz_consumer = &slot.viz_consumer;
                            audio_meter(
                                ui, 
                                &viz_consumer, 
                                meter_level, 
                                egui::vec2(20.0, 120.0),
                                true,
                                *accent_color
                            );
                        });

                    });

                    ui.add_space(8.0);
                    horizontal_line(ui, *accent_color, 2.0, None, 1.0);
                    ui.add_space(4.0);

                    // 2. Mute / Solo Toggle Buttons
                    ui.horizontal(|ui| {

                        // 3. Vertical Volume Fader
                        let mut strip_vol = slot.strip.volume.load(std::sync::atomic::Ordering::Relaxed);
                                                
                        if rotary_dial(ui, &mut strip_vol, 0.0..=2.0, Some(*accent_color)).changed() {
                            slot.strip.volume.store(strip_vol, std::sync::atomic::Ordering::Relaxed);
                        }

                        let mut muted = slot.strip.muted.load(std::sync::atomic::Ordering::Relaxed);

                        let mute_off = egui::Image::new(egui::include_image!("../assets/speaker-sound.svg"));
                        let mute_on  = Some(egui::Image::new(egui::include_image!("../assets/speaker-mute.svg")));

                        let response = icon_toggle_button(
                            ui,
                            &mut muted,
                            mute_off,
                            mute_on,
                            egui::vec2(24.0, 24.0),
                            4.0,
                            4.0,
                            None,
                            Some(egui::Color32::from_rgb(239, 68, 68)),
                            None
                        );

                        // Optional tooltip: Check if a tooltip message should be displayed on hover
                        let tooltip_text = if muted { "Unmute Microphone" } else { "Mute Microphone" };
                        response.clone().on_hover_text(tooltip_text);

                        if response.clicked() {
                            slot.strip.muted.store(muted, std::sync::atomic::Ordering::Relaxed);
                        }

                        vertical_line(ui, *accent_color, 2.0, None, 1.0);                    

                        ui.vertical(|ui| {
                            let mut send_master = slot.strip.send_to_master.load(std::sync::atomic::Ordering::Relaxed);

                            let master_image = egui::Image::new(egui::include_image!("../assets/out.svg"));

                            let response = icon_toggle_button(
                                ui,
                                &mut send_master,
                                master_image,
                                None,
                                egui::vec2(24.0, 24.0),
                                4.0,
                                4.0,
                                None,
                                Some(*accent_color),
                                Some(true),
                            );

                            response.clone().on_hover_text("Send to Master");

                            if response.clicked() {
                                slot.strip.set_send_to_master(send_master);
                            }

                            ui.add_space(10.0);

                            let mut send_monitor = slot.strip.send_to_monitor.load(std::sync::atomic::Ordering::Relaxed);

                            let monitor_image = egui::Image::new(egui::include_image!("../assets/headphone.svg"));

                            let response = icon_toggle_button(
                                ui,
                                &mut send_monitor,
                                monitor_image,
                                None,
                                egui::vec2(24.0, 24.0),
                                4.0,
                                4.0,
                                None,
                                Some(*accent_color),
                                Some(true),
                            );

                            response.clone().on_hover_text("Send to Monitor");

                            if response.clicked() {
                                slot.strip.set_send_to_monitor(send_monitor);
                            }
                        });
                    });
                } else {
                    let remaining_height = ui.available_height();
                    let label_height = ui.text_style_height(&egui::TextStyle::Body);
                    let top_pad = ((remaining_height - label_height) * 0.5).max(0.0);

                    ui.add_space(top_pad);
                    ui.vertical_centered(|ui| {
                        ui.label("Channel Inactive");
                    });
                }
            });
        });
}

fn get_effect_icon_path(effect_name: &str) -> &'static str {
    match effect_name.to_lowercase().as_str() {
        "gain" => "../assets/effects/gain.svg",
        "limiter" => "../assets/effects/limiter.svg",
        "delay" => "../assets/effects/delay.svg",
        "lowpass" => "../assets/effects/lowpass.svg",
        "highpass" => "../assets/effects/highpass.svg",
        "dc offset" | "dc" => "../assets/effects/dc.svg",
        "varispeed" => "../assets/effects/varispeed.svg",
        "ringmod" | "ring mod" => "../assets/effects/ringmod.svg",
        "bitcrusher" => "../assets/effects/bitcrusher.svg",
        "tremolo" => "../assets/effects/tremolo.svg",
        "distortion" => "../assets/effects/distortion.svg",
        _ => "../assets/effects/default_effect.svg", // Fallback icon if needed
    }
}

pub fn effect_rack_ui(
    ui: &mut egui::Ui,
    index: usize,
    accent_color: &mut egui::Color32,
    strip: &ChannelStrip,
    config: &mut EffectConfigState,
) {
    egui::Frame::none() // or egui::Frame::group(ui.style()) for theme-aware styling
        .rounding(8.0) // Adjust the corner radius as needed
        .stroke(egui::Stroke::new(1.0, *accent_color)) // Border color and width
        .inner_margin(8.0) // Optional: padding inside the border
        .show(ui, |ui| {
            ui.set_width(0.0);
            ui.set_height(120.0);

            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("FX")
                        .size(9.0)
                        .strong()
                        .color(egui::Color32::from_rgb(113, 113, 122))
                );
                
                ui.add_space(2.0);

                // Enumerate actions we want to perform after the UI loop drops its locks
                enum RackAction {
                    Add(Box<dyn AudioEffect>),
                    Remove(usize),
                    Clear,
                }
                let mut pending_action: Option<RackAction> = None;

                // 1. Render Scroll Area & UI controls (Lock is strictly scoped inside here)
                egui::ScrollArea::vertical()
                    .max_height(75.0)
                    .id_salt(format!("effect_rack_scroll_{}", index))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            // Safely scope the lock so it drops immediately after iteration
                            if let Ok(mut fx_list) = strip.effects.lock() {
                                for (fx_idx, effect) in fx_list.iter_mut().enumerate() {
                                    let popup_id = ui.make_persistent_id(format!("fx_popup_{}_{}", index, fx_idx));
                                    
                                    ui.horizontal(|ui| {
                                        let icon_path = get_effect_icon_path(effect.name());

                                        // 2. Create the image dynamically (using a match or hardcoded paths per branch if include_image! requires static literals)
                                        // Note: Since egui::include_image! requires a static string literal, you can match directly:
                                        let effect_image = match icon_path {
                                            "../assets/effects/gain.svg" => egui::Image::new(egui::include_image!("../assets/effects/gain.svg")),
                                            "../assets/effects/limiter.svg" => egui::Image::new(egui::include_image!("../assets/effects/limiter.svg")),
                                            "../assets/effects/delay.svg" => egui::Image::new(egui::include_image!("../assets/effects/delay.svg")),
                                            "../assets/effects/lowpass.svg" => egui::Image::new(egui::include_image!("../assets/effects/lowpass.svg")),
                                            "../assets/effects/highpass.svg" => egui::Image::new(egui::include_image!("../assets/effects/highpass.svg")),
                                            "../assets/effects/dc.svg" => egui::Image::new(egui::include_image!("../assets/effects/dc.svg")),
                                            "../assets/effects/varispeed.svg" => egui::Image::new(egui::include_image!("../assets/effects/varispeed.svg")),
                                            "../assets/effects/ringmod.svg" => egui::Image::new(egui::include_image!("../assets/effects/ringmod.svg")),
                                            "../assets/effects/bitcrusher.svg" => egui::Image::new(egui::include_image!("../assets/effects/bitcrusher.svg")),
                                            "../assets/effects/tremolo.svg" => egui::Image::new(egui::include_image!("../assets/effects/tremolo.svg")),
                                            "../assets/effects/distortion.svg" => egui::Image::new(egui::include_image!("../assets/effects/distortion.svg")),
                                            _ => egui::Image::new(egui::include_image!("../assets/effects/default_effect.svg")),
                                        };

                                        // 3. Render your reusable icon button in place of the text badge!
                                        let response = icon_button(ui, effect_image, egui::vec2(18.0, 18.0), 4.0, 4.0, Some(*accent_color));

                                        // Optional: Add a helpful tooltip showing the effect name on hover
                                        let response = response.on_hover_text(effect.name());

                                        // Notice `set_min_width(110.0)` so multi-slider popouts (like Delay) can expand
                                        let config = PopoutConfig {
                                            width: None,
                                            ..Default::default()
                                        };

                                        render_popout(ui, ("fx_popup", index, fx_idx), &response, config, |popup_ui| {
                                            popup_ui.set_min_width(110.0);
                                            popup_ui.add_space(4.0);

                                            // --- RENDER CONTROLS ---
                                            if let Some(gain_fx) = effect.as_any_mut().downcast_mut::<GainEffect>() {
                                                popup_ui.add(egui::Slider::new(&mut gain_fx.gain, 0.0..=4.0).text("Gain"));
                                            } else if let Some(delay_fx) = effect.as_any_mut().downcast_mut::<DelayEffect>() {
                                                popup_ui.add(egui::Slider::new(&mut delay_fx.delay_ms, 10.0..=2000.0).text("Time (ms)"));
                                                popup_ui.add(egui::Slider::new(&mut delay_fx.feedback, 0.0..=0.95).text("Feedback"));
                                                popup_ui.add(egui::Slider::new(&mut delay_fx.mix, 0.0..=1.0).text("Mix"));
                                            } else if let Some(limiter_fx) = effect.as_any_mut().downcast_mut::<LimiterEffect>() {
                                                popup_ui.add(egui::Slider::new(&mut limiter_fx.threshold, 0.1..=1.0).text("Threshold"));
                                            }
                                            // Add other effect downcasts here...

                                            popup_ui.add_space(4.0);

                                            if popup_ui.small_button("❌").clicked() {
                                                pending_action = Some(RackAction::Remove(fx_idx));
                                            }
                                        });

                                        ui.add_space(10.0);
                                        
                                    });

                                    ui.add_space(4.0);
                                }
                            }
                        });
                    });

                ui.add_space(4.0);

                ui.with_layout(egui::Layout::left_to_right(egui::Align::BOTTOM), |ui| {                    
                    let plus_icon = egui::Image::new(egui::include_image!("../assets/plus.svg"));
                    
                    let trigger_response = icon_button(ui, plus_icon, egui::vec2(24.0, 24.0), 4.0, 4.0, None);

                    trigger_response.clone().on_hover_text("Add Effect");

                    let config_popout = PopoutConfig {
                        width: Some(170.0),
                        ..Default::default()
                    };

                    render_popout(
                        ui,
                        ("add_fx_popout", index),
                        &trigger_response,
                        config_popout,
                        |popup_ui| {
                            let all_types = [
                                EffectTypeSelection::Gain,
                                EffectTypeSelection::Limiter,
                                EffectTypeSelection::LowPass,
                                EffectTypeSelection::HighPass,
                                EffectTypeSelection::Dc,
                                EffectTypeSelection::Delay,
                                EffectTypeSelection::Varispeed,
                                EffectTypeSelection::RingMod,
                                EffectTypeSelection::Bitcrusher,
                                EffectTypeSelection::Tremolo,
                                EffectTypeSelection::Distortion,
                            ];

                            egui::ScrollArea::vertical()
                                .max_height(200.0)
                                .show(popup_ui, |scroll_ui| {
                                    for t in all_types {
                                        let row_size = egui::vec2(scroll_ui.available_width(), 26.0);
                                        let (rect, response) = scroll_ui.allocate_exact_size(row_size, egui::Sense::click());
                                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

                                        let is_hovered = response.hovered();
                                        let is_selected = config.selected_type == t;

                                        // Explicit hover fill state (takes priority while hovered, falls back to selected or transparent)
                                        let (fill_color, text_color) = if is_hovered {
                                            (
                                                egui::Color32::from_rgb(63, 63, 70), // Zinc 700 hover fill
                                                egui::Color32::WHITE,
                                            )
                                        } else if is_selected {
                                            (
                                                egui::Color32::from_rgb(39, 39, 42), // Zinc 800 selected fill
                                                egui::Color32::from_rgb(244, 244, 245),
                                            )
                                        } else {
                                            (
                                                egui::Color32::TRANSPARENT,
                                                egui::Color32::from_rgb(161, 161, 170), // Zinc 400 default text
                                            )
                                        };

                                        scroll_ui.painter().rect_filled(rect, 6.0, fill_color);

                                        let display_text = t.name().to_string();

                                        scroll_ui.painter().text(
                                            rect.left_center() + egui::vec2(10.0, 0.0),
                                            egui::Align2::LEFT_CENTER,
                                            display_text,
                                            egui::FontId::proportional(13.0),
                                            text_color,
                                        );

                                        if response.clicked() {
                                            config.selected_type = t;

                                            let new_effect: Box<dyn AudioEffect> = match t {
                                                EffectTypeSelection::Gain => Box::new(GainEffect::new(config.gain_val)),
                                                EffectTypeSelection::Limiter => Box::new(LimiterEffect::new(config.limiter_val)),
                                                EffectTypeSelection::LowPass => Box::new(LowPassFilter::new(config.cutoff_val)),
                                                EffectTypeSelection::HighPass => Box::new(HighPassFilter::new(config.cutoff_val)),
                                                EffectTypeSelection::Dc => Box::new(DcOffsetRemover::new()),
                                                EffectTypeSelection::Delay => Box::new(DelayEffect::new(config.delay_ms, config.delay_fb, config.delay_mix)),
                                                EffectTypeSelection::Varispeed => Box::new(VarispeedEffect::new(config.speed_val)),
                                                EffectTypeSelection::RingMod => Box::new(RingModulator::new(config.freq_val)),
                                                EffectTypeSelection::Bitcrusher => Box::new(BitcrusherEffect::new(config.bits_val, config.downsample_val)),
                                                EffectTypeSelection::Tremolo => Box::new(TremoloEffect::new(config.tremolo_rate, config.tremolo_depth)),
                                                EffectTypeSelection::Distortion => Box::new(DistortionEffect::new(config.distortion_drive)),
                                            };
                                            pending_action = Some(RackAction::Add(new_effect));
                                            scroll_ui.ctx().memory_mut(|mem| mem.close_popup());
                                        }
                                    }
                                });
                        },
                    );

                    if strip.effects.lock().unwrap().len() > 0 {
                        let trash_icon = egui::Image::new(egui::include_image!("../assets/trash.svg"));

                        let response = icon_button(ui, trash_icon, egui::vec2(24.0, 24.0), 4.0, 4.0, None);

                        response.clone().on_hover_text("Clear All Effects");

                        if response.clicked() {
                            pending_action = Some(RackAction::Clear);
                        }
                    }

                    // 3. Execute the pending action safely AFTER all UI drawing and locks are fully released
                    if let Some(action) = pending_action {
                        if let Ok(mut fx_list) = strip.effects.lock() {
                            match action {
                                RackAction::Add(fx) => fx_list.push(fx),
                                RackAction::Remove(idx) => {
                                    if idx < fx_list.len() {
                                        fx_list.remove(idx);
                                    }
                                }
                                RackAction::Clear => fx_list.clear(),
                            }
                        }
                    }
                });            
            });
    });
}