//! Bluetooth through BlueZ's `bluetoothctl`: power, known devices, scanning, pairing and
//! connecting, for the overview's side panel.

use std::time::Duration;

use tokio::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// BlueZ's icon name, e.g. `audio-headset` or `input-mouse`.
    pub icon: String,
    /// Battery level, when the device reports one.
    pub battery: Option<u8>,
}

impl Device {
    /// What kind of thing it is, in a word.
    pub fn kind(&self) -> &'static str {
        let i = self.icon.as_str();
        if i.starts_with("audio-head") {
            "Headphones"
        } else if i.starts_with("audio") {
            "Speaker"
        } else if i == "input-mouse" {
            "Mouse"
        } else if i == "input-keyboard" {
            "Keyboard"
        } else if i == "input-gaming" {
            "Controller"
        } else if i.starts_with("input") {
            "Input"
        } else if i == "phone" {
            "Phone"
        } else if i == "computer" {
            "Computer"
        } else {
            "Device"
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bluetooth {
    /// No controller, or bluetoothctl missing.
    pub available: bool,
    pub powered: bool,
    /// Paired devices first (connected ones on top), then ones found nearby.
    pub devices: Vec<Device>,
}

async fn output(args: &[&str], secs: u64) -> Option<String> {
    let out = tokio::time::timeout(Duration::from_secs(secs), Command::new("bluetoothctl").args(args).kill_on_drop(true).output()).await.ok()?.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `Device AA:BB:… Name` lines.
fn parse_devices(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ').unwrap_or((rest, ""));
            Some((mac.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// A device's `bluetoothctl info`.
fn parse_info(mac: &str, name: &str, text: &str) -> Device {
    let get = |k: &str| text.lines().map(str::trim).find_map(|l| l.strip_prefix(k).map(|v| v.trim().to_string()));
    let yes = |k: &str| get(k).is_some_and(|v| v == "yes");
    Device {
        mac: mac.to_string(),
        name: get("Alias:").or_else(|| get("Name:")).unwrap_or_else(|| name.to_string()),
        paired: yes("Paired:"),
        connected: yes("Connected:"),
        icon: get("Icon:").unwrap_or_default(),
        // "Battery Percentage: 0x50 (80)"
        battery: get("Battery Percentage:").and_then(|v| v.rsplit_once('(').and_then(|(_, n)| n.trim_end_matches(')').parse().ok())),
    }
    .with_seen(text)
}

impl Device {
    /// Unpaired devices only count if they were seen lately (BlueZ reports a signal strength).
    fn with_seen(self, text: &str) -> Device {
        if self.paired || text.contains("RSSI:") { self } else { Device { name: String::new(), ..self } }
    }
}

/// An unnamed device's name is its address with dashes; those aren't worth listing.
fn has_real_name(d: &Device) -> bool {
    !d.name.is_empty() && d.name.replace('-', ":") != d.mac
}

pub async fn read() -> Bluetooth {
    let Some(show) = output(&["show"], 3).await.filter(|s| s.contains("Controller ")) else { return Bluetooth::default() };
    let powered = show.lines().any(|l| l.trim() == "Powered: yes");
    let mut devices = Vec::new();
    if powered {
        for (mac, name) in parse_devices(&output(&["devices"], 3).await.unwrap_or_default()) {
            let info = output(&["info", &mac], 3).await.unwrap_or_default();
            let d = parse_info(&mac, &name, &info);
            if d.paired || has_real_name(&d) {
                devices.push(d);
            }
        }
    } else {
        // still list the paired ones, so you can see what's there
        for (mac, name) in parse_devices(&output(&["devices", "Paired"], 3).await.unwrap_or_default()) {
            devices.push(Device { mac, name, paired: true, connected: false, icon: String::new(), battery: None });
        }
    }
    devices.sort_by(|a, b| (b.connected, b.paired).cmp(&(a.connected, a.paired)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Bluetooth { available: true, powered, devices }
}

/// What the bar shows: whether Bluetooth is on, and the connected device's name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quick {
    pub powered: bool,
    pub connected: Option<String>,
}

/// A cheap read for the bar (two bluetoothctl calls); `None` without Bluetooth.
pub async fn quick() -> Option<Quick> {
    let show = output(&["show"], 3).await.filter(|s| s.contains("Controller "))?;
    let powered = show.lines().any(|l| l.trim() == "Powered: yes");
    let connected = if powered { parse_devices(&output(&["devices", "Connected"], 3).await.unwrap_or_default()).into_iter().next().map(|(_, n)| n) } else { None };
    Some(Quick { powered, connected })
}

impl Bluetooth {
    pub fn quick(&self) -> Option<Quick> {
        self.available.then(|| Quick { powered: self.powered, connected: self.devices.iter().find(|d| d.connected).map(|d| d.name.clone()) })
    }
}

/// Look for nearby devices for a few seconds, then read everything.
pub async fn scan() -> Bluetooth {
    let _ = output(&["--timeout", "8", "scan", "on"], 12).await;
    read().await
}

#[derive(Debug, Clone)]
pub enum Cmd {
    Power(bool),
    Connect(String),
    Disconnect(String),
    /// Pair, trust (so it reconnects by itself) and connect a new device.
    Pair(String),
    Forget(String),
}

impl Cmd {
    pub fn busy_text(&self, name: &str) -> String {
        match self {
            Cmd::Power(true) => "Turning Bluetooth on…".into(),
            Cmd::Power(false) => "Turning Bluetooth off…".into(),
            Cmd::Connect(_) => format!("Connecting to {name}…"),
            Cmd::Disconnect(_) => format!("Disconnecting {name}…"),
            Cmd::Pair(_) => format!("Pairing with {name}…"),
            Cmd::Forget(_) => format!("Forgetting {name}…"),
        }
    }
}

/// One bluetoothctl command; its complaint (if any) as the error.
async fn step(args: &[&str], secs: u64) -> Result<(), String> {
    let out = tokio::time::timeout(Duration::from_secs(secs), Command::new("bluetoothctl").args(args).kill_on_drop(true).output())
        .await
        .map_err(|_| "It took too long; is the device on and nearby?".to_string())?
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let failed = text.lines().map(str::trim).find(|l| l.starts_with("Failed") || l.contains("not available") || l.starts_with("org.bluez.Error"));
    match (out.status.success(), failed) {
        (true, None) => Ok(()),
        (_, Some(l)) => Err(l.to_string()),
        (false, None) => Err(text.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("bluetoothctl refused").to_string()),
    }
}

pub async fn run(cmd: Cmd) -> Result<(), String> {
    match cmd {
        Cmd::Power(on) => {
            if on {
                // a soft-blocked adapter can't power on
                let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).output().await;
            }
            step(&["power", if on { "on" } else { "off" }], 5).await
        }
        Cmd::Connect(mac) => step(&["--timeout", "15", "connect", &mac], 20).await,
        Cmd::Disconnect(mac) => step(&["disconnect", &mac], 10).await,
        Cmd::Pair(mac) => {
            step(&["--timeout", "20", "pair", &mac], 25).await?;
            step(&["trust", &mac], 5).await?;
            step(&["--timeout", "15", "connect", &mac], 20).await
        }
        Cmd::Forget(mac) => step(&["remove", &mac], 5).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_devices_and_info() {
        assert_eq!(parse_devices("Device 38:18:4C:C7:86:47 WF-1000XM3\nController x\n"), [("38:18:4C:C7:86:47".to_string(), "WF-1000XM3".to_string())]);
        let info = "Device 38:18:4C:C7:86:47 (public)\n\tName: WF-1000XM3\n\tAlias: Sony Buds\n\tIcon: audio-headset\n\tPaired: yes\n\tConnected: no\n\tBattery Percentage: 0x50 (80)\n";
        let d = parse_info("38:18:4C:C7:86:47", "WF-1000XM3", info);
        assert_eq!(d.name, "Sony Buds");
        assert!(d.paired && !d.connected);
        assert_eq!(d.kind(), "Headphones");
        assert_eq!(d.battery, Some(80));
        // unpaired and not seen lately: dropped
        let stale = parse_info("AA:BB:CC:DD:EE:FF", "Thing", "\tName: Thing\n\tPaired: no\n");
        assert!(!has_real_name(&stale));
        let unnamed = parse_info("AA:BB:CC:DD:EE:FF", "AA-BB-CC-DD-EE-FF", "\tName: AA-BB-CC-DD-EE-FF\n\tPaired: no\n\tRSSI: -60\n");
        assert!(!has_real_name(&unnamed));
    }
}
