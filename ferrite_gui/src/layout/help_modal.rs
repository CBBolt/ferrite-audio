use audio_core::{EffectTypeSelection};
use crate::ui::{horizontal_line, dummy_channel_strip_ui, 
    dummy_system_routing_frame, dummy_apps_routing_frame};
use crate::theme::app_theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HelpTab {
    GettingStarted,
    Routing,
    Configs,
    Settings,
    Effects,
}

impl Default for HelpTab {
    fn default() -> Self {
        Self::GettingStarted
    }
}

pub fn render_help_modal(
    ctx: &egui::Context,
    show_help: &mut bool,
    accent_color: &mut [u8; 3],
) {
    if !*show_help {
        return;
    }

    let screen_rect = ctx.screen_rect();
    let [r, g, b] = *accent_color;
    let accent = egui::Color32::from_rgb(r, g, b);

    let theme = app_theme(ctx);

    // Dim background overlay behind the modal window
    let backdrop_response = egui::Area::new(egui::Id::new("help_modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (_, rect) = ui.allocate_space(screen_rect.size());
            let response = ui.interact(rect, ui.id().with("interaction"), egui::Sense::click());

            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));

            response
        });

    if backdrop_response.inner.clicked() {
        *show_help = false;
    }

    let active_tab_id = egui::Id::new("help_modal_active_tab");
    let mut active_tab = ctx.data_mut(|d| *d.get_temp_mut_or_default::<HelpTab>(active_tab_id));

    let mut open = true;
    egui::Window::new("Help")
        .id(egui::Id::new("help_modal_window"))
        .order(egui::Order::Foreground)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(egui::vec2(440.0, 380.0))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen_rect.center())
        .show(ctx, |ui| {
            ui.heading("Quick Help");
            ui.add_space(6.0);

            // Compact horizontally scrollable tab bar
            egui::ScrollArea::horizontal()
                .id_salt("help_modal_tabs_hscroll")
                .max_height(32.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (tab, label) in [
                            (HelpTab::GettingStarted, "Getting Started"),
                            (HelpTab::Routing, "Audio Routing"),
                            (HelpTab::Effects, "Channel Effects"),
                            (HelpTab::Configs, "Saving / Loading Configs"),
                            (HelpTab::Settings, "Settings"),
                        ] {
                            let selected = active_tab == tab;
                            let btn = egui::Button::new(
                                egui::RichText::new(label).color(if selected {
                                    egui::Color32::WHITE
                                } else {
                                    ui.visuals().text_color()
                                }),
                            )
                            .fill(if selected {
                                accent
                            } else {
                                ui.visuals().widgets.inactive.bg_fill
                            })
                            .min_size(egui::vec2(0.0, 24.0))
                            .rounding(4.0);

                            if ui.add(btn).clicked() {
                                active_tab = tab;
                            }
                        }
                    });
                });

            ui.add_space(6.0);
            horizontal_line(ui, accent, 2.0, None, 4.0);
            ui.add_space(8.0);

            // Vertically scrollable instructions section
            let scroll_height = ui.available_height().max(240.0);
            egui::ScrollArea::vertical()
                .id_salt("help_tab_scroll")
                .hscroll(false)
                .vscroll(true)
                .max_height(scroll_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let content_width = ui.available_width().max(100.0);
                    ui.set_min_width(content_width);
                    ui.set_max_width(content_width);

                    match active_tab {
                        HelpTab::GettingStarted => {
                            ui.strong("Starting a Session");
                            ui.add_space(4.0);
                            ui.label("Choose how many auxiliary channels you need and launch a new session, or load a saved config.");
                        
                            ui.add_space(8.0);
                            horizontal_line(ui, theme.text_primary, 1.0, None, 4.0);
                            ui.add_space(8.0);

                            ui.strong("Inputs, Monitor & Aux Channels");
                            ui.add_space(4.0);
                            ui.label("The default input (mic) and output (monitor) device will be picked unless changed in settings.
                            \nOnce started, configure per-channel names, colors, outputs, and effects.
                            \nBelow shows the basic channel layout. Feel free to practice below:");
                            ui.add_space(8.0);

                            ui.vertical_centered(|ui| {
                                dummy_channel_strip_ui(ui, "help_routing_preview", true, accent);
                            });
                            ui.add_space(10.0);
                            ui.strong("What Each Control Does");
                            ui.add_space(4.0);
                            ui.label("• Color dot: Picks the channel accent color.");
                            ui.label("• Speaker icon: Selects the output device to capture audio from apps or the main output.");
                            ui.label("• Meter & Volume / Pan Dials: Shows live level and adjusts channel volume and pan.");
                            ui.label("• Effect Rack: Add and adjust effects to channel in real time.");
                            ui.label("• Master & Monitor: Toggles to route audio to master / monitor output.");    
                        }
                        HelpTab::Routing => {
                            ui.strong("Windows 11 Routing");
                            ui.label("Use the Windows 11 Volume Mixer button as a shortcut to the volume mixer.
                            \nSet the output of apps or the main computer output to the output device you'd like.
                            \nOnce set, the channels can pick up system or per-app audio.");

                            ui.add_space(4.0);
                            
                            horizontal_line(ui, theme.text_primary, 1.0, None, 4.0);

                            ui.add_space(8.0);
                            dummy_system_routing_frame(ui, "help_routing_system", accent);

                            ui.add_space(8.0);
                            dummy_apps_routing_frame(ui, "help_routing_apps");
                            
                            ui.label("Note: If the output device is set to Default it will be captured by the system level output device.");
                        }
                        HelpTab::Configs => {
                            ui.strong("Saving / Loading Configs");
                            ui.label("You can save and load setups to save time on starting the engine. The config will save colors, channel names, effects, and volumes.");
                            ui.label("Note: Loaded setups can also be updated or saved as other ones.");
                        }
                        HelpTab::Settings => {
                            ui.strong("Settings");
                            
                            horizontal_line(ui, accent, 1.0, None, 4.0);
                            ui.add_space(8.0);

                            ui.strong("Audio Devices");
                            ui.label("You can set the default input (mic) / output (monitor) that will be saved in configs.");
                            ui.label("Note: Opening settings will refresh and update to show connected / disconnected devices.");

                            ui.add_space(8.0);
                            horizontal_line(ui, theme.text_primary, 1.0, None, 4.0);
                            ui.add_space(8.0);

                            ui.strong("Startup");

                            ui.label("• Auto enable/disable devices: When checked, this will enable and disable the devices on startup / close.
                            \nThis can be used to declutter your computer and not show all the voicemeeter devices.
                            \nNote: This will require admin privilleges.\n");
                            ui.label("• Dark / Light Mode: This only effects the theme on startup. This can be changed at any time via the main theme button.");
                            ui.label("• Accent Color: The main accent color used throughout the app");
                        }
                        HelpTab::Effects => {
                            ui.strong("Audio Effects & Starting Values");
                            ui.add_space(4.0);
                            ui.label("Add effects to a channel rack in real time. Start with these values and adjust to taste.");
                            ui.add_space(8.0);

                            let mut effects = EffectTypeSelection::ALL;
                            effects.sort_by_key(|e| e.name());

                            for (idx, effect) in effects.iter().enumerate() {
                                if idx > 0 {
                                    ui.add_space(6.0);
                                }

                                egui::Frame::default()
                                    .fill(theme.card_fill)
                                    .rounding(6.0)
                                    .stroke(egui::Stroke::new(1.0_f32, theme.row_selected_fill))
                                    .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());

                                        ui.horizontal(|ui| {
                                            ui.strong(effect.name());
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(
                                                    egui::RichText::new(effect.best_values())
                                                        .size(11.0)
                                                        .color(accent),
                                                );
                                            });
                                        });

                                        ui.add_space(2.0);
                                        ui.label(
                                            egui::RichText::new(effect.summary())
                                                .size(12.0)
                                                .color(theme.text_muted),
                                        );
                                    });
                            }
                        }
                    }
                });
        });

    ctx.data_mut(|d| d.insert_temp(active_tab_id, active_tab));

    if !open {
        *show_help = false;
    }
}