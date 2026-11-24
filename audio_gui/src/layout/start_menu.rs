use audio_core::{list_saved_configs, delete_config};
use std::path::{PathBuf};

#[derive(Debug, Clone)]
pub enum StartMenuAction {
    LoadConfig(PathBuf),
    NewConfig,
    DeletedConfig(PathBuf),
}

pub fn render_start_menu(
    ui: &mut egui::Ui,
    aux_channels: &mut usize,
    pending_delete: &mut Option<PathBuf>,
) -> Option<StartMenuAction> {
    const MAX_AUX_CHANNELS: usize = 6;
    let mut action = None;
    let mut error_msg = None;

    *aux_channels = (*aux_channels).min(MAX_AUX_CHANNELS);

    ui.vertical(|ui| {
        ui.heading("Audio Engine Menu");
        ui.add_space(6.0);

        match list_saved_configs() {
            Ok(configs) if configs.is_empty() => {
                ui.weak("No saved configs found.");
            }
            Ok(configs) => {
                for item in configs {
                    let is_confirming = pending_delete.as_ref() == Some(&item.path);

                    ui.horizontal(|ui| {
                        // 1. Clickable config card
                        let card_resp = ui.group(|ui| {
                            ui.set_min_width((ui.available_width() - 140.0).max(0.0));
                            ui.vertical(|ui| {
                                ui.strong(&item.config_name);
                                ui.weak(&item.file_name);
                                ui.label(format!(
                                    "Mic: {} | Channels: {} | Monitor: {}",
                                    if item.mic_device.is_empty() {
                                        "None"
                                    } else {
                                        &item.mic_device
                                    },
                                    item.channel_count,
                                    if item.monitor_device.is_empty() {
                                        "None"
                                    } else {
                                        &item.monitor_device
                                    },
                                ));
                            });
                        });

                        let card_click_resp = ui.interact(
                            card_resp.response.rect,
                            ui.id().with("config_card").with(&item.path),
                            egui::Sense::click(),
                        );

                        if card_click_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        if card_click_resp.clicked() {
                            action = Some(StartMenuAction::LoadConfig(item.path.clone()));
                        }

                        // 2. Delete / confirmation buttons outside the card
                        if is_confirming {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Confirm Delete").color(egui::Color32::WHITE),
                                    )
                                    .fill(egui::Color32::from_rgb(180, 50, 50)),
                                )
                                .clicked()
                            {
                                match delete_config(&item.path) {
                                    Ok(()) => {
                                        *pending_delete = None;
                                        action = Some(StartMenuAction::DeletedConfig(item.path.clone()));
                                    }
                                    Err(err) => {
                                        error_msg = Some(format!(
                                            "Failed to delete {}: {err}",
                                            item.file_name
                                        ));
                                    }
                                }
                            }

                            if ui.small_button("Cancel").clicked() {
                                *pending_delete = None;
                            }
                        } else if ui.small_button("Delete").clicked() {
                            *pending_delete = Some(item.path.clone());
                        }
                    });

                    ui.add_space(4.0);
                }
            }
            Err(err) => {
                error_msg = Some(format!("Failed to list configs: {err}"));
            }
        }

        if let Some(msg) = error_msg {
            ui.add_space(4.0);
            ui.colored_label(egui::Color32::from_rgb(220, 90, 90), msg);
        }

        ui.add_space(8.0);
        ui.separator();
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
            action = Some(StartMenuAction::NewConfig);
        }
    });

    action
}