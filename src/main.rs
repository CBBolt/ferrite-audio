mod device_manager;
mod audio_engine;

use audio_engine::AudioEngine;
use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

fn print_help() {
    println!("\n=== Available Commands ===");
    println!("  help                             - Show this help menu");
    println!("  list                             - Show status of all channel slots & volumes");
    println!("  mic <device name>                - Change/start Main Microphone (Slot 0)");
    println!("  monitor-dev <device name>        - Switch monitor playback device (Headphones/Speakers)");
    println!("  start <slot 1-4> <device name>   - Start/swap an auxiliary channel");
    println!("  stop <slot 1-4>                  - Stop an auxiliary channel");
    println!("  vol <slot 0-4> <0.0 - 2.0>       - Set volume for a channel strip");
    println!("  mute <slot 0-4> <true/false>     - Mute or unmute a channel strip");
    println!("  master <0.0 - 2.0>               - Set master output volume (CABLE Input)");
    println!("  monitor <0.0 - 2.0>              - Set monitor output volume");
    println!("  exit / quit                      - Shutdown app cleanly\n");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== Voicemeeter & Audio Engine Controller ===");

    // 1. Enable virtual audio devices via UAC prompt
    println!("Enabling virtual audio devices...");
    device_manager::set_voicemeeter_devices_enabled(true)?;

    // Give Windows a brief 4-second buffer to spin up PnP audio endpoints
    println!("Waiting for Windows to register audio endpoints...");
    thread::sleep(Duration::from_secs(4));

    // 2. Start the Core Audio Engine
    // Slot 0 = Microphone, Master Output = CABLE Input, Monitor Output = Headphones
    println!("Starting multi-channel audio engine...");
    let mut engine = AudioEngine::start("Microphone", "CABLE Input", "Headphones")?;

    engine.channels[0].strip.set_volume(1.0);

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
            _ => {
                println!("Unknown command: '{}'. Type 'help' for available commands.", parts[0]);
            }
        }
    }

    // 4. Drop audio engine to stop streams cleanly
    println!("\nStopping audio engine streams...");
    drop(engine);

    println!("Waiting for Windows to unregister audio endpoints...");
    thread::sleep(Duration::from_secs(4));

    // 5. Disable virtual audio devices on shutdown
    println!("Hiding virtual audio devices...");
    device_manager::set_voicemeeter_devices_enabled(false)?;

    println!("Application shutdown cleanly.");
    Ok(())
}

// V2
//mod device_manager;
// mod audio_engine;

// use audio_engine::AudioEngine;
// use std::io::{self, Write};
// use std::sync::atomic::Ordering;
// use std::thread;
// use std::time::Duration;

// fn print_help() {
//     println!("\n=== Available Commands ===");
//     println!("  help                          - Show this help menu");
//     println!("  list                          - Show status of all channel slots");
//     println!("  start <slot> <device name>    - Start/swap a channel (Slots 1-4)");
//     println!("  stop <slot>                   - Stop an auxiliary channel (Slots 1-4)");
//     println!("  vol <slot> <0.0 - 2.0>        - Set volume for a slot (0 = Mic, 1-4 = Aux)");
//     println!("  mute <slot> <true/false>      - Mute or unmute a slot");
//     println!("  master <0.0 - 2.0>            - Set master output volume (CABLE Input)");
//     println!("  monitor <0.0 - 2.0>           - Set monitor output volume (Headphones)");
//     println!("  exit / quit                   - Shutdown app cleanly\n");
// }

// fn main() -> Result<(), Box<dyn std::error::Error>> {
//     println!("=== Voicemeeter & Audio Engine Controller ===");

//     // 1. Enable virtual audio devices via UAC prompt
//     println!("Enabling virtual audio devices...");
//     device_manager::set_voicemeeter_devices_enabled(true)?;

//     // Give Windows a brief 4-second buffer to spin up PnP audio endpoints
//     println!("Waiting for Windows to register audio endpoints...");
//     thread::sleep(Duration::from_secs(4));

//     // 2. Start the Core Audio Engine
//     // Slot 0 = Microphone, Master Output = CABLE Input, Monitor Output = Headphones
//     println!("Starting multi-channel audio engine...");
//     let mut engine = AudioEngine::start("Microphone", "CABLE Input", "Headphones")?;

//     // Set default mic volume nicely
//     engine.channels[0].strip.set_volume(1.0);

//     print_help();

//     // 3. Interactive command loop
//     let stdin = io::stdin();
//     loop {
//         print!("audio-app> ");
//         io::stdout().flush()?;
        
//         let mut input = String::new();
//         stdin.read_line(&mut input)?;
//         let line = input.trim();

//         if line.is_empty() {
//             continue;
//         }

//         let parts: Vec<&str> = line.split_whitespace().collect();
//         let cmd = parts[0].to_lowercase();

//         match cmd.as_str() {
//             "exit" | "quit" => {
//                 break;
//             }
//             "help" => {
//                 print_help();
//             }
//             "list" => {
//                 println!("\n--- Channel Slot Status ---");
//                 for (i, slot) in engine.channels.iter().enumerate() {
//                     let name = if i == 0 { "Main Mic" } else { &format!("Aux Channel {}", i) };
//                     let enabled = slot.strip.is_enabled();
//                     let vol = slot.strip.volume.load(Ordering::Relaxed);
//                     let muted = slot.strip.muted.load(Ordering::Relaxed);
//                     let has_stream = slot.stream.is_some();
//                     println!("  [Slot {}] {} | Active Stream: {} | Enabled: {} | Vol: {:.2} | Muted: {}", 
//                         i, name, has_stream, enabled, vol, muted);
//                 }
//                 let m_vol = engine.master_volume.load(Ordering::Relaxed);
//                 let mon_vol = engine.monitor_volume.load(Ordering::Relaxed);
//                 println!("  Master Volume:  {:.2}", m_vol);
//                 println!("  Monitor Volume: {:.2}\n", mon_vol);
//             }
//             "start" => {
//                 if parts.len() < 3 {
//                     println!("Usage: start <slot_index> <device_name>");
//                     println!("Example: start 1 Voicemeeter In 1");
//                     continue;
//                 }
//                 match parts[1].parse::<usize>() {
//                     Ok(slot_idx) => {
//                         let device_name = parts[2..].join(" ");
//                         match engine.start_channel(slot_idx, &device_name) {
//                             Ok(_) => println!("Successfully started slot {} with '{}'", slot_idx, device_name),
//                             Err(e) => eprintln!("Failed to start channel: {}", e),
//                         }
//                     }
//                     Err(_) => println!("Invalid slot index. Use 1, 2, 3, or 4."),
//                 }
//             }
//             "stop" => {
//                 if parts.len() < 2 {
//                     println!("Usage: stop <slot_index>");
//                     continue;
//                 }
//                 match parts[1].parse::<usize>() {
//                     Ok(slot_idx) => {
//                         match engine.stop_channel(slot_idx) {
//                             Ok(_) => println!("Successfully stopped slot {}", slot_idx),
//                             Err(e) => eprintln!("Failed to stop channel: {}", e),
//                         }
//                     }
//                     Err(_) => println!("Invalid slot index."),
//                 }
//             }
//             "vol" => {
//                 if parts.len() < 3 {
//                     println!("Usage: vol <slot_index> <value>");
//                     continue;
//                 }
//                 let slot_idx = match parts[1].parse::<usize>() {
//                     Ok(i) => i,
//                     Err(_) => { println!("Invalid slot index."); continue; }
//                 };
//                 let val = match parts[2].parse::<f32>() {
//                     Ok(v) => v,
//                     Err(_) => { println!("Invalid volume value (use floats like 1.0, 0.8)."); continue; }
//                 };

//                 if slot_idx < engine.channels.len() {
//                     engine.channels[slot_idx].strip.set_volume(val);
//                     println!("Set Slot [{}] volume to {:.2}", slot_idx, val);
//                 } else {
//                     println!("Slot index out of range (0 to 4).");
//                 }
//             }
//             "mute" => {
//                 if parts.len() < 3 {
//                     println!("Usage: mute <slot_index> <true/false>");
//                     continue;
//                 }
//                 let slot_idx = match parts[1].parse::<usize>() {
//                     Ok(i) => i,
//                     Err(_) => { println!("Invalid slot index."); continue; }
//                 };
//                 let mute_val = match parts[2].parse::<bool>() {
//                     Ok(b) => b,
//                     Err(_) => { println!("Use true or false."); continue; }
//                 };

//                 if slot_idx < engine.channels.len() {
//                     engine.channels[slot_idx].strip.set_muted(mute_val);
//                     println!("Set Slot [{}] muted to {}", slot_idx, mute_val);
//                 } else {
//                     println!("Slot index out of range.");
//                 }
//             }
//             "master" => {
//                 if parts.len() < 2 {
//                     println!("Usage: master <value>");
//                     continue;
//                 }
//                 match parts[1].parse::<f32>() {
//                     Ok(val) => {
//                         engine.master_volume.store(val.clamp(0.0, 2.0), Ordering::Relaxed);
//                         println!("Master volume set to {:.2}", val);
//                     }
//                     Err(_) => println!("Invalid volume number."),
//                 }
//             }
//             "monitor" => {
//                 if parts.len() < 2 {
//                     println!("Usage: monitor <value>");
//                     continue;
//                 }
//                 match parts[1].parse::<f32>() {
//                     Ok(val) => {
//                         engine.monitor_volume.store(val.clamp(0.0, 2.0), Ordering::Relaxed);
//                         println!("Monitor volume set to {:.2}", val);
//                     }
//                     Err(_) => println!("Invalid volume number."),
//                 }
//             }
//             _ => {
//                 println!("Unknown command: '{}'. Type 'help' for available commands.", parts[0]);
//             }
//         }
//     }

//     // 4. Drop audio engine to stop streams cleanly
//     println!("\nStopping audio engine streams...");
//     drop(engine);

//     // 5. Disable virtual audio devices on shutdown
//     println!("Hiding virtual audio devices...");
//     device_manager::set_voicemeeter_devices_enabled(false)?;

//     println!("Application shutdown cleanly.");
//     Ok(())
// }

// V1
//mod device_manager;
// mod audio_engine;

// use audio_engine::AudioEngine;
// use std::io::{self, Write};
// use std::thread;
// use std::time::Duration;

// fn main() -> Result<(), Box<dyn std::error::Error>> {
//     println!("=== Voicemeeter & Audio Engine Controller ===");

//     // 1. Enable virtual audio devices via UAC prompt
//     println!("Enabling virtual audio devices...");
//     device_manager::set_voicemeeter_devices_enabled(true)?;

//     // Give Windows a brief 2-second buffer to spin up the PnP audio endpoints
//     println!("Waiting for Windows to register audio endpoints...");
//     thread::sleep(Duration::from_secs(4));

//     // 2. Start the Audio Engine Pass-Through
//     // (Update these strings to match your exact device names or partial matches)
//     println!("Starting audio pass-through engine...");

//     // 1. Start engine with Mic as Slot 0, Master output (Cable Output), and Monitor output (Headphones)
//     let mut engine = AudioEngine::start("Microphone", "CABLE Input", "Headphones")?;

//     engine.channels[0].strip.set_volume(6.0);

//     // 2. Later, when the user turns on Chrome (Channel 2 / Slot 2):
//     engine.start_channel(2, "Voicemeeter In")?;

//     // 3. Adjust volume or mute on the fly anytime:
//     engine.channels[2].strip.set_volume(0.8);

//     // 4. When the user closes or removes Chrome (Channel 2):
//     // engine.stop_channel(2)?;

//     // audio_engine_instance.mixer.set_volume(0.8);

//     // 3. Interactive command loop
//     println!("\nType 'exit' or 'quit' to stop audio, shutdown streams, and hide devices.\n");
//     let mut input = String::new();
//     loop {
//         print!("audio-app> ");
//         io::stdout().flush()?;
        
//         input.clear();
//         io::stdin().read_line(&mut input)?;
        
//         if input.trim() == "exit" || input.trim() == "quit" {
//             break;
//         }
//     }

//     // 4. Drop the audio engine to cleanly stop CPAL input/output streams
//     println!("Stopping audio engine streams...");
//     drop(engine);

//     // 5. Disable virtual audio devices on shutdown
//     println!("Hiding virtual audio devices...");
//     device_manager::set_voicemeeter_devices_enabled(false)?;

//     println!("Application shutdown cleanly.");
//     Ok(())
// }