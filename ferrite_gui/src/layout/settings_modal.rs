use crate::config::DEFAULT_ACCENT_COLOR;
use crate::theme::{app_theme, ThemeMode};
use crate::ui::{dialog_buttons, horizontal_line};

/// Edits made in the Settings window, kept separate until Apply is pressed.
#[derive(Clone)]
pub struct SettingsDraft {
    pub input: String,
    pub monitor: String,
    pub theme: ThemeMode,
    pub accent_color: [u8; 3],
    pub manage_virtual_devices: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    None,
    Apply,
    /// Restart the mic and monitor streams, e.g. after re-plugging a device.
    ReconnectDevices,
}

fn is_physical(device: &str) -> bool {
    let name = device.trim_start().to_lowercase();
    !name.starts_with("voicemeeter") && !name.starts_with("cable")
}

fn device_combo(ui: &mut egui::Ui, id: &str, label: &str, devices: &[String], selected: &mut String) {
    ui.label(label);
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(if selected.is_empty() {
            "None selected"
        } else {
            selected.as_str()
        })
        .truncate()
        .show_ui(ui, |ui| {
            for dev in devices.iter().filter(|dev| is_physical(dev)) {
                ui.selectable_value(selected, dev.clone(), dev);
            }
        });
}

pub fn render_settings_modal(
    ctx: &egui::Context,
    show_settings: &mut bool,
    input_devices: &[String],
    output_devices: &[String],
    engine_running: bool,
    draft: &mut SettingsDraft,
) -> SettingsAction {
    let mut action = SettingsAction::None;
    if !*show_settings {
        return action;
    }

    let screen_rect = ctx.screen_rect();
    let theme = app_theme(ctx);
    let [r, g, b] = draft.accent_color;
    let accent = egui::Color32::from_rgb(r, g, b);

    // Dim the app and swallow clicks behind the window
    let backdrop_response = egui::Area::new(egui::Id::new("modal_backdrop"))
        .order(egui::Order::Background)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (_, rect) = ui.allocate_space(screen_rect.size());
            let response = ui.interact(rect, ui.id().with("interaction"), egui::Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));
            response
        });
    if backdrop_response.inner.clicked() {
        *show_settings = false;
    }

    let section = |ui: &mut egui::Ui, title: &str| {
        ui.label(egui::RichText::new(title).size(15.0).strong());
        horizontal_line(ui, accent, 1.5, None, 4.0);
        ui.add_space(4.0);
    };
    let note = |ui: &mut egui::Ui, text: &str| {
        ui.label(egui::RichText::new(text).size(11.5).color(theme.text_muted));
    };

    let mut open = true;
    egui::Window::new("Settings")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen_rect.center())
        .show(ctx, |ui| {
            ui.set_width(400.0);
            ui.add_space(4.0);

            section(ui, "Devices");
            device_combo(ui, "modal_input_combo", "Microphone (input)", input_devices, &mut draft.input);
            ui.add_space(6.0);
            device_combo(ui, "modal_monitor_combo", "Monitor / headphones (playback)", output_devices, &mut draft.monitor);
            if engine_running {
                ui.add_space(6.0);
                if ui
                    .button("Reconnect devices")
                    .on_hover_text("Restart the current mic and monitor, e.g. after unplugging and re-plugging one")
                    .clicked()
                {
                    action = SettingsAction::ReconnectDevices;
                }
            }

            ui.add_space(14.0);
            section(ui, "Virtual Audio");
            ui.checkbox(
                &mut draft.manage_virtual_devices,
                "Show virtual devices only while Ferrite is open",
            );
            note(ui, "Enables VB-Cable and Voicemeeter when Ferrite opens and hides them when it closes. Windows asks for admin access each time.");

            ui.add_space(14.0);
            section(ui, "Appearance");
            ui.horizontal(|ui| {
                ui.label("Theme");
                ui.selectable_value(&mut draft.theme, ThemeMode::Light, "Light");
                ui.selectable_value(&mut draft.theme, ThemeMode::Dark, "Dark");
                ui.add_space(20.0);
                ui.label("Accent color");
                ui.color_edit_button_srgb(&mut draft.accent_color);
                if draft.accent_color != DEFAULT_ACCENT_COLOR && ui.button("Reset").clicked() {
                    draft.accent_color = DEFAULT_ACCENT_COLOR;
                }
            });

            ui.add_space(16.0);
            let (confirmed, cancelled) = dialog_buttons(ui, "Apply", accent);
            if confirmed {
                action = SettingsAction::Apply;
            }
            if cancelled {
                *show_settings = false;
            }
        });

    if !open {
        *show_settings = false;
    }

    action
}
