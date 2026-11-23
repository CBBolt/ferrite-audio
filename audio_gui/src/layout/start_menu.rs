pub fn render_start_menu(ui: &mut egui::Ui) -> bool {
    let mut launch_clicked = false;

    ui.vertical(|ui| {
        ui.label("Audio Engine Menu");

        if ui.button("🚀 Launch Audio Engine").clicked() {
            launch_clicked = true;
        }
    });

    launch_clicked
}