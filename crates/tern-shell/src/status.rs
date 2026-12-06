//! Bar status: battery from sysfs, volume from wpctl, Wi-Fi from NetworkManager.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub battery: Option<(u8, bool)>, // percent, charging or full
    pub volume: Option<(u8, bool)>,  // percent, muted
    /// The battery's charge limit in percent (`charge_control_end_threshold`), if it has one below 100.
    pub charge_limit: Option<u8>,
    pub wifi: crate::network::Wifi,
}

impl Status {
    /// Battery percent to show: with `scale`, relative to the charge limit, so a battery
    /// charged to its limit shows 100% (as DMS's "Scale to charge limit" does).
    pub fn battery_shown(&self, scale: bool) -> Option<(u8, bool)> {
        let (b, plugged) = self.battery?;
        Some(match self.charge_limit.filter(|_| scale) {
            Some(limit) => (((b as f32 / limit as f32) * 100.0).round().min(100.0) as u8, plugged),
            None => (b, plugged),
        })
    }
}

pub async fn read() -> Status {
    let (volume, wifi) = tokio::join!(volume(), crate::network::read());
    Status { battery: battery(), volume, charge_limit: charge_limit(), wifi }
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

fn charge_limit() -> Option<u8> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for e in dir.flatten() {
        let p = e.path();
        if std::fs::read_to_string(p.join("type")).unwrap_or_default().trim() != "Battery" {
            continue;
        }
        let v: u8 = std::fs::read_to_string(p.join("charge_control_end_threshold")).ok()?.trim().parse().ok()?;
        return (v > 0 && v < 100).then_some(v);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::Status;

    #[test]
    fn scales_to_limit() {
        let s = Status { battery: Some((68, false)), charge_limit: Some(90), ..Default::default() };
        assert_eq!(s.battery_shown(true), Some((76, false)));
        assert_eq!(s.battery_shown(false), Some((68, false)));
        let full = Status { battery: Some((92, true)), charge_limit: Some(90), ..Default::default() };
        assert_eq!(full.battery_shown(true), Some((100, true)));
        let none = Status { battery: Some((68, false)), ..Default::default() };
        assert_eq!(none.battery_shown(true), Some((68, false)));
    }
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
