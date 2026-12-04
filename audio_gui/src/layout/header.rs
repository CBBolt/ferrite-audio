use crate::theme::{app_theme, is_dark, set_app_theme, ThemeMode};
use crate::ui::{icon_button, icon_toggle_button, vertical_line, mic_cable_notice_frame};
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
        let ferrite_image = 
            egui::Image::new(egui::include_image!("../../assets/ferrite.svg"));

        ui.add(ferrite_image);

        ui.heading("Ferrite - Studio Mixer");
        ui.add_space(20.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.horizontal(|ui| {
                let question_icon =
                    egui::Image::new(egui::include_image!("../../assets/question.svg"));
                let question_resp =
                    icon_button(ui, question_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
                question_resp.clone().on_hover_text("Quick Help");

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
                gear_resp.clone().on_hover_text("Settings / Devices");

                if gear_resp.clicked() {
                    *show_settings = true;
                    refresh_devices(); 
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

            if is_engine {
                ui.add_space(5.0);

                vertical_line(ui, accent, 2.0, None, 4.0);

                ui.add_space(5.0);

                ui.horizontal(|ui| {
                    let stop_icon =
                        egui::Image::new(egui::include_image!("../../assets/stop.svg"));
                    let stop_resp =
                        icon_button(ui, stop_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
                    stop_resp.clone().on_hover_text("Stop Engine");

                    if stop_resp.clicked() {
                        stop_engine();
                    }

                    let config_icon =
                        egui::Image::new(egui::include_image!("../../assets/save-new.svg"));
                    let config_resp =
                        icon_button(ui, config_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
                    config_resp.clone().on_hover_text("Save Config As...");

                    if config_resp.clicked() {
                        save_config();
                    }

                    if has_active_config {
                        let update_icon =
                            egui::Image::new(egui::include_image!("../../assets/save.svg"));
                        let update_resp =
                            icon_button(ui, update_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
                        update_resp.clone().on_hover_text("Update Active Config");

                        if update_resp.clicked() {
                            update_config();
                        }
                    }

                    ui.add_space(10.0);
                    mic_cable_notice_frame(ui, accent);
                });
            }
        });
    });
}