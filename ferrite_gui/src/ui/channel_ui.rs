use audio_core::{ChannelSlot, EffectConfigState};

use crate::theme::app_theme;
use crate::ui::{audio_meter, effect_rack_ui, horizontal_line, icon_button, icon_toggle_button,
    menu_row, render_popout, rotary_dial, toggle_pill, PopoutConfig};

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

/// Inner size of a channel card.
pub const CARD_INNER: egui::Vec2 = egui::vec2(200.0, 290.0);
/// Horizontal margin inside the card frame.
const CARD_MARGIN_X: f32 = 6.0;
/// Total width a card takes up, for laying cards out in rows.
pub const CARD_OUTER_WIDTH: f32 = CARD_INNER.x + CARD_MARGIN_X * 2.0;

/// What the user asked for on a channel card this frame.
#[derive(Default)]
pub struct ChannelActions {
    /// Start (or switch to) this device.
    pub start: Option<String>,
    pub stop: bool,
    pub set_enabled: Option<bool>,
    /// A device menu was just opened, so the device list should be re-scanned.
    pub rescan_devices: bool,
}

/// The outer frame shared by real channel cards and the Help practice card.
pub fn channel_card_frame(ui: &egui::Ui, accent: egui::Color32) -> egui::Frame {
    egui::Frame::default()
        .fill(app_theme(ui.ctx()).card_fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(2.5_f32, accent))
        .inner_margin(egui::Margin::symmetric(CARD_MARGIN_X, 3.0))
        .shadow(egui::Shadow {
            offset: egui::vec2(0.0, 4.0),
            blur: 8.0,
            spread: 0.0,
            color: egui::Color32::from_black_alpha(100),
        })
}

/// Small line under the channel name showing which device feeds the channel.
pub fn device_subtitle(ui: &mut egui::Ui, device: Option<&str>) {
    let theme = app_theme(ui.ctx());
    let text = device.unwrap_or("No device");
    ui.add(
        egui::Label::new(egui::RichText::new(text).size(10.5).color(theme.text_muted)).truncate(),
    )
    .on_hover_text(text);
}

/// Device list for a popup menu. Returns the clicked device.
pub fn device_menu(
    ui: &mut egui::Ui,
    devices: &[String],
    active: Option<&str>,
    accent: egui::Color32,
) -> Option<String> {
    let theme = app_theme(ui.ctx());
    let mut picked = None;

    ui.add(
        egui::Label::new(
            egui::RichText::new(active.unwrap_or("Choose a device"))
                .size(12.0)
                .strong()
                .color(theme.text_primary),
        )
        .truncate(),
    );
    horizontal_line(ui, accent, 2.0, None, 4.0);

    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
        if devices.is_empty() {
            ui.label(egui::RichText::new("No devices found").color(theme.text_muted));
        }
        for dev in devices {
            let selected = active.is_some_and(|a| a.trim() == dev.trim());
            if menu_row(ui, dev, selected).on_hover_text(dev).clicked() {
                picked = Some(dev.clone());
                ui.memory_mut(|mem| mem.close_popup());
            }
        }
    });

    picked
}

/// Dial with a small centered caption underneath.
pub fn captioned_dial(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    caption: &str,
    accent: egui::Color32,
) -> egui::Response {
    ui.vertical(|ui| {
        let response = rotary_dial(ui, value, range, None, Some(accent));
        control_caption(ui, response.rect.width(), caption);
        response
    })
    .inner
}

fn control_caption(ui: &mut egui::Ui, width: f32, caption: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, ui.text_style_height(&egui::TextStyle::Small)),
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.label(egui::RichText::new(caption).small());
        },
    );
}

/// Mute button with a caption, sized to line up with the dials next to it.
pub fn mute_control(ui: &mut egui::Ui, muted: &mut bool) -> egui::Response {
    let red = egui::Color32::from_rgb(239, 68, 68);
    let theme = app_theme(ui.ctx());

    ui.vertical(|ui| {
        let width = 44.0;
        ui.add_space(9.0);
        let response = icon_toggle_button(
            ui,
            muted,
            egui::Image::new(egui::include_image!("../../assets/speaker-sound.svg")),
            Some(egui::Image::new(egui::include_image!("../../assets/speaker-mute.svg"))),
            egui::vec2(width, 36.0),
            6.0,
            7.0,
            Some(theme.text_primary),
            Some(red),
            None,
        );
        ui.painter().rect_stroke(
            response.rect,
            6.0,
            egui::Stroke::new(1.0_f32, if *muted { red } else { theme.border }),
        );
        ui.add_space(13.0 - ui.spacing().item_spacing.y);
        control_caption(ui, width, if *muted { "MUTED" } else { "MUTE" });
        response.on_hover_text(if *muted { "Unmute Channel" } else { "Mute Channel" })
    })
    .inner
}

/// Labeled Master / Monitor send buttons, filling the card width.
/// Returns (master changed, monitor changed).
pub fn routing_pills(
    ui: &mut egui::Ui,
    master: &mut bool,
    monitor: &mut bool,
    accent: egui::Color32,
) -> (bool, bool) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let size = egui::vec2((ui.available_width() - gap) * 0.5, 24.0);
        let master_resp = toggle_pill(
            ui,
            master,
            egui::Image::new(egui::include_image!("../../assets/out.svg")),
            "Master",
            accent,
            size,
        )
        .on_hover_text("Send to Master: what other apps hear through CABLE Output");
        let monitor_resp = toggle_pill(
            ui,
            monitor,
            egui::Image::new(egui::include_image!("../../assets/headphone.svg")),
            "Monitor",
            accent,
            size,
        )
        .on_hover_text("Send to Monitor: what you hear in your headphones");
        (master_resp.changed(), monitor_resp.changed())
    })
    .inner
}

/// Centered message for a card that has no controls to show. Returns the
/// response of its button when `button` is given.
pub fn empty_card_body(
    ui: &mut egui::Ui,
    message: &str,
    button: Option<&str>,
) -> Option<egui::Response> {
    let theme = app_theme(ui.ctx());
    ui.add_space((ui.available_height() * 0.5 - 35.0).max(0.0));
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(message).color(theme.text_muted));
        button.map(|label| {
            ui.add_space(8.0);
            ui.add(
                egui::Button::new(label)
                    .rounding(6.0)
                    .min_size(egui::vec2(130.0, 30.0)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
        })
    })
    .inner
}

/// Green / red on-off dot for a channel.
pub fn enable_dot(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let color = if enabled {
        egui::Color32::from_rgb(52, 235, 91)
    } else {
        egui::Color32::from_rgb(239, 68, 68)
    };
    icon_button(
        ui,
        egui::Image::new(egui::include_image!("../../assets/circle.svg")),
        egui::vec2(20.0, 20.0),
        4.0,
        3.0,
        Some(color),
    )
    .on_hover_text(if enabled {
        "Channel is on. Click to turn it off."
    } else {
        "Channel is off. Click to turn it on."
    })
}

/// Draws one channel card. `devices` are the devices this channel can capture.
#[allow(clippy::too_many_arguments)]
pub fn channel_strip_ui(
    ui: &mut egui::Ui,
    name: &mut String,
    accent_color: &mut egui::Color32,
    index: usize,
    config: &mut EffectConfigState,
    slot: &ChannelSlot,
    meter_level: &mut (f32, f32),
    devices: &[String],
) -> ChannelActions {
    use std::sync::atomic::Ordering;

    let mut actions = ChannelActions::default();
    let is_aux = index != 0;
    let is_enabled = slot.strip.is_enabled();
    let has_stream = slot.stream.is_some();
    let active_device = if has_stream {
        slot.device_name.lock().ok().and_then(|name| name.clone())
    } else {
        None
    };
    let active_device = active_device.as_deref();

    channel_card_frame(ui, *accent_color).show(ui, |ui| {
        ui.set_width(CARD_INNER.x);
        ui.set_height(CARD_INNER.y);

        let menu_config = || PopoutConfig {
            width: Some(290.0),
            ..Default::default()
        };

        ui.vertical(|ui| {
            // Header: color, device menu, name, on/off and stop
            ui.horizontal(|ui| {
                render_color_picker_popup(ui, index, accent_color);
                ui.add_space(4.0);

                let image = match (is_aux, has_stream) {
                    (false, _) => egui::Image::new(egui::include_image!("../../assets/microphone.svg")),
                    (true, true) => egui::Image::new(egui::include_image!("../../assets/speaker.svg")),
                    (true, false) => egui::Image::new(egui::include_image!("../../assets/speaker-none.svg")),
                };
                let response =
                    icon_button(ui, image, egui::vec2(20.0, 20.0), 4.0, 0.0, Some(*accent_color))
                        .on_hover_text("Change Device");
                actions.rescan_devices |= response.clicked();

                let picked = render_popout(ui, ("device_popup", index), &response, menu_config(), |ui| {
                    device_menu(ui, devices, active_device, *accent_color)
                });
                if let Some(device) = picked.flatten() {
                    actions.start = Some(device);
                }

                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(name)
                        .desired_width(80.0)
                        .frame(false),
                )
                .on_hover_text("Click to rename");

                // Without a device there is nothing to turn on or stop.
                if is_aux && has_stream {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if enable_dot(ui, is_enabled).clicked() {
                            actions.set_enabled = Some(!is_enabled);
                        }
                        let stop_icon = egui::Image::new(egui::include_image!("../../assets/stop.svg"));
                        if icon_button(ui, stop_icon, egui::vec2(20.0, 20.0), 4.0, 3.0, None)
                            .on_hover_text("Stop and remove device")
                            .clicked()
                        {
                            actions.stop = true;
                        }
                    });
                }
            });

            device_subtitle(ui, active_device);
            horizontal_line(ui, *accent_color, 2.0, None, 1.0);

            if !has_stream {
                if let Some(button) = empty_card_body(ui, "No device selected", Some("Choose device...")) {
                    actions.rescan_devices |= button.clicked();
                    let picked = render_popout(ui, ("idle_device_popup", index), &button, menu_config(), |ui| {
                        device_menu(ui, devices, None, *accent_color)
                    });
                    if let Some(device) = picked.flatten() {
                        actions.start = Some(device);
                    }
                }
                return;
            }
            if !is_enabled {
                if let Some(button) = empty_card_body(ui, "Channel is off", Some("Turn on")) {
                    if button.clicked() {
                        actions.set_enabled = Some(true);
                    }
                }
                return;
            }

            // Effect rack and level meter
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                effect_rack_ui(ui, index, accent_color, &slot.strip, config);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    audio_meter(
                        ui,
                        &slot.viz_consumer,
                        meter_level,
                        egui::vec2(20.0, 120.0),
                        true,
                        *accent_color,
                    );
                });
            });

            horizontal_line(ui, *accent_color, 2.0, None, 1.0);

            // Volume, pan, mute
            ui.horizontal(|ui| {
                let mut volume = slot.strip.volume.load(Ordering::Relaxed);
                if captioned_dial(ui, &mut volume, 0.0..=2.0, "VOLUME", *accent_color).changed() {
                    slot.strip.volume.store(volume, Ordering::Relaxed);
                }

                let mut pan = slot.strip.get_pan();
                if captioned_dial(ui, &mut pan, -1.0..=1.0, "PAN", *accent_color).changed() {
                    slot.strip.set_pan(pan);
                }

                ui.add_space(4.0);
                let mut muted = slot.strip.muted.load(Ordering::Relaxed);
                if mute_control(ui, &mut muted).changed() {
                    slot.strip.muted.store(muted, Ordering::Relaxed);
                }
            });

            // Where the channel is sent
            let mut master = slot.strip.send_to_master.load(Ordering::Relaxed);
            let mut monitor = slot.strip.send_to_monitor.load(Ordering::Relaxed);
            let (master_changed, monitor_changed) =
                routing_pills(ui, &mut master, &mut monitor, *accent_color);
            if master_changed {
                slot.strip.set_send_to_master(master);
            }
            if monitor_changed {
                slot.strip.set_send_to_monitor(monitor);
            }
        });
    });

    actions
}
