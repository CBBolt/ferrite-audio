pub fn render_settings_modal(
    ctx: &egui::Context,
    show_settings: &mut bool,
    input_devices: &[String],
    selected_input: &mut String,
    output_devices: &[String],
    selected_monitor: &mut String,
) -> bool {
    let mut apply_clicked = false;

    if !*show_settings {
        return false;
    }

    let screen_rect = ctx.screen_rect();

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
            ui.set_min_size(egui::vec2(400.0, 250.0));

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

            ui.add_space(15.0);

            ui.horizontal(|ui| {
                // Hot-swap / Apply button
                if ui.button("Apply Changes").clicked() {
                    apply_clicked = true;
                }

                if ui.button("Close").clicked() {
                    *show_settings = false;
                }
            });
        });

    if !open {
        *show_settings = false;
    }

    apply_clicked
}