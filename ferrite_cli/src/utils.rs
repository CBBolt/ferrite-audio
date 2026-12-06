use std::io::{self, Write};
use cpal::{
    self,
    traits::{DeviceTrait, HostTrait},
};
use inquire::Select;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use audio_core::{AudioEngine, MIN_AUX_CHANNELS, MAX_AUX_CHANNELS};
use crate::colors::*;

/// Helper to prompt the user for input with a default fallback option.
pub fn prompt_user(prompt: &str, default: &str) -> io::Result<String> {
    print!("{} [Default: '{}']: ", prompt, default);
    io::stdout().flush()?;
    
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let trimmed = input.trim();
    
    if trimmed.is_empty() {
        Ok(default.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub enum DeviceDirection {
    Input,
    Output,
}

pub fn is_non_virtual_device(dev_name: &str) -> bool {
    let name = dev_name.trim_start().to_lowercase();
    !name.starts_with("voicemeeter") && !name.starts_with("cable")
}

fn list_device_names<F>(direction: DeviceDirection, filter: Option<F>) -> Vec<String>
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

pub fn select_device_interactive<F>(
    prompt_label: &str,
    direction: DeviceDirection,
    allow_none: bool,
    fallback_default: &str,
    filter: Option<F>,
) -> Result<String, Box<dyn std::error::Error>>
where
    F: Fn(&str) -> bool,
{
    let mut options = list_device_names(direction, filter);

    if options.is_empty() {
        return Ok(prompt_user(prompt_label, fallback_default)?);
    }

    if allow_none {
        options.push("[None / Leave Unassigned]".to_string());
    }

    match Select::new(prompt_label, options).prompt() {
        Ok(choice) if allow_none && choice == "[None / Leave Unassigned]" => Ok(String::new()),
        Ok(choice) => Ok(choice),
        Err(_) => Ok(prompt_user(prompt_label, fallback_default)?),
    }
}

pub fn select_aux_channel_count(default_count: usize) -> Result<usize, Box<dyn std::error::Error>> {
    let clamped_default = default_count.min(MIN_AUX_CHANNELS);
    let options: Vec<String> = (MIN_AUX_CHANNELS..=MAX_AUX_CHANNELS)
        .map(|n| {
            if n == 0 {
                "0 (Main Mic only, no aux slots)".to_string()
            } else if n == 1 {
                "1 auxiliary channel".to_string()
            } else {
                format!("{n} auxiliary channels")
            }
        })
        .collect();

    let starting_cursor = clamped_default;

    let prompt = format!(
        "Select number of auxiliary channels ({}-{})",
        MIN_AUX_CHANNELS, MAX_AUX_CHANNELS
    );

    match Select::new(&prompt, options)
        .with_starting_cursor(starting_cursor)
        .prompt()
    {
        Ok(choice) => {
            let count = choice
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(clamped_default);
            Ok(count.min(6))
        }
        Err(_) => {
            let raw = prompt_user(
                &prompt,
                &clamped_default.to_string(),
            )?;
            let parsed = raw.trim().parse::<usize>().unwrap_or(clamped_default);
            Ok(parsed.min(MIN_AUX_CHANNELS))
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
            println!("\r\x1b[2K  [{i}] {label:<50} {}", meter_bar(peak, 24));
        }
        io::stdout().flush()?;
        thread::sleep(Duration::from_millis(interval_ms));
    }

    println!();
    Ok(())
}