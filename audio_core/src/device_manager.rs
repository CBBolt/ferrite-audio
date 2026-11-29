use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use std::process::Command;
use cpal::traits::{DeviceTrait, HostTrait};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceOpKind {
    Enable,
    Disable,
}

pub struct DeviceOpTask {
    state: Arc<Mutex<Option<Result<(), String>>>>,
    running: bool,
    kind: Option<DeviceOpKind>,
}

impl Default for DeviceOpTask {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceOpTask {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
            running: false,
            kind: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn kind(&self) -> Option<DeviceOpKind> {
        self.kind
    }

    /// Starts `set_voicemeeter_devices_enabled(enable)` on a background thread if not already running.
    pub fn start(&mut self, enable: bool, wait_after_enable: Duration) {
        if self.running {
            return;
        }

        let state_slot = Arc::clone(&self.state);
        *state_slot.lock().unwrap() = None;
        self.running = true;
        self.kind = Some(if enable {
            DeviceOpKind::Enable
        } else {
            DeviceOpKind::Disable
        });

        thread::spawn(move || {
            let res = set_voicemeeter_devices_enabled(enable)
                .map_err(|e| e.to_string())
                .map(|()| {
                    if enable && !wait_after_enable.is_zero() {
                        thread::sleep(wait_after_enable);
                    }
                });

            *state_slot.lock().unwrap() = Some(res);
        });
    }

    /// Polls whether the background task has completed without blocking the UI thread.
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        if !self.running {
            return None;
        }

        let completed = self.state.lock().unwrap().take();
        if completed.is_some() {
            self.running = false;
            self.kind = None;
        }
        completed
    }
}

/// Enables or disables all Voicemeeter and VB-Cable PnP audio devices globally.
/// Triggers a single UAC elevation prompt via PowerShell with a visible window.
pub fn set_voicemeeter_devices_enabled(enable: bool) -> Result<(), Box<dyn std::error::Error>> {
    let action_desc = if enable { "enabling" } else { "disabling" };

    // When disabling, we must first force-stop any running Voicemeeter background processes 
    // that hold exclusive handles on the audio endpoints, otherwise Windows blocks PnP disabling.
    let inner_command = if !enable {
        r#"
        Stop-Process -Name "voicemeeter", "voicemeeter8", "voicemeeterpro", "voicemeeterbanana", "voicemeeterpotato" -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
        Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object { $_.FriendlyName -like '*Voicemeeter*' -or $_.FriendlyName -like '*VB-Audio*' -or $_.FriendlyName -like '*CABLE*' -or $_.Description -like '*Voicemeeter*' } | Disable-PnpDevice -Confirm:$false -ErrorAction SilentlyContinue
        Restart-Service -Name "audiosrv" -Force -ErrorAction SilentlyContinue
        "#.to_string()
    } else {
        format!(
            "Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object {{ $_.FriendlyName -like '*Voicemeeter*' -or $_.FriendlyName -like '*VB-Audio*' -or $_.FriendlyName -like '*CABLE*' -or $_.Description -like '*Voicemeeter*' }} | Enable-PnpDevice -Confirm:$false -ErrorAction SilentlyContinue; Restart-Service -Name 'audiosrv' -Force -ErrorAction SilentlyContinue"
        )
    };

    let escaped_inner = inner_command.replace('\'', "''");

    let outer_command = format!(
        "Start-Process powershell -ArgumentList '-WindowStyle Hidden', '-Command', '{}' -Verb RunAs -Wait",
        escaped_inner
    );

    println!("Prompting for Administrator privileges to {} Voicemeeter PnP devices...", action_desc);

    let mut cmd = Command::new("powershell");
    cmd.args(&["-Command", &outer_command]);

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let status = cmd.status()?;

    if status.success() {
        println!("Successfully completed operation.");
    } else {
        println!("Operation failed, or the UAC elevation prompt was cancelled.");
    }

    Ok(())
}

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