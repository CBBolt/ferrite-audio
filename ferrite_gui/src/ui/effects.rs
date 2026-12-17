use audio_core::{
    AudioEffect, BitcrusherEffect, ChannelStrip, ChorusEffect, DelayEffect, DistortionEffect,
    EffectConfigState, EffectTypeSelection, GainEffect, HighPassFilter, LimiterEffect,
    LowPassFilter, NoiseGateEffect, RingModulator, TremoloEffect, VarispeedEffect,
};

use crate::theme::app_theme;
use crate::ui::{icon_button, icon_text_button, menu_row, paint_icon, render_popout, rotary_dial, PopoutConfig};

fn effect_image(effect_name: &str) -> egui::Image<'static> {
    let source = match effect_name.to_lowercase().as_str() {
        "gain" => egui::include_image!("../../assets/effects/gain.svg"),
        "limiter" => egui::include_image!("../../assets/effects/limiter.svg"),
        "delay" => egui::include_image!("../../assets/effects/delay.svg"),
        "lowpass" | "low pass filter" => egui::include_image!("../../assets/effects/lowpass.svg"),
        "highpass" | "high pass filter" => egui::include_image!("../../assets/effects/highpass.svg"),
        "varispeed" => egui::include_image!("../../assets/effects/varispeed.svg"),
        "ringmod" | "ring modulator" => egui::include_image!("../../assets/effects/ringmod.svg"),
        "bitcrusher" | "bit crusher" => egui::include_image!("../../assets/effects/bitcrusher.svg"),
        "tremolo" => egui::include_image!("../../assets/effects/tremolo.svg"),
        "distortion" => egui::include_image!("../../assets/effects/distortion.svg"),
        "chorus" => egui::include_image!("../../assets/effects/chorus.svg"),
        "noisegate" | "noise gate" => egui::include_image!("../../assets/effects/noisegate.svg"),
        _ => egui::include_image!("../../assets/effects/default_effect.svg"),
    };
    egui::Image::new(source)
}

/// Frame around the effect list, shared with the Help practice card.
pub fn effect_rack_frame(accent: egui::Color32) -> egui::Frame {
    egui::Frame::none()
        .rounding(8.0)
        .stroke(egui::Stroke::new(1.5_f32, accent))
        .inner_margin(egui::Margin::symmetric(6.0, 5.0))
}

pub const EFFECT_RACK_INNER: egui::Vec2 = egui::vec2(126.0, 116.0);

/// One effect in the rack: icon plus name, clickable to edit it.
pub fn effect_row(ui: &mut egui::Ui, name: &str, accent: egui::Color32) -> egui::Response {
    let theme = app_theme(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::click());
    let fill = if response.hovered() {
        theme.row_hover_fill
    } else {
        theme.row_selected_fill
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    paint_icon(ui, effect_image(name), rect.left_center() + egui::vec2(12.0, 0.0), 14.0, accent);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(
            rect.left_center() + egui::vec2(24.0, 0.0),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(11.5),
            theme.text_primary,
        );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn dial_with_label(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: Option<f32>,
    accent: Option<egui::Color32>,
) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.label(label);
        if rotary_dial(ui, value, range, step, accent).changed() {
            changed = true;
        }
    });
    changed
}

pub fn effect_rack_ui(
    ui: &mut egui::Ui,
    index: usize,
    accent_color: &mut egui::Color32,
    strip: &ChannelStrip,
    config: &mut EffectConfigState,
) {
    let theme = app_theme(ui.ctx());
    effect_rack_frame(*accent_color)
        .show(ui, |ui| {
            ui.set_width(EFFECT_RACK_INNER.x);
            ui.set_height(EFFECT_RACK_INNER.y);

            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("EFFECTS")
                        .size(9.0)
                        .strong()
                        .color(theme.text_muted),
                );

                ui.add_space(2.0);

                enum RackAction {
                    Add(Box<dyn AudioEffect>),
                    Remove(usize),
                    Clear,
                }
                let mut pending_action: Option<RackAction> = None;
                let mut edited_effect: Option<(usize, audio_core::EffectConfig)> = None;

                // 1. Render Scroll Area & UI controls
                egui::ScrollArea::vertical()
                    .max_height(70.0)
                    .id_salt(format!("effect_rack_scroll_{}", index))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            let effect_count = strip.effect_count();
                            for fx_idx in 0..effect_count {
                                let effect_info = strip.with_effects(|fx_list| {
                                    fx_list.get(fx_idx).map(|fx| {
                                        (
                                            fx.name().to_string(),
                                            fx.to_config(),
                                        )
                                    })
                                }).flatten();

                                let Some((effect_name, Some(mut fx_cfg))) = effect_info else {
                                    continue;
                                };

                                ui.horizontal(|ui| {
                                    let response = effect_row(ui, &effect_name, *accent_color)
                                        .on_hover_text(format!("Edit {effect_name}"));

                                    let popout_cfg = PopoutConfig {
                                        width: None,
                                        ..Default::default()
                                    };

                                    render_popout(
                                        ui,
                                        ("fx_popup", index, fx_idx),
                                        &response,
                                        popout_cfg,
                                        |popup_ui| {
                                            popup_ui.set_min_width(110.0);
                                            popup_ui.add_space(4.0);

                                            let accent = Some(*accent_color);
                                            let mut changed = false;

                                            popup_ui.horizontal(|ui| {
                                                match &mut fx_cfg {
                                                    audio_core::EffectConfig::Gain { gain } => {
                                                        changed |= dial_with_label(ui, "Gain", gain, 0.0..=4.0, None, accent);
                                                    }
                                                    audio_core::EffectConfig::Limiter { threshold } => {
                                                        changed |= dial_with_label(ui, "Threshold", threshold, 0.1..=1.0, None, accent);
                                                    }
                                                    audio_core::EffectConfig::NoiseGate { threshold, release_ms } => {
                                                        changed |= dial_with_label(ui, "Threshold", threshold, 0.0..=0.5, None, accent);
                                                        changed |= dial_with_label(ui, "Release (ms)", release_ms, 5.0..=1000.0, Some(5.0), accent);
                                                    }
                                                    audio_core::EffectConfig::LowPass { cutoff } => {
                                                        changed |= dial_with_label(ui, "Cutoff", cutoff, 0.01..=1.0, None, accent);
                                                    }
                                                    audio_core::EffectConfig::HighPass { cutoff } => {
                                                        changed |= dial_with_label(ui, "Cutoff", cutoff, 0.0..=0.99, None, accent);
                                                    }
                                                    audio_core::EffectConfig::Delay { delay_ms, feedback, mix } => {
                                                        changed |= dial_with_label(ui, "Time (ms)", delay_ms, 10.0..=2000.0, Some(10.0), accent);
                                                        changed |= dial_with_label(ui, "Feedback", feedback, 0.0..=0.95, None, accent);
                                                        changed |= dial_with_label(ui, "Mix", mix, 0.0..=1.0, None, accent);
                                                    }
                                                    audio_core::EffectConfig::Chorus { rate, depth_ms, mix } => {
                                                        changed |= dial_with_label(ui, "Rate (Hz)", rate, 0.05..=10.0, None, accent);
                                                        changed |= dial_with_label(ui, "Depth (ms)", depth_ms, 0.5..=25.0, None, accent);
                                                        changed |= dial_with_label(ui, "Mix", mix, 0.0..=1.0, None, accent);
                                                    }
                                                    audio_core::EffectConfig::Varispeed { speed } => {
                                                        changed |= dial_with_label(ui, "Speed", speed, 0.8..=1.2, Some(0.05), accent);
                                                    }
                                                    audio_core::EffectConfig::RingMod { frequency } => {
                                                        changed |= dial_with_label(ui, "Freq (Hz)", frequency, 5.0..=500.0, Some(5.0), accent);
                                                    }
                                                    audio_core::EffectConfig::Bitcrusher { bit_depth, downsample_factor } => {
                                                        let mut bits_f = *bit_depth as f32;
                                                        let mut ds_f = *downsample_factor as f32;
                                                        let b_changed = dial_with_label(ui, "Bits", &mut bits_f, 2.0..=24.0, None, accent);
                                                        let d_changed = dial_with_label(ui, "Downsample", &mut ds_f, 1.0..=32.0, None, accent);
                                                        if b_changed || d_changed {
                                                            *bit_depth = bits_f.round().clamp(2.0, 24.0) as u32;
                                                            *downsample_factor = ds_f.round().clamp(1.0, 32.0) as usize;
                                                            changed = true;
                                                        }
                                                    }
                                                    audio_core::EffectConfig::Tremolo { rate, depth } => {
                                                        changed |= dial_with_label(ui, "Rate (Hz)", rate, 0.1..=20.0, None, accent);
                                                        changed |= dial_with_label(ui, "Depth", depth, 0.0..=1.0, None, accent);
                                                    }
                                                    audio_core::EffectConfig::Distortion { drive } => {
                                                        changed |= dial_with_label(ui, "Drive", drive, 1.0..=50.0, None, accent);
                                                    }
                                                }

                                                if changed {
                                                    edited_effect = Some((fx_idx, fx_cfg));
                                                }

                                                ui.add_space(4.0);

                                                let trash_icon =
                                                    egui::Image::new(egui::include_image!("../../assets/trash.svg"));
                                                let trash_resp =
                                                    icon_button(ui, trash_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, 
                                                    Some(egui::Color32::from_rgb(180, 50, 50)));
                                                
                                                if trash_resp.on_hover_text("Remove Effect").clicked() {
                                                    pending_action = Some(RackAction::Remove(fx_idx));
                                                }
                                            });
                                        },
                                    );

                                });

                            }
                        });
                    });

                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    let plus_icon = egui::Image::new(egui::include_image!("../../assets/plus.svg"));

                    let trigger_response =
                        icon_text_button(ui, plus_icon, "Add effect", None);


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
                                EffectTypeSelection::Bitcrusher,
                                EffectTypeSelection::Chorus,
                                EffectTypeSelection::Delay,
                                EffectTypeSelection::Distortion,
                                EffectTypeSelection::Gain,
                                EffectTypeSelection::HighPass,
                                EffectTypeSelection::Limiter,
                                EffectTypeSelection::LowPass,
                                EffectTypeSelection::NoiseGate,
                                EffectTypeSelection::RingMod,
                                EffectTypeSelection::Tremolo,
                                EffectTypeSelection::Varispeed,
                            ];

                            egui::ScrollArea::vertical()
                                .max_height(200.0)
                                .show(popup_ui, |scroll_ui| {
                                    for t in all_types {
                                        let response = menu_row(scroll_ui, t.name(), config.selected_type == t);

                                        if response.clicked() {
                                            config.selected_type = t;

                                            let new_effect: Box<dyn AudioEffect> = match t {
                                                EffectTypeSelection::Gain => {
                                                    Box::new(GainEffect::new(config.gain_val))
                                                }
                                                EffectTypeSelection::Limiter => {
                                                    Box::new(LimiterEffect::new(config.limiter_val))
                                                }
                                                EffectTypeSelection::LowPass => {
                                                    Box::new(LowPassFilter::new(config.cutoff_val))
                                                }
                                                EffectTypeSelection::HighPass => {
                                                    Box::new(HighPassFilter::new(config.cutoff_val))
                                                }
                                                EffectTypeSelection::Delay => {
                                                    Box::new(DelayEffect::new(
                                                        config.delay_ms,
                                                        config.delay_fb,
                                                        config.delay_mix,
                                                    ))
                                                }
                                                EffectTypeSelection::Varispeed => {
                                                    Box::new(VarispeedEffect::new(config.speed_val))
                                                }
                                                EffectTypeSelection::RingMod => {
                                                    Box::new(RingModulator::new(config.freq_val))
                                                }
                                                EffectTypeSelection::Bitcrusher => {
                                                    Box::new(BitcrusherEffect::new(
                                                        config.bits_val,
                                                        config.downsample_val,
                                                    ))
                                                }
                                                EffectTypeSelection::Tremolo => {
                                                    Box::new(TremoloEffect::new(
                                                        config.tremolo_rate,
                                                        config.tremolo_depth,
                                                    ))
                                                }
                                                EffectTypeSelection::Distortion => {
                                                    Box::new(DistortionEffect::new(
                                                        config.distortion_drive,
                                                    ))
                                                }
                                                EffectTypeSelection::Chorus => {
                                                    Box::new(ChorusEffect::new(
                                                        config.chorus_rate,
                                                        config.chorus_depth_ms,
                                                        config.chorus_mix,
                                                    ))
                                                }
                                                EffectTypeSelection::NoiseGate => {
                                                    Box::new(NoiseGateEffect::new(
                                                        config.gate_threshold,
                                                        config.gate_release_ms,
                                                    ))
                                                }
                                            };
                                            pending_action = Some(RackAction::Add(new_effect));
                                            scroll_ui.ctx().memory_mut(|mem| mem.close_popup());
                                        }
                                    }
                                });
                        },
                    );

                    if strip.has_effects() {
                        let trash_icon =
                            egui::Image::new(egui::include_image!("../../assets/trash.svg"));

                        let response =
                            icon_button(ui, trash_icon, egui::vec2(20.0, 20.0), 4.0, 3.0, None);

                        response.clone().on_hover_text("Clear All Effects");

                        if response.clicked() {
                            pending_action = Some(RackAction::Clear);
                        }
                    }

                    if let Some((fx_idx, updated_cfg)) = edited_effect {
                        let _ = strip.set_effect_config(fx_idx, &updated_cfg);
                    }

                    if let Some(action) = pending_action {
                        match action {
                            RackAction::Add(fx) => strip.add_boxed_effect(fx),
                            RackAction::Remove(idx) => {
                                let _ = strip.remove_effect(idx);
                            }
                            RackAction::Clear => strip.clear_effects(),
                        }
                    }
                });
            });
        });
}
