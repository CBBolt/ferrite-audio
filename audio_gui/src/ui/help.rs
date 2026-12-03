use crate::theme::app_theme;

use crate::ui::{PopoutConfig, render_popout, 
    horizontal_line, vertical_line, icon_button, icon_toggle_button, rotary_dial,
    render_color_picker_popup};

#[derive(Clone, Debug)]
struct DummyChannelPreviewState {
    name: String,
    accent: egui::Color32,
    is_active: bool,
    has_stream: bool,
    muted: bool,
    send_to_master: bool,
    send_to_monitor: bool,
    volume: f32,
    pan: f32,
    meter_level: (f32, f32),
    selected_device: String,
}

impl Default for DummyChannelPreviewState {
    fn default() -> Self {
        Self {
            name: "Aux 1".to_string(),
            accent: egui::Color32::from_rgb(59, 130, 246),
            is_active: true,
            has_stream: true,
            muted: false,
            send_to_master: true,
            send_to_monitor: false,
            volume: 1.0,
            pan: 0.0,
            meter_level: (0.45, 0.38),
            selected_device: "Virtual Mic".to_string(),
        }
    }
}

/// Skeleton / dummy channel strip for visual reference inside the help modal.
/// All controls update local preview state only and perform no real audio actions.
pub fn dummy_channel_strip_ui(
    ui: &mut egui::Ui,
    preview_id_salt: &str,
    is_aux: bool,
    default_accent: egui::Color32,
) {
    let ctx = ui.ctx().clone();
    let state_id = egui::Id::new(("help_dummy_channel_strip", preview_id_salt));

    let mut state = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(state_id, || DummyChannelPreviewState {
            name: if is_aux {
                "Aux 1".to_string()
            } else {
                "Mic In".to_string()
            },
            accent: default_accent,
            ..Default::default()
        })
        .clone()
    });

    let theme = app_theme(&ctx);
    let dummy_devices = vec![
        "Studio Mic USB".to_string(),
        "Virtual Cable A".to_string(),
        "Headset Input".to_string(),
    ];

    egui::Frame::default()
        .fill(theme.card_fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(2.5_f32, state.accent))
        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
        .shadow(egui::Shadow {
            offset: egui::vec2(0.0, 4.0),
            blur: 8.0,
            spread: 0.0,
            color: egui::Color32::from_black_alpha(100),
        })
        .show(ui, |ui| {
            ui.set_width(200.0);
            ui.set_height(275.0);

            let is_active = state.is_active;
            let has_stream = state.has_stream;

            ui.vertical(|ui| {
                // 1. Header with color picker, device/mic icon, editable sample name, and status toggles
                ui.horizontal(|ui| {
                    render_color_picker_popup(ui, 9001, &mut state.accent);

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
                        let response = icon_button(
                            ui,
                            image_asset,
                            egui::vec2(20.0, 20.0),
                            4.0,
                            0.0,
                            Some(state.accent),
                        )
                        .on_hover_text("Preview: Select Device (No-op)");

                        let popout_cfg = PopoutConfig {
                            width: None,
                            ..Default::default()
                        };

                        render_popout(
                            ui,
                            ("help_dummy_device_popup", preview_id_salt),
                            &response,
                            popout_cfg,
                            |popup_ui| {
                                popup_ui.set_min_width(110.0);
                                popup_ui.add_space(4.0);

                                popup_ui.horizontal(|ui| {
                                    let status_text = if has_stream {
                                        state.selected_device.clone()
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
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let stop_icon = egui::Image::new(
                                                    egui::include_image!("../../assets/stop.svg"),
                                                );
                                                let stop_resp = icon_button(
                                                    ui,
                                                    stop_icon,
                                                    egui::vec2(24.0, 24.0),
                                                    4.0,
                                                    6.0,
                                                    None,
                                                )
                                                .on_hover_text("Preview: Clear Stream");
                                                if stop_resp.clicked() {
                                                    state.has_stream = false;
                                                }
                                            },
                                        );
                                    }
                                });

                                popup_ui.separator();

                                egui::ScrollArea::vertical()
                                    .max_height(200.0)
                                    .show(popup_ui, |scroll_ui| {
                                        for dev in &dummy_devices {
                                            let row_size =
                                                egui::vec2(scroll_ui.available_width(), 26.0);
                                            let (rect, row_resp) = scroll_ui.allocate_exact_size(
                                                row_size,
                                                egui::Sense::click(),
                                            );
                                            let row_resp = row_resp
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);

                                            let is_hovered = row_resp.hovered();
                                            let is_selected =
                                                has_stream && dev == &state.selected_device;

                                            let (fill_color, text_color) = if is_hovered {
                                                (theme.row_hover_fill, theme.text_primary)
                                            } else if is_selected {
                                                (theme.row_selected_fill, theme.text_primary)
                                            } else {
                                                (egui::Color32::TRANSPARENT, theme.text_muted)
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
                                                state.selected_device = dev.clone();
                                                state.has_stream = true;
                                                scroll_ui.ctx().memory_mut(|mem| mem.close_popup());
                                            }
                                        }
                                    });
                            },
                        );
                    } else {
                        let tinted_image = image_asset
                            .tint(state.accent)
                            .max_size(egui::vec2(16.0, 16.0));
                        ui.add(tinted_image);
                    }

                    ui.add_space(4.0);

                    ui.add(
                        egui::TextEdit::singleline(&mut state.name)
                            .desired_width(80.0)
                            .frame(false),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_aux {
                            ui.horizontal(|ui| {
                                let circle_icon = egui::Image::new(egui::include_image!(
                                    "../../assets/circle.svg"
                                ));
                                let color = if is_active {
                                    egui::Color32::from_rgb(52, 235, 91)
                                } else {
                                    egui::Color32::from_rgb(239, 68, 68)
                                };

                                let response = icon_button(
                                    ui,
                                    circle_icon,
                                    egui::vec2(20.0, 20.0),
                                    4.0,
                                    3.0,
                                    Some(color),
                                )
                                .on_hover_text(if is_active {
                                    "Preview: Toggle Inactive"
                                } else {
                                    "Preview: Toggle Active"
                                });

                                if response.clicked() {
                                    state.is_active = !state.is_active;
                                }

                                if has_stream {
                                    let stop_icon = egui::Image::new(egui::include_image!(
                                        "../../assets/stop.svg"
                                    ));
                                    let stop_resp = icon_button(
                                        ui,
                                        stop_icon,
                                        egui::vec2(20.0, 20.0),
                                        4.0,
                                        3.0,
                                        None,
                                    )
                                    .on_hover_text("Preview: Clear Stream");
                                    if stop_resp.clicked() {
                                        state.has_stream = false;
                                    }
                                }
                            });
                        }
                    });
                });

                if is_active {
                    ui.add_space(4.0);
                    horizontal_line(ui, state.accent, 2.0, None, 1.0);
                    ui.add_space(4.0);

                    // 2. Effects rack placeholder + level meter
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(92.0);
                            ui.set_min_height(120.0);
                            ui.label(
                                egui::RichText::new("Effects Rack")
                                    .size(11.0)
                                    .strong()
                                    .color(theme.text_muted),
                            );
                            ui.add_space(4.0);
                            for effect_name in ["Noise Gate", "Delay", "Low Pass Filter"] {
                                egui::Frame::default()
                                    .fill(theme.row_selected_fill)
                                    .rounding(4.0)
                                    .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                                    .show(ui, |ui| {
                                        ui.set_width(80.0);
                                        ui.label(
                                            egui::RichText::new(effect_name)
                                                .size(11.0)
                                                .color(theme.text_primary),
                                        );
                                    });
                                ui.add_space(2.0);
                            }
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(10.0);
                            // Static/dummy meter bar matching the 20x120 slot
                            let (meter_rect, _) = ui.allocate_exact_size(
                                egui::vec2(14.0, 120.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                meter_rect,
                                3.0,
                                theme.row_selected_fill,
                            );
                            let fill_h =
                                meter_rect.height() * state.meter_level.0.clamp(0.0, 1.0);
                            let fill_rect = egui::Rect::from_min_max(
                                egui::pos2(meter_rect.left(), meter_rect.bottom() - fill_h),
                                meter_rect.right_bottom(),
                            );
                            ui.painter().rect_filled(fill_rect, 3.0, state.accent);
                        });
                    });

                    ui.add_space(8.0);
                    horizontal_line(ui, state.accent, 2.0, None, 1.0);
                    ui.add_space(4.0);

                    // 3. Gain dial, Mute button, and Master / Monitor routing toggles
                    ui.horizontal(|ui| {
                        // let _ = rotary_dial(
                        //     ui,
                        //     &mut state.volume,
                        //     0.0..=2.0,
                        //     None,
                        //     Some(state.accent),
                        // );

                        ui.vertical(|ui| {
                            let dial_resp = rotary_dial(ui, &mut state.volume, 0.0..=2.0, None, Some(state.accent));
                            
                            ui.allocate_ui_with_layout(
                                egui::vec2(dial_resp.rect.width(), ui.text_style_height(&egui::TextStyle::Small)),
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.label(egui::RichText::new("VOLUME").small());
                                },
                            );
                        });

                        ui.vertical(|ui| {
                            let dial_resp = rotary_dial(ui, &mut state.pan, -1.0..=1.0, None, Some(state.accent));

                            ui.allocate_ui_with_layout(
                                egui::vec2(dial_resp.rect.width(), ui.text_style_height(&egui::TextStyle::Small)),
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.label(egui::RichText::new("PAN").small());
                                },
                            );
                        });

                        let mute_off = egui::Image::new(egui::include_image!(
                            "../../assets/speaker-sound.svg"
                        ));
                        let mute_on = Some(egui::Image::new(egui::include_image!(
                            "../../assets/speaker-mute.svg"
                        )));

                        let mute_resp = icon_toggle_button(
                            ui,
                            &mut state.muted,
                            mute_off,
                            mute_on,
                            egui::vec2(24.0, 24.0),
                            4.0,
                            4.0,
                            Some(egui::Color32::from_rgb(255, 255, 255)),
                            Some(egui::Color32::from_rgb(239, 68, 68)),
                            None,
                        )
                        .on_hover_text(if state.muted {
                            "Unmute (Preview)"
                        } else {
                            "Mute (Preview)"
                        });
                        let _ = mute_resp.clicked();

                        vertical_line(ui, state.accent, 2.0, None, 1.0);

                        ui.vertical(|ui| {
                            let master_image =
                                egui::Image::new(egui::include_image!("../../assets/out.svg"));
                            let _ = icon_toggle_button(
                                ui,
                                &mut state.send_to_master,
                                master_image,
                                None,
                                egui::vec2(24.0, 24.0),
                                4.0,
                                4.0,
                                None,
                                Some(state.accent),
                                Some(true),
                            )
                            .on_hover_text("Send to Master (Preview)");

                            ui.add_space(10.0);

                            let monitor_image = egui::Image::new(egui::include_image!(
                                "../../assets/headphone.svg"
                            ));
                            let _ = icon_toggle_button(
                                ui,
                                &mut state.send_to_monitor,
                                monitor_image,
                                None,
                                egui::vec2(24.0, 24.0),
                                4.0,
                                4.0,
                                None,
                                Some(state.accent),
                                Some(true),
                            )
                            .on_hover_text("Send to Monitor (Preview)");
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

    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

#[derive(Clone, Debug)]
struct DummySystemRoutingState {
    volume: f32,
    input_device: usize,
    output_device: usize,
}

impl Default for DummySystemRoutingState {
    fn default() -> Self {
        Self {
            volume: 75.0,
            input_device: 0,
            output_device: 0,
        }
    }
}

/// Dummy "System" frame for the help modal showing a volume slider
/// and Inputs / Outputs select dropdowns with local preview state only.
pub fn dummy_system_routing_frame(ui: &mut egui::Ui, id_salt: &str, accent: egui::Color32) {
    let ctx = ui.ctx().clone();
    let state_id = egui::Id::new(("help_dummy_system_routing", id_salt));

    let mut state = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(state_id, DummySystemRoutingState::default)
            .clone()
    });
    let theme = app_theme(&ctx);

    let input_devices = [
        "Default Input",
        "Microphone (USB)",
        "Aux Input 1",
    ];
    let output_devices = [
        "Default Output",
        "Headphones (Studio)",
        "Speakers (Monitor)",
    ];

    egui::Frame::default()
        .fill(theme.card_fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(1.5_f32, theme.row_selected_fill))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                ui.strong("System");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("Preview")
                            .size(11.0)
                            .color(theme.text_muted),
                    );
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            // Dummy Volume Slider
            ui.horizontal(|ui| {
                ui.label("Volume");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:.0}%", state.volume))
                            .size(12.0)
                            .color(theme.text_muted),
                    );
                });
            });
            ui.add_space(2.0);
            ui.scope(|ui| {
                ui.visuals_mut().selection.bg_fill = accent;
                ui.add(
                    egui::Slider::new(&mut state.volume, 0.0..=100.0)
                        .show_value(false),
                );
            });

            ui.add_space(8.0);

            // Dropdown 1: Inputs
            ui.label("Inputs");
            ui.add_space(2.0);
            egui::ComboBox::from_id_salt((id_salt, "system_inputs_combo"))
                .width(ui.available_width())
                .selected_text(input_devices[state.input_device])
                .show_ui(ui, |ui| {
                    for (idx, label) in input_devices.iter().enumerate() {
                        ui.selectable_value(&mut state.input_device, idx, *label);
                    }
                });

            ui.add_space(8.0);

            // Dropdown 2: Outputs
            ui.label("Outputs");
            ui.add_space(2.0);
            egui::ComboBox::from_id_salt((id_salt, "system_outputs_combo"))
                .width(ui.available_width())
                .selected_text(output_devices[state.output_device])
                .show_ui(ui, |ui| {
                    for (idx, label) in output_devices.iter().enumerate() {
                        ui.selectable_value(&mut state.output_device, idx, *label);
                    }
                });
        });

    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

#[derive(Clone, Debug)]
struct DummyAppRoutingEntry {
    name: &'static str,
    input_device: usize,
    output_device: usize,
}

#[derive(Clone, Debug)]
struct DummyAppsRoutingState {
    apps: Vec<DummyAppRoutingEntry>,
}

impl Default for DummyAppsRoutingState {
    fn default() -> Self {
        Self {
            apps: vec![
                DummyAppRoutingEntry {
                    name: "Chrome",
                    input_device: 0,
                    output_device: 1,
                },
                DummyAppRoutingEntry {
                    name: "Spotify",
                    input_device: 0,
                    output_device: 2,
                },
            ],
        }
    }
}

/// Dummy "Apps" frame for the help modal showing Chrome and Spotify,
/// each with Input and Output dropdowns using local preview state only.
pub fn dummy_apps_routing_frame(ui: &mut egui::Ui, id_salt: &str) {
    let ctx = ui.ctx().clone();
    let state_id = egui::Id::new(("help_dummy_apps_routing", id_salt));

    let mut state = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(state_id, DummyAppsRoutingState::default)
            .clone()
    });
    let theme = app_theme(&ctx);

    let input_devices = [
        "Default Input",
        "Microphone (USB)",
        "Aux Input 1",
    ];
    let output_devices = [
        "Default Output",
        "Headphones (Studio)",
        "Speakers (Monitor)",
    ];

    egui::Frame::default()
        .fill(theme.card_fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(1.5_f32, theme.row_selected_fill))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                ui.strong("Apps");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("Preview")
                            .size(11.0)
                            .color(theme.text_muted),
                    );
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            for (app_idx, app) in state.apps.iter_mut().enumerate() {
                if app_idx > 0 {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);
                }

                ui.strong(app.name);
                ui.add_space(4.0);

                ui.label("Output");
                ui.add_space(2.0);
                egui::ComboBox::from_id_salt((id_salt, app.name, "output"))
                    .width(ui.available_width())
                    .selected_text(output_devices[app.output_device])
                    .show_ui(ui, |ui| {
                        for (idx, label) in output_devices.iter().enumerate() {
                            ui.selectable_value(&mut app.output_device, idx, *label);
                        }
                    });

                ui.add_space(6.0);

                ui.label("Input");
                ui.add_space(2.0);
                egui::ComboBox::from_id_salt((id_salt, app.name, "input"))
                    .width(ui.available_width())
                    .selected_text(input_devices[app.input_device])
                    .show_ui(ui, |ui| {
                        for (idx, label) in input_devices.iter().enumerate() {
                            ui.selectable_value(&mut app.input_device, idx, *label);
                        }
                    });             
            }
        });

    ctx.data_mut(|d| d.insert_temp(state_id, state));
}