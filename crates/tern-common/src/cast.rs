//! Casting all of the computer's sound to a Chromecast, Google speaker or Sonos (Settings →
//! Sound → Cast). The Sound page picks one, found here (Chromecasts over mDNS with
//! `avahi-browse`, Sonos with crate::sonos); tern-shell does the casting and leaves a line here
//! saying how it's going.

use std::process::{Command, Stdio};

/// The null sink tern-shell makes while casting: the default output, sent to the device.
pub const SINK: &str = "tern_cast";

/// How a device is told to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// The Cast protocol.
    #[default]
    Chromecast,
    /// UPnP, on the group's coordinator.
    Sonos,
}

/// A Chromecast, Google TV, Nest speaker, Sonos group or speaker group on the network.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Device {
    pub kind: Kind,
    /// Stays the same when its address changes.
    pub id: String,
    /// The name it was given ("Living room").
    pub name: String,
    /// What it is ("Chromecast", "Nest Audio", "Google Cast Group").
    pub model: String,
    pub ip: String,
    pub port: u16,
    /// For a Sonos group, every speaker in it: still found by a speaker's id when the group
    /// is led by another.
    pub members: Vec<String>,
}

impl Device {
    /// Is this the device saved as `id`?
    pub fn is(&self, id: &str) -> bool {
        self.id == id || self.members.iter().any(|m| m == id)
    }
}

/// The devices on the network now (takes about a second): Chromecasts, then Sonos.
pub fn discover() -> Vec<Device> {
    let sonos = std::thread::spawn(crate::sonos::discover);
    let mut found = chromecasts();
    found.extend(sonos.join().unwrap_or_default());
    found
}

/// The Chromecasts. None without avahi.
pub fn chromecasts() -> Vec<Device> {
    let Ok(out) = Command::new("avahi-browse").args(["-rtp", "_googlecast._tcp"]).stderr(Stdio::null()).output() else { return Vec::new() };
    parse(&String::from_utf8_lossy(&out.stdout))
}

/// `avahi-browse -rtp` lines into devices: IPv4 only, once each, by name.
pub fn parse(text: &str) -> Vec<Device> {
    let mut found: Vec<Device> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.splitn(10, ';').collect();
        if f.len() < 10 || f[0] != "=" || f[2] != "IPv4" {
            continue;
        }
        let txt = txt(f[9]);
        let get = |k: &str| txt.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let id = get("id");
        let Ok(port) = f[8].parse() else { continue };
        if id.is_empty() || found.iter().any(|d| d.id == id) {
            continue;
        }
        let name = get("fn");
        found.push(Device { name: if name.is_empty() { unescape(f[3]) } else { name }, model: get("md"), ip: f[7].to_string(), port, id, ..Default::default() });
    }
    found.sort_by_key(|d| d.name.to_lowercase());
    found
}

/// A TXT record as avahi prints it: `"k=v" "k2=v2"`.
fn txt(s: &str) -> Vec<(String, String)> {
    s.trim()
        .trim_matches('"')
        .split("\" \"")
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), unescape(v)))
        .collect()
}

/// avahi writes odd characters as `\DDD` (decimal) and some as `\.`.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
            out.push(s[i + 1..i + 4].parse::<u16>().unwrap_or(63).min(255) as u8);
            i += 4;
        } else if b[i] == b'\\' && i + 1 < b.len() {
            out.push(b[i + 1]);
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where tern-shell says how casting is going.
pub fn status_path() -> std::path::PathBuf {
    crate::cache_dir().join("cast-status")
}

pub fn write_status(s: &str) {
    let p = status_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

pub fn read_status() -> String {
    std::fs::read_to_string(status_path()).map(|s| s.trim().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_from_avahi() {
        let text = r#"+;wlp0s20f3;IPv4;Chromecast-2990;_googlecast._tcp;local
=;wlp0s20f3;IPv4;Chromecast-2990;_googlecast._tcp;local;2990.local;172.22.28.37;8009;"id=2990" "md=Chromecast" "fn=East\032Gym" "rs="
=;wlp0s20f3;IPv6;Chromecast-2990;_googlecast._tcp;local;2990.local;fe80::1;8009;"id=2990" "md=Chromecast" "fn=East Gym"
=;eth0;IPv4;Chromecast-2990;_googlecast._tcp;local;2990.local;172.22.28.37;8009;"id=2990" "md=Chromecast" "fn=East Gym"
=;wlp0s20f3;IPv4;Group-1;_googlecast._tcp;local;g.local;172.22.28.161;32187;"id=abcd" "md=Google Cast Group" "fn=Downstairs""#;
        let d = parse(text);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].name, "Downstairs");
        assert_eq!(d[0].port, 32187);
        assert_eq!(d[1], Device { id: "2990".into(), name: "East Gym".into(), model: "Chromecast".into(), ip: "172.22.28.37".into(), port: 8009, ..Default::default() });
    }
}
