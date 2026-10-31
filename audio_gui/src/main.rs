use audio_core::AudioEngine;
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([450.0, 400.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Audio Router - Setup",
        options,
        Box::new(|_cc| Ok(Box::new(AudioApp::new()))),
    )
}

enum AppState {
    Config {
        input_devices: Vec<String>,
        output_devices: Vec<String>,
        selected_input: String,
        selected_cable: String,
        selected_monitor: String,
        error_message: Option<String>,
    },
    Running {
        engine: Arc<Mutex<AudioEngine>>,
        available_inputs: Vec<String>,
    },
}

struct AudioApp {
    state: AppState,
}

impl AudioApp {
    fn new() -> Self {
        // Query system devices via CPAL
        let host = cpal::default_host();
        
        let input_devices: Vec<String> = host
            .input_devices()
            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default();

        let output_devices: Vec<String> = host
            .output_devices()
            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default();

        let default_in = input_devices.first().cloned().unwrap_or_default();
        let default_out = output_devices.first().cloned().unwrap_or_default();

        Self {
            state: AppState::Config {
                input_devices,
                output_devices,
                selected_input: default_in.clone(),
                selected_cable: default_out.clone(),
                selected_monitor: default_out,
                error_message: None,
            },
        }
    }
}

impl eframe::App for AudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // If we are already running, show the active mixer view
        let running_data = if let AppState::Running { engine, available_inputs } = &self.state {
            Some((Arc::clone(engine), available_inputs.clone()))
        } else {
            None
        };

        if let Some((engine, available_inputs)) = running_data {
            let mut reset_requested = false;

            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("🎛️ Audio Router - Live Mixer");
                ui.add_space(10.0);

                // Lock the engine safely to read/write state
                if let Ok(mut eng) = engine.lock() {
                    // --- GLOBAL VOLUMES ---
                    ui.horizontal(|ui| {
                        ui.label("🔊 Master Volume:");
                        let mut m_vol = eng.master_volume.load(std::sync::atomic::Ordering::Relaxed);
                        if ui.add(egui::Slider::new(&mut m_vol, 0.0..=2.0)).changed() {
                            eng.master_volume.store(m_vol, std::sync::atomic::Ordering::Relaxed);
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("🎧 Monitor Volume:");
                        let mut mon_vol = eng.monitor_volume.load(std::sync::atomic::Ordering::Relaxed);
                        if ui.add(egui::Slider::new(&mut mon_vol, 0.0..=2.0)).changed() {
                            eng.monitor_volume.store(mon_vol, std::sync::atomic::Ordering::Relaxed);
                        }
                    });

                    ui.separator();
                    ui.heading("🎙️ Channel Strips");
                    ui.add_space(5.0);

                    // --- CHANNEL STRIPS LOOP ---
                    let mut action_to_run: Option<(usize, Option<String>)> = None;

                    for i in 0..eng.channels.len() {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                let title = if i == 0 {
                                    "Slot 0: Main Microphone".to_string()
                                } else {
                                    format!("Slot {}: Aux Channel", i)
                                };
                                ui.strong(title);

                                // Check status
                                let has_stream = eng.channels[i].stream.is_some();
                                if has_stream {
                                    ui.colored_label(egui::Color32::GREEN, "🟢 Active");
                                    if ui.button("⏹ Stop").clicked() {
                                        action_to_run = Some((i, None));
                                    }
                                } else {
                                    ui.colored_label(egui::Color32::GRAY, "⚪ Muted");
                                    if ui.button("▶ Start").clicked() {
                                        if let Some(default_dev) = available_inputs.first() {
                                            action_to_run = Some((i, Some(default_dev.clone())));
                                        }
                                    }
                                }
                            });

                            // Device Selection ComboBox per slot (uses cached available_inputs!)
                            ui.horizontal(|ui| {
                                ui.label("Device:");
                                let has_stream = eng.channels[i].stream.is_some();
                                let current_text = if has_stream {
                                    "Configured Device"
                                } else {
                                    "Select device to start..."
                                };
                                
                                egui::ComboBox::from_id_salt(format!("channel_dev_combo_{}", i))
                                    .selected_text(current_text)
                                    .show_ui(ui, |ui| {
                                        for dev in &available_inputs {
                                            if ui.button(dev).clicked() {
                                                action_to_run = Some((i, Some(dev.clone())));
                                            }
                                        }
                                    });
                            });

                            // Channel Volume Slider
                            ui.horizontal(|ui| {
                                ui.label("Volume:");
                                let mut strip_vol = eng.channels[i].strip.volume.load(std::sync::atomic::Ordering::Relaxed);
                                if ui.add(egui::Slider::new(&mut strip_vol, 0.0..=2.0).text("")).changed() {
                                    eng.channels[i].strip.volume.store(strip_vol, std::sync::atomic::Ordering::Relaxed);
                                }
                            });
                        });
                        ui.add_space(5.0);
                    }

                    // Execute requested action after loop completes
                    if let Some((i, device_opt)) = action_to_run {
                        if let Some(dev_name) = device_opt {
                            let _ = eng.start_channel(i, &dev_name);
                        } else {
                            let _ = eng.stop_channel(i);
                        }
                    }

                    ui.add_space(15.0);
                    if ui.button("⏹ Stop Engine & Change Devices").clicked() {
                        reset_requested = true;
                    }
                } else {
                    ui.colored_label(egui::Color32::RED, "⚠️ Error locking audio engine state.");
                }
            });

            if reset_requested {
                self.state = AudioApp::new().state;
            }
            return;
        }

        // Config State View
        let mut start_requested = false;
        let mut new_engine_state = None;

        if let AppState::Config {
            input_devices,
            output_devices,
            selected_input,
            selected_cable: _,
            selected_monitor,
            error_message,
        } = &mut self.state {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("🎛️ Audio Router Device Setup");
                ui.add_space(10.0);
                ui.label("Select your audio hardware targets before launching the engine:");
                ui.add_space(15.0);

                // 1. Microphone Input selection
                ui.label("Main Microphone (Input):");
                egui::ComboBox::from_id_salt("input_combo")
                    .selected_text(selected_input.clone())
                    .show_ui(ui, |ui| {
                        for dev in input_devices {
                            ui.selectable_value(selected_input, dev.clone(), dev.clone());
                        }
                    });

                ui.add_space(10.0);
                ui.label("Virtual Cable (Routing Target): CABLE Input");
                ui.add_space(10.0);

                // 2. Monitor Device selection
                ui.label("Monitor / Headphones (Playback):");
                egui::ComboBox::from_id_salt("monitor_combo")
                    .selected_text(selected_monitor.clone())
                    .show_ui(ui, |ui| {
                        for dev in output_devices {
                            ui.selectable_value(selected_monitor, dev.clone(), dev.clone());
                        }
                    });

                ui.add_space(20.0);

                if let Some(err) = error_message {
                    ui.colored_label(egui::Color32::RED, format!("❌ Error: {}", err));
                    ui.add_space(10.0);
                }

                if ui.button("🚀 Start Audio Engine").clicked() {
                    let host = cpal::default_host();
                    // ✅ Cache input devices properly ONCE when starting the engine
                    let available_inputs: Vec<String> = host.output_devices()
                        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
                        .unwrap_or_default();
                    
                    match AudioEngine::start(selected_input, "CABLE Input", selected_monitor) {
                        Ok(engine) => {
                            println!("Audio Engine started successfully from GUI!");
                            new_engine_state = Some(AppState::Running {
                                engine: Arc::new(Mutex::new(engine)),
                                available_inputs,
                            });
                            start_requested = true;
                        }
                        Err(e) => {
                            *error_message = Some(e.to_string());
                        }
                    }
                }
            });
        }

        if start_requested {
            if let Some(new_state) = new_engine_state {
                self.state = new_state;
            }
        }
    }
}