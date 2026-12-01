use std::io::{self, Write};
use cpal::{
    self,
    traits::{DeviceTrait, HostTrait},
};
use inquire::Select;

use audio_core::{MIN_AUX_CHANNELS, MAX_AUX_CHANNELS};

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