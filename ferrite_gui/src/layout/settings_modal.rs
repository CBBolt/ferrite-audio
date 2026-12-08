use crate::ui::{horizontal_line, icon_button, icon_toggle_button, bluetooth_mic_frame};

pub fn render_settings_modal(
    ctx: &egui::Context,
    show_settings: &mut bool,
    input_devices: &[String],
    selected_input: &mut String,
    output_devices: &[String],
    selected_monitor: &mut String,
    mut light_mode: &mut bool,
    accent_color: &mut [u8; 3],
    manage_virtual_devices_on_lifecycle: &mut bool,
) -> bool {
    let mut apply_clicked = false;

    if !*show_settings {
        return false;
    }

    let screen_rect = ctx.screen_rect();

    let [r, g, b] = accent_color;
    let accent = egui::Color32::from_rgb(*r, *g, *b);

    // Dim background overlay
    let backdrop_response = egui::Area::new(egui::Id::new("modal_backdrop"))
        .order(egui::Order::Background)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            // Allocate the screen size and make it sense clicks so they don't pass through
            let (_, rect) = ui.allocate_space(screen_rect.size());
            let response = ui.interact(rect, ui.id().with("interaction"), egui::Sense::click());

            // Draw the dim color
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));

            response
        });

    // Close the modal automatically if the user clicks outside the window (on the backdrop)
    if backdrop_response.inner.clicked() {
        *show_settings = false;
    }

    let mut open = true;
    egui::Window::new("Audio Hardware Settings")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen_rect.center())
        .show(ctx, |ui| {
            ui.set_min_size(egui::vec2(400.0, 320.0));

            ui.label("Main Microphone (Input):");
            egui::ComboBox::from_id_salt("modal_input_combo")
                .selected_text(selected_input.as_str())
                .show_ui(ui, |ui| {
                    for dev in input_devices.iter().filter(|dev| {
                        let name = dev.trim_start().to_lowercase();
                        !name.starts_with("voicemeeter") && !name.starts_with("cable")
                    }) {
                        let _response = ui.radio_value(selected_input, dev.clone(), dev.clone());
                    }
                });

            bluetooth_mic_frame(ui, accent);

            ui.add_space(15.0);

            ui.label("Monitor / Headphones (Playback):");

            // Monitor / Output Device Selector
            egui::ComboBox::from_id_salt("modal_monitor_combo")
                .selected_text(selected_monitor.as_str())
                .show_ui(ui, |ui| {
                    for dev in output_devices.iter().filter(|dev| {
                        let name = dev.trim_start().to_lowercase();
                        !name.starts_with("voicemeeter") && !name.starts_with("cable")
                    }) {
                        let _response = ui.radio_value(selected_monitor, dev.clone(), dev.clone());
                    }
                });

            ui.add_space(12.0);
            ui.checkbox(
                manage_virtual_devices_on_lifecycle,
                "Auto-enable/disable virtual audio devices on open & close",
            )
            .on_hover_text(
                "Enable VB-Cable / Voicemeeter devices when opening and disable them when closing to reduce desktop audio clutter",
            );

            ui.add_space(15.0);
            horizontal_line(ui, accent, 2.0, None, 4.0);
            ui.add_space(10.0);

            ui.label("Appearance:");
            ui.horizontal(|ui| {
                let dark = egui::Image::new(egui::include_image!("../../assets/moon.svg"));
                let light = Some(egui::Image::new(egui::include_image!("../../assets/sun.svg")));

                let response = icon_toggle_button(
                    ui,
                    &mut light_mode,
                    dark,
                    light,
                    egui::vec2(24.0, 24.0),
                    6.0,
                    2.0,
                    None,
                    None,
                    None,
                );

                let tooltip_text = if *light_mode {
                    "Light Mode On Start"
                } else {
                    "Dark Mode On Start"
                };
                response.clone().on_hover_text(tooltip_text);

                ui.add_space(16.0);
                ui.label("Accent Color:");
                ui.color_edit_button_srgb(accent_color);
            });

            ui.add_space(15.0);

            ui.horizontal(|ui| {
                // Hot-swap / Apply button
                let check_icon =
                    egui::Image::new(egui::include_image!("../../assets/check.svg"));
                let check_resp =
                    icon_button(ui, check_icon, egui::vec2(20.0, 20.0), 4.0, 2.0,
                    Some(egui::Color32::from_rgb(53, 230, 62)));

                if check_resp.on_hover_text("Apply Changes").clicked() {
                    apply_clicked = true;
                }

                let cross_icon =
                    egui::Image::new(egui::include_image!("../../assets/cross.svg"));
                let cross_resp =
                    icon_button(ui, cross_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, None);
                if cross_resp.clicked() {
                    *show_settings = false;
                }
            });
        });

    if !open {
        *show_settings = false;
    }

    apply_clicked
}