use audio_core::{sanitize_config_name};

use crate::ui::{icon_button};

pub fn render_config_modal(
    ctx: &egui::Context,
    show_config: &mut bool,
    prefill_name: &mut Option<String>,
) -> (bool, String) {
    let mut save_clicked = false;

    if !*show_config {
        return (false, String::new());
    }

    let screen_rect = ctx.screen_rect();
    let input_id = egui::Id::new("config_file_name_input");

    // Seed the text box once when `prefill_name` is provided
    let mut config_name = ctx.data_mut(|d| {
        if let Some(seed) = prefill_name.take() {
            d.insert_persisted(input_id, seed.clone());
            seed
        } else {
            d.get_persisted_mut_or_default::<String>(input_id).clone()
        }
    });

    // Dim background overlay above standard UI, below the modal window
    let backdrop_response = egui::Area::new(egui::Id::new("modal_backdrop"))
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
        *show_config = false;
    }

    let mut open = true;
    egui::Window::new("Save Config")
        .open(&mut open)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen_rect.center())
        .show(ctx, |ui| {
            ui.set_min_size(egui::vec2(400.0, 250.0));

            ui.label("Config Name:");
            let edit_response = ui.text_edit_singleline(&mut config_name);

            if edit_response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                save_clicked = true;
            }

            match sanitize_config_name(&config_name) {
                Ok(stem) => {
                    ui.weak(format!("Will save as: {stem}.json"));
                }
                Err(err) => {
                    ui.colored_label(egui::Color32::from_rgb(220, 90, 90), err.to_string());
                }
            }

            ui.add_space(15.0);

            ui.horizontal(|ui| {
                let check_icon =
                    egui::Image::new(egui::include_image!("../../assets/check.svg"));
                let check_resp =
                    icon_button(ui, check_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, 
                    Some(egui::Color32::from_rgb(53, 230, 62))
                );
                
                if check_resp.on_hover_text("Save Config").clicked() {
                    save_clicked = true;
                }

                let cross_icon =
                    egui::Image::new(egui::include_image!("../../assets/cross.svg"));
                let cross_resp =
                    icon_button(ui, cross_icon, egui::vec2(20.0, 20.0), 4.0, 2.0, None);
                if cross_resp.clicked() {
                    *show_config = false;
                }
            });
        });

    if !open {
        *show_config = false;
    }

    // Write updated text back to egui memory
    ctx.data_mut(|d| {
        d.insert_persisted(input_id, config_name.clone());
    });

    (save_clicked, config_name)
}