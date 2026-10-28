use cpal::traits::{DeviceTrait, HostTrait};
use std::io::{self, Write};

/// Checks if virtual audio cables (like VB-Cable or Voicemeeter) are present on the system.
pub fn verify_virtual_drivers() -> bool {
    let host = cpal::default_host();
    let mut found = false;

    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            if let Ok(name) = dev.name() {
                let lower = name.to_lowercase();
                if lower.contains("cable input") || lower.contains("voicemeeter") {
                    found = true;
                    break;
                }
            }
        }
    }
    found
}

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