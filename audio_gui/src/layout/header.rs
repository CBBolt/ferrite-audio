use audio_core::{open_win11_volume_mixer};
use crate::theme::{set_app_theme, app_theme, is_dark, ThemeMode};
use crate::ui::{icon_toggle_button, icon_button};

pub fn render_top_bar(
    ui: &mut egui::Ui,
    show_settings: &mut bool
) {
    ui.horizontal(|ui| {
        ui.heading("Audio Router - Studio Mixer");
        ui.add_space(20.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let gear_icon =
                egui::Image::new(egui::include_image!("../../assets/gear.svg"));
            let gear_resp =
                icon_button(ui, gear_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
            gear_resp.clone().on_hover_text("Settings / Devices");

            if gear_resp.clicked() {
                *show_settings = true;
            }

            let speaker_icon =
                egui::Image::new(egui::include_image!("../../assets/speaker.svg"));
            let speaker_resp =
                icon_button(ui, speaker_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
            speaker_resp.clone().on_hover_text("Win 11 Volume Mixer");

            if speaker_resp.clicked() {
                open_win11_volume_mixer();
            }

            let current = app_theme(ui.ctx());
            let mut currently_dark = is_dark(ui.ctx());

            let dark = egui::Image::new(egui::include_image!("../../assets/moon.svg"));
            let light = Some(egui::Image::new(egui::include_image!("../../assets/sun.svg")));

            let response = icon_toggle_button(
                ui,
                &mut currently_dark,
                dark,
                light,
                egui::vec2(24.0, 24.0),
                6.0,
                2.0,
                None,
                None,
                None,
            );

            let tooltip_text = if currently_dark {
                "Light Mode"
            } else {
                "Dark Mode"
            };
            response.clone().on_hover_text(tooltip_text);

            if response.clicked() {
                let next = if current.is_dark() {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                set_app_theme(ui.ctx(), next);
            }
        });
    });
}