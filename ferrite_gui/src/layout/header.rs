use crate::theme::{app_theme, is_dark, set_app_theme, ThemeMode};
use crate::ui::{icon_button, icon_text_button, icon_toggle_button, mic_cable_hint, vertical_line};
use audio_core::open_win11_volume_mixer;

pub fn render_top_bar(
    ui: &mut egui::Ui,
    accent: egui::Color32,
    is_engine: bool,
    has_active_config: bool,
    show_settings: &mut bool,
    show_help: &mut bool,
    mut refresh_devices: impl FnMut(),
    mut stop_engine: impl FnMut(),
    mut save_config: impl FnMut(),
    mut update_config: impl FnMut(),
) {
    ui.horizontal(|ui| {
        ui.set_max_height(50.0);

        let ferrite_image = 
            egui::Image::new(egui::include_image!("../../assets/ferrite.svg"))
            .fit_to_exact_size(egui::vec2(500.0 / 3.0, 50.0))
            .tint(accent);

        ui.add(ferrite_image);
        ui.label(
                egui::RichText::new(concat!("V", env!("CARGO_PKG_VERSION")))
                    .size(10.0)
                    .color(accent),
            );
        ui.add_space(20.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let question_icon =
                egui::Image::new(egui::include_image!("../../assets/question.svg"));
            let question_resp =
                icon_button(ui, question_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
            question_resp.clone().on_hover_text("Help");

            if question_resp.clicked() {
                *show_help = true;
            }

            ui.add_space(5.0);

            vertical_line(ui, accent, 2.0, None, 4.0);

            ui.add_space(5.0);
            
            let gear_icon =
                egui::Image::new(egui::include_image!("../../assets/gear.svg"));
            let gear_resp =
                icon_button(ui, gear_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
            gear_resp.clone().on_hover_text("Settings");

            if gear_resp.clicked() {
                *show_settings = true;
                refresh_devices(); 
            }

            let mixer_icon =
                egui::Image::new(egui::include_image!("../../assets/mixer.svg"));
            let mixer_resp =
                icon_button(ui, mixer_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
            mixer_resp.clone().on_hover_text("Open Windows Volume Mixer");

            if mixer_resp.clicked() {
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
                "Switch to light mode"
            } else {
                "Switch to dark mode"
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

            if is_engine {
                ui.add_space(5.0);

                vertical_line(ui, accent, 2.0, None, 4.0);

                ui.add_space(5.0);

                // Laid out right to left
                let stop_icon = egui::Image::new(egui::include_image!("../../assets/stop.svg"));
                if icon_text_button(ui, stop_icon, "Stop Engine", Some(egui::Color32::from_rgb(185, 48, 48)))
                    .on_hover_text("Stop all audio and return to the start screen")
                    .clicked()
                {
                    stop_engine();
                }

                let save_as_icon = egui::Image::new(egui::include_image!("../../assets/save-new.svg"));
                if icon_text_button(ui, save_as_icon, "Save As", None)
                    .on_hover_text("Save this setup as a new config")
                    .clicked()
                {
                    save_config();
                }

                if has_active_config {
                    let save_icon = egui::Image::new(egui::include_image!("../../assets/save.svg"));
                    if icon_text_button(ui, save_icon, "Save", None)
                        .on_hover_text("Update the loaded config")
                        .clicked()
                    {
                        update_config();
                    }
                }

                // Only when there is room for it next to the buttons
                if ui.available_width() > 260.0 {
                    ui.add_space(10.0);
                    mic_cable_hint(ui);
                }
            }
        });
    });
}
