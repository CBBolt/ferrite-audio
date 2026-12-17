use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use audio_core::{AtomicF32, AudioEngine};

use crate::theme::app_theme;
use crate::ui::{audio_meter, icon_toggle_button, rotary_dial};

/// Master / Monitor controls pinned to the bottom of the window.
pub fn render_bottom_tray(
    ctx: &egui::Context,
    show_tray: &mut bool,
    engine: &Arc<Mutex<AudioEngine>>,
    monitor_device: &str,
    master_meter_state: &mut (f32, f32),
    monitor_meter_state: &mut (f32, f32),
    accent: egui::Color32,
) {
    let theme = app_theme(ctx);
    let frame = egui::Frame::side_top_panel(&ctx.style())
        .fill(theme.card_fill)
        .inner_margin(egui::Margin::symmetric(10.0, 6.0));

    egui::TopBottomPanel::bottom("bottom_tray")
        .frame(frame)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let left = egui::Image::new(egui::include_image!("../../assets/angle-left.svg"));
                let right = egui::Image::new(egui::include_image!("../../assets/angle-right.svg"));
                icon_toggle_button(
                    ui,
                    show_tray,
                    right,
                    Some(left),
                    egui::vec2(24.0, 24.0),
                    6.0,
                    2.0,
                    Some(accent),
                    Some(accent),
                    None,
                )
                .on_hover_text(if *show_tray {
                    "Hide Master / Monitor"
                } else {
                    "Show Master / Monitor"
                });

                if !*show_tray {
                    ui.label(
                        egui::RichText::new("Master / Monitor")
                            .size(11.0)
                            .color(theme.text_muted),
                    );
                    return;
                }

                ui.add_space(10.0);
                let Ok(eng) = engine.lock() else { return };
                ui.columns(2, |cols| {
                    render_bus_control(
                        &mut cols[0],
                        egui::Image::new(egui::include_image!("../../assets/out.svg")),
                        "Master",
                        "to CABLE Input",
                        &eng.master_volume,
                        &eng.master_out_consumer,
                        master_meter_state,
                        accent,
                    );
                    render_bus_control(
                        &mut cols[1],
                        egui::Image::new(egui::include_image!("../../assets/headphone.svg")),
                        "Monitor",
                        &format!("to {monitor_device}"),
                        &eng.monitor_volume,
                        &eng.monitor_out_consumer,
                        monitor_meter_state,
                        accent,
                    );
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_bus_control(
    ui: &mut egui::Ui,
    image: egui::Image<'_>,
    label: &str,
    destination: &str,
    volume_atomic: &Arc<AtomicF32>,
    meter_consumer: &Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    meter_state: &mut (f32, f32),
    accent: egui::Color32,
) {
    let theme = app_theme(ui.ctx());
    ui.horizontal(|ui| {
        ui.add(image.tint(accent).max_size(egui::vec2(16.0, 16.0)));
        ui.label(
            egui::RichText::new(label)
                .size(13.0)
                .strong()
                .color(theme.text_primary),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(destination)
                    .size(11.0)
                    .color(theme.text_muted),
            )
            .truncate(),
        )
        .on_hover_text(destination);
    });

    ui.horizontal(|ui| {
        let mut vol = volume_atomic.load(Ordering::Relaxed);
        if rotary_dial(ui, &mut vol, 0.0..=2.0, None, Some(accent)).changed() {
            volume_atomic.store(vol, Ordering::Relaxed);
        }
        let width = (ui.available_width() - 12.0).max(60.0);
        audio_meter(ui, meter_consumer, meter_state, egui::vec2(width, 16.0), false, accent);
    });
}
