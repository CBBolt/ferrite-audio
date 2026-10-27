use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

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

// V1
//use std::process::Command;

// #[cfg(windows)]
// use std::os::windows::process::CommandExt;

// #[cfg(windows)]
// const CREATE_NO_WINDOW: u32 = 0x08000000;

// /// Enables or disables all Voicemeeter and VB-Cable PnP audio devices globally.
// /// Triggers a single UAC elevation prompt via PowerShell with a visible window.
// pub fn set_voicemeeter_devices_enabled(enable: bool) -> Result<(), Box<dyn std::error::Error>> {
//     let action = if enable { "Enable-PnpDevice" } else { "Disable-PnpDevice" };
//     let action_desc = if enable { "enabling" } else { "disabling" };

//     let inner_command = format!(
//         "Get-PnpDevice -Class 'Audio', 'AudioEndpoint', 'Media' | Where-Object {{ $_.FriendlyName -like '*Voicemeeter*' -or $_.FriendlyName -like '*VB-Audio*' }} | {} -Confirm:$false",
//         action
//     );

//     let escaped_inner = inner_command.replace('\'', "''");

//     // We pass -WindowStyle Hidden to PowerShell as an extra safety measure,
//     // and instruct Start-Process to stay hidden where possible.
//     let outer_command = format!(
//         "Start-Process powershell -ArgumentList '-WindowStyle Hidden', '-Command', '{}' -Verb RunAs -Wait",
//         escaped_inner
//     );

//     println!("Prompting for Administrator privileges to {} Voicemeeter PnP devices...", action_desc);

//     let mut cmd = Command::new("powershell");
//     cmd.args(&["-Command", &outer_command]);

//     // Apply the Windows-specific flag to hide the initial command window shell
//     #[cfg(windows)]
//     {
//         cmd.creation_flags(CREATE_NO_WINDOW);
//     }

//     let status = cmd.status()?;

//     if status.success() {
//         println!("Successfully completed operation.");
//     } else {
//         println!("Operation failed, or the UAC elevation prompt was cancelled.");
//     }

//     Ok(())
// }