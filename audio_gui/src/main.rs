mod ui;
mod theme;

use std::time::Duration;
use std::thread;
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

use audio_core::{AudioEngine, EffectConfigState, open_win11_volume_mixer, 
    verify_virtual_drivers, set_voicemeeter_devices_enabled
};

/*
TODO:

Nice to have:

Add config file for saving slots / logic?

*/

use ui::{rotary_dial, audio_meter, channel_strip_ui, icon_toggle_button, icon_button, load_icon, 
    show_yes_no_viewport, YesNoPopupConfig, ToastKind, ToastManager};
use theme::{set_app_theme, app_theme, is_dark, ThemeMode};

pub struct ChannelStateData {
    pub name: String,
    pub color: egui::Color32,
}

pub struct AudioApp {
    pub engine: Option<Arc<Mutex<AudioEngine>>>,
    pub meter_levels: [(f32, f32); 5],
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
        let num_channels = 5; // Matching your 5-element meter_levels and effect_configs
        let channels: Vec<ChannelStateData> = (0..num_channels).map(|i| {
            let default_name = if i == 0 { "Microphone".to_string() } else { format!("Aux {}", i) };
            ChannelStateData {
                name: default_name,
                color: egui::Color32::from_rgb(63, 63, 70),
            }
        }).collect();

        let mut app = Self {
            engine: None,
            meter_levels: [(0.0, 0.0); 5],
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
        match AudioEngine::start(&self.selected_input, "CABLE Input", &self.selected_monitor) {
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
            ui.horizontal(|ui| {
                ui.heading("Audio Router - Studio Mixer");
                ui.add_space(20.0);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let gear_icon =
                        egui::Image::new(egui::include_image!("../assets/gear.svg"));
                    let gear_resp =
                        icon_button(ui, gear_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
                    gear_resp.clone().on_hover_text("Settings / Devices");
                    
                    if gear_resp.clicked() {
                        self.show_settings = true;
                        // Refresh available hardware lists when opening settings
                        self.refresh_devices();
                    }
                    
                    let speaker_icon =
                        egui::Image::new(egui::include_image!("../assets/speaker.svg"));
                    let speaker_resp =
                        icon_button(ui, speaker_icon, egui::vec2(24.0, 24.0), 4.0, 2.0, None);
                    speaker_resp.clone().on_hover_text("Win 11 Volume Mixer");
                    
                    if speaker_resp.clicked() {
                        open_win11_volume_mixer();
                    }

                    let current = app_theme(ui.ctx());

                    let dark = egui::Image::new(egui::include_image!("../assets/moon.svg"));
                    let light  = Some(egui::Image::new(egui::include_image!("../assets/sun.svg")));

                    let response = icon_toggle_button(
                        ui,
                        &mut is_dark(ui.ctx()),
                        dark,
                        light,
                        egui::vec2(24.0, 24.0),
                        6.0,
                        2.0,
                        None,
                        None,
                        None
                    );

                    let tooltip_text = if is_dark(ui.ctx()) { "Light Mode" } else { "Dark Mode" };
                    response.clone().on_hover_text(tooltip_text);

                    if response.clicked() {
                        let next = if current.is_dark() {
                            ThemeMode::Light
                        } else {
                            ThemeMode::Dark
                        };
                        set_app_theme(ui.ctx(), next);
                    }
                });
            });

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

                ui.centered_and_justified(|ui| {
                    if ui.button("🚀 Launch Audio Engine").clicked() {
                        self.start_engine();
                    }
                });
            }

            if let Some(err) = self.error_message.take() {
                self.toasts.push(ctx, ToastKind::Error, format!("Error: {err}"), 3.0);
            }

            // --- SETTINGS & HOT-SWAP MODAL POPUP ---
            if self.show_settings {
                let screen_rect = ui.ctx().screen_rect();

                // Dim background overlay
                let backdrop_response = egui::Area::new(egui::Id::new("modal_backdrop"))
                    .order(egui::Order::Background)
                    .fixed_pos(screen_rect.min)
                    .show(ui.ctx(), |ui| {
                        // Allocate the screen size and make it sense clicks so they don't pass through
                        let (_, rect) = ui.allocate_space(screen_rect.size());
                        let response = ui.interact(rect, ui.id().with("interaction"), egui::Sense::click());
                        
                        // Draw the dim color
                        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));
                        
                        response
                    });

                // Optional bonus: Close the modal automatically if the user clicks outside the window (on the backdrop)
                if backdrop_response.inner.clicked() {
                    self.show_settings = false;
                }

                let mut open = true;
                egui::Window::new("Audio Hardware Settings")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .pivot(egui::Align2::CENTER_CENTER)
                    .default_pos(screen_rect.center())
                    .show(ui.ctx(), |ui| {
                        ui.set_min_size(egui::vec2(400.0, 250.0));

                        ui.label("Main Microphone (Input):");
                        egui::ComboBox::from_id_salt("modal_input_combo")
                            .selected_text(&self.selected_input)
                            .show_ui(ui, |ui| {
                                for dev in self.input_devices.iter().filter(|dev| {
                                    let name = dev.trim_start().to_lowercase();
                                    !name.starts_with("voicemeeter") && !name.starts_with("cable")
                                }) {
                                    let _response = ui.radio_value(&mut self.selected_input, dev.clone(), dev.clone());
                                }
                            });

                        ui.add_space(15.0);

                        ui.label("Monitor / Headphones (Playback):");

                        // Monitor / Output Device Selector
                        egui::ComboBox::from_id_salt("modal_monitor_combo")
                            .selected_text(&self.selected_monitor)
                            .show_ui(ui, |ui| {
                                for dev in self.output_devices.iter().filter(|dev| {
                                    let name = dev.trim_start().to_lowercase();
                                    !name.starts_with("voicemeeter") && !name.starts_with("cable")
                                }) {
                                    let _response = ui.radio_value(&mut self.selected_monitor, dev.clone(), dev.clone());
                                }
                            });

                        ui.add_space(15.0);

                        ui.horizontal(|ui| {
                            // Hot-swap / Apply button
                            if ui.button("Apply Changes").clicked() {
                                self.apply_device_changes();
                            }

                            if ui.button("Close").clicked() {
                                self.show_settings = false;
                            }
                        });
                    });

                if !open {
                    self.show_settings = false;
                }
            }

            if self.engine.is_some() {
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(60.0);
                    let theme = app_theme(ui.ctx());

                    let frame = egui::Frame::default()
                        .fill(theme.card_fill.gamma_multiply(0.5))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 75, 90)))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0));

                    frame.show(ui, |ui| {
                        if !self.show_tray {
                            ui.set_max_width(80.0);
                        }

                        ui.horizontal(|ui| {
                            let left = Some(egui::Image::new(egui::include_image!("../assets/angle-left.svg")));
                            let right = egui::Image::new(egui::include_image!("../assets/angle-right.svg"));

                            let response = icon_toggle_button(
                                ui,
                                &mut self.show_tray,
                                right,
                                left,
                                egui::vec2(24.0, 24.0),
                                6.0,
                                2.0,
                                None,
                                None,
                                None
                            );

                            let tooltip_text = if self.show_tray { "Hide Tray" } else { "Show Tray" };
                            response.clone().on_hover_text(tooltip_text);

                            if self.show_tray {
                                ui.add_space(20.0);

                                if let Some(ref engine_arc) = self.engine {
                                    if let Ok(eng) = engine_arc.lock() {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(egui::RichText::new("Master")
                                                        .size(11.0)
                                                        .color(ui.visuals().weak_text_color()));

                                                ui.add_space(4.0);

                                                ui.horizontal(|ui| {
                                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                                        let mut master_vol = eng.master_volume.load(std::sync::atomic::Ordering::Relaxed);

                                                        if rotary_dial(ui, &mut master_vol, 0.0..=2.0, None).changed() {
                                                            eng.master_volume.store(master_vol, std::sync::atomic::Ordering::Relaxed);
                                                        }

                                                        ui.add_space(10.0);

                                                        audio_meter(
                                                            ui,
                                                            &eng.master_out_consumer,
                                                            &mut self.master_meter_state,
                                                            egui::vec2(120.0, 16.0),
                                                            false,
                                                            egui::Color32::LIGHT_BLUE,
                                                        );
                                                    });
                                                });
                                            });

                                            ui.add_space(50.0);

                                            ui.vertical(|ui| {
                                                ui.label(egui::RichText::new("Monitor")
                                                        .size(11.0)
                                                        .color(ui.visuals().weak_text_color()));

                                                ui.add_space(4.0);

                                                ui.horizontal(|ui| {
                                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                                        let mut monitor_vol = eng.monitor_volume.load(std::sync::atomic::Ordering::Relaxed);

                                                        if rotary_dial(ui, &mut monitor_vol, 0.0..=2.0, None).changed() {
                                                            eng.monitor_volume.store(monitor_vol, std::sync::atomic::Ordering::Relaxed);
                                                        }

                                                        ui.add_space(10.0);

                                                        audio_meter(
                                                            ui,
                                                            &eng.monitor_out_consumer,
                                                            &mut self.monitor_meter_state,
                                                            egui::vec2(120.0, 16.0),
                                                            false,
                                                            egui::Color32::LIGHT_BLUE,
                                                        );
                                                    });
                                                });
                                            });

                                        });                                
                                    }
                                }
                            }
                        });
                    });
                });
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