use audio_core::{ChannelSlot, EffectConfigState};

use crate::theme::app_theme;
use crate::ui::{PopoutConfig, render_popout, 
    horizontal_line, vertical_line, icon_button, icon_toggle_button, 
    effect_rack_ui, rotary_dial, audio_meter};

pub fn render_color_picker_popup(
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

pub fn channel_strip_ui<FStop, FStart, FEnable, FDisable>(
    ui: &mut egui::Ui,
    name: &mut String,                 
    accent_color: &mut egui::Color32,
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

    egui::Frame::default()
        .fill(theme.card_fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(2.5_f32, *accent_color))
        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
        .shadow(egui::Shadow {
            offset: egui::vec2(0.0, 4.0),
            blur: 8.0,
            spread: 0.0,
            color: egui::Color32::from_black_alpha(100),
        })
        .show(ui, |ui| {
            // Fix the width of each channel strip card
            ui.set_width(200.0);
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
                            egui::Image::new(egui::include_image!("../../assets/speaker.svg"))
                        } else {
                            egui::Image::new(egui::include_image!("../../assets/speaker-none.svg"))
                        }
                    } else {
                        egui::Image::new(egui::include_image!("../../assets/microphone.svg"))
                    };

                    if is_aux {
                        let response = icon_button(ui, 
                            image_asset, 
                            egui::vec2(20.0, 20.0), 
                            4.0,
                            0.0,
                             Some(*accent_color)
                        );

                        let response = response.on_hover_text("Change Device");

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

                                // Header showing active device & Stop button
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
                                                egui::Image::new(egui::include_image!("../../assets/stop.svg"));
                                            let stop_resp =
                                                icon_button(ui, stop_icon, egui::vec2(24.0, 24.0), 4.0, 6.0, None);
                                            stop_resp.clone().on_hover_text("Stop Channel");
                                            if stop_resp.clicked() {
                                                pending_stop = true;
                                            }
                                        });
                                    }
                                });

                                horizontal_line(popup_ui, *accent_color, 2.0, None, 4.0);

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
                            .desired_width(80.0)
                            .frame(false)
                    );
                    
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_aux {
                            ui.horizontal(|ui| {
                                let circle_icon = egui::Image::new(egui::include_image!("../../assets/circle.svg"));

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
                                    let stop_icon = egui::Image::new(egui::include_image!("../../assets/stop.svg"));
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

                    // Effect Rack and Audio Meter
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

                    // Volume, Mute, Routing Buttons
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let mut strip_vol = slot.strip.volume.load(std::sync::atomic::Ordering::Relaxed);
                            let dial_resp = rotary_dial(ui, &mut strip_vol, 0.0..=2.0, None, Some(*accent_color));
                            if dial_resp.changed() {
                                slot.strip.volume.store(strip_vol, std::sync::atomic::Ordering::Relaxed);
                            }

                            ui.allocate_ui_with_layout(
                                egui::vec2(dial_resp.rect.width(), ui.text_style_height(&egui::TextStyle::Small)),
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.label(egui::RichText::new("VOLUME").small());
                                },
                            );
                        });

                        ui.vertical(|ui| {
                            let mut strip_pan = slot.strip.get_pan();
                            let dial_resp = rotary_dial(ui, &mut strip_pan, -1.0..=1.0, None, Some(*accent_color));
                            if dial_resp.changed() {
                                slot.strip.set_pan(strip_pan);
                            }

                            ui.allocate_ui_with_layout(
                                egui::vec2(dial_resp.rect.width(), ui.text_style_height(&egui::TextStyle::Small)),
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.label(egui::RichText::new("PAN").small());
                                },
                            );
                        });

                        let mut muted = slot.strip.muted.load(std::sync::atomic::Ordering::Relaxed);

                        let mute_off = egui::Image::new(egui::include_image!("../../assets/speaker-sound.svg"));
                        let mute_on  = Some(egui::Image::new(egui::include_image!("../../assets/speaker-mute.svg")));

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

                        let tooltip_text = if muted { "Unmute Microphone" } else { "Mute Microphone" };
                        response.clone().on_hover_text(tooltip_text);

                        if response.clicked() {
                            slot.strip.muted.store(muted, std::sync::atomic::Ordering::Relaxed);
                        }

                        vertical_line(ui, *accent_color, 2.0, None, 1.0);                    

                        ui.vertical(|ui| {
                            let mut send_master = slot.strip.send_to_master.load(std::sync::atomic::Ordering::Relaxed);

                            let master_image = egui::Image::new(egui::include_image!("../../assets/out.svg"));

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

                            let monitor_image = egui::Image::new(egui::include_image!("../../assets/headphone.svg"));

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