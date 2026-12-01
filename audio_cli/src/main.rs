mod utils;

use audio_core::{
    load_config, save_config, list_saved_configs, set_voicemeeter_devices_enabled,
    verify_virtual_drivers, AudioEngine, BitcrusherEffect, ChorusEffect, DelayEffect,
    DistortionEffect, GainEffect, HighPassFilter, LimiterEffect, LowPassFilter,
    NoiseGateEffect, RingModulator, TremoloEffect, VarispeedEffect, 
    MIN_AUX_CHANNELS, MAX_AUX_CHANNELS,
};
use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use utils::{is_non_virtual_device, 
    select_device_interactive, select_aux_channel_count,
    DeviceDirection};

// Lightweight ANSI color helpers for readable terminal output
const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";

fn meter_bar(peak: f32, width: usize) -> String {
    let clamped = peak.clamp(0.0, 1.0);
    let filled = ((clamped * width as f32).round() as usize).min(width);
    let color = if clamped > 0.85 {
        RED
    } else if clamped > 0.6 {
        YELLOW
    } else {
        GREEN
    };
    let bar = "█".repeat(filled);
    let empty = "░".repeat(width.saturating_sub(filled));
    format!("{color}[{bar}{empty}]{RESET} {clamped:>4.2}")
}

fn sample_slot_peak(slot: &audio_core::ChannelSlot) -> f32 {
    let mut peak = 0.0_f32;
    if let Ok(mut guard) = slot.viz_consumer.try_lock() {
        if let Some(ref mut cons) = *guard {
            while let Some(s) = cons.pop() {
                if s.is_finite() {
                    peak = peak.max(s.abs());
                }
            }
        }
    }
    peak
}

fn run_live_meters(engine: &AudioEngine, interval_ms: u64) -> io::Result<()> {
    let channel_count = engine.channels.len();
    if channel_count == 0 {
        return Ok(());
    }

    let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_reader = Arc::clone(&stop_flag);

    // Wait for Enter on a background thread so the meter loop can refresh smoothly
    thread::spawn(move || {
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        stop_reader.store(true, Ordering::Relaxed);
    });

    println!("\n{BOLD}--- Live Meters (press Enter to stop) ---{RESET}");
    let mut first_frame = true;

    while !stop_flag.load(Ordering::Relaxed) {
        if !first_frame {
            // Move cursor up to overwrite the previous meter block
            print!("\x1b[{}A", channel_count);
        }
        first_frame = false;

        for (i, slot) in engine.channels.iter().enumerate() {
            let label = slot
                .strip
                .name
                .lock()
                .map(|n| n.to_string())
                .unwrap_or_else(|_| format!("Slot {i}"));
            let peak = sample_slot_peak(slot);
            // \r + clear line avoids leftover characters if widths vary
            println!("\r\x1b[2K  [{i}] {label:<22} {}", meter_bar(peak, 24));
        }
        io::stdout().flush()?;
        thread::sleep(Duration::from_millis(interval_ms));
    }

    println!();
    Ok(())
}

fn print_help() {
    println!("\n{CYAN}{BOLD}=== Audio Engine CLI Commands ==={RESET}");
    println!("  {BOLD}help{RESET}                                    Show this menu");
    println!("  {BOLD}list{RESET}                                    Show channel slots, routing, and levels");
    println!("  {BOLD}meters{RESET}                                  Sample recent peak meters across slots");
    println!("  {BOLD}mic <device>{RESET}                            Switch/start Main Mic (Slot 0)");
    println!("  {BOLD}monitor-dev <device>{RESET}                    Switch monitor output device");
    println!("  {BOLD}start <slot> <device>{RESET}                   Start/swap an auxiliary channel");
    println!("  {BOLD}stop <slot> [disable:true/false]{RESET}        Stop a channel slot");
    println!("  {BOLD}vol <slot> <0.0-2.0>{RESET}                    Set channel volume");
    println!("  {BOLD}mute <slot> <true/false>{RESET}                Mute or unmute channel");
    println!("  {BOLD}enable <slot> <true/false>{RESET}              Enable or disable channel processing");
    println!("  {BOLD}route <slot> <master|monitor> <bool>{RESET}    Toggle master or monitor send");
    println!("  {BOLD}master <0.0-2.0>{RESET}                        Set master output volume");
    println!("  {BOLD}monitor <0.0-2.0>{RESET}                       Set monitor output volume");
    println!("{DIM}  --- Effects ---{RESET}");
    println!("  {BOLD}fx <slot> list{RESET}                          List active effects in slot");
    println!("  {BOLD}fx <slot> clear{RESET}                         Clear all effects in slot");
    println!("  {BOLD}fx <slot> remove <idx>{RESET}                  Remove effect at index");
    println!("  {BOLD}fx <slot> add gain <val>{RESET}                Gain (0.0 - 4.0)");
    println!("  {BOLD}fx <slot> add limiter <thresh>{RESET}          Limiter (0.05 - 1.0)");
    println!("  {BOLD}fx <slot> add gate <thresh> <rel_ms>{RESET}    Noise gate (thresh 0-0.5, release ms)");
    println!("  {BOLD}fx <slot> add lowpass <cutoff>{RESET}          Low-pass (0.01 - 1.0)");
    println!("  {BOLD}fx <slot> add highpass <cutoff>{RESET}         High-pass (0.0 - 0.99)");
    println!("  {BOLD}fx <slot> add delay <ms> <fb> <mix>{RESET}     Delay (ms, fb 0-0.95, mix 0-1)");
    println!("  {BOLD}fx <slot> add chorus <rate> <depth> <mix>{RESET} Chorus (Hz, depth ms, mix 0-1)");
    println!("  {BOLD}fx <slot> add varispeed <speed>{RESET}         Varispeed (0.8 - 1.25)");
    println!("  {BOLD}fx <slot> add ringmod <freq>{RESET}            Ring mod (Hz)");
    println!("  {BOLD}fx <slot> add bitcrusher <bits> <ds>{RESET}    Bitcrusher (bits 2-24, downsample 1+)");
    println!("  {BOLD}fx <slot> add tremolo <rate> <depth>{RESET}    Tremolo (Hz, depth 0.0-1.0)");
    println!("  {BOLD}fx <slot> add distortion <drive>{RESET}        Distortion (1.0 - 50.0)");
    println!("{DIM}  --- Presets ---{RESET}");
    println!("  {BOLD}presets{RESET}                                 List saved JSON configs");
    println!("  {BOLD}save <name>{RESET}                             Save current engine state to config");
    println!("  {BOLD}load <name>{RESET}                             Load a saved config into the engine");
    println!("  {BOLD}exit / quit{RESET}                             Stop engine and exit\n");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("{CYAN}{BOLD}=== Audio Engine Controller (CLI) ==={RESET}");

    println!("Checking virtual audio drivers (VB-Cable / Voicemeeter)...");
    let mut drivers_found = verify_virtual_drivers();

    if !drivers_found {
        println!("{YELLOW}⚠️ Virtual audio devices appear hidden or disabled.{RESET}");
        print!("Enable them now (UAC prompt may appear)? (y/n): ");
        io::stdout().flush()?;

        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        if choice.trim().eq_ignore_ascii_case("y") {
            if let Err(e) = set_voicemeeter_devices_enabled(true) {
                eprintln!("{RED}❌ Failed to enable virtual devices: {e}{RESET}");
            } else {
                println!("Waiting for Windows audio endpoints...");
                thread::sleep(Duration::from_secs(4));
            }
            drivers_found = verify_virtual_drivers();
        }
    }

    if !drivers_found {
        println!("\n{YELLOW}⚠️ VB-Cable / Voicemeeter not detected ('CABLE Input' may be unavailable).{RESET}");
        print!("Continue starting the engine anyway? (y/n): ");
        io::stdout().flush()?;

        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        if !choice.trim().eq_ignore_ascii_case("y") {
            println!("Exiting.");
            return Ok(());
        }
    } else {
        println!("{GREEN}✅ Virtual audio drivers ready.{RESET}");
    }

    println!("\n{BOLD}--- Audio Device Setup ---{RESET}");
    let mic_name = select_device_interactive(
        "Select Microphone input device",
        DeviceDirection::Input,
        false,
        "Microphone",
        Some(is_non_virtual_device)
    )?;
    let monitor_name = select_device_interactive(
        "Select Monitor / Headphones output device",
        DeviceDirection::Output,
        false,
        "Headphones",
        Some(is_non_virtual_device),
    )?;
    let aux_channels = select_aux_channel_count(MIN_AUX_CHANNELS.min(0))?;
    let master_output = "CABLE Input";

    let mut engine = match AudioEngine::start(&mic_name, master_output, &monitor_name, aux_channels) {
        Ok(eng) => {
            println!("{GREEN}🚀 Audio engine active.{RESET}");
            eng
        }
        Err(e) => {
            eprintln!("{RED}❌ Failed to start audio engine: {e}{RESET}");
            return Err(e.into());
        }
    };

    print_help();

    let stdin = io::stdin();
    loop {
        print!("{CYAN}{BOLD}audio-cli>{RESET} ");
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
            "exit" | "quit" => break,
            "help" => print_help(),

            "list" => {
                println!("\n{BOLD}--- Channel Slots ---{RESET}");
                for (i, slot) in engine.channels.iter().enumerate() {
                    let strip_label = slot.strip.name.lock().map(|n| n.to_string()).unwrap_or_default();
                    let role = if i == 0 { "Mic" } else { "Aux" };
                    let active = if slot.stream.is_some() {
                        format!("{GREEN}ON{RESET}")
                    } else {
                        format!("{DIM}OFF{RESET}")
                    };
                    let state = if !slot.strip.is_enabled() {
                        format!("{DIM}DISABLED{RESET}")
                    } else if slot.strip.muted.load(Ordering::Relaxed) {
                        format!("{YELLOW}MUTED{RESET}")
                    } else {
                        format!("{GREEN}LIVE{RESET}")
                    };
                    let vol = slot.strip.volume.load(Ordering::Relaxed);
                    let sr = slot.sample_rate.load(Ordering::Relaxed);
                    let fx_cnt = slot.strip.effect_count();
                    let m_send = if slot.strip.send_to_master.load(Ordering::Relaxed) { "M" } else { "-" };
                    let mon_send = if slot.strip.send_to_monitor.load(Ordering::Relaxed) { "P" } else { "-" };
                    let peak = sample_slot_peak(slot);

                    println!(
                        "  [{i}] {role:<3} {BOLD}{strip_label:<22}{RESET} | Stream:{active} | {state} | Vol:{vol:.2} | {sr}Hz | FX:{fx_cnt} | Bus:{m_send}/{mon_send} | {}",
                        meter_bar(peak, 14)
                    );
                }
                println!(
                    "  Master Vol: {BOLD}{:.2}{RESET} | Monitor Vol: {BOLD}{:.2}{RESET}\n",
                    engine.master_volume.load(Ordering::Relaxed),
                    engine.monitor_volume.load(Ordering::Relaxed)
                );
            }

            "live_meter" => {
                let interval_ms = parts
                    .get(1)
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(|ms| ms.clamp(25, 1000))
                    .unwrap_or(80);
                if let Err(e) = run_live_meters(&engine, interval_ms) {
                    eprintln!("{RED}Live meter error: {e}{RESET}");
                }
            }

            "meters" => {
                if parts.get(1).map(|s| s.eq_ignore_ascii_case("live")).unwrap_or(false) {
                    if let Err(e) = run_live_meters(&engine, 80) {
                        eprintln!("{RED}Live meter error: {e}{RESET}");
                    }
                    continue;
                }
                println!("\n{BOLD}--- Live Peak Snapshot ---{RESET}");
                for (i, slot) in engine.channels.iter().enumerate() {
                    let label = slot
                        .strip
                        .name
                        .lock()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|_| format!("Slot {i}"));
                    let peak = sample_slot_peak(slot);
                    println!("  [{i}] {label:<22} {}", meter_bar(peak, 24));
                }
                println!();
            }

            "mic" => {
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
                match engine.start_channel(0, &dev) {
                    Ok(_) => println!("{GREEN}Main mic set to '{dev}'{RESET}"),
                    Err(e) => eprintln!("{RED}Failed to switch mic: {e}{RESET}"),
                }
            }

            "monitor-dev" => {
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
                match engine.switch_monitor_device(&dev) {
                    Ok(_) => println!("{GREEN}Monitor device set to '{dev}'{RESET}"),
                    Err(e) => eprintln!("{RED}Failed to switch monitor device: {e}{RESET}"),
                }
            }

            "start" => {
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
                } else if idx >= engine.channels.len() {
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

                match engine.start_channel(idx, &dev) {
                    Ok(_) => println!("{GREEN}Slot [{idx}] started with '{dev}'{RESET}"),
                    Err(e) => eprintln!("{RED}Failed to start slot [{idx}]: {e}{RESET}"),
                }
            }

            "stop" => {
                if parts.len() < 2 {
                    println!("Usage: stop <slot> [disable:true/false]");
                    continue;
                }
                let Ok(idx) = parts[1].parse::<usize>() else {
                    println!("{RED}Invalid slot index.{RESET}");
                    continue;
                };
                let disable = parts.get(2).and_then(|s| s.parse::<bool>().ok()).unwrap_or(false);
                match engine.stop_channel(idx, disable) {
                    Ok(_) => println!("Stopped slot [{idx}] (disabled={disable})"),
                    Err(e) => eprintln!("{RED}Failed to stop slot [{idx}]: {e}{RESET}"),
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
                if let Some(slot) = engine.channels.get(idx) {
                    slot.strip.set_volume(val);
                    println!("Slot [{idx}] volume -> {:.2}", val.clamp(0.0, 2.0));
                } else {
                    println!("{RED}Slot index out of range.{RESET}");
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
                if let Some(slot) = engine.channels.get(idx) {
                    slot.strip.set_muted(m);
                    println!("Slot [{idx}] muted -> {m}");
                } else {
                    println!("{RED}Slot index out of range.{RESET}");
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
                if let Some(slot) = engine.channels.get(idx) {
                    slot.strip.set_enabled(en);
                    println!("Slot [{idx}] enabled -> {en}");
                } else {
                    println!("{RED}Slot index out of range.{RESET}");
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
                let Some(slot) = engine.channels.get(idx) else {
                    println!("{RED}Slot index out of range.{RESET}");
                    continue;
                };
                match parts[2].to_lowercase().as_str() {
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
            }

            "master" => {
                if let Some(Ok(val)) = parts.get(1).map(|v| v.parse::<f32>()) {
                    let clamped = val.clamp(0.0, 2.0);
                    engine.master_volume.store(clamped, Ordering::Relaxed);
                    println!("Master volume -> {clamped:.2}");
                } else {
                    println!("Usage: master <0.0-2.0>");
                }
            }

            "monitor" => {
                if let Some(Ok(val)) = parts.get(1).map(|v| v.parse::<f32>()) {
                    let clamped = val.clamp(0.0, 2.0);
                    engine.monitor_volume.store(clamped, Ordering::Relaxed);
                    println!("Monitor volume -> {clamped:.2}");
                } else {
                    println!("Usage: monitor <0.0-2.0>");
                }
            }

            "fx" => {
                if parts.len() < 3 {
                    println!("Usage: fx <slot> <list|clear|remove|add> [args...]");
                    continue;
                }
                let Ok(idx) = parts[1].parse::<usize>() else {
                    println!("{RED}Invalid slot index.{RESET}");
                    continue;
                };
                let Some(slot) = engine.channels.get(idx) else {
                    println!("{RED}Slot index out of range.{RESET}");
                    continue;
                };

                let sr = {
                    let raw = slot.sample_rate.load(Ordering::Relaxed) as f32;
                    if raw > 1.0 { raw } else { 44100.0 }
                };

                match parts[2].to_lowercase().as_str() {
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
                        let Some(Ok(fx_idx)) = parts.get(3).map(|s| s.parse::<usize>()) else {
                            println!("Usage: fx <slot> remove <effect_index>");
                            continue;
                        };
                        if slot.strip.remove_effect(fx_idx) {
                            println!("Removed effect [{fx_idx}] from slot [{idx}].");
                        } else {
                            println!("{RED}Effect index [{fx_idx}] out of range.{RESET}");
                        }
                    }
                    "add" => {
                        let Some(fx_type) = parts.get(3).map(|s| s.to_lowercase()) else {
                            println!("Usage: fx <slot> add <effect_name> [params...]");
                            continue;
                        };
                        match fx_type.as_str() {
                            "gain" => {
                                let v = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
                                slot.strip.add_effect(GainEffect::new(v));
                                println!("{GREEN}+ Gain ({v:.2}) -> slot [{idx}]{RESET}");
                            }
                            "limiter" => {
                                let v = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.95);
                                slot.strip.add_effect(LimiterEffect::new(v));
                                println!("{GREEN}+ Limiter ({v:.2}) -> slot [{idx}]{RESET}");
                            }
                            "gate" => {
                                let th = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.02);
                                let rel = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(80.0);
                                slot.strip.add_effect(NoiseGateEffect::with_sample_rate(th, rel, sr));
                                println!("{GREEN}+ NoiseGate (th={th:.3}, rel={rel:.0}ms, {sr:.0}Hz) -> slot [{idx}]{RESET}");
                            }
                            "lowpass" => {
                                let c = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.5);
                                slot.strip.add_effect(LowPassFilter::new(c));
                                println!("{GREEN}+ LowPass ({c:.2}) -> slot [{idx}]{RESET}");
                            }
                            "highpass" => {
                                let c = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.5);
                                slot.strip.add_effect(HighPassFilter::new(c));
                                println!("{GREEN}+ HighPass ({c:.2}) -> slot [{idx}]{RESET}");
                            }
                            "delay" => {
                                let ms = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(250.0);
                                let fb = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.4);
                                let mix = parts.get(6).and_then(|s| s.parse().ok()).unwrap_or(0.3);
                                slot.strip.add_effect(DelayEffect::with_sample_rate(ms, fb, mix, sr));
                                println!("{GREEN}+ Delay ({ms:.0}ms, fb={fb:.2}, mix={mix:.2}) -> slot [{idx}]{RESET}");
                            }
                            "chorus" => {
                                let rate = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.2);
                                let depth = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(4.0);
                                let mix = parts.get(6).and_then(|s| s.parse().ok()).unwrap_or(0.35);
                                slot.strip.add_effect(ChorusEffect::with_sample_rate(rate, depth, mix, sr));
                                println!("{GREEN}+ Chorus ({rate:.1}Hz, {depth:.1}ms, mix={mix:.2}) -> slot [{idx}]{RESET}");
                            }
                            "varispeed" => {
                                let spd = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
                                slot.strip.add_effect(VarispeedEffect::new(spd));
                                println!("{GREEN}+ Varispeed ({spd:.2}) -> slot [{idx}]{RESET}");
                            }
                            "ringmod" => {
                                let freq = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(40.0);
                                slot.strip.add_effect(RingModulator::with_sample_rate(freq, sr));
                                println!("{GREEN}+ RingMod ({freq:.1}Hz) -> slot [{idx}]{RESET}");
                            }
                            "bitcrusher" => {
                                let bits = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(8);
                                let ds = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(2);
                                slot.strip.add_effect(BitcrusherEffect::new(bits, ds));
                                println!("{GREEN}+ Bitcrusher ({bits}b, ds={ds}) -> slot [{idx}]{RESET}");
                            }
                            "tremolo" => {
                                let rate = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(4.0);
                                let depth = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.7);
                                slot.strip.add_effect(TremoloEffect::with_sample_rate(rate, depth, sr));
                                println!("{GREEN}+ Tremolo ({rate:.1}Hz, depth={depth:.2}) -> slot [{idx}]{RESET}");
                            }
                            "distortion" => {
                                let drv = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(5.0);
                                slot.strip.add_effect(DistortionEffect::new(drv));
                                println!("{GREEN}+ Distortion ({drv:.1}) -> slot [{idx}]{RESET}");
                            }
                            _ => println!("{RED}Unknown effect '{fx_type}'.{RESET}"),
                        }
                    }
                    _ => println!("{RED}Unknown fx action. Use list, clear, remove, or add.{RESET}"),
                }
            }

            "presets" => match list_saved_configs() {
                Ok(items) if items.is_empty() => println!("No saved presets found."),
                Ok(items) => {
                    println!("\n{BOLD}--- Saved Presets ---{RESET}");
                    for p in items {
                        println!("  {BOLD}{}{RESET} ({}) — {} ch", p.config_name, p.file_name, p.channel_count);
                    }
                    println!();
                }
                Err(e) => eprintln!("{RED}Failed to list presets: {e}{RESET}"),
            },

            "save" => {
                if parts.len() < 2 {
                    println!("Usage: save <preset_name>");
                    continue;
                }
                let name = parts[1..].join(" ");
                let cfg = engine.to_config(name.clone());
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
                            engine.stop();
                            engine = new_engine;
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
    engine.stop();
    drop(engine);
    println!("{GREEN}Shutdown complete.{RESET}");
    Ok(())
}