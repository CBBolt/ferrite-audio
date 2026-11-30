use std::sync::{Mutex, Arc};
use std::sync::atomic::Ordering;

use audio_core::{AudioEngine, AtomicF32};
use crate::ui::{rotary_dial, audio_meter, icon_toggle_button};
use crate::UiSettings;
use crate::theme::app_theme;

pub fn render_bottom_tray(
    ui: &mut egui::Ui,
    show_tray: &mut bool,
    engine: Option<&std::sync::Arc<std::sync::Mutex<AudioEngine>>>,
    master_meter_state: &mut (f32, f32),
    monitor_meter_state: &mut (f32, f32),
    ui_settings: &UiSettings,
) {
    let [r, g, b] = ui_settings.accent_color;
    let accent = egui::Color32::from_rgb(r, g, b);

    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.add_space(60.0);
        let theme = app_theme(ui.ctx());

        let frame = egui::Frame::default()
            .fill(theme.card_fill.gamma_multiply(0.5))
            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 75, 90)))
            .rounding(8.0)
            .inner_margin(egui::Margin::symmetric(8.0, 4.0));

        frame.show(ui, |ui| {
            if !*show_tray {
                ui.set_max_width(80.0);
            }

            ui.horizontal(|ui| {
                let left = Some(egui::Image::new(egui::include_image!("../../assets/angle-left.svg")));
                let right = egui::Image::new(egui::include_image!("../../assets/angle-right.svg"));

                let response = icon_toggle_button(
                    ui,
                    show_tray,
                    right,
                    left,
                    egui::vec2(24.0, 24.0),
                    6.0,
                    2.0,
                    Some(accent),
                    Some(accent),
                    None,
                );

                let tooltip_text = if *show_tray { "Hide Tray" } else { "Show Tray" };
                response.clone().on_hover_text(tooltip_text);

                if *show_tray {
                    ui.add_space(20.0);

                    if let Some(engine_arc) = engine {
                        if let Ok(eng) = engine_arc.lock() {
                            ui.horizontal(|ui| {
                                render_bus_control(
                                    ui,
                                    "Master",
                                    &eng.master_volume,
                                    &eng.master_out_consumer,
                                    master_meter_state,
                                    accent,
                                    true,
                                );

                                ui.add_space(50.0);

                                render_bus_control(
                                    ui,
                                    "Monitor",
                                    &eng.monitor_volume,
                                    &eng.monitor_out_consumer,
                                    monitor_meter_state,
                                    accent,
                                    false
                                );
                            });
                        }
                    }
                }
            });
        });
    });
}

fn render_bus_control(
    ui: &mut egui::Ui,
    label: &str,
    volume_atomic: &Arc<AtomicF32>,
    meter_consumer: &Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    meter_state: &mut (f32, f32),
    accent: egui::Color32,
    master: bool,
) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let image = if master 
                { egui::Image::new(egui::include_image!("../../assets/out.svg")) }
                else { egui::Image::new(egui::include_image!("../../assets/headphone.svg")) };

            let tinted_image = image
                .tint(accent)
                .max_size(egui::vec2(16.0, 16.0));

            ui.add(tinted_image);

            ui.label(
                egui::RichText::new(label)
                    .size(11.0)
                    .color(ui.visuals().weak_text_color()),
            );
        });

        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let mut vol = volume_atomic.load(std::sync::atomic::Ordering::Relaxed);

                if rotary_dial(ui, &mut vol, 0.0..=2.0, None, Some(accent)).changed() {
                    volume_atomic.store(vol, Ordering::Relaxed);
                }

                ui.add_space(10.0);

                audio_meter(
                    ui,
                    meter_consumer,
                    meter_state,
                    egui::vec2(120.0, 16.0),
                    false,
                    accent,
                );
            });
        });
    });
}