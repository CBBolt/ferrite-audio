use crate::theme::app_theme;

use crate::ui::{
    captioned_dial, channel_card_frame, device_menu, device_subtitle, effect_rack_frame, effect_row,
    empty_card_body, enable_dot, horizontal_line, icon_button, mute_control,
    render_color_picker_popup, render_popout, routing_pills, PopoutConfig, CARD_INNER,
    EFFECT_RACK_INNER,
};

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
            selected_device: "Voicemeeter In 1".to_string(),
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

    let devices = [
        "Voicemeeter In 1".to_string(),
        "Voicemeeter In 2".to_string(),
        "Speakers".to_string(),
    ];
    let accent = state.accent;
    let active_device = state.has_stream.then(|| state.selected_device.clone());
    let mut picked: Option<String> = None;
    let menu_config = || PopoutConfig {
        width: Some(220.0),
        ..Default::default()
    };

    // Built from the same pieces as the real card in channel_ui.rs.
    channel_card_frame(ui, accent).show(ui, |ui| {
        ui.set_width(CARD_INNER.x);
        ui.set_height(CARD_INNER.y);

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                render_color_picker_popup(ui, 9001, &mut state.accent);
                ui.add_space(4.0);

                let image = match (is_aux, state.has_stream) {
                    (false, _) => egui::Image::new(egui::include_image!("../../assets/microphone.svg")),
                    (true, true) => egui::Image::new(egui::include_image!("../../assets/speaker.svg")),
                    (true, false) => egui::Image::new(egui::include_image!("../../assets/speaker-none.svg")),
                };
                let response = icon_button(ui, image, egui::vec2(20.0, 20.0), 4.0, 0.0, Some(accent))
                    .on_hover_text("Change Device (practice)");
                let choice = render_popout(ui, ("help_device_popup", preview_id_salt), &response, menu_config(), |ui| {
                    device_menu(ui, &devices, active_device.as_deref(), accent)
                });
                picked = picked.take().or(choice.flatten());

                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.name)
                        .desired_width(80.0)
                        .frame(false),
                );

                if is_aux && state.has_stream {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if enable_dot(ui, state.is_active).clicked() {
                            state.is_active = !state.is_active;
                        }
                        let stop_icon = egui::Image::new(egui::include_image!("../../assets/stop.svg"));
                        if icon_button(ui, stop_icon, egui::vec2(20.0, 20.0), 4.0, 3.0, None)
                            .on_hover_text("Stop and remove device (practice)")
                            .clicked()
                        {
                            state.has_stream = false;
                        }
                    });
                }
            });

            device_subtitle(ui, active_device.as_deref());
            horizontal_line(ui, accent, 2.0, None, 1.0);

            if active_device.is_none() {
                if let Some(button) = empty_card_body(ui, "No device selected", Some("Choose device...")) {
                    let choice = render_popout(ui, ("help_idle_popup", preview_id_salt), &button, menu_config(), |ui| {
                        device_menu(ui, &devices, None, accent)
                    });
                    picked = picked.take().or(choice.flatten());
                }
                return;
            }
            if !state.is_active {
                if let Some(button) = empty_card_body(ui, "Channel is off", Some("Turn on")) {
                    if button.clicked() {
                        state.is_active = true;
                    }
                }
                return;
            }

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                effect_rack_frame(accent).show(ui, |ui| {
                    ui.set_width(EFFECT_RACK_INNER.x);
                    ui.set_height(EFFECT_RACK_INNER.y);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("EFFECTS")
                                .size(9.0)
                                .strong()
                                .color(app_theme(ui.ctx()).text_muted),
                        );
                        for name in ["Noise Gate", "Delay", "Low Pass Filter"] {
                            effect_row(ui, name, accent);
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(20.0, 120.0), egui::Sense::hover());
                    let mut fill = rect;
                    fill.min.y = rect.max.y - rect.height() * state.meter_level.0;
                    ui.painter().rect_filled(fill, 3.0, egui::Color32::from_rgb(46, 204, 113));
                    ui.painter()
                        .rect_stroke(rect.shrink(1.0), 3.0, egui::Stroke::new(1.5_f32, accent));
                });
            });

            horizontal_line(ui, accent, 2.0, None, 1.0);

            ui.horizontal(|ui| {
                captioned_dial(ui, &mut state.volume, 0.0..=2.0, "VOLUME", accent);
                captioned_dial(ui, &mut state.pan, -1.0..=1.0, "PAN", accent);
                ui.add_space(4.0);
                mute_control(ui, &mut state.muted);
            });

            routing_pills(ui, &mut state.send_to_master, &mut state.send_to_monitor, accent);
        });
    });

    if let Some(device) = picked {
        state.selected_device = device;
        state.has_stream = true;
        state.is_active = true;
    }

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
            output_device: 1,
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
        "CABLE Output",
    ];
    let output_devices = [
        "Default Output",
        "Voicemeeter In 1",
        "Voicemeeter In 2",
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
                    name: "Discord",
                    input_device: 2,
                    output_device: 3,
                },
            ],
        }
    }
}

/// Dummy "Apps" frame for the help modal showing Chrome (captured) and Discord (listening to CABLE Output),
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
        "CABLE Output",
    ];
    let output_devices = [
        "Default Output",
        "Voicemeeter In 1",
        "Voicemeeter In 2",
        "Headphones",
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
