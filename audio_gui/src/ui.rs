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

    egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ui.ctx(), |area_ui| {
            let frame_response = egui::Frame::default()
                .fill(egui::Color32::from_rgb(24, 24, 27)) // Zinc 900
                .rounding(8.0)
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(63, 63, 70))) // Zinc 700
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

pub fn radio_select<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    id_source: impl std::hash::Hash,
    current_value: &mut T,
    options: &[(T, String)], // Pairs of (Value, Display Label)
) -> bool {
    let mut changed = false;

    // Find the label for the currently selected value to display on the button
    let current_label = options
        .iter()
        .find(|(val, _)| val == current_value)
        .map(|(_, label)| label.as_str())
        .unwrap_or("Select...");

    egui::ComboBox::from_id_source(id_source)
        .selected_text(current_label)
        .show_ui(ui, |ui| {
            for (val, label) in options {
                let response = ui.radio_value(current_value, val.clone(), label);
                if response.changed() {
                    changed = true;
                }
            }
        });

    changed
}

pub fn icon_button(
    ui: &mut egui::Ui, 
    image: egui::Image, 
    size: egui::Vec2, 
    rounding: f32,
    custom_tint: Option<egui::Color32>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    
    // Check hover state
    let is_hovered = response.hovered() || ui.rect_contains_pointer(rect);
    
    // Define theme colors
    let fill_color = if is_hovered {
        egui::Color32::from_rgb(63, 63, 70)  // Zinc 700 hover background
    } else {
        egui::Color32::TRANSPARENT         // Default background
    };
    
    let tint_color = if let Some(color) = custom_tint {
        color
    } else if is_hovered {
        egui::Color32::from_rgb(244, 244, 245)
    } else {
        egui::Color32::from_rgb(161, 161, 170)
    };

    // Draw background fill with rounded corners
    ui.painter().rect_filled(rect, rounding, fill_color);

    // Size and tint the image
    let icon_size = size * 0.6;
    let configured_image = image
        .max_size(icon_size)
        .tint(tint_color);

    // Center the image inside the button rect safely using rect shrinking or layout
    // Shrink the rect slightly to act as padding, then paint into it directly
    let padded_rect = rect.shrink2(egui::vec2(
        (size.x - icon_size.x) * 0.5,
        (size.y - icon_size.y) * 0.5,
    ));
    configured_image.paint_at(ui, padded_rect);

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
    custom_tint_off: Option<egui::Color32>,
    custom_tint_on: Option<egui::Color32>,
    background_tint: Option<bool>,
) -> egui::Response {
    let use_bg_tint = background_tint.unwrap_or(false);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());

    if response.clicked() {
        *active = !*active;
        response.mark_changed();
    }

    let is_hovered = response.hovered() || ui.rect_contains_pointer(rect);

    // Resolve the intended color for the current state
    let state_color = if *active {
        custom_tint_on.unwrap_or(egui::Color32::from_rgb(244, 244, 245))
    } else {
        custom_tint_off.unwrap_or_else(|| {
            if is_hovered {
                egui::Color32::from_rgb(244, 244, 245)
            } else {
                egui::Color32::from_rgb(161, 161, 170)
            }
        })
    };

    // Apply `state_color` either to the background fill or to the SVG tint
    let (fill_color, icon_tint) = if use_bg_tint {
        let bg = if *active || is_hovered {
            let base = if *active {
                state_color
            } else {
                egui::Color32::from_rgb(63, 63, 70)
            };
            if is_hovered && *active {
                // Slightly brighten on hover when active
                base.linear_multiply(1.15)
            } else {
                base
            }
        } else {
            egui::Color32::TRANSPARENT
        };

        // Keep icon legible against a colored or dark background
        let fg = if *active {
            egui::Color32::from_rgb(24, 24, 27) // Dark text/icon contrast on bright bg
        } else if is_hovered {
            egui::Color32::from_rgb(244, 244, 245)
        } else {
            egui::Color32::from_rgb(161, 161, 170)
        };

        (bg, fg)
    } else {
        let bg = match (*active, is_hovered) {
            (true, true) => egui::Color32::from_rgb(82, 82, 91),
            (true, false) => egui::Color32::from_rgb(63, 63, 70),
            (false, true) => egui::Color32::from_rgb(50, 50, 56),
            (false, false) => egui::Color32::TRANSPARENT,
        };

        (bg, state_color)
    };

    ui.painter().rect_filled(rect, rounding, fill_color);

    let current_image = if *active {
        image_on.unwrap_or(image_off)
    } else {
        image_off
    };

    let icon_size = size * 0.6;
    let configured_image = current_image.max_size(icon_size).tint(icon_tint);

    let padded_rect = rect.shrink2(egui::vec2(
        (size.x - icon_size.x) * 0.5,
        (size.y - icon_size.y) * 0.5,
    ));
    configured_image.paint_at(ui, padded_rect);

    if is_hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    response
}