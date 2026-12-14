mod utils;
mod colors;
mod helpers;

use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use audio_core::{
    load_config, save_config, list_saved_configs, set_voicemeeter_devices_enabled,
    verify_virtual_drivers, virtual_audio_status, wait_for_virtual_drivers, VirtualProduct,
    AudioEngine, BitcrusherEffect, ChorusEffect, DelayEffect,
    DistortionEffect, GainEffect, HighPassFilter, LimiterEffect, LowPassFilter,
    NoiseGateEffect, RingModulator, TremoloEffect, VarispeedEffect,
    MIN_AUX_CHANNELS, open_win11_volume_mixer,
};

use utils::{
    is_non_virtual_device, select_device_interactive, select_aux_channel_count,
    run_live_meters, DeviceDirection,
};

use helpers::*;
use colors::*;

struct CLIState {
    engine_running: bool,
    engine: Option<Arc<Mutex<AudioEngine>>>,
}

impl CLIState {
    fn with_engine<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&mut AudioEngine) -> R,
    {
        let arc = self.engine.as_ref()?;
        let mut guard = arc.lock().ok()?;
        Some(f(&mut guard))
    }

    fn stop_engine(&mut self) {
        if let Some(arc) = self.engine.take() {
            if let Ok(mut eng) = arc.lock() {
                eng.stop();
            }
        }
        self.engine_running = false;
    }

    fn set_engine(&mut self, eng: AudioEngine) {
        self.stop_engine();
        self.engine = Some(Arc::new(Mutex::new(eng)));
        self.engine_running = true;
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("{ORANGE}{BOLD}=== Ferrite Audio Engine Controller [V1.0.2] ==={RESET}");

    println!("Checking virtual audio drivers (VB-Cable / Voicemeeter)...");
    // Both VB-Cable and Voicemeeter must be usable; check each separately.
    let mut drivers_found = verify_virtual_drivers();

    if !drivers_found {
        let status = virtual_audio_status();
        for line in status.describe() {
            println!("  - {line}");
        }

        // Only offer to enable products that are installed but turned off.
        let to_enable = status.needs_enable();
        if !to_enable.is_empty() {
            let names: Vec<&str> = to_enable.iter().map(|p| p.name()).collect();
            println!("{YELLOW}⚠️ {} disabled.{RESET}", names.join(" and "));
            print!("Enable now (UAC prompt may appear)? (y/n): ");
            io::stdout().flush()?;

            let mut choice = String::new();
            io::stdin().read_line(&mut choice)?;
            if choice.trim().eq_ignore_ascii_case("y") {
                println!("Requesting administrator access to enable virtual audio devices...");
                if let Err(e) = set_voicemeeter_devices_enabled(true) {
                    eprintln!("{RED}❌ Failed to enable virtual devices: {e}{RESET}");
                } else {
                    println!("Waiting for Windows audio endpoints...");
                    // Returns as soon as every installed product's devices appear.
                    wait_for_virtual_drivers(Duration::from_secs(15));
                }
                drivers_found = verify_virtual_drivers();
            }
        }
    }

    if !drivers_found {
        let status = virtual_audio_status();
        println!("\n{YELLOW}⚠️ VB-Cable and Voicemeeter are both required:{RESET}");
        for line in status.describe() {
            println!("  - {line}");
        }
        for product in status.not_installed() {
            let url = match product {
                VirtualProduct::VbCable => "https://vb-audio.com/Cable/",
                VirtualProduct::Voicemeeter => "https://vb-audio.com/Voicemeeter/banana.htm",
            };
            println!("{YELLOW}Install {}: {url}{RESET}", product.name());
        }
        print!("Continue starting the engine anyway? (y/n): ");
        io::stdout().flush()?;

        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        if !choice.trim().eq_ignore_ascii_case("y") {
            println!("Exiting.");
            return Ok(());
        }
    } else {
        println!("{GREEN}✅ VB-Cable and Voicemeeter ready.{RESET}");
    }

    let mut state = CLIState {
        engine_running: false,
        engine: None,
    };

    print_help();

    let stdin = io::stdin();
    loop {
        print!("{ORANGE}{BOLD}ferrite-cli>{RESET} ");
        io::stdout().flush()?;

        let mut input = String::new();
        stdin.read_line(&mut input)?;
        let line = input.trim();
        if line.is_empty() {
            continue;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        let cmd = parts[0].to_lowercase();

        match cmd.as_str() {
            "quit" | "exit" => {
                let disable_devices = parts
                    .get(1)
                    .map(|arg| arg.eq_ignore_ascii_case("disable") || arg.eq_ignore_ascii_case("--disable"))
                    .unwrap_or(false);

                if parts.len() > 2 || (parts.len() == 2 && !disable_devices) {
                    println!("Usage: {} [disable]", parts[0]);
                    continue;
                }

                // Stop active streams before disabling virtual audio endpoints
                let _ = state.with_engine(|eng| {
                    eng.stop();
                });

                if disable_devices {
                    println!("Disabling virtual audio devices before exiting...");
                    if let Err(e) = set_voicemeeter_devices_enabled(false) {
                        eprintln!("Failed to disable virtual audio devices: {e}");
                    }
                }
                break;
            }
            "help" => print_help(),

            "volume-mixer" => {
                open_win11_volume_mixer();
                println!("Opening the Windows Volume Mixer. Set each app's output to a virtual cable (e.g. CABLE Input) to capture it on an aux channel.");
            }

            "engine" => {
                let subcmd = parts.get(1).map(|s| s.to_ascii_lowercase());
                match subcmd.as_deref() {
                    Some("stop") => {
                        if !state.engine_running {
                            println!("Engine is already stopped.");
                            continue;
                        }
                        state.stop_engine();
                        println!("{GREEN}Engine stopped. You can now reconfigure devices/channels.{RESET}");
                    }
                    Some("start") => {
                        if state.engine_running {
                            println!("Engine is already running.");
                            continue;
                        }

                        println!("\n{BOLD}--- Audio Device Setup ---{RESET}");

                        let mic_name = select_device_interactive(
                            "Select Microphone input device",
                            DeviceDirection::Input,
                            false,
                            "Microphone",
                            Some(is_non_virtual_device),
                        )?;
                        let monitor_name = select_device_interactive(
                            "Select Monitor / Headphones output device",
                            DeviceDirection::Output,
                            false,
                            "Headphones",
                            Some(is_non_virtual_device),
                        )?;
                        let aux_channels = select_aux_channel_count(MIN_AUX_CHANNELS)?;
                        let master_output = "CABLE Input";

                        match AudioEngine::start(&mic_name, master_output, &monitor_name, aux_channels) {
                            Ok(new_engine) => {
                                state.set_engine(new_engine);
                                println!("{GREEN}🚀 Audio engine active.{RESET}");
                            }
                            Err(e) => eprintln!("{RED}❌ Failed to start audio engine: {e}{RESET}"),
                        }
                    }
                    Some("help") => {
                        print_engine_help();
                    }
                    None => {
                        println!("Usage: engine <help|start|stop>");
                    }
                    Some(other) => {
                        println!("{RED}Unknown engine subcommand '{other}'.{RESET}");
                        println!("Usage: engine <help|start|stop>");
                    }
                }
            }

            "list" => {
                let Some(()) = state.with_engine(|eng| {
                    println!("\n{BOLD}--- Channel Slots ---{RESET}");
                    for (i, slot) in eng.channels.iter().enumerate() {
                        let strip_label = slot.strip.name.lock().map(|n| n.to_string()).unwrap_or_default();
                        let role = if i == 0 { "Mic" } else { "Aux" };
                        let active = if slot.stream.is_some() {
                            format!("{GREEN}ON{RESET}")
                        } else {
                            format!("{DIM}OFF{RESET}")
                        };
                        let slot_state = if !slot.strip.is_enabled() {
                            format!("{DIM}DISABLED{RESET}")
                        } else if slot.strip.muted.load(Ordering::Relaxed) {
                            format!("{YELLOW}MUTED{RESET}")
                        } else {
                            format!("{GREEN}LIVE{RESET}")
                        };
                        let vol = slot.strip.volume.load(Ordering::Relaxed);
                        let pan = slot.strip.get_pan();
                        let fx_cnt = slot.strip.effect_count();
                        let m_send = if slot.strip.send_to_master.load(Ordering::Relaxed) { "[Master]" } else { "-" };
                        let mon_send = if slot.strip.send_to_monitor.load(Ordering::Relaxed) { "[Monitor]" } else { "-" };

                        println!(
                            "  [{i}] {role:<3} {BOLD}{strip_label:<50}{RESET} | Stream: {active} | {slot_state} | Vol: {vol:.2} | Pan: {pan:.2} | FX: {fx_cnt} | Routing: {m_send} / {mon_send}",
                        );
                    }
                    println!(
                        "  Master Vol: {BOLD}{:.2}{RESET} | Monitor Vol: {BOLD}{:.2}{RESET}\n",
                        eng.master_volume.load(Ordering::Relaxed),
                        eng.monitor_volume.load(Ordering::Relaxed)
                    );
                }) else {
                    println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}");
                    continue;
                };
            }

            "meters" => {
                let interval_ms = parts
                    .get(1)
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(|ms| ms.clamp(25, 1000))
                    .unwrap_or(80);

                let res = state.with_engine(|eng| run_live_meters(eng, interval_ms));
                match res {
                    Some(Ok(())) => {}
                    Some(Err(e)) => eprintln!("{RED}Live meter error: {e}{RESET}"),
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "mic" => {
                if !state.engine_running {
                    println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}");
                    continue;
                }
                let dev = if parts.len() >= 2 {
                    parts[1..].join(" ")
                } else {
                    match select_device_interactive(
                        "Select Main Microphone input device",
                        DeviceDirection::Input,
                        false,
                        "Microphone",
                        Some(is_non_virtual_device),
                    ) {
                        Ok(name) if !name.trim().is_empty() => name,
                        Ok(_) => continue,
                        Err(e) => {
                            eprintln!("{RED}Device selection failed: {e}{RESET}");
                            continue;
                        }
                    }
                };
                if let Some(res) = state.with_engine(|eng| eng.start_channel(0, &dev)) {
                    match res {
                        Ok(_) => println!("{GREEN}Main mic set to '{dev}'{RESET}"),
                        Err(e) => eprintln!("{RED}Failed to switch mic: {e}{RESET}"),
                    }
                }
            }

            "monitor" => {
                if !state.engine_running {
                    println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}");
                    continue;
                }
                let dev = if parts.len() >= 2 {
                    parts[1..].join(" ")
                } else {
                    match select_device_interactive(
                        "Select Monitor / Headphones output device",
                        DeviceDirection::Output,
                        false,
                        "Headphones",
                        Some(is_non_virtual_device),
                    ) {
                        Ok(name) if !name.trim().is_empty() => name,
                        Ok(_) => continue,
                        Err(e) => {
                            eprintln!("{RED}Device selection failed: {e}{RESET}");
                            continue;
                        }
                    }
                };
                if let Some(res) = state.with_engine(|eng| eng.switch_monitor_device(&dev)) {
                    match res {
                        Ok(_) => println!("{GREEN}Monitor device set to '{dev}'{RESET}"),
                        Err(e) => eprintln!("{RED}Failed to switch monitor device: {e}{RESET}"),
                    }
                }
            }

            "start" => {
                if !state.engine_running {
                    println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}");
                    continue;
                }
                if parts.len() < 2 {
                    println!("Usage: start <slot> [device_name]");
                    continue;
                }
                let Ok(idx) = parts[1].parse::<usize>() else {
                    println!("{RED}Invalid slot index.{RESET}");
                    continue;
                };
                if idx == 0 {
                    println!("{RED}Slot index 0 invalid.{RESET}");
                    continue;
                }

                let out_of_range = state
                    .with_engine(|eng| idx >= eng.channels.len())
                    .unwrap_or(true);
                if out_of_range {
                    println!("{RED}Slot index out of range.{RESET}");
                    continue;
                }

                let dev = if parts.len() >= 3 {
                    parts[2..].join(" ")
                } else {
                    let prompt = format!("Select device for Slot [{idx}]");
                    let chosen = match select_device_interactive(
                        &prompt,
                        DeviceDirection::Output,
                        false,
                        "",
                        None::<fn(&str) -> bool>,
                    ) {
                        Ok(name) => name,
                        Err(e) => {
                            eprintln!("{RED}Device selection cancelled or failed: {e}{RESET}");
                            continue;
                        }
                    };

                    if chosen.trim().is_empty() {
                        println!("Cancelled starting slot [{idx}].");
                        continue;
                    }
                    chosen
                };

                if let Some(res) = state.with_engine(|eng| eng.start_channel(idx, &dev)) {
                    match res {
                        Ok(_) => println!("{GREEN}Slot [{idx}] started with '{dev}'{RESET}"),
                        Err(e) => eprintln!("{RED}Failed to start slot [{idx}]: {e}{RESET}"),
                    }
                }
            }

            "stop" => {
                if !state.engine_running {
                    println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}");
                    continue;
                }
                if parts.len() < 2 {
                    println!("Usage: stop-slot <slot> [disable:true/false]");
                    continue;
                }
                let Ok(idx) = parts[1].parse::<usize>() else {
                    println!("{RED}Invalid slot index.{RESET}");
                    continue;
                };
                let disable = parts.get(2).and_then(|s| s.parse::<bool>().ok()).unwrap_or(false);
                if let Some(res) = state.with_engine(|eng| eng.stop_channel(idx, disable)) {
                    match res {
                        Ok(_) => println!("Stopped slot [{idx}] (disabled={disable})"),
                        Err(e) => eprintln!("{RED}Failed to stop slot [{idx}]: {e}{RESET}"),
                    }
                }
            }

            "name" => {
                if parts.len() < 3 {
                    println!("Usage: name <slot> <channel-name>");
                    continue;
                }

                let Ok(idx) = parts[1].parse::<usize>() else {
                    println!("{RED}Invalid slot.{RESET}");
                    continue;
                };

                // Joins multi-word names like `name 0 Mic Input` -> "Mic Input"
                let val = parts[2..].join(" ");
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    println!("{RED}Channel name cannot be empty.{RESET}");
                    continue;
                }

                match state.with_engine(|eng| {
                    if let Some(slot) = eng.channels.get_mut(idx) {
                        if let Ok(mut guard) = slot.strip.name.lock() {
                            *guard = Arc::from(trimmed);
                            println!("Slot [{idx}] name -> {trimmed}");
                        } else {
                            eprintln!("{RED}Failed to lock channel name mutex.{RESET}");
                        }
                    } else {
                        println!("{RED}Slot index out of range.{RESET}");
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "vol" => {
                if parts.len() < 3 {
                    println!("Usage: vol <slot> <0.0-2.0>");
                    continue;
                }
                let (Ok(idx), Ok(val)) = (parts[1].parse::<usize>(), parts[2].parse::<f32>()) else {
                    println!("{RED}Invalid slot or volume.{RESET}");
                    continue;
                };
                match state.with_engine(|eng| {
                    if let Some(slot) = eng.channels.get(idx) {
                        slot.strip.set_volume(val);
                        println!("Slot [{idx}] volume -> {:.2}", val.clamp(0.0, 2.0));
                    } else {
                        println!("{RED}Slot index out of range.{RESET}");
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "pan" => {
                if parts.len() < 3 {
                    println!("Usage: pan <slot> <-1.0..1.0>");
                    continue;
                }
                let (Ok(idx), Ok(val)) = (parts[1].parse::<usize>(), parts[2].parse::<f32>()) else {
                    println!("{RED}Invalid slot or pan value.{RESET}");
                    continue;
                };
                if !val.is_finite() {
                    println!("{RED}Pan value must be a finite number.{RESET}");
                    continue;
                }
                match state.with_engine(|eng| {
                    if let Some(slot) = eng.channels.get(idx) {
                        slot.strip.set_pan(val);
                        let applied = slot.strip.get_pan();
                        let (gain_l, gain_r) = slot.strip.pan_gains();
                        println!(
                            "Slot [{idx}] pan -> {applied:+.2} (L:{gain_l:.2}, R:{gain_r:.2})"
                        );
                    } else {
                        println!("{RED}Slot index out of range.{RESET}");
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "mute" => {
                if parts.len() < 3 {
                    println!("Usage: mute <slot> <true/false>");
                    continue;
                }
                let (Ok(idx), Ok(m)) = (parts[1].parse::<usize>(), parts[2].parse::<bool>()) else {
                    println!("{RED}Usage: mute <slot> <true/false>{RESET}");
                    continue;
                };
                match state.with_engine(|eng| {
                    if let Some(slot) = eng.channels.get(idx) {
                        slot.strip.set_muted(m);
                        println!("Slot [{idx}] muted -> {m}");
                    } else {
                        println!("{RED}Slot index out of range.{RESET}");
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "enable" => {
                if parts.len() < 3 {
                    println!("Usage: enable <slot> <true/false>");
                    continue;
                }
                let (Ok(idx), Ok(en)) = (parts[1].parse::<usize>(), parts[2].parse::<bool>()) else {
                    println!("{RED}Usage: enable <slot> <true/false>{RESET}");
                    continue;
                };
                match state.with_engine(|eng| {
                    if let Some(slot) = eng.channels.get(idx) {
                        slot.strip.set_enabled(en);
                        println!("Slot [{idx}] enabled -> {en}");
                    } else {
                        println!("{RED}Slot index out of range.{RESET}");
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "route" => {
                if parts.len() < 4 {
                    println!("Usage: route <slot> <master|monitor> <true/false>");
                    continue;
                }
                let (Ok(idx), Ok(flag)) = (parts[1].parse::<usize>(), parts[3].parse::<bool>()) else {
                    println!("{RED}Invalid slot or boolean.{RESET}");
                    continue;
                };
                let bus = parts[2].to_lowercase();
                match state.with_engine(|eng| {
                    let Some(slot) = eng.channels.get(idx) else {
                        println!("{RED}Slot index out of range.{RESET}");
                        return;
                    };
                    match bus.as_str() {
                        "master" => {
                            slot.strip.set_send_to_master(flag);
                            println!("Slot [{idx}] send_to_master -> {flag}");
                        }
                        "monitor" => {
                            slot.strip.set_send_to_monitor(flag);
                            println!("Slot [{idx}] send_to_monitor -> {flag}");
                        }
                        _ => println!("{RED}Bus must be 'master' or 'monitor'.{RESET}"),
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "master-vol" => {
                let Some(Ok(val)) = parts.get(1).map(|v| v.parse::<f32>()) else {
                    println!("Usage: master-vol <0.0-2.0>");
                    continue;
                };
                let clamped = val.clamp(0.0, 2.0);
                match state.with_engine(|eng| {
                    eng.master_volume.store(clamped, Ordering::Relaxed);
                    println!("Master volume -> {clamped:.2}");
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "monitor-vol" => {
                let Some(Ok(val)) = parts.get(1).map(|v| v.parse::<f32>()) else {
                    println!("Usage: monitor-vol <0.0-2.0>");
                    continue;
                };
                let clamped = val.clamp(0.0, 2.0);
                match state.with_engine(|eng| {
                    eng.monitor_volume.store(clamped, Ordering::Relaxed);
                    println!("Monitor volume -> {clamped:.2}");
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "fx" => {
                if parts
                    .get(1)
                    .is_some_and(|s| s.eq_ignore_ascii_case("help"))
                {
                    print_effects_help();
                    continue;
                }

                if parts.len() < 3 {
                    println!("Usage: fx <slot> <list|clear|remove|add> [args...]");
                    println!("Type 'fx help' for effect names and parameters.");
                    continue;
                }

                let Ok(idx) = parts[1].parse::<usize>() else {
                    println!("{RED}Invalid slot index.{RESET}");
                    continue;
                };
                let action = parts[2].to_lowercase();
                let p3 = parts.get(3).map(|s| s.to_string());
                let p4 = parts.get(4).map(|s| s.to_string());
                let p5 = parts.get(5).map(|s| s.to_string());
                let p6 = parts.get(6).map(|s| s.to_string());

                match state.with_engine(|eng| {
                    let Some(slot) = eng.channels.get(idx) else {
                        println!("{RED}Slot index out of range.{RESET}");
                        return;
                    };

                    let sr = {
                        let raw = slot.sample_rate.load(Ordering::Relaxed) as f32;
                        if raw > 1.0 { raw } else { 44100.0 }
                    };

                    match action.as_str() {
                        "list" => {
                            let names = slot.strip.get_effect_names();
                            if names.is_empty() {
                                println!("Slot [{idx}] has no effects.");
                            } else {
                                println!("{BOLD}Slot [{idx}] Effects:{RESET}");
                                for n in names {
                                    println!("  {n}");
                                }
                            }
                        }
                        "clear" => {
                            slot.strip.clear_effects();
                            println!("Cleared effects on slot [{idx}].");
                        }
                        "remove" => {
                            let Some(Ok(fx_idx)) = p3.as_deref().map(|s| s.parse::<usize>()) else {
                                println!("Usage: fx <slot> remove <effect_index>");
                                return;
                            };
                            if slot.strip.remove_effect(fx_idx) {
                                println!("Removed effect [{fx_idx}] from slot [{idx}].");
                            } else {
                                println!("{RED}Effect index [{fx_idx}] out of range.{RESET}");
                            }
                        }
                        "add" => {
                            let Some(fx_type) = p3.map(|s| s.to_lowercase()) else {
                                println!("Usage: fx <slot> add <effect_name> [params...]");
                                return;
                            };
                            match fx_type.as_str() {
                                "gain" => {
                                    let v = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                                    slot.strip.add_effect(GainEffect::new(v));
                                    println!("{GREEN}+ Gain ({v:.2}) -> slot [{idx}]{RESET}");
                                }
                                "limiter" => {
                                    let v = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.95);
                                    slot.strip.add_effect(LimiterEffect::new(v));
                                    println!("{GREEN}+ Limiter ({v:.2}) -> slot [{idx}]{RESET}");
                                }
                                "gate" => {
                                    let th = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.02);
                                    let rel = p5.as_deref().and_then(|s| s.parse().ok()).unwrap_or(80.0);
                                    slot.strip.add_effect(NoiseGateEffect::with_sample_rate(th, rel, sr));
                                    println!("{GREEN}+ NoiseGate (th={th:.3}, rel={rel:.0}ms, {sr:.0}Hz) -> slot [{idx}]{RESET}");
                                }
                                "lowpass" => {
                                    let c = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.5);
                                    slot.strip.add_effect(LowPassFilter::new(c));
                                    println!("{GREEN}+ LowPass ({c:.2}) -> slot [{idx}]{RESET}");
                                }
                                "highpass" => {
                                    let c = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.5);
                                    slot.strip.add_effect(HighPassFilter::new(c));
                                    println!("{GREEN}+ HighPass ({c:.2}) -> slot [{idx}]{RESET}");
                                }
                                "delay" => {
                                    let ms = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(250.0);
                                    let fb = p5.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.4);
                                    let mix = p6.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.3);
                                    slot.strip.add_effect(DelayEffect::with_sample_rate(ms, fb, mix, sr));
                                    println!("{GREEN}+ Delay ({ms:.0}ms, fb={fb:.2}, mix={mix:.2}) -> slot [{idx}]{RESET}");
                                }
                                "chorus" => {
                                    let rate = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(1.2);
                                    let depth = p5.as_deref().and_then(|s| s.parse().ok()).unwrap_or(4.0);
                                    let mix = p6.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.35);
                                    slot.strip.add_effect(ChorusEffect::with_sample_rate(rate, depth, mix, sr));
                                    println!("{GREEN}+ Chorus ({rate:.1}Hz, {depth:.1}ms, mix={mix:.2}) -> slot [{idx}]{RESET}");
                                }
                                "varispeed" => {
                                    let spd = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                                    slot.strip.add_effect(VarispeedEffect::new(spd));
                                    println!("{GREEN}+ Varispeed ({spd:.2}) -> slot [{idx}]{RESET}");
                                }
                                "ringmod" => {
                                    let freq = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(40.0);
                                    slot.strip.add_effect(RingModulator::with_sample_rate(freq, sr));
                                    println!("{GREEN}+ RingMod ({freq:.1}Hz) -> slot [{idx}]{RESET}");
                                }
                                "bitcrusher" => {
                                    let bits = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(8);
                                    let ds = p5.as_deref().and_then(|s| s.parse().ok()).unwrap_or(2);
                                    slot.strip.add_effect(BitcrusherEffect::new(bits, ds));
                                    println!("{GREEN}+ Bitcrusher ({bits}b, ds={ds}) -> slot [{idx}]{RESET}");
                                }
                                "tremolo" => {
                                    let rate = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(4.0);
                                    let depth = p5.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.7);
                                    slot.strip.add_effect(TremoloEffect::with_sample_rate(rate, depth, sr));
                                    println!("{GREEN}+ Tremolo ({rate:.1}Hz, depth={depth:.2}) -> slot [{idx}]{RESET}");
                                }
                                "distortion" => {
                                    let drv = p4.as_deref().and_then(|s| s.parse().ok()).unwrap_or(5.0);
                                    slot.strip.add_effect(DistortionEffect::new(drv));
                                    println!("{GREEN}+ Distortion ({drv:.1}) -> slot [{idx}]{RESET}");
                                }
                                _ => println!("{RED}Unknown effect '{fx_type}'.{RESET}"),
                            }
                        }
                        _ => println!("{RED}Unknown fx action. Use list, clear, remove, or add.{RESET}"),
                    }
                }) {
                    Some(()) => {}
                    None => println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}"),
                }
            }

            "presets" => {
                let subcmd = parts.get(1).map(|s| s.to_ascii_lowercase());
                match subcmd.as_deref() {
                    None => {
                        println!("Usage: presets <list|help>");
                    }
                    Some("help") => {
                        print_presets_help();
                    }
                    Some("list") => match list_saved_configs() {
                        Ok(items) if items.is_empty() => println!("No saved presets found."),
                        Ok(items) => {
                            println!("\n{BOLD}--- Saved Presets ---{RESET}");
                            for p in items {
                                println!(
                                    "  {BOLD}{}{RESET} ({}) — {} ch",
                                    p.config_name, p.file_name, p.channel_count
                                );
                            }
                            println!();
                        }
                        Err(e) => eprintln!("{RED}Failed to list presets: {e}{RESET}"),
                    },
                    Some(other) => {
                        println!("{RED}Unknown presets subcommand '{other}'.{RESET}");
                        println!("Usage: presets <list|help>");
                    }
                }
            }

            "save" => {
                if parts.len() < 2 {
                    println!("Usage: save <preset_name>");
                    continue;
                }
                let name = parts[1..].join(" ");
                let cfg_opt = state.with_engine(|eng| eng.to_config(name.clone()));
                let Some(cfg) = cfg_opt else {
                    println!("{YELLOW}Engine is not running. Run 'engine start' first.{RESET}");
                    continue;
                };
                let path = audio_core::app_config_path(&format!("{name}.json"));
                match save_config(&path, &cfg) {
                    Ok(_) => println!("{GREEN}Saved preset '{name}' to {}{RESET}", path.display()),
                    Err(e) => eprintln!("{RED}Failed to save preset: {e}{RESET}"),
                }
            }

            "load" => {
                if parts.len() < 2 {
                    println!("Usage: load <preset_name>");
                    continue;
                }
                let name = parts[1..].join(" ");
                let path = audio_core::app_config_path(&format!("{name}.json"));
                match load_config(&path) {
                    Ok(cfg) => match AudioEngine::start_from_config(&cfg) {
                        Ok(new_engine) => {
                            state.set_engine(new_engine);
                            println!("{GREEN}Loaded preset '{name}'.{RESET}");
                        }
                        Err(e) => eprintln!("{RED}Failed to apply preset '{name}': {e}{RESET}"),
                    },
                    Err(e) => eprintln!("{RED}Failed to load preset: {e}{RESET}"),
                }
            }

            _ => println!("Unknown command '{cmd}'. Type {BOLD}help{RESET} for commands."),
        }
    }

    println!("\nStopping audio engine...");
    state.stop_engine();
    println!("{GREEN}Shutdown complete.{RESET}");
    Ok(())
}