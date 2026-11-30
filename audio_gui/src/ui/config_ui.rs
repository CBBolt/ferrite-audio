use std::path::{Path, PathBuf};

use audio_core::{ConfigSummary};

use crate::theme::{app_theme, is_dark};
use crate::ui::{icon_button, horizontal_line};

#[derive(Debug, Clone)]
pub enum ConfigCardOutcome {
    LoadConfig(PathBuf),
    DeletedConfig(PathBuf),
    DeleteError(String),
}

/// Renders a square configuration card using `egui::Frame` with internal
/// sub-frames and delete/confirmation controls inside the card.
pub fn config_card_ui<F>(
    ui: &mut egui::Ui,
    item: &ConfigSummary,
    accent: egui::Color32,
    pending_delete: &mut Option<PathBuf>,
    delete_fn: F,
) -> Option<ConfigCardOutcome>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    let card_size = 120.0;
    let is_confirming = pending_delete.as_deref() == Some(item.path.as_path());
    let mut outcome = None;

    let theme = app_theme(ui.ctx());
    let confirm_fill = 
        if is_dark(ui.ctx()) { egui::Color32::from_rgb(52, 28, 30) } 
        else { egui::Color32::from_rgb(242, 172, 178) };

    let card_frame = egui::Frame::group(ui.style())
        .fill(if is_confirming {
            confirm_fill
        } else {
            ui.visuals().faint_bg_color
        })
        .stroke(egui::Stroke::new(
            1.0_f32,
            if is_confirming {
                egui::Color32::from_rgb(180, 50, 50)
            } else {
                ui.visuals().widgets.noninteractive.bg_stroke.color
            },
        ))
        .rounding(6.0)
        .inner_margin(egui::Margin::same(12.0));

    card_frame.show(ui, |ui| {
        ui.set_min_size(egui::vec2(card_size, card_size));
        ui.set_max_size(egui::vec2(card_size, card_size));

        ui.vertical(|ui| {
            let row_width = ui.available_width();
            if row_width.is_finite() && row_width > 0.0 {
                ui.allocate_ui_with_layout(
                    egui::vec2(row_width, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        // 1st added = furthest right
                        if is_confirming {
                            let cross_icon =
                                egui::Image::new(egui::include_image!("../../assets/cross.svg"));
                            let cross_resp =
                                icon_button(ui, cross_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, None);
                            if cross_resp.clicked() {
                                *pending_delete = None;
                            }

                            let trash_icon =
                                egui::Image::new(egui::include_image!("../../assets/check.svg"));
                            let trash_resp =
                                icon_button(ui, trash_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, 
                                Some(egui::Color32::from_rgb(180, 50, 50)));
                            
                            if trash_resp.on_hover_text("Confirm Delete").clicked() {
                                match delete_fn(&item.path) {
                                    Ok(()) => {
                                        *pending_delete = None;
                                        outcome = Some(ConfigCardOutcome::DeletedConfig(item.path.clone()));
                                    }
                                    Err(err) => {
                                        outcome = Some(ConfigCardOutcome::DeleteError(format!(
                                            "Failed to delete {}: {err}",
                                            item.file_name
                                        )));
                                    }
                                }
                            }
                        } else {
                            let delete_icon =
                                egui::Image::new(egui::include_image!("../../assets/trash.svg"));
                            let delete_resp =
                                icon_button(ui, delete_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, None);
                            delete_resp.clone().on_hover_text("Delete Config");
                            if delete_resp.clicked() {
                                *pending_delete = Some(item.path.clone());
                            }
                        }

                        // 2nd added = to the left of delete/confirm
                        if !is_confirming {
                            let load_icon =
                                egui::Image::new(egui::include_image!("../../assets/out.svg"));
                            let load_resp =
                                icon_button(ui, load_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, None);
                            load_resp.clone().on_hover_text("Load Config");
                            if load_resp.clicked() {
                                outcome = Some(ConfigCardOutcome::LoadConfig(item.path.clone()));
                            }
                        }
                    },
                );
            }

            horizontal_line(ui, accent, 2.0, None, 4.0);

            ui.add_space(4.0);

            // 1. Header frame: config name + file name
            egui::Frame::default()
                .fill(theme.card_fill)
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.strong(&item.config_name);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&item.file_name).small().weak(),
                        )
                        .truncate(),
                    );
                });

            ui.add_space(6.0);

            // 2. Specs frame: mic, channels, monitor
            let mic = if item.mic_device.is_empty() {
                "None"
            } else {
                item.mic_device.as_str()
            };
            let monitor = if item.monitor_device.is_empty() {
                "None"
            } else {
                item.monitor_device.as_str()
            };

            egui::Frame::default()
                .fill(theme.card_fill)
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    ui.horizontal(|ui| {
                        let mic_image = egui::Image::new(egui::include_image!("../../assets/microphone.svg"));
                        let tinted_image = mic_image
                            .tint(theme.text_primary)
                            .max_size(egui::vec2(10.0, 10.0));

                        ui.add(tinted_image);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("{mic}")).small(),
                            )
                            .truncate(),
                        );
                    });

                    ui.horizontal(|ui| {
                        let channel_image = egui::Image::new(egui::include_image!("../../assets/speaker.svg"));
                        let tinted_image = channel_image
                            .tint(theme.text_primary)
                            .max_size(egui::vec2(10.0, 10.0));

                        ui.add(tinted_image);
                        ui.add(egui::Label::new(
                            egui::RichText::new(format!("{}", item.channel_count))
                                .small(),
                        ));
                    });

                    ui.horizontal(|ui| {
                        let monitor_image = egui::Image::new(egui::include_image!("../../assets/speaker-sound.svg"));
                        let tinted_image = monitor_image
                            .tint(theme.text_primary)
                            .max_size(egui::vec2(10.0, 10.0));

                        ui.add(tinted_image);

                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("{monitor}")).small(),
                            )
                            .truncate(),
                        );
                    })
                });
        });
    });

    outcome
}