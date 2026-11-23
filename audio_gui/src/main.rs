mod ui;
mod layout;
mod theme;

use std::time::Duration;
use std::thread;
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

use audio_core::{AudioEngine, EffectConfigState, 
    verify_virtual_drivers, set_voicemeeter_devices_enabled
};

/*
TODO:

Ability to set the number of starting channels? (1 - 6)?

Nice to have:

Add config file for saving slots / logic?

*/

use ui::{channel_strip_ui, load_icon, show_yes_no_viewport, 
    YesNoPopupConfig, ToastKind, ToastManager};
use layout::{render_top_bar, render_bottom_tray, render_settings_modal, 
    render_start_menu};

pub struct ChannelStateData {
    pub name: String,
    pub color: egui::Color32,
}

pub struct AudioApp {
    pub engine: Option<Arc<Mutex<AudioEngine>>>,
    pub channel_num: usize,
    pub meter_levels: [(f32, f32); 7],
    pub master_meter_state: (f32, f32),
    pub monitor_meter_state: (f32, f32),
    pub effect_configs: Vec<EffectConfigState>,
    pub channels: Vec<ChannelStateData>,

    pub show_settings: bool,
    pub show_tray: bool,
    pub drivers_ok: bool,
    pub checked_virtual_drivers: bool,
    pub uac_choice: Option<bool>,
    pub uac_prompt_done: bool,
    pub continue_anyway_choice: Option<bool>,
    pub toasts: ToastManager,
    
    // Hardware device caching & selections
    pub input_devices: Vec<String>,
    pub output_devices: Vec<String>,
    pub selected_input: String,
    pub selected_monitor: String,
    pub error_message: Option<String>,
}

impl AudioApp {
    pub fn new() -> Self {
        let num_channels = 7; // Matching your 5-element meter_levels and effect_configs
        let channels: Vec<ChannelStateData> = (0..num_channels).map(|i| {
            let default_name = if i == 0 { "Microphone".to_string() } else { format!("Aux {}", i) };
            ChannelStateData {
                name: default_name,
                color: egui::Color32::from_rgb(63, 63, 70),
            }
        }).collect();

        let mut app = Self {
            engine: None,
            channel_num: 0,
            meter_levels: [(0.0, 0.0); 7],
            master_meter_state: (0.0, 0.0),
            monitor_meter_state: (0.0, 0.0),
            effect_configs: vec![EffectConfigState::default(); 5],
            channels,

            show_settings: false,
            show_tray: true,
            drivers_ok: false,
            checked_virtual_drivers: false,
            uac_choice: None,
            uac_prompt_done: false,
            continue_anyway_choice: None,
            toasts: ToastManager::new(),

            input_devices: Vec::new(),
            output_devices: Vec::new(),
            selected_input: String::new(),
            selected_monitor: String::new(),
            error_message: None,
        };

        // Populate device lists immediately
        app.refresh_devices();

        // Automatically select the first available input and monitor device
        if let Some(first) = app.input_devices.iter().find(|dev| {
            let name = dev.trim_start().to_lowercase();
            !name.starts_with("voicemeeter") && !name.starts_with("cable")
        }) {
            app.selected_input = first.clone();
        }

        if let Some(first) = app.output_devices.iter().find(|dev| {
            let name = dev.trim_start().to_lowercase();
            !name.starts_with("voicemeeter") && !name.starts_with("cable")
        }) {
            app.selected_monitor = first.clone();
        }

        app
    }

    pub fn refresh_devices(&mut self) {
        let host = cpal::default_host();
        self.input_devices = host.input_devices()
            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default();
        self.output_devices = host.output_devices()
            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default();
    }

    pub fn start_engine(&mut self) {
        let aux_count = self.channel_num.clamp(0, 6);
        match AudioEngine::start(&self.selected_input, "CABLE Input", &self.selected_monitor, aux_count) {
            Ok(engine) => {
                self.engine = Some(Arc::new(Mutex::new(engine)));
                self.error_message = None;
            }
            Err(e) => {
                self.error_message = Some(e.to_string());
            }
        }
    }

    pub fn apply_device_changes(&mut self) {
        if let Some(ref engine_arc) = self.engine {
            if let Ok(mut eng) = engine_arc.lock() {
                // Hot-swap slot 0 (Microphone) using your existing engine method!
                if let Err(e) = eng.start_channel(0, &self.selected_input) {
                    self.error_message = Some(format!("Mic switch failed: {}", e));
                    return;
                }
                // Hot-swap monitor device using your existing engine method!
                if let Err(e) = eng.switch_monitor_device(&self.selected_monitor) {
                    self.error_message = Some(format!("Monitor switch failed: {}", e));
                    return;
                }
                self.error_message = None;
                self.show_settings = false;
            }
        } else {
            // If engine wasn't running yet, just start it with these settings
            self.start_engine();
            self.show_settings = false;
        }
    }
}

impl eframe::App for AudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui_extras::install_image_loaders(ctx);

        // Keep 60 FPS repaint running for the meters
        ctx.request_repaint();

        let input_devices = self.output_devices.clone();

        egui::CentralPanel::default().show(ctx, |ui| {
            render_top_bar(ui, &mut self.show_settings);

            ui.separator();
            ui.add_space(10.0);

            // --- MAIN MIXER VIEW ---
            if let Some(ref engine_arc) = self.engine {
                
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Ok(mut eng) = engine_arc.lock() {
                            ui.add_space(5.0);

                            // We collect actions for aux channels to execute after the loop
                            let mut aux_actions: Vec<(usize, Option<String>, bool, bool, bool)> = Vec::new();

                            // Loop through the aux slots (skipping index 0, which is the main mic)
                            for i in 0..eng.channels.len() {
                                while self.effect_configs.len() <= i {
                                    self.effect_configs.push(EffectConfigState::default());
                                }
                                let config = &mut self.effect_configs[i];

                                let mut aux_stop = false;
                                let mut aux_start: Option<String> = None;
                                let mut aux_disable = false;
                                let mut aux_enable = false;

                                ui.horizontal_centered(|ui| {
                                    let aux_channel_ref = &eng.channels[i];
                                    let channel_data = &mut self.channels[i];
                                    channel_strip_ui(
                                        ui,
                                        &mut channel_data.name,
                                        &mut channel_data.color,
                                        i,
                                        config,
                                        aux_channel_ref,
                                        &mut self.meter_levels[i],
                                        i != 0,
                                        Some(
                                            input_devices
                                                .iter()
                                                .filter(|dev| !dev.trim_start().to_lowercase().starts_with("cable"))
                                                .cloned()
                                                .collect::<Vec<_>>(),
                                        ),
                                        || {
                                            aux_stop = true;
                                        },
                                        |dev_name| {
                                            aux_start = Some(dev_name);
                                        },
                                        || {
                                            aux_enable = true;
                                        },
                                        || {
                                            aux_disable = true;
                                        },
                                    );
                                });

                                aux_actions.push((i, aux_start, aux_stop, aux_disable, aux_enable));
                            }

                            for (i, start_opt, stop_flag, disable_flag, enable_flag) in aux_actions {
                                if stop_flag {
                                   let _ = eng.stop_channel(i, false);
                                }
                                if let Some(dev_name) = start_opt {
                                    let _ = eng.start_channel(i, &dev_name);
                                }
                                if disable_flag {
                                    eng.channels[i].strip.set_enabled(false);
                                } else if enable_flag {
                                    eng.channels[i].strip.set_enabled(true);
                                }
                            }
                        }
                    });
                });
            } else {
                // 1. Run the initial check once on first frame
                if !self.checked_virtual_drivers {
                    self.checked_virtual_drivers = true;
                    println!("Checking for virtual audio drivers (VB-Cable / Voicemeeter)...");
                    self.drivers_ok = verify_virtual_drivers();

                    if self.drivers_ok {
                        println!("✅ Virtual audio drivers are active and ready.");
                        self.toasts.push(ctx, ToastKind::Success, "Virtual audio drivers are active and ready", 3.0);
                    } else {
                        println!("⚠️ Virtual audio devices appear to be hidden or disabled.");
                        self.toasts.push(ctx, ToastKind::Warning, "Virtual audio devices appear to be hidden or disabled", 3.0);
                    }
                }

                // 2. Show UAC prompt once if drivers aren't ready and UAC hasn't been handled yet
                if !self.drivers_ok && !self.uac_prompt_done && self.uac_choice.is_none() {
                    self.uac_choice = show_yes_no_viewport(
                        ctx,
                        "uac_prompt",
                        &YesNoPopupConfig {
                            title: "Audio Setup".into(),
                            heading: "Virtual Audio Drivers Disabled".into(),
                            body: "Virtual audio devices appear to be hidden or disabled.\n\nWould you like to request administrator access (UAC) to enable them?".into(),
                            yes_label: "Request Admin (Yes)".into(),
                            no_label: "Skip (No)".into(),
                            ..Default::default()
                        },
                    );
                }

                // 3. Handle BOTH Yes and No when uac_choice is answered
                if let Some(wants_admin) = self.uac_choice.take() {
                    self.uac_prompt_done = true;

                    if wants_admin {
                        println!("Enabling virtual audio devices (UAC prompt incoming)...");
                        if let Err(e) = set_voicemeeter_devices_enabled(true) {
                            eprintln!("❌ Failed to enable devices: {}", e);
                            self.toasts.push(ctx, ToastKind::Error, format!("Failed to enable devices: {}", e), 3.0);
                        } else {
                            println!("Waiting for Windows to register audio endpoints...");
                            self.toasts.push(ctx, ToastKind::Info, "Waiting for Windows to register audio endpoints...", 3.0);
                            thread::sleep(Duration::from_secs(4));
                        }
                        self.drivers_ok = verify_virtual_drivers();
                        if self.drivers_ok {
                            println!("✅ Virtual audio drivers are active and ready.");
                            self.toasts.push(ctx, ToastKind::Success, "Virtual audio drivers are active and ready", 3.0);
                        }
                    } else {
                        println!("Skipping UAC elevation.");
                    }
                }

                // 4. If still missing after UAC step finishes, show the warning prompt once
                if !self.drivers_ok && self.uac_prompt_done && self.continue_anyway_choice.is_none() {
                    println!("\n⚠️  WARNING: Virtual Audio Cable (VB-Cable) or Voicemeeter not detected!");
                    println!("   The master routing output ('CABLE Input') requires VB-Cable to function properly.");
                    println!("   You can download it free from: https://vb-audio.com/Cable/");

                    self.continue_anyway_choice = show_yes_no_viewport(
                        ctx,
                        "missing_driver_prompt",
                        &YesNoPopupConfig {
                            title: "Virtual Audio Warning".into(),
                            heading: "Virtual Audio Cable Not Detected".into(),
                            body: "The master routing output ('CABLE Input') requires VB-Cable or Voicemeeter to function properly.\n\nDo you still want to attempt starting the engine anyway?".into(),
                            download_url: Some("https://vb-audio.com/Cable/".into()),
                            link_label: "Open VB-Cable Download Page".into(),
                            yes_label: "Start Anyway".into(),
                            no_label: "Exit Setup".into(),
                            size: [460.0, 240.0],
                            ..Default::default()
                        },
                    );
                }

                if self.continue_anyway_choice == Some(false) {
                    println!("Exiting setup. Please install VB-Cable and try again.");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                if render_start_menu(ui, &mut self.channel_num) {
                    self.start_engine();
                }
            }

            if let Some(err) = self.error_message.take() {
                self.toasts.push(ctx, ToastKind::Error, format!("Error: {err}"), 3.0);
            }

            // --- SETTINGS & HOT-SWAP MODAL POPUP ---
            if self.show_settings {
                let apply = render_settings_modal(
                    ui.ctx(),
                    &mut self.show_settings,
                    &self.input_devices,
                    &mut self.selected_input,
                    &self.output_devices,
                    &mut self.selected_monitor,
                );

                if apply {
                    self.apply_device_changes();
                }
            }

            if self.engine.is_some() {
                render_bottom_tray(
                    ui,
                    &mut self.show_tray,
                    self.engine.as_ref(),
                    &mut self.master_meter_state,
                    &mut self.monitor_meter_state,
                );
            }

            self.toasts.draw(ctx);
        });
    }
}

fn main() -> eframe::Result<()> {
    let icon = load_icon(include_bytes!("../assets/icon.png"));

    // Configure native window properties
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([650.0, 450.0]) // Starting window dimensions
            .with_min_inner_size([500.0, 350.0])
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "Audio Router Studio Mixer",
        options,
        Box::new(|_cc| {
            // Instantiate our app and wrap it for eframe
            Ok(Box::new(AudioApp::new()))
        }),
    )
}