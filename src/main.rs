mod device_manager;
mod effects;
mod audio_engine;
mod utils;

use utils::{verify_virtual_drivers, prompt_user};
use audio_engine::AudioEngine;
use effects::{GainEffect, DcOffsetRemover, LimiterEffect, LowPassFilter, HighPassFilter, DelayEffect, VarispeedEffect, DistortionEffect, RingModulator, BitcrusherEffect, TremoloEffect};
use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

/*
TODO:
Another command to explain windows routing? (optional)
Bluetooth device resampling?
cli build to run independently?
gui experimentation
GUI / CLI at same time? (console vs UI layout)
*/

fn print_help() {
    println!("\n=== Available Commands ===");
    println!("  help                              - Show this help menu");
    println!("  list                              - Show status of all channel slots & volumes");
    println!("  mic <device name>                 - Change/start Main Microphone (Slot 0)");
    println!("  monitor-dev <device name>         - Switch monitor playback device (Headphones/Speakers)");
    println!("  start <slot 1-4> <device name>    - Start/swap an auxiliary channel");
    println!("  stop <slot 1-4>                   - Stop an auxiliary channel");
    println!("  vol <slot 0-4> <0.0 - 2.0>        - Set volume for a channel strip");
    println!("  mute <slot 0-4> <true/false>      - Mute or unmute a channel strip");
    println!("  master <0.0 - 2.0>                - Set master output volume (CABLE Input)");
    println!("  monitor <0.0 - 2.0>               - Set monitor output volume");
    println!("  ----------------- Effects Commands -----------------");
    println!("  fx <slot 0-4> list                - List active effects in a slot");
    println!("  fx <slot 0-4> clear               - Remove all effects from a channel");
    println!("  fx <slot 0-4> remove <fx_idx>     - Remove a specific effect by its index");println!("  fx <slot 0-4> add gain <val>      - Add gain (0.0 - 4.0)");
    println!("  fx <slot 0-4> add limiter <val>   - Add limiter threshold (0.1 - 1.0)");
    println!("  fx <slot 0-4> add lowpass <val>   - Add low-pass filter (0.01 - 1.0)");
    println!("  fx <slot 0-4> add highpass <val>  - Add high-pass filter (0.0 - 0.99)");
    println!("  fx <slot 0-4> add dc              - Add DC offset remover");
    println!("  fx <slot 0-4> add delay <ms> <fb> <mix> - Add delay (ms, feedback 0-0.95, mix 0-1)");
    println!("  fx <slot 0-4> add varispeed <ms> - Vary speed of slot (0.5 - 2.0)");
    println!("  fx <slot 0-4> add ringmod <freq>  - Add ring modulator (robot voice, e.g. 30-100Hz)");
    println!("  fx <slot 0-4> add bitcrusher <bits> <downsample> - Add bitcrusher (bits 2-24, downsample 1+)");
    println!("  fx <slot 0-4> add tremolo <rate> <depth> - Add tremolo (rate Hz, depth 0.0-1.0)");
    println!("  fx <slot 0-4> add distortion <drive> - Add distortion / overdrive (1.0 - 20.0)");
    println!("  ----------------------------------------------------");
    println!("  exit / quit                       - Shutdown app cleanly\n");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== Voicemeeter & Audio Engine Controller ===");

   // 1. Pre-flight Check & Smart UAC Enable for Virtual Audio Drivers
    println!("Checking for virtual audio drivers (VB-Cable / Voicemeeter)...");
    let mut drivers_found = verify_virtual_drivers();

    if !drivers_found {
        println!("⚠️ Virtual audio devices appear to be hidden or disabled.");
        print!("   Would you like to request administrator access to enable them? (y/n): ");
        io::stdout().flush()?;
        
        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        if choice.trim().eq_ignore_ascii_case("y") {
            println!("Enabling virtual audio devices (UAC prompt incoming)...");
            if let Err(e) = device_manager::set_voicemeeter_devices_enabled(true) {
                eprintln!("❌ Failed to enable devices: {}", e);
            } else {
                // Give Windows a buffer to register them after enabling
                println!("Waiting for Windows to register audio endpoints...");
                thread::sleep(Duration::from_secs(4));
            }
            // Re-verify if they successfully popped up after enabling
            drivers_found = verify_virtual_drivers();
        }
    }

    // Final check: If they are still missing after UAC (or user declined), warn and prompt to abort
    if !drivers_found {
        println!("\n⚠️  WARNING: Virtual Audio Cable (VB-Cable) or Voicemeeter not detected!");
        println!("   The master routing output ('CABLE Input') requires VB-Cable to function properly.");
        println!("   You can download it free from: https://vb-audio.com/Cable/");
        print!("   Do you still want to attempt starting the engine anyway? (y/n): ");
        io::stdout().flush()?;
        
        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        if !choice.trim().eq_ignore_ascii_case("y") {
            println!("Exiting setup. Please install VB-Cable and try again.");
            return Ok(());
        }
    } else {
        println!("✅ Virtual audio drivers are active and ready.");
    }

    // 3. Interactive Device Selection Wizard
    println!("\n--- Audio Device Configuration ---");
    let mic_name = prompt_user("Enter your Microphone device name (or part of it)", "Microphone")?;
    let monitor_name = prompt_user("Enter your Monitor/Headphones device name", "Headphones")?;
    let master_output = "CABLE Input"; // Fixed target for the virtual routing cable

    // 4. Start the Core Audio Engine with error trapping
    println!("\nStarting multi-channel audio engine...");
    let mut engine = match AudioEngine::start(&mic_name, master_output, &monitor_name) {
        Ok(eng) => {
            println!("🚀 Audio Engine successfully started!");
            eng
        }
        Err(e) => {
            eprintln!("\n❌ CRITICAL ERROR: Failed to start audio engine!");
            eprintln!("   Reason: {}", e);
            eprintln!("   Please check your device names using 'list' or ensure devices are plugged in.");
            
            // Attempt to cleanup virtual devices before exiting
            let _ = device_manager::set_voicemeeter_devices_enabled(false);
            return Err(e.into());
        }
    };

    print_help();

    // 3. Interactive command loop
    let stdin = io::stdin();
    loop {
        print!("audio-app> ");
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
            "exit" | "quit" => {
                break;
            }
            "help" => {
                print_help();
            }
            "list" => {
                println!("\n--- Channel Slot Status ---");
                for (i, slot) in engine.channels.iter().enumerate() {
                    let name = if i == 0 { "Main Mic (Slot 0)" } else { &format!("Aux Channel {}", i) };
                    let enabled = slot.strip.is_enabled();
                    let vol = slot.strip.volume.load(Ordering::Relaxed);
                    let muted = slot.strip.muted.load(Ordering::Relaxed);
                    let has_stream = slot.stream.is_some();
                    println!("  [{}] {} | Active: {} | Enabled: {} | Vol: {:.2} | Muted: {}", 
                        i, name, has_stream, enabled, vol, muted);
                }
                let m_vol = engine.master_volume.load(Ordering::Relaxed);
                let mon_vol = engine.monitor_volume.load(Ordering::Relaxed);
                println!("  Master Volume:  {:.2}", m_vol);
                println!("  Monitor Volume: {:.2}\n", mon_vol);
            }
            "mic" => {
                if parts.len() < 2 {
                    println!("Usage: mic <device_name>");
                    continue;
                }
                let mic_name = parts[1..].join(" ");
                match engine.start_channel(0, &mic_name) {
                    Ok(_) => println!("Successfully switched main microphone to '{}'", mic_name),
                    Err(e) => eprintln!("Failed to switch microphone: {}", e),
                }
            }
            "monitor-dev" => {
                if parts.len() < 2 {
                    println!("Usage: monitor-dev <device_name>");
                    continue;
                }
                let dev_name = parts[1..].join(" ");
                match engine.switch_monitor_device(&dev_name) {
                    Ok(_) => println!("Successfully switched monitor output to '{}'", dev_name),
                    Err(e) => eprintln!("Failed to switch monitor device: {}", e),
                }
            }
            "start" => {
                if parts.len() < 3 {
                    println!("Usage: start <slot_index 1-4> <device_name>");
                    continue;
                }
                match parts[1].parse::<usize>() {
                    Ok(slot_idx) => {
                        let device_name = parts[2..].join(" ");
                        match engine.start_channel(slot_idx, &device_name) {
                            Ok(_) => println!("Successfully started auxiliary slot {} with '{}'", slot_idx, device_name),
                            Err(e) => eprintln!("Failed to start channel: {}", e),
                        }
                    }
                    Err(_) => println!("Invalid slot index. Use 1, 2, 3, or 4."),
                }
            }
            "stop" => {
                if parts.len() < 2 {
                    println!("Usage: stop <slot_index 1-4>");
                    continue;
                }
                match parts[1].parse::<usize>() {
                    Ok(slot_idx) => {
                        match engine.stop_channel(slot_idx) {
                            Ok(_) => println!("Successfully stopped slot {}", slot_idx),
                            Err(e) => eprintln!("Failed to stop channel: {}", e),
                        }
                    }
                    Err(_) => println!("Invalid slot index."),
                }
            }
            "vol" => {
                if parts.len() < 3 {
                    println!("Usage: vol <slot_index 0-4> <value>");
                    continue;
                }
                let slot_idx = match parts[1].parse::<usize>() {
                    Ok(i) => i,
                    Err(_) => { println!("Invalid slot index."); continue; }
                };
                let val = match parts[2].parse::<f32>() {
                    Ok(v) => v,
                    Err(_) => { println!("Invalid volume value."); continue; }
                };

                if slot_idx < engine.channels.len() {
                    engine.channels[slot_idx].strip.set_volume(val);
                    println!("Set Slot [{}] volume to {:.2}", slot_idx, val);
                } else {
                    println!("Slot index out of range (0 to 4).");
                }
            }
            "mute" => {
                if parts.len() < 3 {
                    println!("Usage: mute <slot_index 0-4> <true/false>");
                    continue;
                }
                let slot_idx = match parts[1].parse::<usize>() {
                    Ok(i) => i,
                    Err(_) => { println!("Invalid slot index."); continue; }
                };
                let mute_val = match parts[2].parse::<bool>() {
                    Ok(b) => b,
                    Err(_) => { println!("Use true or false."); continue; }
                };

                if slot_idx < engine.channels.len() {
                    engine.channels[slot_idx].strip.set_muted(mute_val);
                    println!("Set Slot [{}] muted to {}", slot_idx, mute_val);
                } else {
                    println!("Slot index out of range.");
                }
            }
            "master" => {
                if parts.len() < 2 {
                    println!("Usage: master <value>");
                    continue;
                }
                match parts[1].parse::<f32>() {
                    Ok(val) => {
                        engine.master_volume.store(val.clamp(0.0, 2.0), Ordering::Relaxed);
                        println!("Master volume set to {:.2}", val);
                    }
                    Err(_) => println!("Invalid volume number."),
                }
            }
            "monitor" => {
                if parts.len() < 2 {
                    println!("Usage: monitor <value>");
                    continue;
                }
                match parts[1].parse::<f32>() {
                    Ok(val) => {
                        engine.monitor_volume.store(val.clamp(0.0, 2.0), Ordering::Relaxed);
                        println!("Monitor volume set to {:.2}", val);
                    }
                    Err(_) => println!("Invalid volume number."),
                }
            }
            "fx" => {
                // Syntax: fx <slot_idx> <list | clear | remove | add> [params...]
                if parts.len() < 3 {
                    println!("Usage: fx <slot 0-4> <list|clear|remove|add> [params]");
                    continue;
                }

                let slot_idx = match parts[1].parse::<usize>() {
                    Ok(i) => i,
                    Err(_) => { println!("Invalid slot index (0-4)."); continue; }
                };

                if slot_idx >= engine.channels.len() {
                    println!("Slot index out of range.");
                    continue;
                }

                let action = parts[2].to_lowercase();
                let strip = &engine.channels[slot_idx].strip;

                if action == "list" {
                    let fx_list = strip.get_effect_names();
                    if fx_list.is_empty() {
                        println!("📭 Slot [{}] has no active effects.", slot_idx);
                    } else {
                        println!("✨ Active Effects in Slot [{}]:", slot_idx);
                        for effect_name in fx_list {
                            println!("  {}", effect_name);
                        }
                    }
                } else if action == "clear" {
                    strip.clear_effects();
                    println!("🧹 Cleared all effects from Slot [{}]", slot_idx);
                } else if action == "remove" {
                    if parts.len() < 4 {
                        println!("Usage: fx <slot> remove <effect_index>");
                        continue;
                    }
                    let fx_idx = match parts[3].parse::<usize>() {
                        Ok(i) => i,
                        Err(_) => { println!("Invalid effect index."); continue; }
                    };

                    if strip.remove_effect(fx_idx) {
                        println!("🗑️ Removed effect at index [{}] from Slot [{}]", fx_idx, slot_idx);
                    } else {
                        println!("❌ Effect index [{}] out of range for Slot [{}]", fx_idx, slot_idx);
                    }
                } else if action == "add" {
                    if parts.len() < 4 {
                        println!("Usage: fx <slot> add <gain|limiter|lowpass|highpass|dc|delay> [params]");
                        continue;
                    }
                    let effect_type = parts[3].to_lowercase();

                    match effect_type.as_str() {
                        "gain" => {
                            let val = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
                            strip.add_effect(GainEffect::new(val));
                            println!("➕ Added GainEffect ({:.2}) to Slot [{}]", val, slot_idx);
                        }
                        "limiter" => {
                            let val = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.95);
                            strip.add_effect(LimiterEffect::new(val));
                            println!("➕ Added LimiterEffect (threshold: {:.2}) to Slot [{}]", val, slot_idx);
                        }
                        "lowpass" => {
                            let val = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
                            strip.add_effect(LowPassFilter::new(val));
                            println!("➕ Added LowPassFilter (cutoff: {:.2}) to Slot [{}]", slot_idx, slot_idx);
                        }
                        "highpass" => {
                            let val = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
                            strip.add_effect(HighPassFilter::new(val));
                            println!("➕ Added HighPassFilter (cutoff: {:.2}) to Slot [{}]", slot_idx, slot_idx);
                        }
                        "dc" => {
                            strip.add_effect(DcOffsetRemover::new());
                            println!("➕ Added DcOffsetRemover to Slot [{}]", slot_idx);
                        }
                        "delay" => {
                            let ms = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(250.0);
                            let fb = parts.get(5).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.4);
                            let mix = parts.get(6).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.3);
                            strip.add_effect(DelayEffect::new(ms, fb, mix));
                            println!("➕ Added DelayEffect ({}ms, fb: {:.2}, mix: {:.2}) to Slot [{}]", ms, fb, mix, slot_idx);
                        }
                        "varispeed" => {
                            let val = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.2);
                            strip.add_effect(VarispeedEffect::new(val));
                            println!("➕ Added VarispeedEffect (speed: {:.2}) to Slot [{}]", val, slot_idx);
                        }
                        "ringmod" => {
                            let freq = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(40.0);
                            strip.add_effect(RingModulator::new(freq));
                            println!("➕ Added RingModulator (freq: {:.1}Hz) to Slot [{}]", freq, slot_idx);
                        }
                        "distortion" => {
                            let drive = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(5.0);
                            strip.add_effect(DistortionEffect::new(drive));
                            println!("➕ Added DistortionEffect (drive: {:.1}) to Slot [{}]", drive, slot_idx);
                        }
                        "bitcrusher" => {
                            let bits = parts.get(4).and_then(|v| v.parse::<u32>().ok()).unwrap_or(8);
                            let downsample = parts.get(5).and_then(|v| v.parse::<usize>().ok()).unwrap_or(2);
                            strip.add_effect(BitcrusherEffect::new(bits, downsample));
                            println!("➕ Added BitcrusherEffect (bits: {}, downsample: {}) to Slot [{}]", bits, downsample, slot_idx);
                        }
                        "tremolo" => {
                            let rate = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(4.0);
                            let depth = parts.get(5).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.7);
                            strip.add_effect(TremoloEffect::new(rate, depth));
                            println!("➕ Added TremoloEffect (rate: {:.1}Hz, depth: {:.2}) to Slot [{}]", rate, depth, slot_idx);
                        }
                        _ => {
                            println!("Unknown effect type: '{}'. Available: gain, limiter, lowpass, highpass, dc, delay", effect_type);
                        }
                    }
                } else {
                    println!("Invalid fx action. Use 'clear' or 'add'.");
                }
            }
            _ => {
                println!("Unknown command: '{}'. Type 'help' for available commands.", parts[0]);
            }
        }
    }

    // 4. Drop audio engine to stop streams cleanly
    println!("\nStopping audio engine streams...");
    drop(engine);

    //== Disabling hiding devices on close for now to prevent UAC fatigue ==
    // Note: May circle back on this in future

    // println!("Waiting for Windows to unregister audio endpoints...");
    // thread::sleep(Duration::from_secs(4));

    // // 5. Disable virtual audio devices on shutdown
    // println!("Hiding virtual audio devices...");
    // device_manager::set_voicemeeter_devices_enabled(false)?;

    println!("Application shutdown cleanly.");
    Ok(())
}