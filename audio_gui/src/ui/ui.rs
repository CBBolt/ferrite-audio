use crate::theme::{app_theme};

pub fn load_icon(png_bytes: &[u8]) -> egui::IconData {
    let img = image::load_from_memory(png_bytes)
        .expect("Failed to decode icon image")
        .into_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

pub struct PopoutConfig {
    pub width: Option<f32>,
    pub offset: egui::Vec2,
    pub close_on_escape: bool,
}

impl Default for PopoutConfig {
    fn default() -> Self {
        Self {
            width: None,
            offset: egui::Vec2::ZERO,
            close_on_escape: true,
        }
    }
}

/// Renders a standardized popout menu anchored below `anchor_response`.
/// Returns `Some(R)` when the popout is open.
pub fn render_popout<R>(
    ui: &mut egui::Ui,
    id_source: impl std::hash::Hash,
    anchor_response: &egui::Response,
    config: PopoutConfig,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let popup_id = ui.id().with(("popout_menu", id_source));

    if anchor_response.clicked() {
        ui.memory_mut(|mem| mem.toggle_popup(popup_id));
    }

    if !ui.memory(|mem| mem.is_popup_open(popup_id)) {
        return None;
    }

    if config.close_on_escape && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.memory_mut(|mem| mem.close_popup());
        return None;
    }

    let popup_pos = anchor_response.rect.left_bottom() + config.offset;
    let mut inner_result = None;
    
    let theme = app_theme(ui.ctx());

    egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ui.ctx(), |area_ui| {
            let frame_response = egui::Frame::default()
                .fill(theme.card_fill) // Zinc 900
                .rounding(8.0)
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(63, 63, 70))) // Zinc 700
                .inner_margin(8.0)
                .shadow(egui::Shadow {
                    offset: egui::vec2(0.0, 4.0),
                    blur: 8.0,
                    spread: 0.0,
                    color: egui::Color32::from_black_alpha(100),
                })
                .show(area_ui, |frame_ui| {
                    if let Some(w) = config.width {
                        frame_ui.set_width(w);
                    }
                    add_contents(frame_ui)
                });

            inner_result = Some(frame_response.inner);

            // Close when clicking outside both the anchor widget and the popout frame
            if area_ui.input(|i| i.pointer.any_pressed()) {
                if let Some(pointer_pos) = area_ui.input(|i| i.pointer.interact_pos()) {
                    let clicked_anchor = anchor_response.rect.contains(pointer_pos);
                    let clicked_popup = frame_response.response.rect.contains(pointer_pos);
                    if !clicked_anchor && !clicked_popup {
                        area_ui.memory_mut(|mem| mem.close_popup());
                    }
                }
            }
        });

    inner_result
}

// #[derive(Clone, Debug)]
// pub struct YesNoPopupConfig {
//     pub title: String,
//     pub heading: String,
//     pub body: String,
//     pub download_url: Option<String>,
//     pub link_label: String,
//     pub yes_label: String,
//     pub no_label: String,
//     pub size: [f32; 2],
//     pub default_on_close: bool,
// }

// impl Default for YesNoPopupConfig {
//     fn default() -> Self {
//         Self {
//             title: "Confirm".to_string(),
//             heading: String::new(),
//             body: String::new(),
//             download_url: None,
//             link_label: "Open Link".to_string(),
//             yes_label: "Yes".to_string(),
//             no_label: "No".to_string(),
//             size: [440.0, 220.0],
//             default_on_close: false,
//         }
//     }
// }

// pub fn show_yes_no_viewport(
//     ctx: &egui::Context,
//     id_salt: &str,
//     config: &YesNoPopupConfig,
// ) -> Option<bool> {
//     let mut answer = None;
//     let icon = load_icon(include_bytes!("../../assets/icon.png"));

//     let builder = egui::ViewportBuilder::default()
//         .with_title(&config.title)
//         .with_inner_size(config.size)
//         .with_resizable(false)
//         .with_icon(icon)
//         .with_always_on_top();

//     ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(id_salt), builder, |ui_ctx, _class| {
//         egui::CentralPanel::default().show(ui_ctx, |ui| {
//             if !config.heading.is_empty() {
//                 ui.add_space(6.0);
//                 ui.heading(&config.heading);
//             }
//             if !config.body.is_empty() {
//                 ui.add_space(8.0);
//                 ui.label(&config.body);
//             }
//             if let Some(ref url) = config.download_url {
//                 ui.add_space(8.0);
//                 if ui.link(&config.link_label).clicked() {
//                     ui_ctx.open_url(egui::OpenUrl::new_tab(url));
//                 }
//             }

//             ui.add_space(16.0);
//             ui.separator();
//             ui.add_space(8.0);

//             ui.horizontal(|ui| {
//                 if ui.button(&config.yes_label).clicked() {
//                     answer = Some(true);
//                 }
//                 if ui.button(&config.no_label).clicked() {
//                     answer = Some(false);
//                 }
//             });
//         });

//         if ui_ctx.input(|i| i.viewport().close_requested()) && answer.is_none() {
//             answer = Some(config.default_on_close);
//         }
//     });

//     answer
// }

pub fn horizontal_line(
    ui: &mut egui::Ui,
    color: egui::Color32,
    thickness: f32,
    width: Option<f32>,
    rounding: f32,
) -> egui::Response {
    let w = width.unwrap_or_else(|| ui.available_width().max(0.0));
    let h = thickness.max(0.5);
    let corner_radius = rounding.min(h * 0.5).max(0.0);

    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, corner_radius, color);
    }

    response
}

pub fn vertical_line(
    ui: &mut egui::Ui,
    color: egui::Color32,
    thickness: f32,
    height: Option<f32>,
    rounding: f32,
) -> egui::Response {
    let w = thickness.max(0.5);
    let h = height.unwrap_or_else(|| ui.available_height().max(0.0));
    let corner_radius = rounding.min(w * 0.5).max(0.0);

    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, corner_radius, color);
    }

    response
}

pub fn icon_button(
    ui: &mut egui::Ui,
    image: egui::Image,
    size: egui::Vec2,
    rounding: f32,
    padding: impl Into<egui::Margin>,
    custom_tint: Option<egui::Color32>,
) -> egui::Response {
    let margin: egui::Margin = padding.into();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    
    let theme = app_theme(ui.ctx());

    // Check hover state
    let is_hovered = response.hovered() || ui.rect_contains_pointer(rect);

    // Define theme colors
    let fill_color = if is_hovered {
        theme.text_muted // Zinc 700 hover background
    } else {
        egui::Color32::TRANSPARENT // Default background
    };

    let tint_color = if let Some(color) = custom_tint {
        color
    } else if is_hovered {
        theme.icon_hover
    } else {
        theme.text_primary
    };

    // Draw background fill with rounded corners
    ui.painter().rect_filled(rect, rounding, fill_color);

    // Apply padding manually so it works across egui versions
    let avail_w = (rect.width() - margin.left as f32 - margin.right as f32).max(0.0);
    let avail_h = (rect.height() - margin.top as f32 - margin.bottom as f32).max(0.0);
    let icon_size = avail_w.min(avail_h);

    if icon_size > 0.0 {
        let center_x = rect.left() + margin.left as f32 + avail_w * 0.5;
        let center_y = rect.top() + margin.top as f32 + avail_h * 0.5;

        let configured_image = image
            .max_size(egui::vec2(icon_size, icon_size))
            .tint(tint_color);

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(center_x, center_y),
            egui::vec2(icon_size, icon_size),
        );
        configured_image.paint_at(ui, icon_rect);
    }

    // Set cursor icon on hover
    if is_hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    response
}

pub fn icon_toggle_button(
    ui: &mut egui::Ui,
    active: &mut bool,
    image_off: egui::Image,
    image_on: Option<egui::Image>,
    size: egui::Vec2,
    rounding: f32,
    padding: impl Into<egui::Margin>,
    custom_tint_off: Option<egui::Color32>,
    custom_tint_on: Option<egui::Color32>,
    background_tint: Option<bool>,
) -> egui::Response {
    let margin: egui::Margin = padding.into();
    let use_bg_tint = background_tint.unwrap_or(false);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());

    let theme = app_theme(ui.ctx());

    if response.clicked() {
        *active = !*active;
        response.mark_changed();
    }

    let is_hovered = response.hovered() || ui.rect_contains_pointer(rect);

    let (fill_color, icon_tint) = if use_bg_tint {
        let accent = custom_tint_on.unwrap_or(theme.icon_hover);

        let bg = if *active {
            accent
        } else if is_hovered {
            theme.row_hover_fill
        } else {
            egui::Color32::TRANSPARENT
        };

        let fg = if *active {
            egui::Color32::from_rgb(24, 24, 27)
        } else if is_hovered {
            theme.icon_hover
        } else {
            custom_tint_off.unwrap_or(theme.icon_default)
        };

        (bg, fg)
    } else {
        let bg = match (*active, is_hovered) {
            (true, true) => theme.row_hover_fill,
            (true, false) => theme.row_selected_fill,
            (false, true) => theme.row_hover_fill,
            (false, false) => egui::Color32::TRANSPARENT,
        };

        let fg = if *active {
            custom_tint_on.unwrap_or(theme.text_primary)
        } else if is_hovered {
            theme.icon_hover
        } else {
            custom_tint_off.unwrap_or(theme.icon_default)
        };

        (bg, fg)
    };

    ui.painter().rect_filled(rect, rounding, fill_color);

    if use_bg_tint && *active && is_hovered {
        ui.painter().rect_stroke(
            rect,
            rounding,
            egui::Stroke::new(1.5_f32, theme.text_primary),
        );
    }

    let current_image = if *active {
        image_on.unwrap_or(image_off)
    } else {
        image_off
    };

    // Apply padding manually so it works across egui versions
    let avail_w = (rect.width() - margin.left as f32 - margin.right as f32).max(0.0);
    let avail_h = (rect.height() - margin.top as f32 - margin.bottom as f32).max(0.0);
    let icon_size = avail_w.min(avail_h);

    if icon_size > 0.0 {
        let center_x = rect.left() + margin.left as f32 + avail_w * 0.5;
        let center_y = rect.top() + margin.top as f32 + avail_h * 0.5;

        let configured_image = current_image
            .max_size(egui::vec2(icon_size, icon_size))
            .tint(icon_tint);

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(center_x, center_y),
            egui::vec2(icon_size, icon_size),
        );
        configured_image.paint_at(ui, icon_rect);
    }

    if is_hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    response
}