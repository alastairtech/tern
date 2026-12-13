//! Tern's on-screen keyboard (tern-osk): its settings, the socket that shows and hides it (for
//! UniBar's keyboard button and `tern-osk toggle`), and whether there's a touchscreen.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// When the keyboard opens by itself, as a text field takes focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Auto {
    Never,
    /// Only on a computer with a touchscreen.
    #[default]
    Touchscreen,
    Always,
}

impl Auto {
    pub const ALL: [Auto; 3] = [Auto::Never, Auto::Touchscreen, Auto::Always];

    pub fn name(self) -> &'static str {
        match self {
            Auto::Never => "Never",
            Auto::Touchscreen => "With a touchscreen",
            Auto::Always => "Always",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub auto: Auto,
    /// Height of a row of keys, in pixels.
    pub key_height: u32,
    /// How solid the background behind the keys is, in percent (the keys stay solid).
    pub opacity: u32,
    /// Windows move up out of its way (else it covers their bottom).
    pub make_room: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { auto: Auto::Touchscreen, key_height: 54, opacity: 100, make_room: true }
    }
}

pub fn path() -> PathBuf {
    crate::config_dir().join("osk.toml")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(crate::config_dir())?;
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path(), format!("# Tern's on-screen keyboard (Tern Settings > Keyboard & mouse).\n{text}"))
    }

    /// Whether it opens by itself here.
    pub fn opens_by_itself(&self) -> bool {
        match self.auto {
            Auto::Never => false,
            Auto::Touchscreen => has_touchscreen(),
            Auto::Always => true,
        }
    }
}

/// Is there a touchscreen: an input device that points directly at the screen
/// (INPUT_PROP_DIRECT) with multi-touch (ABS_MT_POSITION_X)? Touchpads point indirectly; pens
/// are direct but not multi-touch.
pub fn has_touchscreen() -> bool {
    let Ok(dir) = std::fs::read_dir("/sys/class/input") else { return false };
    dir.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("event")).any(|e| {
        let dev = e.path().join("device");
        let props = std::fs::read_to_string(dev.join("properties")).unwrap_or_default();
        let abs = std::fs::read_to_string(dev.join("capabilities/abs")).unwrap_or_default();
        is_touchscreen(&props, &abs)
    })
}

const INPUT_PROP_DIRECT: u64 = 1 << 1;
const ABS_MT_POSITION_X: u32 = 0x35;

/// From sysfs's `properties` and `capabilities/abs` (hex words, most significant first).
pub fn is_touchscreen(props: &str, abs: &str) -> bool {
    let direct = u64::from_str_radix(props.trim(), 16).is_ok_and(|p| p & INPUT_PROP_DIRECT != 0);
    direct && has_bit(abs, ABS_MT_POSITION_X)
}

fn has_bit(words: &str, bit: u32) -> bool {
    let words: Vec<&str> = words.split_whitespace().collect();
    let (word, within) = ((bit / 64) as usize, bit % 64);
    let Some(w) = words.len().checked_sub(word + 1).and_then(|i| words.get(i)) else { return false };
    u64::from_str_radix(w, 16).is_ok_and(|v| v & (1 << within) != 0)
}

/// The socket tern-osk listens on: `toggle`, `show` or `hide` in, its state out (`shown` or
/// `hidden`); `status` only asks.
pub fn socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("tern-osk.sock")
}

/// Send a command; Ok(true) when the keyboard is showing afterwards.
pub fn send(cmd: &str) -> Result<bool, String> {
    let mut s = UnixStream::connect(socket()).map_err(|e| format!("tern-osk isn't running ({e})"))?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok();
    s.write_all(format!("{cmd}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).map_err(|e| e.to_string())?;
    match reply.trim() {
        "shown" => Ok(true),
        "hidden" => Ok(false),
        other => Err(other.trim_start_matches("error: ").to_string()),
    }
}

/// Send a command, starting tern-osk (its user service) first if it isn't running.
pub fn send_starting(cmd: &str) -> Result<bool, String> {
    if let Ok(v) = send(cmd) {
        return Ok(v);
    }
    let _ = std::process::Command::new("systemctl").args(["--user", "start", "tern-osk.service"]).status();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(v) = send(cmd) {
            return Ok(v);
        }
    }
    send(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touchscreens() {
        // this laptop's: a Wacom touchscreen, a Synaptics touchpad
        assert!(is_touchscreen("2\n", "260800000000003\n"));
        assert!(!is_touchscreen("5\n", "2e0800000000003\n"));
        // a pen: direct, but no multi-touch
        assert!(!is_touchscreen("2\n", "1000003\n"));
        assert!(!is_touchscreen("0\n", "0\n"));
        // more than one word
        assert!(has_bit("1 0", 64));
        assert!(!has_bit("1 0", 0));
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings { auto: Auto::Always, key_height: 60, opacity: 70, make_room: false };
        assert_eq!(toml::from_str::<Settings>(&toml::to_string(&s).unwrap()).unwrap(), s);
        assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
    }
}
