use std::process::Command;

pub fn open_win11_volume_mixer() {
    let _ = Command::new("cmd")
        .args(["/c", "start", "ms-settings:apps-volume"])
        .spawn();
}