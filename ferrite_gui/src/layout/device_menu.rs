use std::time::Duration;

use audio_core::{verify_virtual_drivers, virtual_driver_state, DeviceOpTask, VirtualDriverState};

/// Upper bound on waiting for endpoints after enabling; finishes early once they appear.
const ENABLE_TIMEOUT: Duration = Duration::from_secs(15);
use crate::ui::{ToastManager, ToastKind};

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
    drivers_ok: bool,
    op_task: DeviceOpTask,
}

impl Default for VirtualDriverSetup {
    fn default() -> Self {
        Self {
            stage: SetupStage::InitialCheck,
            drivers_ok: false,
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
                self.drivers_ok = verify_virtual_drivers();

                if self.drivers_ok {
                    toasts.push(
                        ctx,
                        ToastKind::Success,
                        "Virtual audio drivers are active and ready",
                        3.0,
                    );
                    self.stage = SetupStage::Done(DriverSetupOutcome::ReadyToProceed);
                    return Some(DriverSetupOutcome::ReadyToProceed);
                }

                // Distinguish "not installed" (nothing to enable) from "disabled".
                if virtual_driver_state() == VirtualDriverState::NotInstalled {
                    toasts.push(
                        ctx,
                        ToastKind::Warning,
                        "VB-Cable / Voicemeeter are not installed",
                        5.0,
                    );
                    self.stage = SetupStage::MissingDriverPrompt;
                    return None;
                }

                toasts.push(
                    ctx,
                    ToastKind::Warning,
                    "Virtual audio devices appear to be hidden or disabled",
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
                    "Completing UAC / PnP setup and waiting for Windows audio endpoints...",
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

                    self.drivers_ok = verify_virtual_drivers();
                    if self.drivers_ok {
                        toasts.push(
                            ctx,
                            ToastKind::Success,
                            "Virtual audio drivers are active and ready",
                            3.0,
                        );
                        self.stage = SetupStage::Done(DriverSetupOutcome::ReadyToProceed);
                        return Some(DriverSetupOutcome::ReadyToProceed);
                    } else {
                        self.stage = SetupStage::MissingDriverPrompt;
                    }
                }

                ctx.request_repaint();
            }

            SetupStage::UacPrompt => {
                if let Some(wants_admin) = render_inline_prompt(
                    ui,
                    accent,
                    "Audio Setup",
                    "Virtual Audio Drivers Disabled",
                    "Virtual audio devices appear to be hidden or disabled.\n\nWould you like to request administrator access (UAC) to enable them?",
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
                if let Some(start_anyway) = render_inline_prompt(
                    ui,
                    accent,
                    "Virtual Audio Warning",
                    "Virtual Audio Cable Not Detected",
                    "The master routing output ('CABLE Input') requires VB-Cable and Voicemeeter to function properly.
                    \nIf not installed, please download both VoiceMeeter Banana and VB-Cable Below.
                    \nDo you still want to attempt starting the engine anyway?",
                    Some("https://vb-audio.com/Cable/"),
                    Some("Open VB-Cable Download Page"),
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
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(65, 68, 76)))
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
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(65, 68, 76)))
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