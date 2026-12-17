use std::path::PathBuf;

use audio_core::{list_saved_configs, ConfigSummary, delete_config, MAX_AUX_CHANNELS};
use crate::ui::{config_card_ui, ConfigCardOutcome, framed_slider, SliderStyle, vertical_line};
use crate::theme::app_theme;
use crate::config::UiSettings;

#[derive(Debug, Clone)]
pub enum StartMenuAction {
    LoadConfig(PathBuf),
    NewConfig,
    DeletedConfig(PathBuf),
}

/// Saved configs plus the egui time they were read at.
type ConfigCache = (f64, Vec<ConfigSummary>);

fn config_cache_id() -> egui::Id {
    egui::Id::new("saved_configs_cache")
}

/// Reads the saved configs at most once a second instead of on every frame.
fn cached_configs(ui: &egui::Ui) -> Result<Vec<ConfigSummary>, String> {
    let now = ui.input(|i| i.time);
    if let Some((read_at, configs)) = ui.data(|d| d.get_temp::<ConfigCache>(config_cache_id())) {
        if now - read_at < 1.0 {
            return Ok(configs);
        }
    }
    let configs = list_saved_configs().map_err(|e| e.to_string())?;
    ui.data_mut(|d| d.insert_temp(config_cache_id(), (now, configs.clone())));
    Ok(configs)
}

pub fn render_start_menu(
    ui: &mut egui::Ui,
    aux_channels: &mut usize,
    show_help: &mut bool,
    mut pending_delete: &mut Option<PathBuf>,
    ui_settings: &UiSettings,
) -> Option<StartMenuAction> {
    let mut action = None;
    let mut error_msg = None;

    let theme = app_theme(ui.ctx());
    let [r, g, b] = ui_settings.accent_color;
    let accent = egui::Color32::from_rgb(r, g, b);

    *aux_channels = (*aux_channels).min(MAX_AUX_CHANNELS);

    ui.vertical(|ui| {
        let session_card_width = 180.0;

        ui.with_layout(
            egui::Layout::left_to_right(egui::Align::TOP),
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);

                ui.vertical(|ui| {

                    // 1. Left: New Session card
                    egui::Frame::default()
                        .fill(ui.visuals().faint_bg_color)
                        .stroke(egui::Stroke::new(1.0_f32, theme.border))
                        .rounding(6.0)
                        .inner_margin(egui::Margin::same(12.0))
                        .show(ui, |ui| {
                            ui.set_width(session_card_width);
                            ui.set_max_width(session_card_width);

                            ui.vertical(|ui| {
                                ui.strong("New Session");
                                ui.add_space(6.0);

                                let style = SliderStyle {
                                    accent,
                                    frame_fill: theme.card_fill,
                                    frame_stroke: egui::Stroke::new(1.0_f32, theme.border),
                                    ..Default::default()
                                };

                                framed_slider(
                                    ui,
                                    "Aux Channels",
                                    aux_channels,
                                    0..=MAX_AUX_CHANNELS,
                                    style,
                                );

                                ui.add_space(6.0);

                                ui.label(
                                    egui::RichText::new(format!(
                                        "Total slots: {}",
                                        1 + *aux_channels,
                                    ))
                                    .weak(),
                                );

                                ui.add_space(5.0);

                                ui.horizontal(|ui| {
                                    ui.horizontal(|ui| {
                                        let mic_image = egui::Image::new(egui::include_image!("../../assets/microphone.svg"));
                                        let tinted_image = mic_image
                                            .tint(theme.text_primary)
                                            .max_size(egui::vec2(16.0, 16.0));

                                        ui.add(tinted_image);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new("1"),
                                            )
                                        );
                                    });

                                    vertical_line(ui, theme.text_primary, 2.0, None, 4.0);

                                    ui.horizontal(|ui| {
                                        let speaker_image = egui::Image::new(egui::include_image!("../../assets/speaker.svg"));
                                        let tinted_image = speaker_image
                                            .tint(theme.text_primary)
                                            .max_size(egui::vec2(16.0, 16.0));

                                        ui.add(tinted_image);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(format!("{}", *aux_channels)),
                                            )
                                        );
                                    });
                                });

                                ui.add_space(10.0);

                                let launch_btn = egui::Button::new(
                                    egui::RichText::new("🚀 Launch Audio Engine")
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(accent)
                                .rounding(6.0)
                                .min_size(egui::vec2(ui.available_width(), 32.0));

                                if ui.add(launch_btn).clicked() {
                                    action = Some(StartMenuAction::NewConfig);
                                }
                            });
                        });

                    ui.add_space(12.0);

                    let help_btn = egui::Button::new(
                        egui::RichText::new("Start Here / Help")
                            .color(theme.text_primary),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::new(1.0_f32, theme.border))
                    .rounding(6.0);

                    if ui.add_sized(egui::vec2(session_card_width + 24.0, 32.0), help_btn).clicked() {
                        *show_help = true;
                    }

                });
                
                vertical_line(ui, accent, 2.0, None, 4.0);

                // 2. Right: Saved configs horizontal scroll area + status
                ui.vertical(|ui| {
                    ui.strong("Saved Configs");
                    ui.add_space(6.0);

                    ui.set_max_width(ui.available_width());

                    match cached_configs(ui) {
                        Ok(configs) if configs.is_empty() => {
                            ui.weak("No saved configs found.");
                        }
                        Ok(configs) => {
                            egui::ScrollArea::horizontal()
                                .id_salt("saved_configs_hscroll")
                                .auto_shrink([false, true])
                                .max_height(220.0)
                                .show(ui, |ui| {
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::TOP),
                                        |ui| {
                                            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);

                                            for item in &configs {
                                                if let Some(card_outcome) = config_card_ui(
                                                    ui,
                                                    item,
                                                    accent,
                                                    &mut pending_delete,
                                                    |path| delete_config(path).map_err(|e| e.to_string()),
                                                ) {
                                                    match card_outcome {
                                                        ConfigCardOutcome::LoadConfig(path) => {
                                                            action = Some(StartMenuAction::LoadConfig(path));
                                                        }
                                                        ConfigCardOutcome::DeletedConfig(path) => {
                                                            ui.data_mut(|d| d.remove::<ConfigCache>(config_cache_id()));
                                                            action = Some(StartMenuAction::DeletedConfig(path));
                                                        }
                                                        ConfigCardOutcome::DeleteError(msg) => {
                                                            error_msg = Some(msg);
                                                        }
                                                    }
                                                }
                                            }
                                        },
                                    );
                                });
                        }
                        Err(err) => {
                            error_msg = Some(format!("Failed to list configs: {err}"));
                        }
                    }

                    if let Some(msg) = error_msg {
                        ui.add_space(4.0);
                        ui.colored_label(egui::Color32::from_rgb(220, 90, 90), msg);
                    }
                });
            },
        );
    });

    action
}
