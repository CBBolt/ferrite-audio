mod args;
mod colors;
mod fx;
mod helpers;
mod utils;

use std::io;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use audio_core::{
    config_file_path_for_name, delete_config, list_saved_configs, load_config,
    open_win11_volume_mixer, save_config, set_voicemeeter_devices_enabled, verify_virtual_drivers,
    virtual_audio_status, wait_for_virtual_drivers, AudioEngine, ChannelSlot, VirtualProduct,
};

use colors::*;
use helpers::*;
use utils::{
    confirm, is_cable_device, is_non_virtual_device, list_device_names, read_line, run_live_meters,
    select_aux_channel_count, select_device_interactive, DeviceDirection,
};

/// A command either succeeds (and prints its own result) or explains what went wrong.
type CommandResult = Result<(), String>;

#[derive(Default)]
struct Cli {
    engine: Option<AudioEngine>,
}

/// Checks both virtual audio products and offers to enable them.
/// Returns false if the user chose to quit.
fn check_drivers() -> io::Result<bool> {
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
            if confirm("Enable now (UAC prompt may appear)?")? {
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
        if !confirm("Continue anyway?")? {
            return Ok(false);
        }
    } else {
        println!("{GREEN}✅ VB-Cable and Voicemeeter ready.{RESET}");
    }

    Ok(true)
}

fn main() -> io::Result<()> {
    println!(
        "{ORANGE}{BOLD}=== Ferrite Audio Engine Controller [V{}] ==={RESET}",
        env!("CARGO_PKG_VERSION")
    );
    if !check_drivers()? {
        println!("Exiting.");
        return Ok(());
    }

    let mut cli = Cli::default();
    print_help();

    let mut disable_devices = false;
    // Ends on `exit`, or when there is no more input to read.
    while let Some(line) = read_line(&format!("{ORANGE}{BOLD}ferrite-cli>{RESET} "))? {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some((command, args)) = parts.split_first() else {
            continue;
        };
        let command = command.to_lowercase();

        if matches!(command.as_str(), "exit" | "quit") {
            match args {
                [] => break,
                [arg] if arg.trim_start_matches('-').eq_ignore_ascii_case("disable") => {
                    disable_devices = true;
                    break;
                }
                _ => println!("Usage: {command} [disable]"),
            }
            continue;
        }
        if let Err(message) = cli.run(&command, args) {
            println!("{RED}{message}{RESET}");
        }
    }

    println!("\nStopping audio engine...");
    // Streams must be closed before the virtual devices are hidden.
    cli.stop_engine();
    if disable_devices {
        println!("Disabling virtual audio devices...");
        if let Err(e) = set_voicemeeter_devices_enabled(false) {
            eprintln!("{RED}Failed to disable virtual audio devices: {e}{RESET}");
        }
    }
    println!("{GREEN}Shutdown complete.{RESET}");
    Ok(())
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Device named on the command line, or picked from a menu. `None` means cancelled.
fn choose_device(
    args: &[&str],
    prompt: &str,
    direction: DeviceDirection,
    allow_none: bool,
    filter: fn(&str) -> bool,
) -> Result<Option<String>, String> {
    if args.is_empty() {
        return select_device_interactive(prompt, direction, allow_none, Some(filter))
            .map_err(|e| format!("Device selection failed: {e}"));
    }
    // Resolve against every device, so the CABLE check sees the real name.
    let names = list_device_names(direction, None::<fn(&str) -> bool>);
    args::device(&names, &args.join(" ")).map(Some)
}

/// Refuses devices that carry Ferrite's own output.
fn check_capture_device(device: &str) -> CommandResult {
    if is_cable_device(device) {
        return Err(format!(
            "'{device}' carries Ferrite's own output, so capturing it would feed back. Use a Voicemeeter device instead."
        ));
    }
    Ok(())
}

impl Cli {
    fn run(&mut self, command: &str, args: &[&str]) -> CommandResult {
        match command {
            "help" => print_help(),
            "volume-mixer" => {
                open_win11_volume_mixer();
                println!("Opening the Windows Volume Mixer. Set an app's output to a Voicemeeter device (e.g. Voicemeeter In 1), then run 'start <slot>' and pick the same device.");
            }
            "engine" => return self.engine_command(args),
            "list" => return self.list(),
            "meters" => return self.meters(args),
            "mic" => return self.mic(args),
            "monitor" => return self.monitor(args),
            "start" => return self.start(args),
            "stop" => return self.stop(args),
            "name" => return self.name(args),
            "vol" => return self.vol(args),
            "pan" => return self.pan(args),
            "mute" => return self.mute(args),
            "enable" => return self.enable(args),
            "route" => return self.route(args),
            "master-vol" | "monitor-vol" => return self.bus_volume(command, args),
            "fx" => return self.fx(args),
            "presets" => return presets(args),
            "save" => return self.save(args),
            "load" => return self.load(args),
            _ => return Err(format!("Unknown command '{command}'. Type 'help' for commands.")),
        }
        Ok(())
    }

    fn stop_engine(&mut self) {
        if let Some(mut engine) = self.engine.take() {
            engine.stop();
        }
    }

    fn engine(&mut self) -> Result<&mut AudioEngine, String> {
        self.engine
            .as_mut()
            .ok_or_else(|| "Engine is not running. Run 'engine start' first.".to_string())
    }

    /// The slot number in `args[0]` and the channel it refers to.
    fn slot(&mut self, args: &[&str]) -> Result<(usize, &ChannelSlot), String> {
        let engine = self.engine()?;
        let index = args::slot(args.first().copied())?;
        let last = engine.channels.len() - 1;
        match engine.channels.get(index) {
            Some(slot) => Ok((index, slot)),
            None => Err(format!("There is no slot {index}. Slots go from 0 to {last}.")),
        }
    }

    // --- Engine ---

    fn engine_command(&mut self, args: &[&str]) -> CommandResult {
        match args.first().map(|s| s.to_lowercase()).as_deref() {
            Some("start") if self.engine.is_some() => println!("Engine is already running."),
            Some("start") => return self.engine_start(),
            Some("stop") if self.engine.is_none() => println!("Engine is already stopped."),
            Some("stop") => {
                self.stop_engine();
                println!("{GREEN}Engine stopped.{RESET}");
            }
            Some("help") => print_help(),
            _ => return Err("Usage: engine <start|stop>".to_string()),
        }
        Ok(())
    }

    fn engine_start(&mut self) -> CommandResult {
        let io_error = |e: io::Error| format!("Setup failed: {e}");
        println!("\n{BOLD}--- Audio Device Setup (Esc to cancel) ---{RESET}");

        let Some(mic) = choose_device(&[], "Microphone", DeviceDirection::Input, true, is_non_virtual_device)? else {
            println!("Cancelled.");
            return Ok(());
        };
        let Some(monitor) = choose_device(&[], "Monitor / headphones", DeviceDirection::Output, false, is_non_virtual_device)? else {
            println!("Cancelled.");
            return Ok(());
        };
        let Some(aux_channels) = select_aux_channel_count().map_err(io_error)? else {
            println!("Cancelled.");
            return Ok(());
        };

        let engine = AudioEngine::start(&mic, "CABLE Input", &monitor, aux_channels)
            .map_err(|e| format!("Failed to start audio engine: {e}"))?;
        self.engine = Some(engine);
        println!("{GREEN}🚀 Audio engine active.{RESET}");
        if aux_channels > 0 {
            println!("Next: 'volume-mixer' to route an app, then 'start 1' to capture it.");
        }
        Ok(())
    }

    fn list(&mut self) -> CommandResult {
        let engine = self.engine()?;
        println!("\n{BOLD}--- Channels ---{RESET}");
        for (i, slot) in engine.channels.iter().enumerate() {
            let strip = &slot.strip;
            let name = strip.name.lock().map(|n| n.to_string()).unwrap_or_default();
            let device = slot
                .stream
                .as_ref()
                .and_then(|_| slot.device_name.lock().ok()?.clone());
            let state = if device.is_none() {
                format!("{DIM}NO DEVICE{RESET}")
            } else if !strip.is_enabled() {
                format!("{DIM}OFF{RESET}")
            } else if strip.muted.load(Ordering::Relaxed) {
                format!("{YELLOW}MUTED{RESET}")
            } else {
                format!("{GREEN}LIVE{RESET}")
            };
            let sends = match (
                strip.send_to_master.load(Ordering::Relaxed),
                strip.send_to_monitor.load(Ordering::Relaxed),
            ) {
                (true, true) => "master + monitor",
                (true, false) => "master",
                (false, true) => "monitor",
                (false, false) => "nowhere",
            };

            println!("  [{i}] {BOLD}{name}{RESET}  {state}");
            if let Some(device) = device {
                println!("      {DIM}device{RESET} {device}");
            }
            println!(
                "      {DIM}vol{RESET} {:.2}  {DIM}pan{RESET} {:+.2}  {DIM}fx{RESET} {}  {DIM}to{RESET} {sends}",
                strip.volume.load(Ordering::Relaxed),
                strip.get_pan(),
                strip.effect_count(),
            );
        }
        println!(
            "\n  Master {BOLD}{:.2}{RESET}   Monitor {BOLD}{:.2}{RESET}\n",
            engine.master_volume.load(Ordering::Relaxed),
            engine.monitor_volume.load(Ordering::Relaxed)
        );
        Ok(())
    }

    fn meters(&mut self, args: &[&str]) -> CommandResult {
        let engine = self.engine()?;
        let interval = match args.first() {
            Some(ms) => args::number("Update interval (ms)", ms, 25.0, 1000.0)? as u64,
            None => 80,
        };
        run_live_meters(engine, interval).map_err(|e| format!("Live meter error: {e}"))
    }

    fn mic(&mut self, args: &[&str]) -> CommandResult {
        let engine = self.engine()?;
        let picked = choose_device(args, "Microphone", DeviceDirection::Input, false, is_non_virtual_device)?;
        let Some(device) = picked else { return Ok(()) };
        check_capture_device(&device)?;
        engine
            .start_channel(0, &device)
            .map_err(|e| format!("Failed to switch mic: {e}"))?;
        println!("{GREEN}Microphone -> {device}{RESET}");
        Ok(())
    }

    fn monitor(&mut self, args: &[&str]) -> CommandResult {
        let engine = self.engine()?;
        let picked = choose_device(args, "Monitor / headphones", DeviceDirection::Output, false, is_non_virtual_device)?;
        let Some(device) = picked else { return Ok(()) };
        engine
            .switch_monitor_device(&device)
            .map_err(|e| format!("Failed to switch monitor device: {e}"))?;
        println!("{GREEN}Monitor -> {device}{RESET}");
        Ok(())
    }

    // --- Channels ---

    fn start(&mut self, args: &[&str]) -> CommandResult {
        if args.is_empty() {
            return Err("Usage: start <slot> [device]. To start the engine, use 'engine start'.".to_string());
        }
        let (index, _) = self.slot(args)?;
        if index == 0 {
            return Err("Slot 0 is the microphone. Use 'mic' to change it.".to_string());
        }
        let prompt = format!("Device to capture on slot {index}");
        let picked = choose_device(&args[1..], &prompt, DeviceDirection::Output, false, |name| !is_cable_device(name))?;
        let Some(device) = picked else { return Ok(()) };
        check_capture_device(&device)?;
        self.engine()?
            .start_channel(index, &device)
            .map_err(|e| format!("Failed to start slot {index}: {e}"))?;
        println!("{GREEN}Slot {index} -> {device}{RESET}");
        Ok(())
    }

    fn stop(&mut self, args: &[&str]) -> CommandResult {
        if args.is_empty() {
            return Err("Usage: stop <slot>. To stop the engine, use 'engine stop'.".to_string());
        }
        let (index, _) = self.slot(args)?;
        self.engine()?
            .stop_channel(index, true)
            .map_err(|e| format!("Failed to stop slot {index}: {e}"))?;
        println!("Slot {index} stopped.");
        Ok(())
    }

    fn name(&mut self, args: &[&str]) -> CommandResult {
        let (index, slot) = self.slot(args)?;
        let name = args[1..].join(" ");
        if name.is_empty() {
            return Err("Usage: name <slot> <name>".to_string());
        }
        *slot.strip.name.lock().unwrap_or_else(|e| e.into_inner()) = Arc::from(name.as_str());
        println!("Slot {index} name -> {name}");
        Ok(())
    }

    fn vol(&mut self, args: &[&str]) -> CommandResult {
        let (index, slot) = self.slot(args)?;
        let value = args.get(1).ok_or("Usage: vol <slot> <0-2>")?;
        let volume = args::number("Volume", value, 0.0, 2.0)?;
        slot.strip.set_volume(volume);
        println!("Slot {index} volume -> {volume:.2}");
        Ok(())
    }

    fn pan(&mut self, args: &[&str]) -> CommandResult {
        let (index, slot) = self.slot(args)?;
        let value = args.get(1).ok_or("Usage: pan <slot> <-1 to 1>")?;
        let pan = args::number("Pan", value, -1.0, 1.0)?;
        slot.strip.set_pan(pan);
        println!("Slot {index} pan -> {pan:+.2}");
        Ok(())
    }

    fn mute(&mut self, args: &[&str]) -> CommandResult {
        let (index, slot) = self.slot(args)?;
        let muted = args::switch(args.get(1).copied(), slot.strip.muted.load(Ordering::Relaxed))?;
        slot.strip.set_muted(muted);
        println!("Slot {index} mute -> {}", on_off(muted));
        Ok(())
    }

    fn enable(&mut self, args: &[&str]) -> CommandResult {
        let (index, slot) = self.slot(args)?;
        let enabled = args::switch(args.get(1).copied(), slot.strip.is_enabled())?;
        slot.strip.set_enabled(enabled);
        println!("Slot {index} enabled -> {}", on_off(enabled));
        Ok(())
    }

    fn route(&mut self, args: &[&str]) -> CommandResult {
        let (index, slot) = self.slot(args)?;
        let strip = &slot.strip;
        let target = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
        let value = args.get(2).copied();
        let on = match target.as_str() {
            "master" => {
                let on = args::switch(value, strip.send_to_master.load(Ordering::Relaxed))?;
                strip.set_send_to_master(on);
                on
            }
            "monitor" => {
                let on = args::switch(value, strip.send_to_monitor.load(Ordering::Relaxed))?;
                strip.set_send_to_monitor(on);
                on
            }
            _ => return Err("Usage: route <slot> <master|monitor> [on|off]".to_string()),
        };
        println!("Slot {index} to {target} -> {}", on_off(on));
        Ok(())
    }

    fn bus_volume(&mut self, command: &str, args: &[&str]) -> CommandResult {
        let engine = self.engine()?;
        let value = args.first().ok_or_else(|| format!("Usage: {command} <0-2>"))?;
        let volume = args::number("Volume", value, 0.0, 2.0)?;
        let (label, bus) = if command == "master-vol" {
            ("Master", &engine.master_volume)
        } else {
            ("Monitor", &engine.monitor_volume)
        };
        bus.store(volume, Ordering::Relaxed);
        println!("{label} volume -> {volume:.2}");
        Ok(())
    }

    // --- Effects ---

    fn fx(&mut self, args: &[&str]) -> CommandResult {
        if args.first().is_some_and(|a| a.eq_ignore_ascii_case("help")) {
            print_effects_help();
            return Ok(());
        }
        if args.is_empty() {
            return Err("Usage: fx <slot> <list|add|set|remove|clear>. See 'fx help'.".to_string());
        }

        let (index, slot) = self.slot(args)?;
        let strip = &slot.strip;
        // The effect at the number given in args[2], with its current settings.
        let effect_at = |usage: &str| -> Result<(usize, &'static fx::Effect, Vec<f32>), String> {
            let number = args.get(2).ok_or_else(|| format!("Usage: {usage}"))?;
            let configs = strip.effect_configs();
            let position = number
                .parse::<usize>()
                .ok()
                .filter(|n| *n < configs.len())
                .ok_or_else(|| format!("Slot {index} has no effect '{number}'. Run 'fx {index} list' to see the numbers."))?;
            let (effect, values) = fx::from_config(&configs[position]);
            Ok((position, effect, values))
        };

        match args.get(1).map(|s| s.to_lowercase()).as_deref() {
            None | Some("list") => {
                let configs = strip.effect_configs();
                if configs.is_empty() {
                    println!("Slot {index} has no effects.");
                }
                for (i, config) in configs.iter().enumerate() {
                    let (effect, values) = fx::from_config(config);
                    println!("  [{i}] {}", effect.describe(&values));
                }
            }
            Some("add") => {
                let name = args.get(2).ok_or("Usage: fx <slot> add <effect> [settings]. See 'fx help'.")?;
                let effect = fx::find(name)
                    .ok_or_else(|| format!("Unknown effect '{name}'. See 'fx help' for the list."))?;
                let mut values = effect.defaults();
                effect.apply_args(&mut values, &args[3..])?;
                // The strip rebuilds it for the device's sample rate.
                strip.add_boxed_effect(effect.config(&values).into_effect());
                println!(
                    "{GREEN}Slot {index} + [{}] {}{RESET}",
                    strip.effect_count() - 1,
                    effect.describe(&values)
                );
            }
            Some("set") => {
                let (position, effect, mut values) = effect_at("fx <slot> set <number> [settings]")?;
                if args.len() == 3 {
                    println!("  [{position}] {}", effect.describe(&values));
                    println!("  {DIM}{}{RESET}", effect.usage());
                    return Ok(());
                }
                effect.apply_args(&mut values, &args[3..])?;
                strip.set_effect_config(position, &effect.config(&values));
                println!("{GREEN}Slot {index} [{position}] {}{RESET}", effect.describe(&values));
            }
            Some("remove") => {
                let (position, effect, _) = effect_at("fx <slot> remove <number>")?;
                strip.remove_effect(position);
                println!("Slot {index} - {}", effect.name);
            }
            Some("clear") => {
                strip.clear_effects();
                println!("Slot {index} effects cleared.");
            }
            Some(other) => {
                return Err(format!("Unknown fx action '{other}'. Use list, add, set, remove or clear."));
            }
        }
        Ok(())
    }

    // --- Presets ---

    fn save(&mut self, args: &[&str]) -> CommandResult {
        if args.is_empty() {
            return Err("Usage: save <name>".to_string());
        }
        let engine = self.engine()?;
        let (name, path) = config_file_path_for_name(&args.join(" ")).map_err(|e| e.to_string())?;
        let mut config = engine.to_config(name.as_str());

        // Channel colors are only known to the GUI, so keep the ones already saved.
        if let Ok(previous) = load_config(&path) {
            for (channel, old) in config.channels.iter_mut().zip(previous.channels) {
                channel.color = old.color;
            }
        }
        save_config(&path, &config).map_err(|e| format!("Failed to save preset: {e}"))?;
        println!("{GREEN}Saved preset '{name}' to {}{RESET}", path.display());
        Ok(())
    }

    fn load(&mut self, args: &[&str]) -> CommandResult {
        if args.is_empty() {
            return Err("Usage: load <name>. Run 'presets' to see what is saved.".to_string());
        }
        let (name, path) = existing_preset(args)?;
        let config = load_config(&path).map_err(|e| format!("Failed to read preset '{name}': {e}"))?;
        // Only replace the running engine once the new one works.
        let engine = AudioEngine::start_from_config(&config)
            .map_err(|e| format!("Failed to apply preset '{name}': {e}"))?;
        self.stop_engine();
        self.engine = Some(engine);
        println!("{GREEN}Loaded preset '{name}'.{RESET}");
        Ok(())
    }
}

/// File behind the preset named in `args`, if there is one.
fn existing_preset(args: &[&str]) -> Result<(String, std::path::PathBuf), String> {
    let (name, path) = config_file_path_for_name(&args.join(" ")).map_err(|e| e.to_string())?;
    if !path.is_file() {
        return Err(format!("There is no preset '{name}'. Run 'presets' to see what is saved."));
    }
    Ok((name, path))
}

fn presets(args: &[&str]) -> CommandResult {
    match args.first().map(|s| s.to_lowercase()).as_deref() {
        None | Some("list") => {
            let saved = list_saved_configs().map_err(|e| format!("Failed to list presets: {e}"))?;
            if saved.is_empty() {
                println!("No saved presets. Use 'save <name>' to create one.");
            }
            for preset in saved {
                // The file name is what load and delete expect.
                let name = preset.file_name.trim_end_matches(".json");
                println!("  {BOLD}{name}{RESET}  {DIM}{} channels{RESET}", preset.channel_count);
            }
        }
        Some("delete") if args.len() > 1 => {
            let (name, path) = existing_preset(&args[1..])?;
            let sure = confirm(&format!("Delete preset '{name}'?")).map_err(|e| e.to_string())?;
            if !sure {
                println!("Kept '{name}'.");
                return Ok(());
            }
            delete_config(&path).map_err(|e| format!("Failed to delete preset: {e}"))?;
            println!("Deleted preset '{name}'.");
        }
        _ => return Err("Usage: presets [list], or presets delete <name>".to_string()),
    }
    Ok(())
}
