use std::time::Duration;

use audio_core::{
    verify_virtual_drivers, virtual_audio_status, DeviceOpTask, VirtualAudioStatus, VirtualProduct,
};
use crate::ui::{ToastManager, ToastKind};

/// Upper bound on waiting for endpoints after enabling; finishes early once they appear.
const ENABLE_TIMEOUT: Duration = Duration::from_secs(15);

const VB_CABLE_URL: &str = "https://vb-audio.com/Cable/";
const VOICEMEETER_URL: &str = "https://vb-audio.com/Voicemeeter/banana.htm";

/// "VB-Cable and Voicemeeter" / "VB-Cable" style list for messages.
fn product_list(products: &[VirtualProduct]) -> String {
    products.iter().map(|p| p.name()).collect::<Vec<_>>().join(" and ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverSetupOutcome {
    ReadyToProceed,
    ExitRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupStage {
    InitialCheck,
    WaitingForEnable,
    UacPrompt,
    MissingDriverPrompt,
    Done(DriverSetupOutcome),
}

pub struct VirtualDriverSetup {
    stage: SetupStage,
    /// Per-product state from the last detailed check (None while everything is ready).
    status: Option<VirtualAudioStatus>,
    op_task: DeviceOpTask,
}

impl Default for VirtualDriverSetup {
    fn default() -> Self {
        Self {
            stage: SetupStage::InitialCheck,
            status: None,
            op_task: DeviceOpTask::default(),
        }
    }
}

impl VirtualDriverSetup {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update_and_ui(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        toasts: &mut ToastManager,
        accent: egui::Color32,
        manage_device_lifecycle: bool,
    ) -> Option<DriverSetupOutcome> {
        if let SetupStage::Done(outcome) = self.stage {
            return Some(outcome);
        }

        match self.stage {
            SetupStage::InitialCheck => {
                render_initial_check_card(ui, accent);

                // Fast path: both VB-Cable and Voicemeeter devices are already visible.
                if verify_virtual_drivers() {
                    toasts.push(
                        ctx,
                        ToastKind::Success,
                        "VB-Cable and Voicemeeter are active and ready",
                        3.0,
                    );
                    self.stage = SetupStage::Done(DriverSetupOutcome::ReadyToProceed);
                    return Some(DriverSetupOutcome::ReadyToProceed);
                }

                // Work out per product what is wrong.
                let status = virtual_audio_status();
                self.status = Some(status);
                let to_enable = status.needs_enable();

                if to_enable.is_empty() {
                    // Nothing an enable can fix: one or both products aren't installed.
                    toasts.push(
                        ctx,
                        ToastKind::Warning,
                        format!("{} not installed", product_list(&status.not_installed())),
                        5.0,
                    );
                    self.stage = SetupStage::MissingDriverPrompt;
                    return None;
                }

                toasts.push(
                    ctx,
                    ToastKind::Warning,
                    format!("{} disabled", product_list(&to_enable)),
                    3.0,
                );

                if manage_device_lifecycle {
                    self.op_task.start(true, ENABLE_TIMEOUT);
                    self.stage = SetupStage::WaitingForEnable;
                    ctx.request_repaint();
                } else {
                    self.stage = SetupStage::UacPrompt;
                }
            }
            SetupStage::WaitingForEnable => {
                render_status_frame(
                    ui,
                    accent,
                    "Audio Setup",
                    "Enabling Virtual Audio Devices",
                    "Enabling VB-Cable and Voicemeeter and waiting for their audio devices...",
                );

                if let Some(res) = self.op_task.poll() {
                    if let Err(e) = res {
                        toasts.push(
                            ctx,
                            ToastKind::Error,
                            format!("Failed to enable devices: {e}"),
                            6.0,
                        );
                    }

                    if verify_virtual_drivers() {
                        toasts.push(
                            ctx,
                            ToastKind::Success,
                            "VB-Cable and Voicemeeter are active and ready",
                            3.0,
                        );
                        self.stage = SetupStage::Done(DriverSetupOutcome::ReadyToProceed);
                        return Some(DriverSetupOutcome::ReadyToProceed);
                    } else {
                        self.status = Some(virtual_audio_status());
                        self.stage = SetupStage::MissingDriverPrompt;
                    }
                }

                ctx.request_repaint();
            }

            SetupStage::UacPrompt => {
                let disabled = self
                    .status
                    .map(|s| product_list(&s.needs_enable()))
                    .unwrap_or_else(|| "Virtual audio devices".to_string());
                let body = format!(
                    "{disabled} appear to be disabled.\n\nWould you like to request administrator access (UAC) to enable them?"
                );
                if let Some(wants_admin) = render_inline_prompt(
                    ui,
                    accent,
                    "Audio Setup",
                    "Virtual Audio Devices Disabled",
                    &body,
                    None,
                    None,
                    "Request Admin (Yes)",
                    "Skip (No)",
                ) {
                    if wants_admin {
                        self.op_task.start(true, ENABLE_TIMEOUT);
                        self.stage = SetupStage::WaitingForEnable;
                        ctx.request_repaint();
                    } else {
                        println!("Skipping UAC elevation.");
                        self.stage = SetupStage::MissingDriverPrompt;
                    }
                }
            }

            SetupStage::MissingDriverPrompt => {
                let status = self.status.unwrap_or_else(VirtualAudioStatus::unknown);
                let missing = status.not_installed();
                let body = format!(
                    "Ferrite needs both VB-Cable (master output 'CABLE Input') and Voicemeeter (aux channel capture).\n\n{}\n\n{}Do you still want to attempt starting the engine anyway?",
                    status.describe().join("\n"),
                    if missing.is_empty() {
                        String::new()
                    } else {
                        format!("Please install {} using the link below.\n\n", product_list(&missing))
                    },
                );
                // Link to whichever product is missing (VB-Cable first, as it is the master output).
                let (url, link_label) = if missing.first() == Some(&VirtualProduct::Voicemeeter) {
                    (VOICEMEETER_URL, "Open Voicemeeter Download Page")
                } else {
                    (VB_CABLE_URL, "Open VB-Cable Download Page")
                };

                if let Some(start_anyway) = render_inline_prompt(
                    ui,
                    accent,
                    "Virtual Audio Warning",
                    "Virtual Audio Devices Not Ready",
                    &body,
                    Some(url),
                    Some(link_label),
                    "Start Anyway",
                    "Exit Setup",
                ) {
                    if start_anyway {
                        self.stage = SetupStage::Done(DriverSetupOutcome::ReadyToProceed);
                        return Some(DriverSetupOutcome::ReadyToProceed);
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        self.stage = SetupStage::Done(DriverSetupOutcome::ExitRequested);
                        return Some(DriverSetupOutcome::ExitRequested);
                    }
                }

                // Lets the user retry after installing or enabling the drivers,
                // without restarting the app.
                ui.add_space(8.0);
                if ui
                    .button("Check Again")
                    .on_hover_text("Re-detect VB-Cable / Voicemeeter (e.g. after installing them)")
                    .clicked()
                {
                    self.reset();
                    ctx.request_repaint();
                }
            }

            SetupStage::Done(_) => {}
        }

        None
    }
}

fn render_status_frame(
    ui: &mut egui::Ui,
    accent: egui::Color32,
    title: &str,
    heading: &str,
    body: &str,
) {
    ui.heading(title);
    ui.add_space(8.0);

    egui::Frame::default()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(1.0_f32, crate::theme::app_theme(ui.ctx()).border))
        .rounding(6.0)
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_max_width(480.0);
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().color(accent));
                ui.add_space(8.0);
                ui.strong(heading);
            });
            ui.add_space(8.0);
            ui.label(body);
            ui.add_space(4.0);
            ui.colored_label(accent, "Please wait...");
        });
}

fn render_inline_prompt(
    ui: &mut egui::Ui,
    accent: egui::Color32,
    title: &str,
    heading: &str,
    body: &str,
    download_url: Option<&str>,
    link_label: Option<&str>,
    yes_label: &str,
    no_label: &str,
) -> Option<bool> {
    let mut choice = None;

    ui.heading(title);
    ui.add_space(8.0);

    egui::Frame::default()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(1.0_f32, crate::theme::app_theme(ui.ctx()).border))
        .rounding(6.0)
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_max_width(480.0);
            ui.strong(heading);
            ui.add_space(8.0);
            ui.label(body);

            if let (Some(url), Some(label)) = (download_url, link_label) {
                ui.add_space(10.0);
                ui.hyperlink_to(label, url);
            }

            ui.add_space(16.0);

            ui.horizontal(|ui| {
                let yes_btn = egui::Button::new(
                    egui::RichText::new(yes_label)
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(accent)
                .rounding(6.0);

                if ui.add(yes_btn).clicked() {
                    choice = Some(true);
                }

                ui.add_space(8.0);

                let no_btn = egui::Button::new(no_label).rounding(6.0);
                if ui.add(no_btn).clicked() {
                    choice = Some(false);
                }
            });
        });

    choice
}

fn render_initial_check_card(ui: &mut egui::Ui, accent: egui::Color32) {
    ui.heading("Audio Setup");
    ui.add_space(8.0);

    egui::Frame::default()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(1.0_f32, accent.linear_multiply(0.55)))
        .rounding(8.0)
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_max_width(480.0);
            ui.horizontal(|ui| {
                // Accent vertical bar or badge dot for visual polish
                let (rect, _) = ui.allocate_exact_size(egui::vec2(4.0, 20.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, accent);
                ui.add_space(6.0);
                ui.strong("Checking Virtual Audio Devices");
            });
            ui.add_space(6.0);
            ui.label("Detecting virtual audio endpoints (VB-Cable / Voicemeeter).");
            ui.add_space(2.0);
            ui.colored_label(accent, "Please wait...");
        });
}
