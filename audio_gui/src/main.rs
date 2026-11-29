mod ui;
mod layout;
mod theme;
mod config;

use std::path::{Path, PathBuf};
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui;
use std::sync::{Arc, Mutex};

use std::time::{Duration};

use audio_core::{AudioEngine, EffectConfigState, 
    save_config, load_config, config_file_path_for_name, EngineConfig, 
    DeviceOpTask
};

use ui::{channel_strip_ui, load_icon, ToastKind, ToastManager, horizontal_line};
use layout::{render_top_bar, render_bottom_tray, render_settings_modal, 
    render_start_menu, render_config_modal, render_help_modal, StartMenuAction, 
    VirtualDriverSetup, DriverSetupOutcome};
use config::{
    load_ui_settings_or_default, save_ui_settings, ui_settings_path, UiSettings,
};
use crate::theme::{set_app_theme, ThemeMode};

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
    pub show_config: bool,
    pub show_help: bool,
    pub active_config_path: Option<PathBuf>,
    pub pending_delete: Option<PathBuf>,
    pub config_modal_prefill: Option<String>,

    pub ui_settings: UiSettings,
    pub applied_initial_theme: bool,
    pub draft_light_mode: Option<bool>,
    pub draft_accent_color: Option<[u8; 3]>,
    pub draft_manage_virtual_devices: Option<bool>,

    pub driver_setup: VirtualDriverSetup,
    pub checked_virtual_drivers: bool,
    pub toasts: ToastManager,
    
    // Hardware device caching & selections
    pub input_devices: Vec<String>,
    pub output_devices: Vec<String>,
    pub selected_input: String,
    pub selected_monitor: String,
    pub error_message: Option<String>,

    pub close_op_task: DeviceOpTask,
    pub closing_cleanup_done: bool,
    pub closing_in_progress: bool,
    pub is_closing_devices: bool,
}

impl AudioApp {
    pub fn new() -> Self {
        let num_channels = 7; // Matching your 5-element meter_levels and effect_configs
        let channels: Vec<ChannelStateData> = (0..num_channels).map(|i| {
            let default_name = if i == 0 { "Microphone".to_string() } else { format!("Aux {}", i) };
            ChannelStateData {
                name: default_name,
                color: egui::Color32::from_rgb(176, 176, 176),
            }
        }).collect();
        let ui_settings = load_ui_settings_or_default(ui_settings_path()).unwrap_or_default();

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
            show_config: false,
            show_help: false,
            active_config_path: None,
            pending_delete: None,
            config_modal_prefill: None,

            ui_settings,
            applied_initial_theme: false,
            draft_light_mode: None,
            draft_accent_color: None,
            draft_manage_virtual_devices: None,

            driver_setup: VirtualDriverSetup::default(),
            checked_virtual_drivers: false,
            toasts: ToastManager::new(),

            input_devices: Vec::new(),
            output_devices: Vec::new(),
            selected_input: String::new(),
            selected_monitor: String::new(),
            error_message: None,

            close_op_task: DeviceOpTask::default(),
            closing_cleanup_done: false,
            closing_in_progress: false,
            is_closing_devices: false,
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

    pub fn apply_theme_settings(ctx: &egui::Context, settings: &UiSettings) {
        set_app_theme(ctx, settings.theme);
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

    fn default_channel_name(i: usize) -> String {
        if i == 0 {
            "Microphone".to_string()
        } else {
            format!("Aux {}", i)
        }
    }

    fn build_engine_config(&self, name: &str) -> Result<EngineConfig, String> {
        let Some(ref engine_arc) = self.engine else {
            return Err("Audio engine is not initialized".to_string());
        };

        let eng = engine_arc
            .lock()
            .map_err(|_| "Failed to lock audio engine".to_string())?;

        let mut cfg = eng.to_config(name);
        cfg.name = name.to_string();
        cfg.master_output = "CABLE Input".to_string();
        cfg.monitor_output = self.selected_monitor.clone();

        for (i, ch_cfg) in cfg.channels.iter_mut().enumerate() {
            if let Some(ui_ch) = self.channels.get(i) {
                if !ui_ch.name.trim().is_empty() {
                    ch_cfg.name = ui_ch.name.clone();
                }
                ch_cfg.color = Some([ui_ch.color.r(), ui_ch.color.g(), ui_ch.color.b()]);
            }
        }

        Ok(cfg)
    }

    pub fn start_engine(&mut self, config_path: Option<&Path>) {
        // Stage channel name & color updates so they only apply if engine startup succeeds
        let mut pending_channel_styles: Vec<(usize, String, egui::Color32)> = Vec::new();

        let loaded_cfg = match config_path {
            Some(path) => match load_config(path) {
                Ok(mut cfg) => {
                    if cfg.master_output.trim().is_empty() {
                        cfg.master_output = "CABLE Input".to_string();
                    }

                    for (i, ch_cfg) in cfg.channels.iter().enumerate() {
                        if i < self.channels.len() {
                            let fallback = if i == 0 {
                                "Microphone".to_string()
                            } else {
                                format!("Aux {}", i)
                            };

                            let name = if !ch_cfg.name.trim().is_empty() {
                                ch_cfg.name.clone()
                            } else {
                                fallback
                            };

                            let color = if let Some([r, g, b]) = ch_cfg.color {
                                egui::Color32::from_rgb(r, g, b)
                            } else {
                                egui::Color32::from_rgb(176, 176, 176)
                            };

                            pending_channel_styles.push((i, name, color));
                        }
                    }

                    Some(cfg)
                }
                Err(e) => {
                    self.error_message = Some(e.to_string());
                    return;
                }
            },
            None => None,
        };

        let result = match loaded_cfg {
            Some(ref cfg) => AudioEngine::start_from_config(cfg),
            None => {
                let aux_count = self.channel_num.clamp(0, 6);
                AudioEngine::start(
                    &self.selected_input,
                    "CABLE Input",
                    &self.selected_monitor,
                    aux_count,
                )
            }
        };

        match result {
            Ok(engine) => {
                // Commit config fields and channel styles only after engine startup succeeds
                if let Some(cfg) = loaded_cfg {
                    self.channel_num = cfg.aux_channels.clamp(0, 6);
                    if !cfg.mic_device.is_empty() {
                        self.selected_input = cfg.mic_device;
                    }
                    if !cfg.monitor_output.is_empty() {
                        self.selected_monitor = cfg.monitor_output;
                    }
                }

                for (i, name, color) in pending_channel_styles {
                    if let Some(ui_ch) = self.channels.get_mut(i) {
                        ui_ch.name = name;
                        ui_ch.color = color;
                    }
                }

                self.engine = Some(Arc::new(Mutex::new(engine)));
                self.error_message = None;
            }
            Err(e) => {
                self.error_message = Some(e.to_string());
            }
        }
    }

    pub fn stop_engine(&mut self) {
        if let Some(engine_arc) = self.engine.take() {
            match Arc::try_unwrap(engine_arc) {
                Ok(mutex) => {
                    let mut engine = mutex.into_inner().unwrap_or_else(|e| e.into_inner());
                    engine.stop();
                    drop(engine); // Drops _master_output_stream, _monitor_output_stream, and channel streams
                }
                Err(shared_arc) => {
                    // Another Arc clone is still alive; stop streams and zero outputs until dropped
                    if let Ok(mut eng) = shared_arc.lock() {
                        eng.stop();
                        eng.master_volume.store(0.0, std::sync::atomic::Ordering::Relaxed);
                        eng.monitor_volume.store(0.0, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        }

        for (i, ch) in self.channels.iter_mut().enumerate() {
            ch.name = Self::default_channel_name(i);
            ch.color = egui::Color32::from_rgb(176, 176, 176);
        }

        self.channel_num = 0;
        self.meter_levels = [(0.0, 0.0); 7];
        self.master_meter_state = (0.0, 0.0);
        self.monitor_meter_state = (0.0, 0.0);
        self.error_message = None;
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
            // self.start_engine(None);
            self.show_settings = false;
        }
    }
}

impl eframe::App for AudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui_extras::install_image_loaders(ctx);

        // Keep 60 FPS repaint running for the meters
        ctx.request_repaint();

        if !self.applied_initial_theme {
            self.applied_initial_theme = true;
            AudioApp::apply_theme_settings(ctx, &self.ui_settings);
        }

        // Intercept initial close request once so we can paint a closing indicator
        // and disable virtual devices before exiting.
        if !self.closing_cleanup_done
            && !self.close_op_task.is_running()
            && ctx.input(|i| i.viewport().close_requested())
        {
            if self.ui_settings.manage_virtual_devices_on_lifecycle {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.stop_engine();
                self.close_op_task.start(false, Duration::ZERO);
                ctx.request_repaint();
            } else {
                self.closing_cleanup_done = true;
            }
        }

        let input_devices = self.output_devices.clone();
        
        let [r, g, b] = self.ui_settings.accent_color;
        let accent = egui::Color32::from_rgb(r, g, b);

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.close_op_task.is_running() {
                let screen_rect = ctx.screen_rect();

                egui::Area::new(egui::Id::new("closing_backdrop"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(screen_rect.min)
                    .show(ctx, |ui| {
                        let (_, rect) = ui.allocate_space(screen_rect.size());
                        let _ = ui.interact(rect, ui.id().with("block"), egui::Sense::click());
                        ui.painter()
                            .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(170));
                    });

                egui::Window::new("Closing Application")
                    .order(egui::Order::Foreground)
                    .collapsible(false)
                    .resizable(false)
                    .pivot(egui::Align2::CENTER_CENTER)
                    .default_pos(screen_rect.center())
                    .show(ctx, |ui| {
                        ui.set_min_size(egui::vec2(320.0, 110.0));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.strong("Disabling virtual audio devices...");
                        });
                        ui.add_space(8.0);
                        ui.label("Stopping audio engine and cleaning up PnP endpoints.");
                    });

                if let Some(res) = self.close_op_task.poll() {
                    if let Err(e) = res {
                        eprintln!("❌ Failed to disable virtual devices on close: {e}");
                    }
                    self.closing_cleanup_done = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                ctx.request_repaint();
            }

            let mut open_settings = self.show_settings;
            let mut open_help = self.show_help;

            let is_engine = self.engine.is_some();
            let has_active_config = self.active_config_path.is_some();
            let mut should_stop = false;
            let mut open_config = false;
            let mut open_prefilled_config = false;

            render_top_bar(
                ui,
                accent,
                is_engine,
                has_active_config,
                &mut open_settings,
                &mut open_help,
                || { self.refresh_devices(); },
                || { should_stop = true; },
                || { open_config = true; },
                || { open_prefilled_config = true; },
            );

            self.show_settings = open_settings;
            self.show_help = open_help;

            if open_config {
                self.config_modal_prefill = Some(String::new());
                self.show_config = true;
            }

            if open_prefilled_config {
                self.config_modal_prefill = self
                    .active_config_path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .map(ToOwned::to_owned);
                self.show_config = true;
            }

            if should_stop {
                self.stop_engine();
            }

            horizontal_line(ui, accent, 1.0, None, 4.0);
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
                if !self.checked_virtual_drivers {
                    if let Some(outcome) = self.driver_setup.update_and_ui(
                        ctx, 
                        ui, 
                        &mut self.toasts, 
                        accent,
                        self.ui_settings.manage_virtual_devices_on_lifecycle,
                    )
                    {
                        if outcome == DriverSetupOutcome::ReadyToProceed {
                            self.checked_virtual_drivers = true;
                        }
                    }
                } else {
                    let mut open_help = self.show_help;

                    if let Some(action) = render_start_menu(
                        ui, 
                        &mut self.channel_num, 
                        &mut open_help,
                        &mut self.pending_delete, 
                        &self.ui_settings) {
                        match action {
                            StartMenuAction::LoadConfig(path) => {
                                self.active_config_path = Some(path.clone());
                                self.start_engine(Some(&path));
                            }
                            StartMenuAction::NewConfig => {
                                self.active_config_path = None;
                                self.start_engine(None);
                            }
                            StartMenuAction::DeletedConfig(path) => {
                                if self.active_config_path.as_ref() == Some(&path) {
                                    self.active_config_path = None;
                                }
                                let deleted_name = path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("Config");
                                self.toasts.push(
                                    ctx,
                                    ToastKind::Success,
                                    format!("{deleted_name} Config Deleted"),
                                    3.0,
                                );
                            }
                        }
                    }
                    
                    self.show_help = open_help;
                }
            }

            if let Some(err) = self.error_message.take() {
                self.toasts.push(ctx, ToastKind::Error, format!("Error: {err}"), 3.0);
            }

            // --- SETTINGS & HOT-SWAP MODAL POPUP ---
            if self.show_settings {
                let light_mode = self
                    .draft_light_mode
                    .get_or_insert_with(|| matches!(self.ui_settings.theme, ThemeMode::Light));
                let accent_color = self
                    .draft_accent_color
                    .get_or_insert(self.ui_settings.accent_color);
                let manage_virtual_devices = self
                    .draft_manage_virtual_devices
                    .get_or_insert(self.ui_settings.manage_virtual_devices_on_lifecycle);

                let apply = render_settings_modal(
                    ui.ctx(),
                    &mut self.show_settings,
                    &self.input_devices,
                    &mut self.selected_input,
                    &self.output_devices,
                    &mut self.selected_monitor,
                    light_mode,
                    accent_color,
                    manage_virtual_devices,
                );

                if apply {
                    let next_light_mode = self
                        .draft_light_mode
                        .unwrap_or_else(|| matches!(self.ui_settings.theme, ThemeMode::Light));
                    let next_accent = self
                        .draft_accent_color
                        .unwrap_or(self.ui_settings.accent_color);
                    let next_manage_virtual_devices = self
                        .draft_manage_virtual_devices
                        .unwrap_or(self.ui_settings.manage_virtual_devices_on_lifecycle);

                    self.ui_settings.theme = if next_light_mode {
                        ThemeMode::Light
                    } else {
                        ThemeMode::Dark
                    };
                    self.ui_settings.accent_color = next_accent;
                    self.ui_settings.manage_virtual_devices_on_lifecycle = next_manage_virtual_devices;
                    self.ui_settings.normalize();

                    if let Err(e) = save_ui_settings(ui_settings_path(), &self.ui_settings) {
                        self.toasts.push(
                            ctx,
                            ToastKind::Error,
                            format!("Failed to save UI settings: {e}"),
                            3.0,
                        );
                    }

                    self.draft_light_mode = None;
                    self.draft_accent_color = None;
                    self.draft_manage_virtual_devices = None;
                    self.apply_device_changes();
                } else if !self.show_settings {
                    // Discarded / closed without applying
                    self.draft_light_mode = None;
                    self.draft_accent_color = None;
                    self.draft_manage_virtual_devices = None;
                }
            } else {
                self.draft_light_mode = None;
                self.draft_accent_color = None;
                self.draft_manage_virtual_devices = None;
            }

            if self.show_help {
                render_help_modal (
                    ctx,
                    &mut self.show_help,
                    &mut self.ui_settings.accent_color
                )
            }

            if self.show_config {
                let (saved, file_name) = render_config_modal(
                    ctx,
                    &mut self.show_config,
                    &mut self.config_modal_prefill,
                );

                if saved {
                    match config_file_path_for_name(&file_name) {
                        Ok((stem, config_path)) => match self.build_engine_config(&stem) {
                            Ok(cfg) => match save_config(&config_path, &cfg) {
                                Ok(()) => {
                                    self.active_config_path = Some(config_path);
                                    self.toasts.push(
                                        ctx,
                                        ToastKind::Success,
                                        format!("{stem} Config Saved!"),
                                        3.0,
                                    );
                                    self.show_config = false;
                                }
                                Err(e) => {
                                    eprintln!("Failed to save config: {}", e);
                                    self.toasts.push(
                                        ctx,
                                        ToastKind::Error,
                                        format!("Failed to save config: {}", e),
                                        3.0,
                                    );
                                }
                            },
                            Err(msg) => {
                                self.toasts.push(ctx, ToastKind::Error, msg, 3.0);
                            }
                        },
                        Err(err) => {
                            self.toasts.push(ctx, ToastKind::Error, err.to_string(), 3.0);
                        }
                    }
                }
            }

            if self.engine.is_some() {
                render_bottom_tray(
                    ui,
                    &mut self.show_tray,
                    self.engine.as_ref(),
                    &mut self.master_meter_state,
                    &mut self.monitor_meter_state,
                    &self.ui_settings,
                );
            }

            self.toasts.draw(ctx);
        });

        // 2. Render closing modal for a brief moment before disabling devices and closing
        // if let Some(started_at) = self.closing_started_at {
        //     let screen_rect = ctx.screen_rect();

        //     egui::Area::new(egui::Id::new("closing_backdrop"))
        //         .order(egui::Order::Foreground)
        //         .fixed_pos(screen_rect.min)
        //         .show(ctx, |ui| {
        //             let (_, rect) = ui.allocate_space(screen_rect.size());
        //             let _ = ui.interact(rect, ui.id().with("block"), egui::Sense::click());
        //             ui.painter()
        //                 .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(170));
        //         });

        //     egui::Window::new("Closing Application")
        //         .order(egui::Order::Foreground)
        //         .collapsible(false)
        //         .resizable(false)
        //         .pivot(egui::Align2::CENTER_CENTER)
        //         .default_pos(screen_rect.center())
        //         .show(ctx, |ui| {
        //             ui.set_min_size(egui::vec2(320.0, 110.0));
        //             ui.add_space(6.0);
        //             ui.horizontal(|ui| {
        //                 ui.spinner();
        //                 ui.add_space(8.0);
        //                 ui.strong("Disabling virtual audio devices...");
        //             });
        //             ui.add_space(8.0);
        //             ui.label("Cleaning up audio endpoints before exit.");
        //         });

        //     if started_at.elapsed() >= CLOSE_INDICATOR_DELAY {
        //         println!("Disabling virtual audio devices on close...");
        //         self.stop_engine();
        //         if let Err(e) = set_voicemeeter_devices_enabled(false) {
        //             eprintln!("❌ Failed to disable virtual devices on close: {}", e);
        //         }

        //         self.closing_started_at = None;
        //         self.closing_cleanup_done = true;
        //         ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        //     }

        //     ctx.request_repaint();
        // }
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