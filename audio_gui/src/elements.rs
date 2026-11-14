use std::sync::{Arc, Mutex};
use ringbuf::{HeapConsumer};
use audio_core::{ChannelSlot, ChannelStrip, GainEffect, LimiterEffect, LowPassFilter, HighPassFilter,
    DcOffsetRemover, DelayEffect, VarispeedEffect, RingModulator, DistortionEffect,
    BitcrusherEffect, TremoloEffect, EffectConfigState, EffectTypeSelection, AudioEffect,
};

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
    vertical: bool,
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

        let color = if *active_level < 0.25 {
            egui::Color32::from_rgb(46, 204, 113) // Green
        } else if *active_level < 0.707 {
            egui::Color32::from_rgb(241, 196, 15) // Yellow
        } else {
            egui::Color32::from_rgb(231, 76, 60)  // Red
        };

        if vertical {
            // Vertical Fill (Bottom up)
            if *active_level > 0.001 {
                let fill_height = rect.height() * *active_level;
                let mut fill_rect = rect;
                fill_rect.min.y = rect.max.y - fill_height;
                painter.rect_filled(fill_rect, 3.0, color);
            }

            // Peak Indicator Line (Horizontal across width)
            if *peak_level > 0.01 {
                let peak_y = rect.max.y - (rect.height() * *peak_level).min(rect.height());
                painter.line_segment(
                    [egui::pos2(rect.min.x, peak_y), egui::pos2(rect.max.x, peak_y)],
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 255, 255))
                );
            }

            // Studio dB Tick Marks (Left edge)
            let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
            for (_, fraction) in db_ticks {
                let tick_y = rect.max.y - rect.height() * fraction;
                painter.line_segment(
                    [egui::pos2(rect.min.x, tick_y), egui::pos2(rect.min.x + 4.0, tick_y)],
                    egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 100))
                );
            }
        } else {
            // Horizontal Fill (Left to right)
            if *active_level > 0.001 {
                let fill_width = rect.width() * *active_level;
                let mut fill_rect = rect;
                fill_rect.max.x = rect.min.x + fill_width;
                painter.rect_filled(fill_rect, 3.0, color);
            }

            // Peak Indicator Line (Vertical across height)
            if *peak_level > 0.01 {
                let peak_x = rect.min.x + (rect.width() * *peak_level).min(rect.width());
                painter.line_segment(
                    [egui::pos2(peak_x, rect.min.y), egui::pos2(peak_x, rect.max.y)],
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 255, 255))
                );
            }

            // Studio dB Tick Marks (Top edge)
            let db_ticks = [(-20.0, 0.1), (-12.0, 0.251), (-6.0, 0.5), (-3.0, 0.707), (0.0, 1.0)];
            for (_, fraction) in db_ticks {
                let tick_x = rect.min.x + rect.width() * fraction;
                painter.line_segment(
                    [egui::pos2(tick_x, rect.min.y), egui::pos2(tick_x, rect.min.y + 4.0)],
                    egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 100))
                );
            }
        }

        // Outer border frame
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 60, 70)));
    }
}

// Define a reusable struct or just a clean function signature
pub fn channel_strip_ui<FStop, FStart, FDisable>(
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
    mut on_disable: FDisable,
) where
    FStop: FnMut(),
    FStart: FnMut(String),
    FDisable: FnMut(),
{
    // Custom Frame styling for the card
    egui::Frame::default()
        .fill(egui::Color32::from_rgb(24, 24, 27)) // Zinc 900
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
            ui.set_width(110.0);

            ui.vertical(|ui| {
                // 1. Header with interactive accent strip and text input
                ui.horizontal(|ui| {
                    render_color_picker_popup(ui, index, accent_color);

                    ui.add_space(4.0);

                    // Safe text input for channel name
                    let remaining_width = ui.available_width();
                    if remaining_width > 10.0 {
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .desired_width(remaining_width)
                                .frame(false)
                        );
                    }
                });

                if is_aux {
                    // Safely unpack input_devices if it's present (Some)
                    if let Some(devices) = &input_devices {
                        ui.horizontal(|ui| {
                            ui.label("Device:");
                            let name_guard = slot.strip.name.lock().unwrap();
                            let has_stream = slot.stream.is_some();
                            let current_text = if has_stream {
                                name_guard.as_ref()
                            } else {
                                "Select device to start..."
                            };
                            
                            // Aux slots: Show ComboBox to select device
                            egui::ComboBox::from_id_salt(format!("channel_dev_combo_{}", index))
                                .selected_text(current_text)
                                .show_ui(ui, |ui| {
                                    for dev in devices {
                                        if ui.button(dev).clicked() {
                                            on_start(dev.to_string());
                                            
                                        }
                                    }
                                });

                            if has_stream {
                                if ui.button("Stop").clicked() {
                                    on_stop();
                                }
                            }
                        });
                    }
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
                
                if is_aux {
                    if ui.button("Disable").clicked() {
                        on_disable();
                    }
                }

                // 2. Mute / Solo Toggle Buttons
                ui.horizontal(|ui| {
                    
                    let mut muted = slot.strip.muted.load(std::sync::atomic::Ordering::Relaxed);
                    if ui.checkbox(&mut muted, "Mute").changed() {
                        slot.strip.muted.store(muted, std::sync::atomic::Ordering::Relaxed);
                    }

                    ui.horizontal(|ui| {
                        ui.label("Routing:");
                        let mut send_master = slot.strip.send_to_master.load(std::sync::atomic::Ordering::Relaxed);
                        if ui.checkbox(&mut send_master, "Master").changed() {
                            slot.strip.set_send_to_master(send_master);
                        }

                        ui.add_space(10.0);

                        let mut send_monitor = slot.strip.send_to_monitor.load(std::sync::atomic::Ordering::Relaxed);
                        if ui.checkbox(&mut send_monitor, "Monitor").changed() {
                            slot.strip.set_send_to_monitor(send_monitor);
                        }
                    });
                });

                ui.add_space(8.0);

                let viz_consumer = &slot.viz_consumer;
                audio_meter(
                    ui, 
                    &viz_consumer, 
                    meter_level, 
                    egui::vec2(120.0, 14.0),
                    true
                );

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                // 3. Vertical Volume Fader
                let mut strip_vol = slot.strip.volume.load(std::sync::atomic::Ordering::Relaxed);
                                        
                if rotary_dial(ui, &mut strip_vol, 0.0..=2.0).changed() {
                    slot.strip.volume.store(strip_vol, std::sync::atomic::Ordering::Relaxed);
                }

                ui.add_space(8.0);

                let strip = &slot.strip;
                let effect_names = strip.get_effect_names();
                
                // Vertical Effect Rack Component
                effect_rack_ui(ui, index, strip, config);

                ui.add_space(4.0);
            });
        });
}

// Put this helper function either in your elements.rs or right above your UI code
fn render_color_picker_popup(
    ui: &mut egui::Ui,
    index: usize,
    accent_color: &mut egui::Color32,
) {
    let color_popup_id = ui.make_persistent_id(format!("color_popup_{}", index));

    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(4.0, 18.0), 
        egui::Sense::click()
    );

    // Paint the accent color onto that strip
    ui.painter().rect_filled(rect, 2.0, *accent_color);

    // FIX: Reassign response so ownership is preserved for checking clicks and position later
    response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    // Toggle the color popup when the accent strip badge is clicked
    if response.clicked() {
        ui.memory_mut(|mem| mem.toggle_popup(color_popup_id));
    }

    // Render the color popout menu using your custom Area + Frame style
    if ui.memory(|mem| mem.is_popup_open(color_popup_id)) {
        // This now works because `response` wasn't permanently consumed!
        let popup_pos = response.rect.left_bottom();
        
        egui::Area::new(color_popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                let frame_response = egui::Frame::default()
                    .fill(egui::Color32::from_rgb(24, 24, 27)) // Zinc 900
                    .rounding(8.0)
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(63, 63, 70))) // Zinc 700 border
                    .inner_margin(8.0)
                    .shadow(egui::Shadow {
                        offset: egui::vec2(0.0, 4.0),
                        blur: 8.0,
                        spread: 0.0,
                        color: egui::Color32::from_black_alpha(100),
                    })
                    .show(ui, |ui| {
                        // Lock width to 110.0 to match your channel strip and prevent layout panics
                        ui.set_width(110.0);
                        ui.add_space(4.0);

                        egui::color_picker::color_picker_color32(
                            ui,
                            accent_color,
                            egui::color_picker::Alpha::Opaque,
                        );

                        ui.add_space(4.0);
                    });

                // Handle closing when clicking outside the badge or popup frame
                if ui.input(|i| i.pointer.any_pressed()) {
                    if let Some(pointer_pos) = ui.input(|i| i.pointer.interact_pos()) {
                        let clicked_badge = response.rect.contains(pointer_pos);
                        let clicked_popup = frame_response.response.rect.contains(pointer_pos);
                        if !clicked_badge && !clicked_popup {
                            ui.memory_mut(|mem| mem.close_popup());
                        }
                    }
                }
            });
    }
}

pub struct EffectSlot {
    pub name: String,
    pub enabled: bool,
    pub param_value: f32,
    pub show_settings: bool
}

pub fn effect_rack_ui(
    ui: &mut egui::Ui,
    index: usize,
    strip: &ChannelStrip,
    config: &mut EffectConfigState,
) {
    ui.label(
        egui::RichText::new("EFFECTS")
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
                            // Style a button to look like a badge
                            let badge_button = egui::Button::new(effect.name())
                                .rounding(6.0)
                                .fill(ui.visuals().code_bg_color);
                            
                            let response = ui.add(badge_button);
                            
                            // Toggle the popup state when the badge is clicked
                            if response.clicked() {
                                ui.memory_mut(|mem| mem.toggle_popup(popup_id));
                            }

                            // Check if this popup is open, then render via Area + Frame directly
                            if ui.memory(|mem| mem.is_popup_open(popup_id)) {
                                let popup_pos = response.rect.left_bottom();
                                
                                egui::Area::new(popup_id)
                                    .order(egui::Order::Foreground)
                                    .fixed_pos(popup_pos)
                                    .show(ui.ctx(), |ui| {
                                        // Your custom Frame is now the sole container for the popout menu
                                        let frame_response = egui::Frame::popup(ui.style())
                                            .fill(egui::Color32::from_rgb(30, 32, 38)) // Custom background
                                            .rounding(8.0)                              // Custom corners
                                            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 65, 75))) // Custom border
                                            .inner_margin(12.0)                         // Padding
                                            .show(ui, |ui| {
                                                ui.set_min_width(110.0);
                                                ui.add_space(4.0);

                                                // --- RENDER CONTROLS ---
                                                if let Some(gain_fx) = effect.as_any_mut().downcast_mut::<GainEffect>() {
                                                    ui.add(egui::Slider::new(&mut gain_fx.gain, 0.0..=4.0).text("Gain"));
                                                } 
                                                else if let Some(delay_fx) = effect.as_any_mut().downcast_mut::<DelayEffect>() {
                                                    ui.add(egui::Slider::new(&mut delay_fx.delay_ms, 10.0..=2000.0).text("Time (ms)"));
                                                    ui.add(egui::Slider::new(&mut delay_fx.feedback, 0.0..=0.95).text("Feedback"));
                                                    ui.add(egui::Slider::new(&mut delay_fx.mix, 0.0..=1.0).text("Mix"));
                                                }
                                                else if let Some(limiter_fx) = effect.as_any_mut().downcast_mut::<LimiterEffect>() {
                                                    ui.add(egui::Slider::new(&mut limiter_fx.threshold, 0.1..=1.0).text("Threshold"));
                                                }
                                                // Add other effect downcasts here...
                                                
                                                ui.add_space(4.0);
                                            });

                                        // Handle closing when clicking outside the badge or the popup frame
                                        if ui.input(|i| i.pointer.any_pressed()) {
                                            if let Some(pointer_pos) = ui.input(|i| i.pointer.interact_pos()) {
                                                let clicked_badge = response.rect.contains(pointer_pos);
                                                let clicked_popup = frame_response.response.rect.contains(pointer_pos);
                                                if !clicked_badge && !clicked_popup {
                                                    ui.memory_mut(|mem| mem.close_popup());
                                                }
                                            }
                                        }
                                    });
                            }

                            // Remove button aligned to the right
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("❌").clicked() {
                                    pending_action = Some(RackAction::Remove(fx_idx));
                                }
                            });
                        });

                        ui.add_space(4.0);
                    }
                }
            });
        });

    ui.add_space(4.0);

    // 2. ComboBox and Add Button
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(format!("fx_type_combo_{}", index))
            .selected_text(config.selected_type.name())
            .show_ui(ui, |ui| {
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
                for t in all_types {
                    ui.selectable_value(&mut config.selected_type, t, t.name());
                }
            });

        ui.add_space(4.0);

        if ui.button("➕").clicked() {
            let new_effect: Box<dyn AudioEffect> = match config.selected_type {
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
        }
    });

    if ui.button("Clear All Effects").clicked() {
        pending_action = Some(RackAction::Clear);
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
}

pub fn radio_select<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    id_source: impl std::hash::Hash,
    current_value: &mut T,
    options: &[(T, String)], // Pairs of (Value, Display Label)
) -> bool {
    let mut changed = false;

    // Find the label for the currently selected value to display on the button
    let current_label = options
        .iter()
        .find(|(val, _)| val == current_value)
        .map(|(_, label)| label.as_str())
        .unwrap_or("Select...");

    egui::ComboBox::from_id_source(id_source)
        .selected_text(current_label)
        .show_ui(ui, |ui| {
            for (val, label) in options {
                let response = ui.radio_value(current_value, val.clone(), label);
                if response.changed() {
                    changed = true;
                }
            }
        });

    changed
}