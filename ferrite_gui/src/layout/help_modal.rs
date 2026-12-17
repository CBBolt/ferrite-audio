use audio_core::{open_win11_volume_mixer, EffectTypeSelection};

use crate::theme::app_theme;
use crate::ui::{
    contrast_text, dummy_apps_routing_frame, dummy_channel_strip_ui, dummy_system_routing_frame,
    horizontal_line, icon_text_button,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum HelpTab {
    #[default]
    QuickStart,
    Channels,
    Routing,
    Effects,
    ConfigsAndSettings,
    Troubleshooting,
}

impl HelpTab {
    const ALL: [(HelpTab, &'static str); 6] = [
        (HelpTab::QuickStart, "Quick Start"),
        (HelpTab::Channels, "Channels"),
        (HelpTab::Routing, "Routing"),
        (HelpTab::Effects, "Effects"),
        (HelpTab::ConfigsAndSettings, "Configs & Settings"),
        (HelpTab::Troubleshooting, "Troubleshooting"),
    ];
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
        .fixed_size(egui::vec2(560.0, 460.0))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen_rect.center())
        .show(ctx, |ui| {
            // Tabs wrap onto a second row when they do not fit
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in HelpTab::ALL {
                    let (fill, text) = if active_tab == tab {
                        (accent, contrast_text(accent))
                    } else {
                        (ui.visuals().widgets.inactive.bg_fill, ui.visuals().text_color())
                    };
                    let button = egui::Button::new(egui::RichText::new(label).color(text))
                        .fill(fill)
                        .min_size(egui::vec2(0.0, 24.0))
                        .rounding(4.0);
                    if ui.add(button).clicked() {
                        active_tab = tab;
                    }
                }
            });

            ui.add_space(6.0);
            horizontal_line(ui, accent, 2.0, None, 4.0);
            ui.add_space(8.0);

            let scroll_height = ui.available_height().max(240.0);
            egui::ScrollArea::vertical()
                .id_salt(("help_tab_scroll", active_tab)) // each tab keeps its own position
                .max_height(scroll_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Leave room for the scroll bar
                    ui.set_width((ui.available_width() - 12.0).max(100.0));
                    match active_tab {
                        HelpTab::QuickStart => quick_start(ui, accent),
                        HelpTab::Channels => channels(ui, accent),
                        HelpTab::Routing => routing(ui, accent),
                        HelpTab::Effects => effects(ui, accent),
                        HelpTab::ConfigsAndSettings => configs_and_settings(ui),
                        HelpTab::Troubleshooting => troubleshooting(ui),
                    }
                    ui.add_space(10.0);
                });
        });

    ctx.data_mut(|d| d.insert_temp(active_tab_id, active_tab));

    if !open {
        *show_help = false;
    }
}

// --- Building blocks ---

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).size(15.0).strong());
    ui.add_space(2.0);
}

fn gap(ui: &mut egui::Ui) {
    ui.add_space(14.0);
}

/// "Term: explanation" line with the term emphasized.
fn term(ui: &mut egui::Ui, name: &str, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.strong(format!("{name}:"));
        ui.label(text);
    });
}

/// Numbered instruction with an optional explanation underneath.
fn step(ui: &mut egui::Ui, number: usize, title: &str, detail: &str, accent: egui::Color32) {
    let theme = app_theme(ui.ctx());
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 11.0, accent);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number,
            egui::FontId::proportional(13.0),
            contrast_text(accent),
        );
        ui.vertical(|ui| {
            ui.add(egui::Label::new(egui::RichText::new(title).strong()).wrap());
            ui.add(egui::Label::new(egui::RichText::new(detail).size(12.5).color(theme.text_muted)).wrap());
        });
    });
    ui.add_space(6.0);
}

/// Problem with a list of things to check, in order.
fn problem(ui: &mut egui::Ui, title: &str, checks: &[&str]) {
    let theme = app_theme(ui.ctx());
    egui::Frame::default()
        .fill(theme.card_fill)
        .rounding(6.0)
        .stroke(egui::Stroke::new(1.0_f32, theme.border))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(title);
            for check in checks {
                ui.label(format!("• {check}"));
            }
        });
    ui.add_space(4.0);
}

/// Chain of boxes joined by arrows. The stop at `highlight` is filled with the accent.
fn signal_path(ui: &mut egui::Ui, stops: &[&str], highlight: usize, accent: egui::Color32) {
    let theme = app_theme(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (i, stop) in stops.iter().enumerate() {
            if i > 0 {
                ui.add(
                    egui::Image::new(egui::include_image!("../../assets/angle-right.svg"))
                        .fit_to_exact_size(egui::Vec2::splat(12.0))
                        .tint(theme.text_muted),
                );
            }
            let (fill, text) = if i == highlight {
                (accent, contrast_text(accent))
            } else {
                (theme.row_selected_fill, theme.text_primary)
            };
            egui::Frame::default()
                .fill(fill)
                .rounding(5.0)
                .inner_margin(egui::Margin::symmetric(7.0, 4.0))
                .show(ui, |ui| ui.label(egui::RichText::new(*stop).size(11.5).color(text)));
        }
    });
}

fn volume_mixer_button(ui: &mut egui::Ui) {
    let icon = egui::Image::new(egui::include_image!("../../assets/mixer.svg"));
    if icon_text_button(ui, icon, "Open Windows Volume Mixer", None).clicked() {
        open_win11_volume_mixer();
    }
}

// --- Tabs ---

fn quick_start(ui: &mut egui::Ui, accent: egui::Color32) {
    ui.label("Ferrite mixes your microphone with sound from your apps, adds effects, and sends the result to other apps as if it were a microphone.");
    gap(ui);

    section(ui, "Example: play a YouTube video through your mic");
    step(ui, 1, "Start Ferrite with 1 aux channel",
        "On the start screen, set Aux Channels to 1 and click Launch Audio Engine. Your mic is already on the first card.", accent);
    step(ui, 2, "Send the browser to a virtual cable",
        "Start playing the video so the browser shows up in the Windows Volume Mixer. Expand it there and set its Output device to Voicemeeter In 1.", accent);
    ui.horizontal(|ui| {
        ui.add_space(30.0);
        volume_mixer_button(ui);
    });
    ui.add_space(8.0);
    step(ui, 3, "Pick that same cable on Aux 1",
        "Click Choose device... on the Aux 1 card and select Voicemeeter In 1. The meter moves when sound arrives.", accent);
    step(ui, 4, "Use CABLE Output as the mic in your other app",
        "In Discord, Zoom, OBS or a game, set the microphone (input device) to CABLE Output. Others now hear your voice and the video.", accent);
    step(ui, 5, "Turn on Monitor to hear the video yourself",
        "The browser no longer plays through your speakers, so click Monitor on the Aux 1 card to hear it in your headphones.", accent);
    gap(ui);

    section(ui, "Two outputs to remember");
    term(ui, "Master", "what other people hear. It goes to CABLE Input, and apps pick it up as CABLE Output.");
    term(ui, "Monitor", "what you hear. It goes to the headphones chosen in Settings.");
    gap(ui);

    ui.label("Only want effects on your voice? Launch with 0 aux channels, add effects on the Microphone card, and do step 4.");
}

fn channels(ui: &mut egui::Ui, accent: egui::Color32) {
    ui.label("Each card is one sound source. The first is your microphone; aux channels capture sound from apps. This card is safe to practice on and does not affect your audio:");
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        dummy_channel_strip_ui(ui, "help_routing_preview", true, accent);
    });
    gap(ui);

    section(ui, "Top of the card");
    term(ui, "Color bar", "changes the channel color.");
    term(ui, "Speaker or mic icon", "changes the device this channel captures.");
    term(ui, "Name", "click it to rename the channel.");
    term(ui, "Square", "stops the channel and removes its device.");
    term(ui, "Green / red dot", "turns the channel on or off and keeps its device.");
    gap(ui);

    section(ui, "Sound controls");
    term(ui, "Effects", "add effects, then click one to adjust or remove it.");
    term(ui, "Volume and Pan", "drag left or right. Volume 1.0 is unchanged; Pan 0.0 is centered.");
    term(ui, "Mute", "silences the channel everywhere.");
    term(ui, "Master and Monitor", "choose who hears this channel: other people, you, or both.");
}

fn routing(ui: &mut egui::Ui, accent: egui::Color32) {
    section(ui, "How sound travels");
    ui.label("What other people hear:");
    signal_path(ui, &["Browser", "Voicemeeter In 1", "Aux 1", "Master", "CABLE Output", "Discord"], 3, accent);
    ui.add_space(6.0);
    ui.label("What you hear:");
    signal_path(ui, &["Browser", "Voicemeeter In 1", "Aux 1", "Monitor", "Your headphones"], 3, accent);
    gap(ui);

    section(ui, "Capture one app");
    ui.label("In the Windows Volume Mixer, set the app's Output to a Voicemeeter device, then choose the same device on an aux channel. Use a different one (In 1, In 2, ...) for each app you want to control separately.");
    ui.add_space(6.0);
    volume_mixer_button(ui);
    ui.add_space(8.0);
    dummy_apps_routing_frame(ui, "help_routing_apps");
    gap(ui);

    section(ui, "Capture the whole computer");
    ui.label("Set the System output to a Voicemeeter device instead. Every app left on Default is then captured together, including voice chat, so set your chat app's output to your headphones to avoid sending people their own voices.");
    ui.add_space(8.0);
    dummy_system_routing_frame(ui, "help_routing_system", accent);
    gap(ui);

    section(ui, "When you are done");
    ui.label("Windows remembers these choices. If an app is silent after you close Ferrite, set its Output back to Default in the Volume Mixer.");
}

fn effects(ui: &mut egui::Ui, accent: egui::Color32) {
    let theme = app_theme(ui.ctx());
    ui.label("Effects run from top to bottom, so order matters. For voice, put Noise Gate first and Limiter last. The colored values are good starting points.");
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

fn configs_and_settings(ui: &mut egui::Ui) {
    section(ui, "Saving your setup");
    ui.label("A config stores the whole mixer: devices, channel names and colors, volume, pan, mute, Master / Monitor choices, and effects.");
    ui.add_space(4.0);
    term(ui, "Save As", "stores the current setup as a new config.");
    term(ui, "Save", "updates the config you loaded. It only appears after loading or saving one.");
    term(ui, "Load", "pick a saved config on the start screen. If a device is unplugged, its card shows No device and you can choose another.");
    gap(ui);

    section(ui, "Devices");
    term(ui, "Microphone and Monitor", "your real mic and headphones. Changing one only restarts that device.");
    term(ui, "Reconnect devices", "restarts both, for example after unplugging a headset. It appears while the engine is running.");
    gap(ui);

    section(ui, "Virtual audio");
    term(ui, "Show virtual devices only while Ferrite is open", "keeps the VB-Cable and Voicemeeter devices out of your Windows sound menus when you are not using them. Windows asks for admin access when Ferrite opens and closes.");
    gap(ui);

    section(ui, "Appearance");
    term(ui, "Theme", "light or dark. The sun / moon button in the top bar changes the same setting.");
    term(ui, "Accent color", "the highlight color used across the app.");
}

fn troubleshooting(ui: &mut egui::Ui) {
    problem(ui, "Other people can't hear me", &[
        "Your chat app must use CABLE Output as its microphone, not your real mic.",
        "Master must be on for the channel, and Mute off.",
        "Check the Master volume and meter at the bottom of the window. If the meter moves, Ferrite is sending sound and the problem is in the other app.",
    ]);
    problem(ui, "Others hear my voice, but music cuts out or sounds bad", &[
        "Turn off noise suppression and echo cancellation in the chat app. They treat music as noise and remove it.",
    ]);
    problem(ui, "An aux channel's meter doesn't move", &[
        "The app's Output in the Volume Mixer and the device on the card must be the same, for example both Voicemeeter In 1.",
        "The app has to be playing sound. Some apps need a restart after changing their output.",
    ]);
    problem(ui, "My mic's meter doesn't move", &[
        "Click the mic icon on the Microphone card and check that the right device is selected.",
        "In Windows Settings > Privacy & security > Microphone, allow desktop apps to use the microphone.",
    ]);
    problem(ui, "I can't hear an app any more", &[
        "Its sound now goes to a virtual cable. Turn on Monitor for its channel.",
        "Check that Settings > Monitor / headphones is the device you are wearing.",
        "If Ferrite is closed, set the app's Output back to Default in the Volume Mixer.",
    ]);
    problem(ui, "Echo or feedback", &[
        "Use headphones. With speakers, your mic picks up everything you play.",
        "Don't capture your Monitor device on an aux channel and send it to Monitor; the sound loops.",
        "Turn off Monitor on the Microphone card if hearing yourself is distracting.",
    ]);
    problem(ui, "Voicemeeter or CABLE devices are missing", &[
        "Open a device menu again; the list refreshes each time.",
        "Restart Ferrite. It checks both products at startup and offers to enable or install what is missing.",
    ]);
}
