use audio_core::{AudioEngine, GainEffect, LimiterEffect, LowPassFilter, HighPassFilter,
    DcOffsetRemover, DelayEffect, VarispeedEffect, RingModulator, DistortionEffect,
    BitcrusherEffect, TremoloEffect
};

use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectTypeSelection {
    Gain,
    Limiter,
    LowPass,
    HighPass,
    Dc,
    Delay,
    Varispeed,
    RingMod,
    Bitcrusher,
    Tremolo,
    Distortion,
}
impl EffectTypeSelection {
    fn name(&self) -> &'static str {
        match self {
            Self::Gain => "Gain",
            Self::Limiter => "Limiter",
            Self::LowPass => "Low-Pass Filter",
            Self::HighPass => "High-Pass Filter",
            Self::Dc => "DC Offset Remover",
            Self::Delay => "Delay Effect",
            Self::Varispeed => "Varispeed",
            Self::RingMod => "Ring Modulator",
            Self::Bitcrusher => "Bitcrusher",
            Self::Tremolo => "Tremolo",
            Self::Distortion => "Distortion / Overdrive",
        }
    }
}

#[derive(Clone, Copy)]
pub struct EffectConfigState {
    pub selected_type: EffectTypeSelection,
    pub gain_val: f32,
    pub limiter_val: f32,
    pub cutoff_val: f32,
    pub delay_ms: f32,
    pub delay_fb: f32,
    pub delay_mix: f32,
    pub speed_val: f32,
    pub freq_val: f32,
    pub bits_val: u32,
    pub downsample_val: usize,
    pub tremolo_rate: f32,
    pub tremolo_depth: f32,
    pub distortion_drive: f32,
}

impl Default for EffectConfigState {
    fn default() -> Self {
        Self {
            selected_type: EffectTypeSelection::Gain,
            gain_val: 1.0,
            limiter_val: 0.95,
            cutoff_val: 0.5,
            delay_ms: 250.0,
            delay_fb: 0.4,
            delay_mix: 0.3,
            speed_val: 1.0,
            freq_val: 40.0,
            bits_val: 8,
            downsample_val: 2,
            tremolo_rate: 4.0,
            tremolo_depth: 0.7,
            distortion_drive: 5.0,
        }
    }
}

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
        effect_configs: Vec<EffectConfigState>,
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
        let mut reset_requested = false;
        let mut action_to_run: Option<(usize, Option<String>)> = None;
        let mut start_requested = false;
        let mut new_engine_state = None;

        egui::CentralPanel::default().show(ctx, |ui| {
            match &mut self.state {
                AppState::Config {
                    input_devices,
                    output_devices,
                    selected_input,
                    selected_cable: _,
                    selected_monitor,
                    error_message,
                } => {
                    ui.heading("🎛️ Audio Router Device Setup");
                    ui.add_space(10.0);
                    ui.label("Select your audio hardware targets before launching the engine:");
                    ui.add_space(15.0);

                    // 1. Microphone Input selection
                    ui.label("Main Microphone (Input):");
                    egui::ComboBox::from_id_salt("input_combo")
                        .selected_text(selected_input.clone())
                        .show_ui(ui, |ui| {
                            for dev in &*input_devices {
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
                            for dev in &*output_devices {
                                ui.selectable_value(selected_monitor, dev.clone(), dev.clone());
                            }
                        });

                    ui.add_space(10.0);

                    // --- REFRESH CPAL DEVICES BUTTON ---
                    let mut refresh_requested = false;
                    if ui.button("🔄 Refresh Audio Devices").clicked() {
                        refresh_requested = true;
                    }

                    if refresh_requested {
                        let host = cpal::default_host();
                        *input_devices = host
                            .input_devices()
                            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
                            .unwrap_or_default();
                        *output_devices = host
                            .output_devices()
                            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
                            .unwrap_or_default();

                        if !input_devices.contains(selected_input) {
                            if let Some(first) = input_devices.first() {
                                *selected_input = first.clone();
                            }
                        }
                        if !output_devices.contains(selected_monitor) {
                            if let Some(first) = output_devices.first() {
                                *selected_monitor = first.clone();
                            }
                        }
                    }

                    ui.add_space(20.0);

                    if let Some(err) = error_message {
                        ui.colored_label(egui::Color32::RED, format!("❌ Error: {}", err));
                        ui.add_space(10.0);
                    }

                    if ui.button("🚀 Start Audio Engine").clicked() {
                        let host = cpal::default_host();
                        let available_inputs: Vec<String> = host.output_devices()
                            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
                            .unwrap_or_default();

                        let effect_configs = vec![EffectConfigState::default(); 5];

                        match AudioEngine::start(selected_input, "CABLE Input", selected_monitor) {
                            Ok(engine) => {
                                println!("Audio Engine started successfully from GUI!");
                                new_engine_state = Some(AppState::Running {
                                    engine: Arc::new(Mutex::new(engine)),
                                    available_inputs,
                                    effect_configs,
                                });
                                start_requested = true;
                            }
                            Err(e) => {
                                *error_message = Some(e.to_string());
                            }
                        }
                    }
                }
                AppState::Running { engine, available_inputs, effect_configs } => {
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

                        if ui.button("⏹ Stop Engine & Change Devices").clicked() {
                            reset_requested = true;
                        }

                        ui.separator();
                        ui.heading("Channel Strips");
                        ui.add_space(5.0);

                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false]) // Keeps it from collapsing if content is short
                            .show(ui, |ui| {

                            // --- CHANNEL STRIPS LOOP ---
                            for i in 0..eng.channels.len() {
                                while effect_configs.len() <= i {
                                    effect_configs.push(EffectConfigState::default());
                                }
                                let config = &mut effect_configs[i];

                                ui.group(|ui| {
                                    ui.horizontal(|ui| {
                                        let title = if i == 0 {
                                            "Slot 0: Main Microphone".to_string()
                                        } else {
                                            format!("Slot {}: Aux Channel", i)
                                        };
                                        ui.strong(title);

                                        let has_stream = eng.channels[i].stream.is_some();
                                        if has_stream {
                                            ui.colored_label(egui::Color32::GREEN, "🟢 Active");
                                            if ui.button("⏹ Stop").clicked() {
                                                action_to_run = Some((i, None));
                                            }
                                        } else {
                                            ui.colored_label(egui::Color32::GRAY, "⚪ Stopped");
                                            if ui.button("▶ Start").clicked() {
                                                if let Some(default_dev) = available_inputs.first() {
                                                    action_to_run = Some((i, Some(default_dev.clone())));
                                                }
                                            }
                                        }
                                    });

                                    ui.horizontal(|ui| {
                                        ui.label("Device:");
                                        let channel = &eng.channels[i];
                                        let name_guard = channel.strip.name.lock().unwrap();
                                        let has_stream = channel.stream.is_some();
                                        let current_text = if has_stream {
                                            name_guard.as_ref()
                                        } else {
                                            "Select device to start..."
                                        };

                                        egui::ComboBox::from_id_salt(format!("channel_dev_combo_{}", i))
                                            .selected_text(current_text)
                                            .show_ui(ui, |ui| {
                                                for dev in &*available_inputs {
                                                    if ui.button(dev).clicked() {
                                                        action_to_run = Some((i, Some(dev.clone())));
                                                    }
                                                }
                                            });
                                    });

                                    ui.horizontal(|ui| {
                                        ui.label("Volume:");
                                        let mut strip_vol = eng.channels[i].strip.volume.load(std::sync::atomic::Ordering::Relaxed);
                                        if ui.add(egui::Slider::new(&mut strip_vol, 0.0..=2.0).text("")).changed() {
                                            eng.channels[i].strip.volume.store(strip_vol, std::sync::atomic::Ordering::Relaxed);
                                        }

                                        ui.add_space(10.0);

                                        let mut is_muted = eng.channels[i].strip.muted.load(std::sync::atomic::Ordering::Relaxed);
                                        let mute_button_text = if is_muted { "🔇 Unmute" } else { "🔊 Mute" };
                                        let mute_button = if is_muted {
                                            ui.add(egui::Button::new(mute_button_text).fill(egui::Color32::DARK_RED))
                                        } else {
                                            ui.button(mute_button_text)
                                        };

                                        if mute_button.clicked() {
                                            is_muted = !is_muted;
                                            eng.channels[i].strip.muted.store(is_muted, std::sync::atomic::Ordering::Relaxed);
                                            eng.channels[i].strip.set_muted(is_muted);
                                        }

                                        ui.horizontal(|ui| {
                                            ui.label("Routing:");
                                            let mut send_master = eng.channels[i].strip.send_to_master.load(std::sync::atomic::Ordering::Relaxed);
                                            if ui.checkbox(&mut send_master, "Master").changed() {
                                                eng.channels[i].strip.set_send_to_master(send_master);
                                            }

                                            ui.add_space(10.0);

                                            let mut send_monitor = eng.channels[i].strip.send_to_monitor.load(std::sync::atomic::Ordering::Relaxed);
                                            if ui.checkbox(&mut send_monitor, "Monitor").changed() {
                                                eng.channels[i].strip.set_send_to_monitor(send_monitor);
                                            }
                                        });
                                    });

                                    let strip = &eng.channels[i].strip;
                                    let effect_names = strip.get_effect_names();

                                    ui.add_space(4.0);
                                    egui::CollapsingHeader::new(format!("✨ Effects Chain ({})", effect_names.len()))
                                        .id_salt(format!("fx_header_{}", i))
                                        .show(ui, |ui| {
                                            if effect_names.is_empty() {
                                                ui.colored_label(egui::Color32::GRAY, "No effects added yet.");
                                            } else {
                                                ui.label("Active Effects:");
                                                let mut fx_to_remove: Option<usize> = None;

                                                for (fx_idx, name) in effect_names.iter().enumerate() {
                                                    ui.horizontal(|ui| {
                                                        ui.label(name);
                                                        if ui.small_button("❌").clicked() {
                                                            fx_to_remove = Some(fx_idx);
                                                        }
                                                    });
                                                }

                                                if let Some(idx) = fx_to_remove {
                                                    strip.remove_effect(idx);
                                                }

                                                if ui.button("🧹 Clear All Effects").clicked() {
                                                    strip.clear_effects();
                                                }
                                            }

                                            ui.separator();
                                            ui.strong("Add New Effect");

                                            egui::ComboBox::from_id_salt(format!("fx_type_combo_{}", i))
                                                .selected_text(config.selected_type.name())
                                                .show_ui(ui, |ui| {
                                                    let all_types = [
                                                        EffectTypeSelection::Gain,
                                                        EffectTypeSelection::Limiter,
                                                        EffectTypeSelection::LowPass,
                                                        EffectTypeSelection::HighPass,
                                                        EffectTypeSelection::Dc,
                                                        EffectTypeSelection::Delay,
                                                        EffectTypeSelection::Varispeed,
                                                        EffectTypeSelection::RingMod,
                                                        EffectTypeSelection::Bitcrusher,
                                                        EffectTypeSelection::Tremolo,
                                                        EffectTypeSelection::Distortion,
                                                    ];
                                                    for t in all_types {
                                                        ui.selectable_value(&mut config.selected_type, t, t.name());
                                                    }
                                                });

                                            ui.add_space(4.0);

                                            match config.selected_type {
                                                EffectTypeSelection::Gain => {
                                                    ui.add(egui::Slider::new(&mut config.gain_val, 0.0..=4.0).text("Gain Multiplier"));
                                                }
                                                EffectTypeSelection::Limiter => {
                                                    ui.add(egui::Slider::new(&mut config.limiter_val, 0.1..=1.0).text("Threshold"));
                                                }
                                                EffectTypeSelection::LowPass | EffectTypeSelection::HighPass => {
                                                    ui.add(egui::Slider::new(&mut config.cutoff_val, 0.01..=1.0).text("Cutoff Frequency"));
                                                }
                                                EffectTypeSelection::Dc => {
                                                    ui.label("Removes DC bias offset automatically (No parameters).");
                                                }
                                                EffectTypeSelection::Delay => {
                                                    ui.add(egui::Slider::new(&mut config.delay_ms, 10.0..=2000.0).text("Delay (ms)"));
                                                    ui.add(egui::Slider::new(&mut config.delay_fb, 0.0..=0.95).text("Feedback"));
                                                    ui.add(egui::Slider::new(&mut config.delay_mix, 0.0..=1.0).text("Mix"));
                                                }
                                                EffectTypeSelection::Varispeed => {
                                                    ui.add(egui::Slider::new(&mut config.speed_val, 0.5..=2.0).text("Speed Multiplier"));
                                                }
                                                EffectTypeSelection::RingMod => {
                                                    ui.add(egui::Slider::new(&mut config.freq_val, 1.0..=500.0).text("Modulation Freq (Hz)"));
                                                }
                                                EffectTypeSelection::Bitcrusher => {
                                                    ui.add(egui::Slider::new(&mut config.bits_val, 2..=24).text("Bit Depth"));
                                                    ui.add(egui::Slider::new(&mut config.downsample_val, 1..=32).text("Downsample Factor"));
                                                }
                                                EffectTypeSelection::Tremolo => {
                                                    ui.add(egui::Slider::new(&mut config.tremolo_rate, 0.1..=20.0).text("Rate (Hz)"));
                                                    ui.add(egui::Slider::new(&mut config.tremolo_depth, 0.0..=1.0).text("Depth"));
                                                }
                                                EffectTypeSelection::Distortion => {
                                                    ui.add(egui::Slider::new(&mut config.distortion_drive, 1.0..=20.0).text("Drive"));
                                                }
                                            }

                                            ui.add_space(4.0);

                                            if ui.button("➕ Add Effect to Chain").clicked() {
                                                match config.selected_type {
                                                    EffectTypeSelection::Gain => {
                                                        strip.add_effect(GainEffect::new(config.gain_val));
                                                    }
                                                    EffectTypeSelection::Limiter => {
                                                        strip.add_effect(LimiterEffect::new(config.limiter_val));
                                                    }
                                                    EffectTypeSelection::LowPass => {
                                                        strip.add_effect(LowPassFilter::new(config.cutoff_val));
                                                    }
                                                    EffectTypeSelection::HighPass => {
                                                        strip.add_effect(HighPassFilter::new(config.cutoff_val));
                                                    }
                                                    EffectTypeSelection::Dc => {
                                                        strip.add_effect(DcOffsetRemover::new());
                                                    }
                                                    EffectTypeSelection::Delay => {
                                                        strip.add_effect(DelayEffect::new(config.delay_ms, config.delay_fb, config.delay_mix));
                                                    }
                                                    EffectTypeSelection::Varispeed => {
                                                        strip.add_effect(VarispeedEffect::new(config.speed_val));
                                                    }
                                                    EffectTypeSelection::RingMod => {
                                                        strip.add_effect(RingModulator::new(config.freq_val));
                                                    }
                                                    EffectTypeSelection::Bitcrusher => {
                                                        strip.add_effect(BitcrusherEffect::new(config.bits_val, config.downsample_val));
                                                    }
                                                    EffectTypeSelection::Tremolo => {
                                                        strip.add_effect(TremoloEffect::new(config.tremolo_rate, config.tremolo_depth));
                                                    }
                                                    EffectTypeSelection::Distortion => {
                                                        strip.add_effect(DistortionEffect::new(config.distortion_drive));
                                                    }
                                                }
                                            }
                                        });
                                });

                                ui.add_space(5.0);
                            }
                        });

                        if let Some((i, device_opt)) = action_to_run {
                            if let Some(dev_name) = device_opt {
                                let _ = eng.start_channel(i, &dev_name);
                            } else {
                                let _ = eng.stop_channel(i);
                            }
                        }
                    } else {
                        ui.colored_label(egui::Color32::RED, "⚠️ Error locking audio engine state.");
                    }
                }
            }
        });

        if reset_requested {
            self.state = AudioApp::new().state;
        }

        if start_requested {
            if let Some(new_state) = new_engine_state {
                self.state = new_state;
            }
        }
    }
}