mod elements;

use audio_core::{AudioEngine, GainEffect, LimiterEffect, LowPassFilter, HighPassFilter,
    DcOffsetRemover, DelayEffect, VarispeedEffect, RingModulator, DistortionEffect,
    BitcrusherEffect, TremoloEffect
};

use elements::{rotary_dial, audio_meter, effect_card, EffectParam};

use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

pub struct AudioApp {
    pub engine: Option<Arc<Mutex<AudioEngine>>>,
    pub meter_levels: [(f32, f32); 5],
    // pub effect_configs: Vec<EffectConfigState>,
    pub show_settings: bool,
    
    // Hardware device caching & selections
    pub input_devices: Vec<String>,
    pub output_devices: Vec<String>,
    pub selected_input: String,
    pub selected_monitor: String,
    pub error_message: Option<String>,
}

impl AudioApp {
    pub fn new() -> Self {
        let mut app = Self {
            engine: None,
            meter_levels: [(0.0, 0.0); 5],
            // effect_configs: vec![EffectConfigState::default(); 5],
            show_settings: false,
            input_devices: Vec::new(),
            output_devices: Vec::new(),
            selected_input: String::new(),
            selected_monitor: String::new(),
            error_message: None,
        };

        // Populate device lists immediately
        app.refresh_devices();

        // Automatically select the first available input and monitor device
        if let Some(first) = app.input_devices.first() {
            app.selected_input = first.clone();
        }
        if let Some(first) = app.output_devices.first() {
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
        // Keep 60 FPS repaint running for the meters
        ctx.request_repaint();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Audio Router - Studio Mixer");
                ui.add_space(20.0);
                
                // Settings Modal Toggle Button
                if ui.button("⚙️ Settings / Devices").clicked() {
                    self.show_settings = true;
                    // Refresh available hardware lists when opening settings
                    self.refresh_devices();
                }
            });

            ui.separator();
            ui.add_space(10.0);

            // --- MAIN MIXER VIEW ---
            if let Some(ref engine_arc) = self.engine {
                if let Ok(eng) = engine_arc.lock() {
                    for (i, slot) in eng.channels.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let name = slot.strip.name.lock().unwrap().clone();
                            ui.label(format!("Slot {} [{}]", i, name));
                            ui.add_space(10.0);

                            // Render our dual-metric meter widget
                            audio_meter(
                                ui, 
                                &slot.viz_consumer, 
                                &mut self.meter_levels[i], 
                                egui::vec2(150.0, 16.0)
                            );
                        });
                        ui.add_space(5.0);
                    }
                }
            } else {
                // Engine hasn't started yet
                ui.centered_and_justified(|ui| {
                    if ui.button("🚀 Launch Audio Engine").clicked() {
                        self.start_engine();
                    }
                });
            }

            // --- SETTINGS & HOT-SWAP MODAL POPUP ---
            if self.show_settings {
                let screen_rect = ui.ctx().screen_rect();

                // Dim background overlay
                ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("modal_overlay")))
                    .rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(150));

                let mut open = true;
                egui::Window::new("⚙️ Audio Hardware Settings")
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
                                for dev in &self.input_devices {
                                    ui.selectable_value(&mut self.selected_input, dev.clone(), dev.clone());
                                }
                            });

                        ui.add_space(15.0);

                        ui.label("Monitor / Headphones (Playback):");
                        egui::ComboBox::from_id_salt("modal_monitor_combo")
                            .selected_text(&self.selected_monitor)
                            .show_ui(ui, |ui| {
                                for dev in &self.output_devices {
                                    ui.selectable_value(&mut self.selected_monitor, dev.clone(), dev.clone());
                                }
                            });

                        ui.add_space(15.0);

                        if let Some(ref err) = self.error_message {
                            ui.colored_label(egui::Color32::RED, format!("❌ {}", err));
                            ui.add_space(10.0);
                        }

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
        });
    }
}

fn main() -> eframe::Result<()> {
    // Configure native window properties
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([650.0, 450.0]) // Starting window dimensions
            .with_min_inner_size([500.0, 350.0]),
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