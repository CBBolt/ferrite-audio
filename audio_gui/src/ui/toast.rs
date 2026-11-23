use crate::theme::{app_theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub expires_at: f64,
}

pub struct ToastManager {
    pub toasts: Vec<Toast>,
}

impl ToastManager {
    pub fn new() -> Self {
        Self { toasts: Vec::new() }
    }

    pub fn push(
        &mut self,
        ctx: &egui::Context,
        kind: ToastKind,
        message: impl Into<String>,
        duration_secs: f64,
    ) {
        let now = ctx.input(|i| i.time);
        self.toasts.push(Toast {
            message: message.into(),
            kind,
            expires_at: now + duration_secs,
        });
    }

    pub fn draw(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.toasts.retain(|t| t.expires_at > now);

        if self.toasts.is_empty() {
            return;
        }

        ctx.request_repaint();

        egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(300.0);

                    for toast in &self.toasts {
                        let remaining = (toast.expires_at - now).max(0.0) as f32;
                        let fade_t = (remaining / 0.25).clamp(0.0, 1.0);
                        // Smoothstep so height eases in/out gently
                        let ease = fade_t * fade_t * (3.0 - 2.0 * fade_t);

                        let color = match toast.kind {
                            ToastKind::Info => egui::Color32::LIGHT_BLUE,
                            ToastKind::Success => egui::Color32::LIGHT_GREEN,
                            ToastKind::Warning => egui::Color32::YELLOW,
                            ToastKind::Error => egui::Color32::LIGHT_RED,
                        };

                        let theme = app_theme(ui.ctx());

                        // Shrink vertical margin & spacing as the toast finishes fading
                        let v_margin = (8.0 * ease).round() as i8;
                        let frame_resp = egui::Frame::default()
                            .fill(theme.card_fill.gamma_multiply(ease))
                            .stroke(egui::Stroke::new(1.0_f32, color.gamma_multiply(ease * 0.7)))
                            .rounding(6.0)
                            .inner_margin(egui::Margin::symmetric(12.0, v_margin.into()))
                            .show(ui, |ui| {
                                // Clip text cleanly as the frame shrinks
                                ui.set_clip_rect(ui.max_rect());
                                ui.label(
                                    egui::RichText::new(&toast.message)
                                        .color(ui.visuals().text_color().gamma_multiply(ease))
                                        .size(12.5),
                                );
                            });

                        // Scale down the allocated height as it exits so neighbors glide together
                        let full_h = frame_resp.response.rect.height();
                        let target_h = full_h * ease;
                        if target_h < full_h {
                            let delta = full_h - target_h;
                            // Pull subsequent items back by the collapsed height
                            ui.add_space(-delta + 6.0 * ease);
                        } else {
                            ui.add_space(6.0);
                        }
                    }
                });
            });
    }
}