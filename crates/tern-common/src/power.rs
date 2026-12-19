//! Power management settings, shared by tern-settings (the Power page) and tern-shell (which acts
//! on them): idle timeouts on AC and on battery, what suspending does, the battery charge limit,
//! the low battery level and power profiles. Stored in `~/.config/tern/power.toml`; until that
//! exists they are read from DankMaterialShell's settings, when there are some, so a DMS user
//! keeps what they had.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What "suspend" does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SuspendBehavior {
    Suspend,
    Hibernate,
    SuspendThenHibernate,
}

impl SuspendBehavior {
    pub const ALL: [SuspendBehavior; 3] = [SuspendBehavior::Suspend, SuspendBehavior::Hibernate, SuspendBehavior::SuspendThenHibernate];

    pub fn name(self) -> &'static str {
        match self {
            SuspendBehavior::Suspend => "Suspend",
            SuspendBehavior::Hibernate => "Hibernate",
            SuspendBehavior::SuspendThenHibernate => "Suspend, then hibernate",
        }
    }

    /// The `systemctl` verb.
    pub fn verb(self) -> &'static str {
        match self {
            SuspendBehavior::Suspend => "suspend",
            SuspendBehavior::Hibernate => "hibernate",
            SuspendBehavior::SuspendThenHibernate => "suspend-then-hibernate",
        }
    }
}

/// Idle timeouts for one power source, in seconds; 0 is never.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Idle {
    pub lock: u32,
    pub monitors_off: u32,
    /// Turn the displays off this long after the screen locks.
    pub monitors_off_after_lock: u32,
    pub suspend: u32,
    pub suspend_behavior: SuspendBehavior,
}

impl Default for Idle {
    fn default() -> Idle {
        // DMS's defaults
        Idle { lock: 300, monitors_off: 300, monitors_off_after_lock: 30, suspend: 1200, suspend_behavior: SuspendBehavior::Suspend }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Power {
    pub ac: Idle,
    pub battery: Idle,
    pub lock_before_suspend: bool,
    /// Stop charging at this percent (100: no limit). Applied to the hardware from the Power page.
    pub charge_limit: u8,
    /// Battery level counted as low (red in the bar, and when the power saver starts).
    pub low_threshold: u8,
    /// Switch to the power-saver profile when the battery gets low.
    pub auto_power_saver: bool,
    /// Power profile to switch to on AC and on battery ("" leaves it alone).
    pub ac_profile: String,
    pub battery_profile: String,
    /// Screen brightness to set on AC and on battery, in percent (0 leaves it alone): when
    /// tern-shell starts, and when the power source changes.
    pub ac_brightness: u8,
    pub battery_brightness: u8,
}

impl Default for Power {
    fn default() -> Power {
        Power {
            ac: Idle::default(),
            battery: Idle { lock: 180, monitors_off: 120, suspend: 600, ..Idle::default() },
            lock_before_suspend: true,
            charge_limit: 100,
            low_threshold: 15,
            auto_power_saver: false,
            ac_profile: String::new(),
            battery_profile: String::new(),
            ac_brightness: 0,
            battery_brightness: 0,
        }
    }
}

/// The timeouts offered (DMS's), in seconds.
pub const TIMEOUTS: [u32; 15] = [0, 15, 30, 60, 120, 180, 300, 600, 900, 1200, 1800, 3600, 5400, 7200, 10800];

/// "Never", "30 seconds", "5 minutes", "1 hour 30 minutes"…
pub fn timeout_name(secs: u32) -> String {
    let plural = |n: u32, unit: &str| if n == 1 { format!("1 {unit}") } else { format!("{n} {unit}s") };
    match secs {
        0 => "Never".into(),
        s if s < 60 => plural(s, "second"),
        s if s < 3600 => plural(s / 60, "minute"),
        s if s % 3600 == 0 => plural(s / 3600, "hour"),
        s => format!("{} {}", plural(s / 3600, "hour"), plural(s % 3600 / 60, "minute")),
    }
}

/// power-profiles-daemon's names, as DMS numbers them (0, 1, 2).
pub const PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];

pub fn path() -> PathBuf {
    crate::config_dir().join("power.toml")
}

fn dms_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| crate::home().join(".config")).join("DankMaterialShell/settings.json")
}

impl Power {
    /// The saved settings, else DMS's, else the defaults.
    pub fn load() -> Power {
        if let Ok(t) = std::fs::read_to_string(path()) {
            return toml::from_str(&t).unwrap_or_default();
        }
        std::fs::read_to_string(dms_path()).ok().map(|t| Power::from_dms(&t)).unwrap_or_default()
    }

    /// Whether these came from the saved file (false: DMS's or the defaults).
    pub fn saved() -> bool {
        path().exists()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(crate::config_dir())?;
        std::fs::write(path(), format!("# Tern Settings' Power page; tern-shell acts on these.\n{text}"))
    }

    pub fn modified() -> Option<std::time::SystemTime> {
        std::fs::metadata(path()).and_then(|m| m.modified()).ok()
    }

    /// The screen brightness for the power source, when one is set.
    pub fn brightness(&self, on_battery: bool) -> Option<u8> {
        Some(if on_battery { self.battery_brightness } else { self.ac_brightness }).filter(|b| *b > 0).map(|b| b.min(100))
    }

    /// The timeouts for the power source in use.
    pub fn idle(&self, on_battery: bool) -> &Idle {
        if on_battery { &self.battery } else { &self.ac }
    }

    /// Read DMS's settings.json (flat keys like `acLockTimeout`). Missing keys keep the defaults.
    pub fn from_dms(json: &str) -> Power {
        let mut p = Power::default();
        let num = |k: &str| json_number(json, k);
        let flag = |k: &str| json_bool(json, k);
        let behavior = |n: Option<f64>| match n.map(|n| n as u32) {
            Some(1) => Some(SuspendBehavior::Hibernate),
            Some(2) => Some(SuspendBehavior::SuspendThenHibernate),
            Some(0) => Some(SuspendBehavior::Suspend),
            _ => None,
        };
        for (prefix, idle) in [("ac", &mut p.ac), ("battery", &mut p.battery)] {
            let n = |s: &str| num(&format!("{prefix}{s}")).map(|v| v.max(0.0) as u32);
            idle.lock = n("LockTimeout").unwrap_or(idle.lock);
            idle.monitors_off = n("MonitorTimeout").unwrap_or(idle.monitors_off);
            idle.monitors_off_after_lock = n("PostLockMonitorTimeout").unwrap_or(idle.monitors_off_after_lock);
            idle.suspend = n("SuspendTimeout").unwrap_or(idle.suspend);
            idle.suspend_behavior = behavior(num(&format!("{prefix}SuspendBehavior"))).unwrap_or(idle.suspend_behavior);
        }
        p.lock_before_suspend = flag("lockBeforeSuspend").unwrap_or(p.lock_before_suspend);
        p.charge_limit = num("batteryChargeLimit").map_or(p.charge_limit, |v| v.clamp(50.0, 100.0) as u8);
        p.low_threshold = num("batteryLowThreshold").map_or(p.low_threshold, |v| v.clamp(5.0, 40.0) as u8);
        p.auto_power_saver = flag("batteryAutoPowerSaver").unwrap_or(p.auto_power_saver);
        let profile = |k: &str| {
            json_string(json, k).map(|s| s.parse::<usize>().ok().and_then(|i| PROFILES.get(i)).map_or(String::new(), |p| p.to_string()))
        };
        p.ac_profile = profile("acProfileName").unwrap_or_default();
        p.battery_profile = profile("batteryProfileName").unwrap_or_default();
        p
    }
}

/// The raw text after `"key":` in a flat JSON object (enough for DMS's top-level settings).
fn json_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
    Some(rest)
}

fn json_number(json: &str, key: &str) -> Option<f64> {
    let v = json_value(json, key)?;
    let end = v.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(v.len());
    v[..end].parse().ok()
}

fn json_bool(json: &str, key: &str) -> Option<bool> {
    let v = json_value(json, key)?;
    if v.starts_with("true") {
        Some(true)
    } else if v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_string(json: &str, key: &str) -> Option<String> {
    let v = json_value(json, key)?.strip_prefix('"')?;
    Some(v[..v.find('"')?].to_string())
}

/// The battery's charge limit file, when the kernel offers one.
pub fn charge_limit_file() -> Option<PathBuf> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let mut bats: Vec<PathBuf> = dir.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("BAT"))).collect();
    bats.sort();
    bats.into_iter().map(|b| b.join("charge_control_end_threshold")).find(|f| f.exists())
}

/// The charge limit the hardware has now.
pub fn hardware_charge_limit() -> Option<u8> {
    std::fs::read_to_string(charge_limit_file()?).ok()?.trim().parse().ok()
}

/// Is there a battery?
pub fn has_battery() -> bool {
    std::fs::read_dir("/sys/class/power_supply")
        .map(|d| d.flatten().any(|e| std::fs::read_to_string(e.path().join("type")).is_ok_and(|t| t.trim() == "Battery")))
        .unwrap_or(false)
}

/// On battery power (no AC adapter online)? False without a battery.
pub fn on_battery() -> bool {
    let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") else { return false };
    let mut any_mains = false;
    for e in dir.flatten() {
        let kind = std::fs::read_to_string(e.path().join("type")).unwrap_or_default();
        if kind.trim() == "Mains" {
            any_mains = true;
            if std::fs::read_to_string(e.path().join("online")).is_ok_and(|o| o.trim() == "1") {
                return false;
            }
        }
    }
    any_mains && has_battery()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dms_settings() {
        let json = r#"{ "acMonitorTimeout": 300, "acLockTimeout": 600, "acSuspendTimeout": 1200, "acSuspendBehavior": 2,
            "acProfileName": "1", "acPostLockMonitorTimeout": 30, "batteryProfileName": "0", "batteryChargeLimit": 90,
            "batteryLowThreshold": 15, "batteryAutoPowerSaver": true, "lockBeforeSuspend": true, "batteryLockTimeout": 120 }"#;
        let p = Power::from_dms(json);
        assert_eq!(p.ac.lock, 600);
        assert_eq!(p.ac.monitors_off, 300);
        assert_eq!(p.ac.suspend_behavior, SuspendBehavior::SuspendThenHibernate);
        assert_eq!(p.battery.lock, 120);
        assert_eq!(p.charge_limit, 90);
        assert!(p.auto_power_saver && p.lock_before_suspend);
        assert_eq!(p.ac_profile, "balanced");
        assert_eq!(p.battery_profile, "power-saver");
    }

    #[test]
    fn brightness_per_source_or_left_alone() {
        let p = Power { ac_brightness: 90, battery_brightness: 0, ..Power::default() };
        assert_eq!(p.brightness(false), Some(90));
        assert_eq!(p.brightness(true), None);
        assert_eq!(Power::default().brightness(false), None);
    }

    #[test]
    fn round_trips_and_names() {
        let p = Power { charge_limit: 80, ..Power::default() };
        let back: Power = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        assert_eq!(timeout_name(0), "Never");
        assert_eq!(timeout_name(30), "30 seconds");
        assert_eq!(timeout_name(60), "1 minute");
        assert_eq!(timeout_name(5400), "1 hour 30 minutes");
        assert_eq!(timeout_name(7200), "2 hours");
    }
}
