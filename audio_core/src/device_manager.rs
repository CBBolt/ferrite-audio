//! Enabling / disabling the VB-Audio virtual drivers (VB-Cable, Voicemeeter) and
//! checking whether they are installed and usable.
//!
//! Windows exposes each VB-Audio product as one driver device (class `MEDIA`,
//! e.g. `ROOT\MEDIA\0000` "VB-Audio Virtual Cable") with many audio endpoints
//! (class `AudioEndpoint`, e.g. "CABLE Input") created underneath it. Only the
//! driver devices are toggled here: their endpoints appear and disappear with them.
//! Toggling endpoints individually races against the parent and can leave
//! endpoints stuck disabled.

use cpal::traits::{DeviceTrait, HostTrait};
use serde::Deserialize;
use std::fmt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Win32_PnPEntity.ConfigManagerErrorCode for a working device.
const CM_OK: i32 = 0;
/// Win32 ERROR_CANCELLED: returned when the UAC prompt is declined.
const EXIT_UAC_CANCELLED: i32 = 1223;

/// Why enabling or disabling the virtual drivers did not fully succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceOpError {
    /// The administrator (UAC) prompt was declined.
    Cancelled,
    /// No VB-Audio driver devices are installed.
    NotInstalled,
    /// Windows could not stop a driver that was in use; the disable completes after a restart.
    RebootRequired,
    /// Drivers are enabled but their audio endpoints did not show up in time.
    EndpointsMissing,
    /// Anything else, with detail from the elevated script.
    Failed(String),
}

impl fmt::Display for DeviceOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => write!(f, "Administrator permission was declined."),
            Self::NotInstalled => write!(f, "VB-Cable / Voicemeeter drivers are not installed."),
            Self::RebootRequired => write!(
                f,
                "A virtual device was still in use, so Windows will finish disabling it after the next restart."
            ),
            Self::EndpointsMissing => write!(
                f,
                "Drivers were enabled, but Windows has not created their audio devices yet. Try checking again in a few seconds."
            ),
            Self::Failed(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for DeviceOpError {}

/// One VB-Audio driver device as reported by Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualDriver {
    pub name: String,
    pub instance_id: String,
    /// Windows device problem code (0 = working, 22 = disabled).
    pub problem_code: i32,
}

impl VirtualDriver {
    pub fn is_enabled(&self) -> bool {
        self.problem_code == CM_OK
    }
}

/// Overall state of the VB-Audio drivers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtualDriverState {
    /// No VB-Audio drivers are installed: enabling can't help, the user must install them.
    NotInstalled,
    /// Installed, but every driver is disabled (or otherwise not working).
    Disabled,
    /// Some drivers are working and some are not.
    PartiallyEnabled,
    /// Every installed driver is working.
    Enabled,
    /// The state could not be queried (e.g. PowerShell unavailable).
    Unknown,
}

impl VirtualDriverState {
    pub fn from_drivers(drivers: &[VirtualDriver]) -> Self {
        let working = drivers.iter().filter(|d| d.is_enabled()).count();
        match (drivers.len(), working) {
            (0, _) => Self::NotInstalled,
            (_, 0) => Self::Disabled,
            (n, w) if w == n => Self::Enabled,
            _ => Self::PartiallyEnabled,
        }
    }
}

pub struct DeviceOpTask {
    state: Arc<Mutex<Option<Result<(), String>>>>,
    running: bool,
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
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Starts `set_voicemeeter_devices_enabled(enable)` on a background thread if not already running.
    ///
    /// When enabling, `wait_after_enable` is the **maximum** time to wait for the
    /// audio endpoints to appear; the task finishes as soon as they do.
    pub fn start(&mut self, enable: bool, wait_after_enable: Duration) {
        if self.running {
            return;
        }

        let state_slot = Arc::clone(&self.state);
        *state_slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.running = true;

        thread::spawn(move || {
            let res = set_voicemeeter_devices_enabled(enable)
                .map_err(|e| e.to_string())
                .and_then(|()| {
                    let endpoints_ready = !enable
                        || wait_after_enable.is_zero()
                        || wait_for_virtual_drivers(wait_after_enable);
                    if endpoints_ready {
                        Ok(())
                    } else {
                        Err(DeviceOpError::EndpointsMissing.to_string())
                    }
                });

            *state_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        });
    }

    /// Polls whether the background task has completed without blocking the UI thread.
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        if !self.running {
            return None;
        }

        let completed = self.state.lock().unwrap_or_else(|e| e.into_inner()).take();
        if completed.is_some() {
            self.running = false;
        }
        completed
    }
}

// ---------------------------------------------------------------------------
// PowerShell scripts
// ---------------------------------------------------------------------------

/// Lists VB-Audio driver devices. Shared by the read-only query and the elevated script.
const PS_GET_DRIVERS: &str = r#"
function Get-VbDrivers {
    @(Get-PnpDevice -Class MEDIA -PresentOnly -ErrorAction SilentlyContinue |
        Where-Object { $_.FriendlyName -like '*VB-Audio*' -or $_.Manufacturer -like '*VB-Audio*' })
}
function ConvertTo-VbInfo($list) {
    @($list | ForEach-Object {
        [pscustomobject]@{ name = $_.FriendlyName; instance_id = $_.InstanceId; code = [int]$_.ConfigManagerErrorCode }
    })
}
"#;

/// Non-elevated: prints the driver list as JSON.
const PS_QUERY: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
ConvertTo-Json -Compress -InputObject (ConvertTo-VbInfo (Get-VbDrivers))
"#;

/// Elevated: toggles the drivers and writes a JSON result to `$resultPath`.
/// `__ACTION__` and `__RESULT_PATH__` are substituted before running.
const PS_ELEVATED: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$action = '__ACTION__'
$resultPath = '__RESULT_PATH__'
$log = New-Object System.Collections.Generic.List[string]

function Finish([string]$outcome, [int]$code) {
    $result = [pscustomobject]@{ outcome = $outcome; devices = (ConvertTo-VbInfo (Get-VbDrivers)); log = @($log) }
    ConvertTo-Json -Compress -Depth 4 -InputObject $result | Set-Content -LiteralPath $resultPath -Encoding UTF8
    exit $code
}
function Set-Drivers([object[]]$list, [bool]$on) {
    $failed = $false
    foreach ($d in $list) {
        try {
            if ($on) { Enable-PnpDevice -InstanceId $d.InstanceId -Confirm:$false }
            else { Disable-PnpDevice -InstanceId $d.InstanceId -Confirm:$false }
            $log.Add("$action $($d.FriendlyName): done")
        } catch {
            $log.Add("$action $($d.FriendlyName) failed: $($_.Exception.Message)")
            $failed = $true
        }
    }
    $failed
}

try {
    $drivers = Get-VbDrivers
    if ($drivers.Count -eq 0) { Finish 'not_installed' 2 }

    if ($action -eq 'enable') {
        $null = Set-Drivers @($drivers | Where-Object { [int]$_.ConfigManagerErrorCode -ne 0 }) $true

        $deadline = (Get-Date).AddSeconds(10)
        while (@(Get-VbDrivers | Where-Object { [int]$_.ConfigManagerErrorCode -ne 0 }).Count -gt 0 -and (Get-Date) -lt $deadline) {
            Start-Sleep -Milliseconds 250
        }

        # Earlier versions disabled the endpoints individually. Those stay disabled even
        # after the driver is back, so re-enable any that reappear disabled.
        for ($i = 0; $i -lt 4; $i++) {
            Start-Sleep -Milliseconds 750
            $stale = @(Get-PnpDevice -Class AudioEndpoint -PresentOnly -ErrorAction SilentlyContinue |
                Where-Object { $_.FriendlyName -like '*VB-Audio*' -and [int]$_.ConfigManagerErrorCode -eq 22 })
            if ($stale.Count -eq 0) { break }
            foreach ($e in $stale) {
                try { Enable-PnpDevice -InstanceId $e.InstanceId -Confirm:$false; $log.Add("Re-enabled endpoint $($e.FriendlyName)") }
                catch { $log.Add("Re-enable endpoint $($e.FriendlyName) failed: $($_.Exception.Message)") }
            }
        }

        if (@(Get-VbDrivers | Where-Object { [int]$_.ConfigManagerErrorCode -ne 0 }).Count -gt 0) { Finish 'failed' 3 }
        Finish 'ok' 0
    }

    # Disable: Voicemeeter and the Windows audio service hold the drivers open. Release
    # them first so Windows stops the drivers now instead of deferring to a reboot.
    Get-Process -Name 'voicemeeter*' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    $threw = $false
    try {
        Stop-Service -Name audiosrv -Force -ErrorAction SilentlyContinue
        $threw = Set-Drivers $drivers $false
        $pending = @(Get-VbDrivers | Where-Object { [int]$_.ConfigManagerErrorCode -ne 22 })
        if ($pending.Count -gt 0) {
            $log.Add('Retrying with AudioEndpointBuilder stopped')
            Stop-Service -Name AudioEndpointBuilder -Force -ErrorAction SilentlyContinue
            $threw = Set-Drivers $pending $false
        }
    } finally {
        Start-Service -Name AudioEndpointBuilder -ErrorAction SilentlyContinue
        Start-Service -Name audiosrv -ErrorAction SilentlyContinue
    }

    if (@(Get-VbDrivers | Where-Object { [int]$_.ConfigManagerErrorCode -ne 22 }).Count -eq 0) { Finish 'ok' 0 }
    if ($threw) { Finish 'failed' 3 }
    Finish 'reboot_required' 3010
} catch {
    $log.Add("Unexpected error: $($_.Exception.Message)")
    Finish 'failed' 3
}
"#;

#[derive(Deserialize)]
struct RawDriver {
    name: Option<String>,
    instance_id: String,
    code: i32,
}

impl From<RawDriver> for VirtualDriver {
    fn from(raw: RawDriver) -> Self {
        Self {
            name: raw.name.unwrap_or_else(|| raw.instance_id.clone()),
            instance_id: raw.instance_id,
            problem_code: raw.code,
        }
    }
}

#[derive(Deserialize)]
struct ElevatedResult {
    outcome: String,
    #[serde(default)]
    log: Vec<String>,
}

/// Encodes a script for `powershell -EncodedCommand` (base64 of UTF-16LE).
/// This avoids every quoting/escaping problem of passing scripts on a command line.
fn encode_ps_command(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Runs PowerShell with no console window. `mode` is `-EncodedCommand` or `-Command`.
fn powershell(mode: &str, script: &str) -> Command {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        mode,
        script,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Drops comments, blank lines and indentation to keep encoded command lines short.
fn compact_script(script: &str) -> String {
    script
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn elevated_script(enable: bool, result_path: &str) -> String {
    let action = if enable { "enable" } else { "disable" };
    let body = PS_ELEVATED
        .replace("__ACTION__", action)
        .replace("__RESULT_PATH__", &result_path.replace('\'', "''"));
    compact_script(&format!("{PS_GET_DRIVERS}\n{body}"))
}

/// Wrapper run without elevation: launches the elevated script via UAC and returns its exit code.
fn launcher_script(elevated_encoded: &str) -> String {
    format!(
        "try {{ $p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -Wait -PassThru \
         -ArgumentList '-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{elevated_encoded}'; \
         exit $p.ExitCode }} catch {{ exit {EXIT_UAC_CANCELLED} }}"
    )
}

fn unique_result_path() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!("ferrite-devices-{}-{nanos}.json", std::process::id()))
}

/// Lists installed VB-Audio driver devices and their state. Does not need administrator rights.
pub fn query_virtual_drivers() -> Result<Vec<VirtualDriver>, String> {
    let script = format!("{PS_GET_DRIVERS}\n{PS_QUERY}");
    let output = powershell("-EncodedCommand", &encode_ps_command(&script))
        .output()
        .map_err(|e| format!("Could not run PowerShell: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let raw: Vec<RawDriver> = serde_json::from_str(text.trim().trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Unexpected device query output: {e}"))?;
    Ok(raw.into_iter().map(VirtualDriver::from).collect())
}

/// Summarises the VB-Audio driver state. Does not need administrator rights.
pub fn virtual_driver_state() -> VirtualDriverState {
    query_virtual_drivers()
        .map(|drivers| VirtualDriverState::from_drivers(&drivers))
        .unwrap_or(VirtualDriverState::Unknown)
}

/// Enables or disables the VB-Audio driver devices (VB-Cable, Voicemeeter) globally.
///
/// Triggers a single UAC prompt. Returns an error (a boxed [`DeviceOpError`]) when the
/// prompt is declined, nothing is installed, a disable has to wait for a reboot, or the
/// operation fails. Only the driver devices are toggled; their endpoints follow.
pub fn set_voicemeeter_devices_enabled(enable: bool) -> Result<(), Box<dyn std::error::Error>> {
    let result_path = unique_result_path();
    let elevated = encode_ps_command(&elevated_script(enable, &result_path.to_string_lossy()));
    // The launcher holds only plain text and base64, so it can be passed as-is.
    let status = powershell("-Command", &launcher_script(&elevated)).status()?;
    let result_text = std::fs::read_to_string(&result_path).ok();
    let _ = std::fs::remove_file(&result_path);

    let Some(text) = result_text else {
        return Err(Box::new(match status.code() {
            Some(EXIT_UAC_CANCELLED) => DeviceOpError::Cancelled,
            code => DeviceOpError::Failed(format!(
                "The device script did not report a result (exit code {}).",
                code.map_or_else(|| "unknown".to_string(), |c| c.to_string())
            )),
        }));
    };

    let result: ElevatedResult = serde_json::from_str(text.trim().trim_start_matches('\u{feff}'))
        .map_err(|e| DeviceOpError::Failed(format!("Unexpected device script output: {e}")))?;

    match result.outcome.as_str() {
        "ok" => Ok(()),
        "not_installed" => Err(Box::new(DeviceOpError::NotInstalled)),
        "reboot_required" => Err(Box::new(DeviceOpError::RebootRequired)),
        _ => {
            let detail = result
                .log
                .iter()
                .filter(|l| l.contains("failed") || l.contains("error"))
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            let action = if enable { "enable" } else { "disable" };
            Err(Box::new(DeviceOpError::Failed(if detail.is_empty() {
                format!("Could not {action} the virtual audio drivers.")
            } else {
                format!("Could not {action} the virtual audio drivers: {detail}")
            })))
        }
    }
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

/// Polls [`verify_virtual_drivers`] until the endpoints appear or `timeout` passes.
pub fn wait_for_virtual_drivers(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if verify_virtual_drivers() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_vectors() {
        // "Hi" in UTF-16LE = 48 00 69 00
        assert_eq!(encode_ps_command("Hi"), "SABpAA==");
        assert_eq!(encode_ps_command("a"), "YQA=");
        assert_eq!(encode_ps_command(""), "");
    }

    #[test]
    fn elevated_command_fits_windows_limits() {
        let path = r"C:\Users\Some O'Name\AppData\Local\Temp\ferrite-devices-1234-5678901234.json";
        let elevated = encode_ps_command(&elevated_script(false, path));
        let launcher = launcher_script(&elevated);
        // CreateProcess command lines are limited to 32767 characters; stay well clear.
        assert!(launcher.len() < 16_000, "launcher is {} chars", launcher.len());
        assert!(elevated_script(true, path).contains("Some O''Name"));
    }

    /// Syntax-checks a script with PowerShell's parser without executing it.
    fn assert_parses(script: &str) {
        let checker = format!(
            "$src = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('{}')); \
             $errs = $null; $null = [System.Management.Automation.Language.Parser]::ParseInput($src, [ref]$null, [ref]$errs); \
             if ($errs.Count) {{ $errs | ForEach-Object {{ [Console]::Error.WriteLine($_.ToString()) }}; exit 1 }}",
            encode_ps_command(script)
        );
        let out = powershell("-Command", &checker).output().expect("run powershell");
        assert!(out.status.success(), "parse errors:\n{}", String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn scripts_are_valid_powershell() {
        assert_parses(&elevated_script(true, r"C:\tmp\r.json"));
        assert_parses(&elevated_script(false, r"C:\tmp\it's.json"));
        assert_parses(&format!("{PS_GET_DRIVERS}\n{PS_QUERY}"));
        assert_parses(&launcher_script("QUJD"));
    }

    /// Read-only; depends on the machine, so run explicitly with `--ignored`.
    #[test]
    #[ignore]
    fn live_query() {
        let drivers = query_virtual_drivers().expect("query");
        println!("{drivers:#?} => {:?}", VirtualDriverState::from_drivers(&drivers));
    }

    #[test]
    fn state_summary() {
        let d = |code| VirtualDriver { name: "x".into(), instance_id: "id".into(), problem_code: code };
        assert_eq!(VirtualDriverState::from_drivers(&[]), VirtualDriverState::NotInstalled);
        assert_eq!(VirtualDriverState::from_drivers(&[d(22), d(22)]), VirtualDriverState::Disabled);
        assert_eq!(VirtualDriverState::from_drivers(&[d(0), d(22)]), VirtualDriverState::PartiallyEnabled);
        assert_eq!(VirtualDriverState::from_drivers(&[d(0), d(0)]), VirtualDriverState::Enabled);
    }
}
