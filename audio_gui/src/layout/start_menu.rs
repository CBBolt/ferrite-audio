pub fn render_start_menu(ui: &mut egui::Ui, aux_channels: &mut usize) -> bool {
    const MAX_AUX_CHANNELS: usize = 6;
    let mut launch_clicked = false;

    *aux_channels = (*aux_channels).min(MAX_AUX_CHANNELS);

    ui.vertical(|ui| {
        ui.heading("Audio Engine Menu");

        ui.add_space(6.0);
        ui.add(
            egui::Slider::new(aux_channels, 0..=MAX_AUX_CHANNELS)
                .text("Aux Channels"),
        );
        ui.label(format!(
            "Total slots: {} (1 Mic + {} Aux)",
            1 + *aux_channels,
            *aux_channels
        ));

        ui.add_space(10.0);
        if ui.button("🚀 Launch Audio Engine").clicked() {
            launch_clicked = true;
        }
    });

    launch_clicked
}