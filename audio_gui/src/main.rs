mod elements;
mod ui;

use audio_core::{AudioEngine, GainEffect, LimiterEffect, LowPassFilter, HighPassFilter,
    DcOffsetRemover, DelayEffect, VarispeedEffect, RingModulator, DistortionEffect,
    BitcrusherEffect, TremoloEffect, EffectConfigState, open_win11_volume_mixer
};

use elements::{rotary_dial, audio_meter, channel_strip_ui};
use ui::{radio_select};

use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

/*

TODO: 

Update effects / settings layout
Update UI for app

*/

pub struct ChannelStateData {
    pub name: String,
    pub color: egui::Color32,
}

pub struct AudioApp {
    pub engine: Option<Arc<Mutex<AudioEngine>>>,
    pub meter_levels: [(f32, f32); 5],
    pub effect_configs: Vec<EffectConfigState>,
    pub show_settings: bool,
    pub channels: Vec<ChannelStateData>,
    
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
            effect_configs: vec![EffectConfigState::default(); 5],
            show_settings: false,
            channels,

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
        egui_extras::install_image_loaders(ctx);

        // Keep 60 FPS repaint running for the meters
        ctx.request_repaint();

        let input_devices = self.output_devices.clone();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Audio Router - Studio Mixer");
                ui.add_space(20.0);
                
                // Settings Modal Toggle Button
                if ui.button("Settings / Devices").clicked() {
                    self.show_settings = true;
                    // Refresh available hardware lists when opening settings
                    self.refresh_devices();
                }
                
                if ui.button("Win 11 Volume Mixer").clicked() {
                    open_win11_volume_mixer();
                }
            });

            ui.separator();
            ui.add_space(10.0);

            // --- MAIN MIXER VIEW ---
            if let Some(ref engine_arc) = self.engine {
                
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {

                        if let Ok(mut eng) = engine_arc.lock() {
                            ui.add_space(5.0);

                            // 2. Track the first available inactive slot in our pool
                            let mut next_available_slot = None;
                            
                            // We collect actions for aux channels to execute after the loop
                            let mut aux_actions: Vec<(usize, Option<String>, bool, bool)> = Vec::new(); // (index, start_dev, stop_flag, disable_flag)

                            // Loop through the aux slots (skipping index 0, which is the main mic)
                            for (i, slot) in eng.channels.iter().enumerate() {
                                while self.effect_configs.len() <= i {
                                    self.effect_configs.push(EffectConfigState::default());
                                }
                                let config = &mut self.effect_configs[i];

                                let is_active = slot.strip.is_enabled();

                                // Render the active aux channel strip
                                if is_active {
                                    let mut aux_stop = false;
                                    let mut aux_start: Option<String> = None;
                                    let mut aux_disable = false;

                                    ui.horizontal_centered(|ui| {

                                        {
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
                                                Some(input_devices.clone()),
                                                || { aux_stop = true; },
                                                |dev_name| { aux_start = Some(dev_name); },
                                                || { aux_disable = true; },
                                            );
                                        }
                                    });

                                    aux_actions.push((i, aux_start, aux_stop, aux_disable));
                                } else if next_available_slot.is_none() {
                                    // Capture the index of the very first inactive slot we find
                                    next_available_slot = Some(i);
                                }
                            }

                            for (i, start_opt, stop_flag, disable_flag) in aux_actions {
                                if stop_flag {
                                    eng.stop_channel(i, false);
                                }
                                if let Some(dev_name) = start_opt {
                                    let _ = eng.start_channel(i, &dev_name);
                                }
                                if disable_flag {
                                    eng.channels[i].strip.set_enabled(false);
                                }
                            }

                            // ui.add_space(10.0);

                            // 3. If there is an inactive slot available in our pool, show a single "Add" button
                            if let Some(idx) = next_available_slot {
                                if ui.button(format!("➕ Enable Aux Channel {}", idx)).clicked() {
                                    eng.channels[idx].strip.set_enabled(true); // Activate this slot in the pre-allocated pool!
                                }
                            } else {
                                ui.label("⚠️ All aux channels are currently active.");
                            }
                                }
                        });
                });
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
                                    let response = ui.radio_value(&mut self.selected_input, dev.clone(), dev.clone());
                                    // if response.changed() {
                                    //     self.selected_input = response;
                                    // }
                                }
                            });

                        ui.add_space(15.0);

                        ui.label("Monitor / Headphones (Playback):");

                        // Monitor / Output Device Selector
                        egui::ComboBox::from_id_salt("modal_monitor_combo")
                            .selected_text(&self.selected_monitor)
                            .show_ui(ui, |ui| {
                                for dev in &self.output_devices {
                                    let response = ui.radio_value(&mut self.selected_monitor, dev.clone(), dev.clone());
                                    // if response.changed() {
                                    //     self.selected_monitor = response;
                                    // }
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