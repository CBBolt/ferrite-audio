use std::io::{self, Write};
use cpal::{
    self,
    traits::{DeviceTrait, HostTrait},
};
use inquire::{InquireError, Select};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use audio_core::{AudioEngine, MAX_AUX_CHANNELS, MIN_AUX_CHANNELS};
use crate::colors::*;

/// Reads one trimmed line. `None` means input has ended (Ctrl+Z or a finished pipe).
pub fn read_line(prompt: &str) -> io::Result<Option<String>> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut input = String::new();
    if io::stdin().read_line(&mut input)? == 0 {
        return Ok(None);
    }
    Ok(Some(input.trim().to_string()))
}

/// Yes / no question. Anything but "y" or "yes" is a no.
pub fn confirm(question: &str) -> io::Result<bool> {
    let answer = read_line(&format!("{question} (y/n): "))?.unwrap_or_default();
    Ok(["y", "yes"].iter().any(|yes| answer.eq_ignore_ascii_case(yes)))
}

pub enum DeviceDirection {
    Input,
    Output,
}

/// CABLE devices carry Ferrite's own output, so capturing one would feed back.
pub fn is_cable_device(dev_name: &str) -> bool {
    dev_name.trim_start().to_lowercase().starts_with("cable")
}

pub fn is_non_virtual_device(dev_name: &str) -> bool {
    let name = dev_name.trim_start().to_lowercase();
    !name.starts_with("voicemeeter") && !name.starts_with("cable")
}

pub fn list_device_names<F>(direction: DeviceDirection, filter: Option<F>) -> Vec<String>
where
    F: Fn(&str) -> bool,
{
    let host = cpal::default_host();
    let devices_iter = match direction {
        DeviceDirection::Input => host.input_devices(),
        DeviceDirection::Output => host.output_devices(),
    };

    let Ok(devices) = devices_iter else {
        return Vec::new();
    };

    let mut names = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(ref pred) = filter {
                if !pred(trimmed) {
                    continue;
                }
            }
            if !names.iter().any(|existing| existing == trimmed) {
                names.push(trimmed.to_string());
            }
        }
    }

    names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    names
}

const NO_DEVICE: &str = "[None]";

/// Lets the user pick a device. `Ok(None)` means they cancelled (Esc).
/// With `allow_none`, choosing "[None]" returns an empty name.
pub fn select_device_interactive<F>(
    prompt_label: &str,
    direction: DeviceDirection,
    allow_none: bool,
    filter: Option<F>,
) -> io::Result<Option<String>>
where
    F: Fn(&str) -> bool,
{
    let mut options = list_device_names(direction, filter);
    if allow_none {
        options.push(NO_DEVICE.to_string());
    }
    if options.is_empty() {
        println!("{YELLOW}No matching devices found.{RESET}");
        return Ok(None);
    }

    match Select::new(prompt_label, options.clone()).prompt() {
        Ok(choice) if choice == NO_DEVICE => Ok(Some(String::new())),
        Ok(choice) => Ok(Some(choice)),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => Ok(None),
        // No interactive menu available (e.g. redirected input): type a name instead.
        Err(_) => {
            println!("{prompt_label}:");
            for option in &options {
                println!("  {option}");
            }
            let typed = read_line("Device name: ")?.filter(|name| !name.is_empty());
            Ok(typed.map(|name| if name == NO_DEVICE { String::new() } else { name }))
        }
    }
}

/// Lets the user pick how many aux channels to create. `Ok(None)` means cancelled.
pub fn select_aux_channel_count() -> io::Result<Option<usize>> {
    let options: Vec<String> = (MIN_AUX_CHANNELS..=MAX_AUX_CHANNELS)
        .map(|n| match n {
            0 => "0 (microphone only)".to_string(),
            1 => "1 aux channel".to_string(),
            _ => format!("{n} aux channels"),
        })
        .collect();
    let prompt = format!("Number of aux channels ({MIN_AUX_CHANNELS}-{MAX_AUX_CHANNELS})");

    match Select::new(&prompt, options).raw_prompt() {
        Ok(choice) => Ok(Some(MIN_AUX_CHANNELS + choice.index)),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => Ok(None),
        Err(_) => {
            let typed = read_line(&format!("{prompt}: "))?;
            let count = typed.and_then(|s| s.parse().ok());
            if !count.is_some_and(|n| (MIN_AUX_CHANNELS..=MAX_AUX_CHANNELS).contains(&n)) {
                println!("{RED}Enter a number from {MIN_AUX_CHANNELS} to {MAX_AUX_CHANNELS}.{RESET}");
                return Ok(None);
            }
            Ok(count)
        }
    }
}

pub fn meter_bar(peak: f32, width: usize) -> String {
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

pub fn sample_slot_peak(slot: &audio_core::ChannelSlot) -> f32 {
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

pub fn run_live_meters(engine: &AudioEngine, interval_ms: u64) -> io::Result<()> {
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
            print!("\x1b[{channel_count}A");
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
            println!("\r\x1b[2K  [{i}] {label:<24} {}", meter_bar(peak, 24));
        }
        io::stdout().flush()?;
        thread::sleep(Duration::from_millis(interval_ms));
    }

    println!();
    Ok(())
}
