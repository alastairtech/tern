//! Battery details from UPower and power profiles from the power-profiles D-Bus service
//! (power-profiles-daemon or tuned-ppd), for the battery menu; with Tern's own Dynamic profile
//! next to them when tern-powerd is running, and what it's doing, for the side panel's graph.

use std::collections::VecDeque;

use tern_common::powerd;
use tokio::process::Command;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Battery {
    /// Real charge in percent.
    pub percent: f32,
    /// UPower's state: "charging", "discharging", "fully-charged", "pending-charge", ...
    pub state: String,
    /// Seconds until empty or full, when UPower knows.
    pub time_to_empty: Option<u64>,
    pub time_to_full: Option<u64>,
    /// Watts going in or out.
    pub rate: Option<f32>,
    /// Watt-hours now, when full, and when new.
    pub energy: Option<f32>,
    pub energy_full: Option<f32>,
    pub energy_full_design: Option<f32>,
    /// Full capacity as a share of design capacity, in percent.
    pub health: Option<f32>,
    pub temperature: Option<f32>,
    /// Charge limit in percent, when one is set.
    pub charge_limit: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    pub active: String,
    pub available: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Power {
    pub battery: Option<Battery>,
    pub profiles: Option<Profiles>,
}

const PP_DEST: &str = "org.freedesktop.UPower.PowerProfiles";
const PP_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

pub async fn read() -> Power {
    let (battery, profiles) = tokio::join!(battery(), profiles());
    Power { battery, profiles }
}

async fn output(prog: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(prog).args(args).kill_on_drop(true).output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn battery() -> Option<Battery> {
    let devices = output("upower", &["-e"]).await?;
    let path = devices.lines().find(|l| l.contains("/battery_"))?.trim().to_string();
    Some(parse_upower(&output("upower", &["-i", &path]).await?))
}

/// Parse `upower -i` for one battery.
pub fn parse_upower(text: &str) -> Battery {
    let mut b = Battery::default();
    let num = |v: &str| v.split_whitespace().next().and_then(|n| n.trim_end_matches('%').replace(',', ".").parse::<f32>().ok());
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "percentage" => b.percent = num(value).unwrap_or(0.0),
            "state" => b.state = value.to_string(),
            "time to empty" => b.time_to_empty = duration(value),
            "time to full" => b.time_to_full = duration(value),
            "energy-rate" => b.rate = num(value),
            "energy" => b.energy = num(value),
            "energy-full" => b.energy_full = num(value),
            "energy-full-design" => b.energy_full_design = num(value),
            "capacity" => b.health = num(value),
            "temperature" => b.temperature = num(value).filter(|t| *t > 0.0),
            "charge-end-threshold" => b.charge_limit = num(value).map(|v| v as u8).filter(|v| *v > 0 && *v < 100),
            _ => {}
        }
    }
    b
}

/// "2.1 hours", "45.3 minutes" or "30 seconds" to seconds.
fn duration(v: &str) -> Option<u64> {
    let mut it = v.split_whitespace();
    let n: f32 = it.next()?.replace(',', ".").parse().ok()?;
    let unit = it.next()?;
    let secs = if unit.starts_with("hour") {
        n * 3600.0
    } else if unit.starts_with("minute") {
        n * 60.0
    } else if unit.starts_with("day") {
        n * 86400.0
    } else {
        n
    };
    Some(secs.round() as u64)
}

/// "2 h 6 min", "45 min".
pub fn format_duration(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600 + 30) / 60);
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

async fn profiles() -> Option<Profiles> {
    let ppd = output("busctl", &["--system", "get-property", PP_DEST, PP_PATH, PP_DEST, "ActiveProfile"]).await.and_then(|s| parse_string(&s));
    let mut available = match &ppd {
        Some(_) => parse_profiles(&output("busctl", &["--system", "get-property", PP_DEST, PP_PATH, PP_DEST, "Profiles"]).await.unwrap_or_default()),
        None => Vec::new(),
    };
    let dynamic = tokio::task::spawn_blocking(tern_common::powerd::status).await.ok().flatten();
    if dynamic.is_some() {
        available.push(powerd::PROFILE.to_string());
    }
    if available.is_empty() {
        return None;
    }
    let active = if dynamic.as_ref().is_some_and(|d| d.on) { powerd::PROFILE.to_string() } else { ppd.unwrap_or_default() };
    Some(Profiles { active, available })
}

/// `s "balanced"` to `balanced`.
fn parse_string(s: &str) -> Option<String> {
    let start = s.find('"')? + 1;
    let end = s[start..].find('"')? + start;
    Some(s[start..end].to_string())
}

/// The `"Profile" s "name"` entries of busctl's `aa{sv}` output, in order.
fn parse_profiles(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("\"Profile\" s \"") {
        rest = &rest[i + "\"Profile\" s \"".len()..];
        if let Some(end) = rest.find('"') {
            out.push(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    out
}

/// Switch the power profile. Returns an error message to show if it failed. Dynamic is
/// tern-powerd's; choosing any other turns it off first (which puts the CPU back as the profile
/// before it had it), then asks power-profiles-daemon.
pub async fn set_profile(name: String) -> Result<(), String> {
    if name == powerd::PROFILE {
        return tokio::task::spawn_blocking(|| powerd::set_dynamic(true)).await.map_err(|e| e.to_string())?;
    }
    if powerd::available() {
        tokio::task::spawn_blocking(|| powerd::set_dynamic(false)).await.map_err(|e| e.to_string())??;
    }
    let out = Command::new("busctl")
        .args(["--system", "set-property", PP_DEST, PP_PATH, PP_DEST, "ActiveProfile", "s", &name])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// What tern-powerd is doing and its recent history, for the side panel's graph, oldest first.
#[derive(Default)]
pub struct Dynamic {
    pub status: powerd::Status,
    /// The level (0 Idle to 4 Max, None while off), work in GHz and watts, a point each.
    pub levels: Vec<Option<u8>>,
    pub work: VecDeque<f32>,
    pub watts: VecDeque<f32>,
    pub cache: iced::widget::canvas::Cache,
}

impl Dynamic {
    pub fn set(&mut self, status: powerd::Status, points: Vec<powerd::Point>) {
        self.status = status;
        self.levels = points.iter().map(|p| p.level).collect();
        self.work = points.iter().map(|p| p.work).collect();
        // a missing reading keeps the line where it was
        let mut last = 0.0;
        self.watts = points
            .iter()
            .map(|p| {
                last = p.watts.unwrap_or(last);
                last
            })
            .collect();
        self.cache.clear();
    }
}

/// tern-powerd's status and history, when it's running.
pub async fn read_dynamic() -> Option<(powerd::Status, Vec<powerd::Point>)> {
    tokio::task::spawn_blocking(|| {
        if !powerd::available() {
            return None;
        }
        Some((powerd::status()?, powerd::history().unwrap_or_default()))
    })
    .await
    .ok()
    .flatten()
}

/// A profile's name for people.
pub fn profile_label(name: &str) -> &str {
    match name {
        "power-saver" => "Battery saver",
        "balanced" => "Balanced",
        "performance" => "Performance",
        "dynamic" => "Dynamic",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_upower() {
        let b = parse_upower(
            "    state:               discharging\n    energy:              20.115 Wh\n    energy-full:         30.9037 Wh\n    energy-full-design:  41.0063 Wh\n    energy-rate:         9.43875 W\n    time to empty:       2.1 hours\n    percentage:          65%\n    temperature:         30.3 degrees C\n    capacity:            75.3635%\n    charge-end-threshold:          90%\n",
        );
        assert_eq!(b.state, "discharging");
        assert_eq!(b.percent, 65.0);
        assert_eq!(b.time_to_empty, Some(7560));
        assert_eq!(b.energy_full, Some(30.9037));
        assert_eq!(b.health, Some(75.3635));
        assert_eq!(b.temperature, Some(30.3));
        assert_eq!(b.charge_limit, Some(90));
        assert_eq!(format_duration(7560), "2 h 6 min");
        assert_eq!(format_duration(45 * 60), "45 min");
    }

    #[test]
    fn parses_profiles() {
        let s = r#"aa{sv} 3 2 "Profile" s "power-saver" "Driver" s "tuned" 2 "Profile" s "balanced" "Driver" s "tuned" 2 "Profile" s "performance" "Driver" s "tuned""#;
        assert_eq!(parse_profiles(s), ["power-saver", "balanced", "performance"]);
        assert_eq!(parse_string("s \"power-saver\"\n").as_deref(), Some("power-saver"));
    }
}
