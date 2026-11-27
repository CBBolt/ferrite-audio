use audio_core::{ChannelStrip, GainEffect, LimiterEffect, LowPassFilter, HighPassFilter,
    DelayEffect, VarispeedEffect, RingModulator, DistortionEffect,
    BitcrusherEffect, TremoloEffect, EffectConfigState, EffectTypeSelection, 
    ChorusEffect, NoiseGateEffect, AudioEffect,
};

use crate::ui::{icon_button, render_popout, rotary_dial, PopoutConfig};

fn get_effect_icon_path(effect_name: &str) -> &'static str {
    match effect_name.to_lowercase().as_str() {
        "gain" => "../../assets/effects/gain.svg",
        "limiter" => "../../assets/effects/limiter.svg",
        "delay" => "../../assets/effects/delay.svg",
        "lowpass" | "low pass filter" => "../../assets/effects/lowpass.svg",
        "highpass" | "high pass filter" => "../../assets/effects/highpass.svg",
        "varispeed" => "../../assets/effects/varispeed.svg",
        "ringmod" | "ring modulator" => "../../assets/effects/ringmod.svg",
        "bitcrusher" | "bit crusher" => "../../assets/effects/bitcrusher.svg",
        "tremolo" => "../../assets/effects/tremolo.svg",
        "distortion" => "../../assets/effects/distortion.svg",
        "chorus" => "../../assets/effects/chorus.svg",
        "noisegate" | "noise gate" => "../../assets/effects/noisegate.svg",
        _ => "../../assets/effects/default_effect.svg", // Fallback icon if needed
    }
}

fn dial_with_label(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: Option<f32>,
    accent: Option<egui::Color32>,
) {
    ui.vertical(|ui| {
        ui.label(label);
        let _ = rotary_dial(ui, value, range, step, accent);
    });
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
        .stroke(egui::Stroke::new(1.0_f32, *accent_color)) // Border color and width
        .inner_margin(8.0) // Optional: padding inside the border
        .show(ui, |ui| {
            ui.set_width(60.0);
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
                                    ui.horizontal(|ui| {
                                        let icon_path = get_effect_icon_path(effect.name());

                                        // 2. Create the image dynamically (using a match or hardcoded paths per branch if include_image! requires static literals)
                                        // Note: Since egui::include_image! requires a static string literal, you can match directly:
                                        let effect_image = match icon_path {
                                            "../../assets/effects/gain.svg" => egui::Image::new(egui::include_image!("../../assets/effects/gain.svg")),
                                            "../../assets/effects/limiter.svg" => egui::Image::new(egui::include_image!("../../assets/effects/limiter.svg")),
                                            "../../assets/effects/delay.svg" => egui::Image::new(egui::include_image!("../../assets/effects/delay.svg")),
                                            "../../assets/effects/lowpass.svg" => egui::Image::new(egui::include_image!("../../assets/effects/lowpass.svg")),
                                            "../../assets/effects/highpass.svg" => egui::Image::new(egui::include_image!("../../assets/effects/highpass.svg")),
                                            "../../assets/effects/varispeed.svg" => egui::Image::new(egui::include_image!("../../assets/effects/varispeed.svg")),
                                            "../../assets/effects/ringmod.svg" => egui::Image::new(egui::include_image!("../../assets/effects/ringmod.svg")),
                                            "../../assets/effects/bitcrusher.svg" => egui::Image::new(egui::include_image!("../../assets/effects/bitcrusher.svg")),
                                            "../../assets/effects/tremolo.svg" => egui::Image::new(egui::include_image!("../../assets/effects/tremolo.svg")),
                                            "../../assets/effects/distortion.svg" => egui::Image::new(egui::include_image!("../../assets/effects/distortion.svg")),
                                            "../../assets/effects/noisegate.svg" => egui::Image::new(egui::include_image!("../../assets/effects/noisegate.svg")),
                                            "../../assets/effects/chorus.svg" => egui::Image::new(egui::include_image!("../../assets/effects/chorus.svg")),
                                            _ => egui::Image::new(egui::include_image!("../../assets/effects/default_effect.svg")),
                                        };

                                        // 3. Render your reusable icon button in place of the text badge!
                                        let response = icon_button(ui, effect_image, egui::vec2(18.0, 18.0), 4.0, 1.0, Some(*accent_color));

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

                                            let accent = Some(*accent_color);

                                            popup_ui.horizontal(|ui| {
                                                let any_fx = effect.as_any_mut();

                                                if let Some(gain_fx) = any_fx.downcast_mut::<GainEffect>() {
                                                    dial_with_label(ui, "Gain", &mut gain_fx.gain, 0.0..=4.0, None, accent);
                                                } else if let Some(limiter_fx) = any_fx.downcast_mut::<LimiterEffect>() {
                                                    dial_with_label(ui, "Threshold", &mut limiter_fx.threshold, 0.1..=1.0, None, accent);
                                                } else if let Some(gate_fx) = any_fx.downcast_mut::<NoiseGateEffect>() {
                                                    dial_with_label(ui, "Threshold", &mut gate_fx.threshold, 0.0..=0.5, None, accent);
                                                    dial_with_label(ui, "Release (ms)", &mut gate_fx.release_ms, 5.0..=1000.0, Some(5.0), accent);
                                                } else if let Some(lpf_fx) = any_fx.downcast_mut::<LowPassFilter>() {
                                                    dial_with_label(ui, "Cutoff", &mut lpf_fx.cutoff, 0.01..=1.0, None, accent);
                                                } else if let Some(hpf_fx) = any_fx.downcast_mut::<HighPassFilter>() {
                                                    dial_with_label(ui, "Cutoff", &mut hpf_fx.cutoff, 0.0..=0.99, None, accent);
                                                } else if let Some(delay_fx) = any_fx.downcast_mut::<DelayEffect>() {
                                                    dial_with_label(ui, "Time (ms)", &mut delay_fx.delay_ms, 10.0..=2000.0, Some(10.0), accent);
                                                    dial_with_label(ui, "Feedback", &mut delay_fx.feedback, 0.0..=0.95, None, accent);
                                                    dial_with_label(ui, "Mix", &mut delay_fx.mix, 0.0..=1.0, None, accent);
                                                } else if let Some(chorus_fx) = any_fx.downcast_mut::<ChorusEffect>() {
                                                    dial_with_label(ui, "Rate (Hz)", &mut chorus_fx.rate, 0.05..=10.0, None, accent);
                                                    dial_with_label(ui, "Depth (ms)", &mut chorus_fx.depth_ms, 0.5..=25.0, None, accent);
                                                    dial_with_label(ui, "Mix", &mut chorus_fx.mix, 0.0..=1.0, None, accent);
                                                } else if let Some(vari_fx) = any_fx.downcast_mut::<VarispeedEffect>() {
                                                    dial_with_label(ui, "Speed", &mut vari_fx.speed, 0.5..=2.0, None, accent);
                                                } else if let Some(ring_fx) = any_fx.downcast_mut::<RingModulator>() {
                                                    dial_with_label(ui, "Freq (Hz)", &mut ring_fx.frequency, 5.0..=500.0, Some(5.0), accent);
                                                } else if let Some(crush_fx) = any_fx.downcast_mut::<BitcrusherEffect>() {
                                                    dial_with_label(ui, "Bits", &mut crush_fx.bit_depth_f, 2.0..=24.0, None, accent);
                                                    dial_with_label(ui, "Downsample", &mut crush_fx.downsample_f, 1.0..=32.0, None, accent);
                                                    crush_fx.sync_from_floats();
                                                } else if let Some(trem_fx) = any_fx.downcast_mut::<TremoloEffect>() {
                                                    dial_with_label(ui, "Rate (Hz)", &mut trem_fx.rate, 0.1..=20.0, None, accent);
                                                    dial_with_label(ui, "Depth", &mut trem_fx.depth, 0.0..=1.0, None, accent);
                                                } else if let Some(dist_fx) = any_fx.downcast_mut::<DistortionEffect>() {
                                                    dial_with_label(ui, "Drive", &mut dist_fx.drive, 1.0..=50.0, None, accent);
                                                }

                                                ui.add_space(4.0);

                                                if ui.small_button("❌").clicked() {
                                                    pending_action = Some(RackAction::Remove(fx_idx));
                                                }
                                            });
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
                    let plus_icon = egui::Image::new(egui::include_image!("../../assets/plus.svg"));
                    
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
                                EffectTypeSelection::Delay,
                                EffectTypeSelection::Varispeed,
                                EffectTypeSelection::RingMod,
                                EffectTypeSelection::Bitcrusher,
                                EffectTypeSelection::Tremolo,
                                EffectTypeSelection::Distortion,
                                EffectTypeSelection::Chorus,
                                EffectTypeSelection::NoiseGate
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
                                                EffectTypeSelection::Delay => Box::new(DelayEffect::new(config.delay_ms, config.delay_fb, config.delay_mix)),
                                                EffectTypeSelection::Varispeed => Box::new(VarispeedEffect::new(config.speed_val)),
                                                EffectTypeSelection::RingMod => Box::new(RingModulator::new(config.freq_val)),
                                                EffectTypeSelection::Bitcrusher => Box::new(BitcrusherEffect::new(config.bits_val, config.downsample_val)),
                                                EffectTypeSelection::Tremolo => Box::new(TremoloEffect::new(config.tremolo_rate, config.tremolo_depth)),
                                                EffectTypeSelection::Distortion => Box::new(DistortionEffect::new(config.distortion_drive)),
                                                EffectTypeSelection::Chorus => Box::new(ChorusEffect::new(config.chorus_rate, config.chorus_depth_ms, config.chorus_mix)),
                                                EffectTypeSelection::NoiseGate => Box::new(NoiseGateEffect::new(config.gate_threshold, config.gate_release_ms)),
                                                                                            };
                                            pending_action = Some(RackAction::Add(new_effect));
                                            scroll_ui.ctx().memory_mut(|mem| mem.close_popup());
                                        }
                                    }
                                });
                        },
                    );

                    if strip.effects.lock().unwrap().len() > 0 {
                        let trash_icon = egui::Image::new(egui::include_image!("../../assets/trash.svg"));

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