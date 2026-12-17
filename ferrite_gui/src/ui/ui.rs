use crate::theme::app_theme;
use super::icons::paint_icon;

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
                .stroke(egui::Stroke::new(1.0_f32, theme.border))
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
        theme.text_muted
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

    ui.painter().rect_filled(rect, rounding, fill_color);

    // Apply padding manually so it works across egui versions
    let avail_w = (rect.width() - margin.left as f32 - margin.right as f32).max(0.0);
    let avail_h = (rect.height() - margin.top as f32 - margin.bottom as f32).max(0.0);
    let icon_size = avail_w.min(avail_h);

    if icon_size > 0.0 {
        let center_x = rect.left() + margin.left as f32 + avail_w * 0.5;
        let center_y = rect.top() + margin.top as f32 + avail_h * 0.5;

        paint_icon(ui, image, egui::pos2(center_x, center_y), icon_size, tint_color);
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

        paint_icon(ui, current_image, egui::pos2(center_x, center_y), icon_size, icon_tint);
    }

    if is_hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    response
}

/// Plain-text reminder of the one setting other apps need. Deliberately not
/// framed, so it does not look clickable.
pub fn mic_cable_hint(ui: &mut egui::Ui) {
    let theme = app_theme(ui.ctx());
    ui.label(
        egui::RichText::new("In other apps, set mic to: CABLE Output")
            .size(12.0)
            .italics()
            .color(theme.text_muted),
    )
    .on_hover_text("Choose CABLE Output as the microphone in Discord, Zoom, OBS, etc. to send them the Ferrite mix.");
}


/// Black or white, whichever is readable on `bg` (accent colors are user-chosen).
pub fn contrast_text(bg: egui::Color32) -> egui::Color32 {
    let luma = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if luma > 160.0 {
        egui::Color32::from_rgb(24, 24, 27)
    } else {
        egui::Color32::WHITE
    }
}

/// Button with a small icon and a text label. `fill` makes it a prominent, filled button.
pub fn icon_text_button(
    ui: &mut egui::Ui,
    image: egui::Image<'_>,
    label: &str,
    fill: Option<egui::Color32>,
) -> egui::Response {
    let theme = app_theme(ui.ctx());
    let text_color = fill.map_or(theme.text_primary, contrast_text);
    let image = image
        .fit_to_exact_size(egui::vec2(14.0, 14.0))
        .tint(text_color);

    ui.add(
        egui::Button::image_and_text(
            image,
            egui::RichText::new(label).size(12.5).color(text_color),
        )
        .fill(fill.unwrap_or(egui::Color32::TRANSPARENT))
        .stroke(egui::Stroke::new(1.0_f32, fill.unwrap_or(theme.border)))
        .rounding(6.0)
        .min_size(egui::vec2(0.0, 24.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Labeled on/off button: filled with `accent` while on, outlined while off.
pub fn toggle_pill(
    ui: &mut egui::Ui,
    active: &mut bool,
    image: egui::Image<'_>,
    label: &str,
    accent: egui::Color32,
    size: egui::Vec2,
) -> egui::Response {
    let theme = app_theme(ui.ctx());
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *active = !*active;
        response.mark_changed();
    }

    let (fill, fg) = if *active {
        (accent, contrast_text(accent))
    } else if response.hovered() {
        (theme.row_hover_fill, theme.text_primary)
    } else {
        (egui::Color32::TRANSPARENT, theme.text_muted)
    };
    let stroke_color = if response.hovered() {
        theme.text_primary
    } else if *active {
        accent
    } else {
        theme.border
    };
    ui.painter()
        .rect(rect, 6.0, fill, egui::Stroke::new(1.0_f32, stroke_color));

    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), egui::FontId::proportional(11.5), fg);
    let icon = 13.0;
    let gap = 5.0;
    let left = rect.center().x - (icon + gap + galley.size().x) * 0.5;
    paint_icon(ui, image, egui::pos2(left + icon * 0.5, rect.center().y), icon, fg);
    ui.painter().galley(
        egui::pos2(left + icon + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Full-width clickable list row with left-aligned text, used by the popup menus.
pub fn menu_row(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let theme = app_theme(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 26.0),
        egui::Sense::click(),
    );

    let (fill, text) = if response.hovered() {
        (theme.row_hover_fill, theme.text_primary)
    } else if selected {
        (theme.row_selected_fill, theme.text_primary)
    } else {
        (egui::Color32::TRANSPARENT, theme.text_muted)
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(
            rect.left_center() + egui::vec2(10.0, 0.0),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            text,
        );

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Right-aligned Cancel / confirm buttons for the bottom of a dialog.
/// Returns (confirmed, cancelled).
pub fn dialog_buttons(ui: &mut egui::Ui, confirm: &str, accent: egui::Color32) -> (bool, bool) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 30.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let size = egui::vec2(84.0, 28.0);
            let confirmed = ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(confirm).strong().color(contrast_text(accent)),
                    )
                    .fill(accent)
                    .rounding(6.0)
                    .min_size(size),
                )
                .clicked();
            let cancelled = ui
                .add(egui::Button::new("Cancel").rounding(6.0).min_size(size))
                .clicked();
            (confirmed, cancelled)
        },
    )
    .inner
}
