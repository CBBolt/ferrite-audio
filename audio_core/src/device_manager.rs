//! Enabling / disabling the VB-Audio virtual devices (VB-Cable, Voicemeeter) and
//! checking that **both** products are installed and usable.
//!
//! Windows exposes each VB-Audio product as a driver device (class `MEDIA`,
//! e.g. `ROOT\MEDIA\0000` "VB-Audio Virtual Cable") with audio endpoints under it
//! (e.g. "CABLE Input"). Endpoints are tracked in two independent layers:
//!
//! * the **Windows audio device list** (MMDevices), which is what apps and Sound
//!   settings use: `DeviceState` 1 = active, 2 = disabled/hidden, 4 = not present; and
//! * **Plug and Play** (`SWD\MMDEVAPI\...` devices).
//!
//! Disabling endpoints through Plug and Play does *not* hide them from Windows
//! audio, and turning off the drivers is vetoed by any process holding them (the
//! audio service, `audiodg.exe`, vendor tools such as the Realtek Audio Console),
//! which defers the change to the next reboot. So:
//!
//! * **Disable** (declutter) hides each endpoint exactly like "Disable" in Sound
//!   settings (`IPolicyConfig::SetEndpointVisibility`). The drivers stay loaded.
//! * **Enable** turns on any driver that is off (also cancelling a deferred,
//!   pending-reboot disable), repairs endpoints disabled through Plug and Play by
//!   older versions, un-hides hidden endpoints, and verifies each product.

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

/// Why enabling or disabling the virtual devices did not fully succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceOpError {
    /// The administrator (UAC) prompt was declined.
    Cancelled,
    /// No VB-Audio driver devices are installed.
    NotInstalled,
    /// The operation ran, but Windows has not exposed the audio devices yet.
    EndpointsMissing,
    /// Anything else, with per-device detail from the elevated script.
    Failed(String),
}

impl fmt::Display for DeviceOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => write!(f, "Administrator permission was declined."),
            Self::NotInstalled => write!(f, "VB-Cable / Voicemeeter drivers are not installed."),
            Self::EndpointsMissing => write!(
                f,
                "Devices were enabled, but Windows has not made them available yet. Try checking again in a few seconds."
            ),
            Self::Failed(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for DeviceOpError {}

/// The two VB-Audio products the app depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VirtualProduct {
    /// Provides "CABLE Input" / "CABLE Output": the app's master output.
    VbCable,
    /// Provides the "Voicemeeter Input"-style devices used to capture app audio on aux channels.
    Voicemeeter,
}

impl VirtualProduct {
    pub const ALL: [Self; 2] = [Self::VbCable, Self::Voicemeeter];

    pub fn name(self) -> &'static str {
        match self {
            Self::VbCable => "VB-Cable",
            Self::Voicemeeter => "Voicemeeter",
        }
    }

    /// Classifies a VB-Audio driver by its Windows friendly name.
    fn from_driver_name(name: &str) -> Option<Self> {
        let lower = name.to_lowercase();
        if lower.contains("voicemeeter") {
            Some(Self::Voicemeeter)
        } else if lower.contains("virtual cable") {
            Some(Self::VbCable)
        } else {
            None
        }
    }

    /// Whether an output device name as reported by cpal belongs to this product.
    fn matches_output_name(self, name: &str) -> bool {
        let lower = name.to_lowercase();
        match self {
            Self::VbCable => lower.contains("cable input"),
            Self::Voicemeeter => lower.contains("voicemeeter"),
        }
    }
}

impl fmt::Display for VirtualProduct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One VB-Audio driver device and the state of its audio endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualDriver {
    pub name: String,
    pub instance_id: String,
    /// Windows device problem code (0 = working, 22 = disabled).
    pub problem_code: i32,
    /// Audio endpoints currently present for this driver.
    pub endpoints: u32,
    /// How many of those endpoints are disabled.
    pub disabled_endpoints: u32,
}

impl VirtualDriver {
    pub fn product(&self) -> Option<VirtualProduct> {
        VirtualProduct::from_driver_name(&self.name)
    }

    /// Driver running with at least one endpoint and none disabled.
    pub fn is_ready(&self) -> bool {
        self.problem_code == CM_OK && self.endpoints > 0 && self.disabled_endpoints == 0
    }
}

/// State of one product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductState {
    /// No driver for this product is installed; enabling can't help.
    NotInstalled,
    /// Installed, but its driver or audio devices are turned off.
    Disabled,
    /// Driver running and its audio devices are enabled.
    Ready,
    /// Could not be determined (e.g. PowerShell unavailable).
    Unknown,
}

/// Per-product state of VB-Cable and Voicemeeter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtualAudioStatus {
    pub vb_cable: ProductState,
    pub voicemeeter: ProductState,
}

impl VirtualAudioStatus {
    pub fn from_drivers(drivers: &[VirtualDriver]) -> Self {
        let state_of = |product| {
            let mut mine = drivers.iter().filter(|d| d.product() == Some(product)).peekable();
            if mine.peek().is_none() {
                ProductState::NotInstalled
            } else if mine.all(VirtualDriver::is_ready) {
                ProductState::Ready
            } else {
                ProductState::Disabled
            }
        };
        Self {
            vb_cable: state_of(VirtualProduct::VbCable),
            voicemeeter: state_of(VirtualProduct::Voicemeeter),
        }
    }

    pub fn unknown() -> Self {
        Self { vb_cable: ProductState::Unknown, voicemeeter: ProductState::Unknown }
    }

    pub fn get(&self, product: VirtualProduct) -> ProductState {
        match product {
            VirtualProduct::VbCable => self.vb_cable,
            VirtualProduct::Voicemeeter => self.voicemeeter,
        }
    }

    /// Both products installed and usable.
    pub fn all_ready(&self) -> bool {
        VirtualProduct::ALL.iter().all(|&p| self.get(p) == ProductState::Ready)
    }

    /// Products that are installed but turned off (or unknown): running enable can fix these.
    pub fn needs_enable(&self) -> Vec<VirtualProduct> {
        VirtualProduct::ALL
            .into_iter()
            .filter(|&p| matches!(self.get(p), ProductState::Disabled | ProductState::Unknown))
            .collect()
    }

    /// Products the user has to install.
    pub fn not_installed(&self) -> Vec<VirtualProduct> {
        VirtualProduct::ALL
            .into_iter()
            .filter(|&p| self.get(p) == ProductState::NotInstalled)
            .collect()
    }

    /// One human-readable line per product, e.g. "VB-Cable: ready".
    pub fn describe(&self) -> Vec<String> {
        VirtualProduct::ALL
            .into_iter()
            .map(|p| {
                let state = match self.get(p) {
                    ProductState::NotInstalled => "not installed",
                    ProductState::Disabled => "installed but disabled",
                    ProductState::Ready => "ready",
                    ProductState::Unknown => "unknown",
                };
                format!("{p}: {state}")
            })
            .collect()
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
    /// audio devices to become visible to the app; the task finishes as soon as they are.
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

/// Shared helpers: VB-Audio drivers, their endpoints in both layers, and a JSON-friendly status.
const PS_HELPERS: &str = r#"
function Get-VbDrivers {
    @(Get-PnpDevice -Class MEDIA -PresentOnly -ErrorAction SilentlyContinue |
        Where-Object { $_.FriendlyName -like '*VB-Audio*' -or $_.Manufacturer -like '*VB-Audio*' })
}
# Plug and Play endpoint devices, named "<endpoint> (<driver friendly name>)".
function Get-AllEndpoints {
    @(Get-PnpDevice -Class AudioEndpoint -PresentOnly -ErrorAction SilentlyContinue)
}
function Get-VbEndpoints($driver, $all) {
    $suffix = "($($driver.FriendlyName))"
    @($all | Where-Object { $_.FriendlyName -and $_.FriendlyName.EndsWith($suffix) })
}
# Windows audio device list (readable without admin). Property ...,6 of
# {b3f8fa53-0004-438e-9003-51a46e139bfc} is the owning driver's friendly name.
# DeviceState: low bits are the state (1 active, 2 disabled, 4 not present,
# 8 unplugged); 0x10000000 is set when the user disabled it (e.g. 0x10000001).
function Get-MmEndpoints {
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($flow in @(@('Render', '{0.0.0.00000000}.'), @('Capture', '{0.0.1.00000000}.'))) {
        $base = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\$($flow[0])"
        foreach ($key in @(Get-ChildItem $base -ErrorAction SilentlyContinue)) {
            $props = Get-ItemProperty (Join-Path $key.PSPath 'Properties') -ErrorAction SilentlyContinue
            if (-not $props) { continue }
            $raw = [int](Get-ItemProperty $key.PSPath -ErrorAction SilentlyContinue).DeviceState
            $base = $raw -band 0x0FFFFFFF
            $out.Add([pscustomobject]@{
                id = $flow[1] + $key.PSChildName
                driver = [string]$props.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6'
                name = [string]$props.'{a45c254e-df1c-4efd-8020-67d146a850e0},2'
                present = ($base -eq 1 -or $base -eq 2)
                hidden = (($raw -band 0x10000000) -ne 0 -or $base -eq 2)
            })
        }
    }
    $out
}
# Present audio endpoints (visible or hidden) belonging to a driver.
function Get-VbMm($driver, $mm) {
    @($mm | Where-Object { $_.driver -eq $driver.FriendlyName -and $_.present })
}
function Get-VbStatus {
    $mm = Get-MmEndpoints
    $pnp = Get-AllEndpoints
    @(Get-VbDrivers | ForEach-Object {
        $mine = Get-VbMm $_ $mm
        $pnpOff = @(Get-VbEndpoints $_ $pnp | Where-Object { [int]$_.ConfigManagerErrorCode -eq 22 })
        [pscustomobject]@{
            name = $_.FriendlyName
            instance_id = $_.InstanceId
            code = [int]$_.ConfigManagerErrorCode
            endpoints = $mine.Count
            disabled_endpoints = @($mine | Where-Object { $_.hidden }).Count + $pnpOff.Count
        }
    })
}
"#;

/// Elevated only: `SetEndpointVisibility`, the call Sound settings' "Disable" makes.
/// Only the vtable slot matters, so the 11 preceding IPolicyConfig methods are placeholders.
const PS_POLICY_CONFIG: &str = r#"
function Initialize-PolicyConfig {
if ('FerriteEndpoints' -as [type]) { return }
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
[Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPolicyConfig {
[PreserveSig] int M0(); [PreserveSig] int M1(); [PreserveSig] int M2(); [PreserveSig] int M3();
[PreserveSig] int M4(); [PreserveSig] int M5(); [PreserveSig] int M6(); [PreserveSig] int M7();
[PreserveSig] int M8(); [PreserveSig] int M9(); [PreserveSig] int M10();
[PreserveSig] int SetEndpointVisibility([MarshalAs(UnmanagedType.LPWStr)] string id, int visible);
}
[ComImport, Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9")] class CPolicyConfigClient {}
public static class FerriteEndpoints {
public static bool Available() { return new CPolicyConfigClient() is IPolicyConfig; }
public static int SetVisible(string id, bool visible) {
return ((IPolicyConfig)new CPolicyConfigClient()).SetEndpointVisibility(id, visible ? 1 : 0);
}
}
'@
}
function Set-Visible($ep, [bool]$visible) {
    $hr = [FerriteEndpoints]::SetVisible($ep.id, $visible)
    if ($hr -eq 0) { $log.Add("$action $($ep.name) ($($ep.driver))") }
    else { $log.Add(("problem: {0} ({1}): visibility change failed (0x{2:X8})" -f $ep.name, $ep.driver, $hr)) }
}
"#;

/// Non-elevated: prints the status as JSON.
const PS_QUERY: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
ConvertTo-Json -Compress -InputObject (Get-VbStatus)
"#;

/// Elevated: enables/disables and writes a JSON result to `$resultPath`.
/// `__ACTION__` and `__RESULT_PATH__` are substituted before running.
/// Log lines starting with `problem:` are surfaced to the user.
const PS_ELEVATED: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$action = '__ACTION__'
$resultPath = '__RESULT_PATH__'
$log = New-Object System.Collections.Generic.List[string]

function Finish([string]$outcome, [int]$code) {
    $result = [pscustomobject]@{ outcome = $outcome; devices = (Get-VbStatus); log = @($log) }
    ConvertTo-Json -Compress -Depth 4 -InputObject $result | Set-Content -LiteralPath $resultPath -Encoding UTF8
    exit $code
}
function Set-Device($device, [bool]$on) {
    try {
        if ($on) { Enable-PnpDevice -InstanceId $device.InstanceId -Confirm:$false }
        else { Disable-PnpDevice -InstanceId $device.InstanceId -Confirm:$false }
        $log.Add("$action $($device.FriendlyName)")
    } catch {
        $log.Add("problem: $($device.FriendlyName): $($_.Exception.Message)")
    }
}

try {
    if ((Get-VbDrivers).Count -eq 0) { Finish 'not_installed' 2 }
    Initialize-PolicyConfig

    if ($action -eq 'enable') {
        # Enabling a running driver is harmless and also cancels a disable that
        # Windows deferred to the next reboot.
        foreach ($d in Get-VbDrivers) { Set-Device $d $true }

        # Endpoints appear asynchronously and per driver. Keep repairing both layers
        # until every driver has endpoints and none are disabled or hidden.
        $deadline = (Get-Date).AddSeconds(15)
        do {
            Start-Sleep -Milliseconds 500
            $pending = New-Object System.Collections.Generic.List[string]
            $mm = Get-MmEndpoints
            $pnp = Get-AllEndpoints
            foreach ($d in Get-VbDrivers) {
                if ([int]$d.ConfigManagerErrorCode -ne 0) { $pending.Add("$($d.FriendlyName): driver is not running (code $([int]$d.ConfigManagerErrorCode))"); continue }
                $pnpOff = @(Get-VbEndpoints $d $pnp | Where-Object { [int]$_.ConfigManagerErrorCode -eq 22 })
                foreach ($e in $pnpOff) { Set-Device $e $true }
                $mine = Get-VbMm $d $mm
                $hidden = @($mine | Where-Object { $_.hidden })
                foreach ($e in $hidden) { Set-Visible $e $true }
                $off = $pnpOff.Count + $hidden.Count
                if ($mine.Count -eq 0) { $pending.Add("$($d.FriendlyName): Windows has not created its audio devices") }
                elseif ($off -gt 0) { $pending.Add("$($d.FriendlyName): $off audio device(s) still disabled") }
            }
        } while ($pending.Count -gt 0 -and (Get-Date) -lt $deadline)

        if ($pending.Count -gt 0) {
            foreach ($p in $pending) { $log.Add("problem: $p") }
            Finish 'failed' 3
        }
        Finish 'ok' 0
    }

    # Disable: hide every active endpoint of every running driver, exactly like
    # Sound settings. Drivers stay loaded, so nothing can veto this.
    $mm = Get-MmEndpoints
    foreach ($d in Get-VbDrivers) {
        if ([int]$d.ConfigManagerErrorCode -ne 0) { continue }
        foreach ($e in @(Get-VbMm $d $mm | Where-Object { -not $_.hidden })) { Set-Visible $e $false }
    }

    $failed = $false
    $deadline = (Get-Date).AddSeconds(5)
    do {
        Start-Sleep -Milliseconds 300
        $mm = Get-MmEndpoints
        $active = @(Get-VbDrivers | Where-Object { [int]$_.ConfigManagerErrorCode -eq 0 } |
            ForEach-Object { Get-VbMm $_ $mm } | Where-Object { -not $_.hidden })
    } while ($active.Count -gt 0 -and (Get-Date) -lt $deadline)
    foreach ($e in $active) { $log.Add("problem: $($e.name) ($($e.driver)): still active"); $failed = $true }
    if ($failed) { Finish 'failed' 3 }
    Finish 'ok' 0
} catch {
    $log.Add("problem: unexpected error: $($_.Exception.Message)")
    Finish 'failed' 3
}
"#;

#[derive(Deserialize)]
struct RawDriver {
    name: Option<String>,
    instance_id: String,
    code: i32,
    #[serde(default)]
    endpoints: u32,
    #[serde(default)]
    disabled_endpoints: u32,
}

impl From<RawDriver> for VirtualDriver {
    fn from(raw: RawDriver) -> Self {
        Self {
            name: raw.name.unwrap_or_else(|| raw.instance_id.clone()),
            instance_id: raw.instance_id,
            problem_code: raw.code,
            endpoints: raw.endpoints,
            disabled_endpoints: raw.disabled_endpoints,
        }
    }
}

#[derive(Deserialize)]
struct ElevatedResult {
    outcome: String,
    #[serde(default)]
    log: Vec<String>,
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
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

/// Encodes a script for `powershell -EncodedCommand` (base64 of UTF-16LE).
/// This avoids every quoting/escaping problem of passing scripts on a command line.
fn encode_ps_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

/// A `-Command` payload that decodes and runs `script`. Base64 of UTF-8 is about
/// half the size of `-EncodedCommand`, and contains no characters needing escapes.
fn bootstrap_command(script: &str) -> String {
    format!(
        "iex ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')))",
        base64(script.as_bytes())
    )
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
    compact_script(&format!("{PS_HELPERS}\n{PS_POLICY_CONFIG}\n{body}"))
}

/// Wrapper run without elevation: starts a second PowerShell running `command`
/// (via UAC when `elevate`) and returns its exit code. A declined UAC prompt
/// makes `Start-Process` throw, which maps to `EXIT_UAC_CANCELLED`.
fn launcher_script(command: &str, elevate: bool) -> String {
    let verb = if elevate { "-Verb RunAs " } else { "" };
    let command = command.replace('\'', "''");
    format!(
        "try {{ $p = Start-Process -FilePath 'powershell.exe' {verb}-WindowStyle Hidden -Wait -PassThru \
         -ArgumentList '-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-Command','{command}'; \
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

/// Lists installed VB-Audio drivers with their endpoint state. Does not need administrator rights.
pub fn query_virtual_drivers() -> Result<Vec<VirtualDriver>, String> {
    let script = compact_script(&format!("{PS_HELPERS}\n{PS_QUERY}"));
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

/// Per-product status of VB-Cable and Voicemeeter. Does not need administrator rights.
pub fn virtual_audio_status() -> VirtualAudioStatus {
    query_virtual_drivers()
        .map(|drivers| VirtualAudioStatus::from_drivers(&drivers))
        .unwrap_or_else(|_| VirtualAudioStatus::unknown())
}

/// Enables or disables the VB-Audio virtual devices (VB-Cable and Voicemeeter).
///
/// Triggers a single UAC prompt. Enabling turns on the drivers and every audio
/// device under them, and only succeeds once each driver has working devices.
/// Disabling hides the audio devices like Sound settings does; the drivers stay
/// loaded. Errors are boxed [`DeviceOpError`]s naming the device that failed.
pub fn set_voicemeeter_devices_enabled(enable: bool) -> Result<(), Box<dyn std::error::Error>> {
    let result_path = unique_result_path();
    let elevated = bootstrap_command(&elevated_script(enable, &result_path.to_string_lossy()));
    // The launcher holds only plain text and base64, so it can be passed as-is.
    let status = powershell("-Command", &launcher_script(&elevated, true)).status()?;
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
        _ => {
            let problems: Vec<&str> = result
                .log
                .iter()
                .filter_map(|l| l.strip_prefix("problem: "))
                .collect();
            let action = if enable { "enable" } else { "disable" };
            Err(Box::new(DeviceOpError::Failed(if problems.is_empty() {
                format!("Could not {action} the virtual audio devices.")
            } else {
                format!("Could not {action} the virtual audio devices: {}", problems.join("; "))
            })))
        }
    }
}

/// Which products currently have an output device visible to the audio engine.
fn visible_products() -> Vec<VirtualProduct> {
    let names: Vec<String> = cpal::default_host()
        .output_devices()
        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();

    VirtualProduct::ALL
        .into_iter()
        .filter(|p| names.iter().any(|n| p.matches_output_name(n)))
        .collect()
}

/// True when **both** VB-Cable ("CABLE Input") and Voicemeeter devices are available
/// to the audio engine. Fast (no PowerShell); use [`virtual_audio_status`] for detail.
pub fn verify_virtual_drivers() -> bool {
    visible_products().len() == VirtualProduct::ALL.len()
}

/// Waits until every **installed** product's devices are visible to the audio engine,
/// or `timeout` passes. Products that aren't installed are not waited for.
pub fn wait_for_virtual_drivers(timeout: Duration) -> bool {
    let installed: Vec<VirtualProduct> = match query_virtual_drivers() {
        Ok(drivers) => VirtualProduct::ALL
            .into_iter()
            .filter(|&p| drivers.iter().any(|d| d.product() == Some(p)))
            .collect(),
        Err(_) => VirtualProduct::ALL.to_vec(),
    };

    let deadline = Instant::now() + timeout;
    loop {
        let visible = visible_products();
        if installed.iter().all(|p| visible.contains(p)) {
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
        let launcher = launcher_script(&bootstrap_command(&elevated_script(false, path)), true);
        // CreateProcess command lines are limited to 32767 characters; stay well clear.
        assert!(launcher.len() < 12_000, "launcher is {} chars", launcher.len());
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
        assert_parses(&compact_script(&format!("{PS_HELPERS}\n{PS_QUERY}")));
        assert_parses(&launcher_script(&bootstrap_command("exit 0"), true));
    }

    /// Runs the real launch chain (launcher → second PowerShell → decoded script)
    /// without elevation: exit codes, quoting and non-ASCII paths must survive.
    #[test]
    fn launch_chain_round_trips() {
        let out_path = std::env::temp_dir().join(format!("ferrite test é'{}.txt", std::process::id()));
        let script = format!(
            "Set-Content -LiteralPath '{}' -Value 'ok é' -Encoding UTF8\nexit 7",
            out_path.to_string_lossy().replace('\'', "''")
        );
        let status = powershell("-Command", &launcher_script(&bootstrap_command(&script), false))
            .status()
            .expect("run launcher");
        let written = std::fs::read_to_string(&out_path).unwrap_or_default();
        let _ = std::fs::remove_file(&out_path);
        assert_eq!(status.code(), Some(7));
        assert_eq!(written.trim().trim_start_matches('\u{feff}'), "ok é");
    }

    /// Compiles the IPolicyConfig wrapper and checks Windows accepts the interface
    /// cast. Does not change any device.
    #[test]
    fn policy_config_interface_is_available() {
        let script = compact_script(&format!(
            "{PS_POLICY_CONFIG}\nInitialize-PolicyConfig\nInitialize-PolicyConfig\nif (-not [FerriteEndpoints]::Available()) {{ exit 1 }}"
        ));
        let out = powershell("-EncodedCommand", &encode_ps_command(&script)).output().expect("run powershell");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    /// Diagnostics: run the real elevated script (UAC prompt!) with a full
    /// transcript, then print exit code, result JSON and transcript. Run explicitly:
    /// `cargo test -p audio_core diag_elevated_enable -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn diag_elevated_enable() {
        run_elevated_diag(true);
    }

    /// See [`diag_elevated_enable`]; hides the VB devices.
    #[test]
    #[ignore]
    fn diag_elevated_disable() {
        run_elevated_diag(false);
    }

    fn run_elevated_diag(enable: bool) {
        let dir = std::env::temp_dir();
        let result_path = dir.join("ferrite-diag-result.json");
        let log_path = dir.join("ferrite-diag-transcript.txt");
        let _ = std::fs::remove_file(&result_path);
        let _ = std::fs::remove_file(&log_path);

        let esc = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
        // Diagnostic only: also record every PowerShell error with the line that raised it.
        let script = format!(
            "Start-Transcript -LiteralPath '{}' | Out-Null\n{}",
            esc(&log_path),
            elevated_script(enable, &result_path.to_string_lossy()).replace(
                "$result = [pscustomobject]@{ outcome",
                "$Error | ForEach-Object { $log.Add('err: ' + $_.ToString() + ' | ' + $_.InvocationInfo.Line.Trim()) }\n$result = [pscustomobject]@{ outcome",
            )
        );
        let status = powershell("-Command", &launcher_script(&bootstrap_command(&script), true))
            .status()
            .expect("run launcher");

        println!("=== exit code: {:?}", status.code());
        println!("=== result:\n{}", std::fs::read_to_string(&result_path).unwrap_or_else(|e| format!("<none: {e}>")));
        println!("=== transcript:\n{}", std::fs::read_to_string(&log_path).unwrap_or_else(|e| format!("<none: {e}>")));
    }

    /// Read-only; depends on the machine, so run explicitly with `--ignored`.
    #[test]
    #[ignore]
    fn live_query() {
        let drivers = query_virtual_drivers().expect("query");
        let status = VirtualAudioStatus::from_drivers(&drivers);
        println!("{drivers:#?}\n{status:?}\n{:?}\nvisible to engine: {:?}", status.describe(), visible_products());
    }

    fn driver(name: &str, code: i32, endpoints: u32, disabled: u32) -> VirtualDriver {
        VirtualDriver {
            name: name.into(),
            instance_id: "id".into(),
            problem_code: code,
            endpoints,
            disabled_endpoints: disabled,
        }
    }

    #[test]
    fn products_are_classified_by_driver_name() {
        assert_eq!(VirtualProduct::from_driver_name("VB-Audio Virtual Cable"), Some(VirtualProduct::VbCable));
        assert_eq!(VirtualProduct::from_driver_name("VB-Audio Voicemeeter VAIO"), Some(VirtualProduct::Voicemeeter));
        assert_eq!(VirtualProduct::from_driver_name("VB-Audio Voicemeeter AUX VAIO"), Some(VirtualProduct::Voicemeeter));
        assert_eq!(VirtualProduct::from_driver_name("VB-Audio Hi-Fi Cable"), None);
        assert!(VirtualProduct::VbCable.matches_output_name("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(!VirtualProduct::VbCable.matches_output_name("CABLE In 16ch (VB-Audio Virtual Cable)"));
        assert!(VirtualProduct::Voicemeeter.matches_output_name("Voicemeeter Input (VB-Audio Voicemeeter VAIO)"));
    }

    #[test]
    fn status_is_tracked_per_product() {
        // The mixed state observed in the field: cable driver off, Voicemeeter
        // driver on but every endpoint disabled.
        let mixed = VirtualAudioStatus::from_drivers(&[
            driver("VB-Audio Virtual Cable", 22, 0, 0),
            driver("VB-Audio Voicemeeter VAIO", 0, 16, 16),
        ]);
        assert_eq!(mixed.vb_cable, ProductState::Disabled);
        assert_eq!(mixed.voicemeeter, ProductState::Disabled);
        assert_eq!(mixed.needs_enable(), VirtualProduct::ALL.to_vec());
        assert!(!mixed.all_ready());

        let one_missing = VirtualAudioStatus::from_drivers(&[driver("VB-Audio Voicemeeter VAIO", 0, 16, 0)]);
        assert_eq!(one_missing.not_installed(), vec![VirtualProduct::VbCable]);
        assert!(one_missing.needs_enable().is_empty());
        assert!(!one_missing.all_ready());

        let ready = VirtualAudioStatus::from_drivers(&[
            driver("VB-Audio Virtual Cable", 0, 3, 0),
            driver("VB-Audio Voicemeeter VAIO", 0, 16, 0),
        ]);
        assert!(ready.all_ready());

        // A driver with only some endpoints disabled is not ready.
        let partial = VirtualAudioStatus::from_drivers(&[
            driver("VB-Audio Virtual Cable", 0, 3, 1),
            driver("VB-Audio Voicemeeter VAIO", 0, 16, 0),
        ]);
        assert_eq!(partial.vb_cable, ProductState::Disabled);
        assert_eq!(partial.voicemeeter, ProductState::Ready);

        assert_eq!(VirtualAudioStatus::from_drivers(&[]).not_installed(), VirtualProduct::ALL.to_vec());
    }
}
