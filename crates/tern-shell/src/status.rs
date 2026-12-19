//! Bar status: battery from sysfs, volume from wpctl, Wi-Fi from NetworkManager.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub battery: Option<(u8, bool)>, // percent, charging or full
    pub volume: Option<(u8, bool)>,  // percent, muted
    pub wifi: crate::network::Wifi,
}

pub async fn read() -> Status {
    let (volume, wifi) = tokio::join!(volume(), crate::network::read());
    Status { battery: battery(), volume, wifi }
}

fn battery() -> Option<(u8, bool)> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for e in dir.flatten() {
        let p = e.path();
        let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        let cap: u8 = std::fs::read_to_string(p.join("capacity")).ok()?.trim().parse().ok()?;
        let st = std::fs::read_to_string(p.join("status")).unwrap_or_default();
        // the charger's own "online" flips the moment it's plugged in; the battery's status can
        // take a few seconds to follow
        let plugged = tern_common::power::has_battery() && !tern_common::power::on_battery() && mains_present() || matches!(st.trim(), "Charging" | "Full" | "Not charging");
        return Some((cap, plugged));
    }
    None
}

/// There is a charger to ask (else only the battery's status says whether it's plugged in).
fn mains_present() -> bool {
    std::fs::read_dir("/sys/class/power_supply")
        .map(|d| d.flatten().any(|e| std::fs::read_to_string(e.path().join("type")).is_ok_and(|t| t.trim() == "Mains")))
        .unwrap_or(false)
}

/// The default output's volume and mute, alone (quicker than a whole `read`).
pub async fn volume() -> Option<(u8, bool)> {
    let out = tokio::process::Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .await
        .ok()?;
    // "Volume: 0.40" or "Volume: 0.40 [MUTED]"
    let s = String::from_utf8_lossy(&out.stdout);
    let v: f32 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some(((v * 100.0).round() as u8, s.contains("MUTED")))
}
