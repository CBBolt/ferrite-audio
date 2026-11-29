use crate::ui::horizontal_line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HelpTab {
    GettingStarted,
    Routing,
    Shortcuts,
    Test1,
    Test2,
    Test3,
    Test4,
    Test5,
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

    // Dim background overlay and absorb clicks so they don't pass through
    let backdrop_response = egui::Area::new(egui::Id::new("help_modal_backdrop"))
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
        *show_help = false;
    }

    let active_tab_id = egui::Id::new("help_modal_active_tab");
    let mut active_tab = ctx.data_mut(|d| *d.get_temp_mut_or_default::<HelpTab>(active_tab_id));

    let mut open = true;
    egui::Window::new("Help")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen_rect.center())
        .show(ctx, |ui| {
            ui.set_min_size(egui::vec2(420.0, 280.0));
            ui.set_max_width(420.0);

            ui.heading("Quick Help");
            ui.add_space(6.0);

            // Horizontally scrollable tab bar
            egui::ScrollArea::horizontal()
                .id_salt("help_modal_tabs_hscroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (tab, label) in [
                            (HelpTab::GettingStarted, "Getting Started"),
                            (HelpTab::Routing, "Audio Routing"),
                            (HelpTab::Shortcuts, "Shortcuts"),
                            (HelpTab::Test1, "Shortcuts 1"),
                            (HelpTab::Test2, "Shortcuts 2"),
                            (HelpTab::Test3, "Shortcuts 3"),
                            (HelpTab::Test4, "Shortcuts 4"),
                            (HelpTab::Test5, "Shortcuts 5"),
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
                            .min_size(egui::vec2(0.0, 28.0))
                            .rounding(4.0);

                            if ui.add(btn).clicked() {
                                active_tab = tab;
                            }
                        }
                    });
                });

            ui.add_space(8.0);
            horizontal_line(ui, accent, 1.0, None, 4.0);
            ui.add_space(10.0);

            // Per-tab instructions
            match active_tab {
                HelpTab::GettingStarted => {
                    ui.strong("Starting a Session");
                    ui.add_space(4.0);
                    ui.label("Choose how many auxiliary channels you need and launch a new session, or load a saved config.");
                }
                HelpTab::Routing => {
                    ui.strong("Inputs, Monitor & Aux Channels");
                    ui.add_space(4.0);
                    ui.label("Assign your microphone input and monitor playback device, and configure per-channel names and colors in your config.");
                }
                HelpTab::Shortcuts => {
                    ui.strong("Tips & Controls");
                    ui.add_space(4.0);
                    ui.label("Click outside the modal or use the close button to return to your session.");
                }
                HelpTab::Test1 => {
                    ui.strong("Tips & Controls");
                    ui.add_space(4.0);
                    ui.label("Click outside the modal or use the close button to return to your session.");
                }
                HelpTab::Test2 => {
                    ui.strong("Tips & Controls");
                    ui.add_space(4.0);
                    ui.label("Click outside the modal or use the close button to return to your session.");
                }
                HelpTab::Test3 => {
                    ui.strong("Tips & Controls");
                    ui.add_space(4.0);
                    ui.label("Click outside the modal or use the close button to return to your session.");
                }
                HelpTab::Test4 => {
                    ui.strong("Tips & Controls");
                    ui.add_space(4.0);
                    ui.label("Click outside the modal or use the close button to return to your session.");
                }
                HelpTab::Test5 => {
                    ui.strong("Tips & Controls");
                    ui.add_space(4.0);
                    ui.label("Click outside the modal or use the close button to return to your session.");
                }
            }
        });

    ctx.data_mut(|d| d.insert_temp(active_tab_id, active_tab));

    if !open {
        *show_help = false;
    }
}