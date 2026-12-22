//! Settings and helpers shared by Tern's programs (tern-settings, tern-wallpaper, tern-lock).

pub mod palette;
pub mod settings_index;
pub mod wallpaper;

use std::path::PathBuf;

/// `$XDG_CONFIG_HOME/tern`.
pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("tern")
}

/// `$XDG_DATA_HOME/tern`.
pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share")).join("tern")
}

/// `$XDG_CACHE_HOME/tern`.
pub fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cache")).join("tern")
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// The niri the Tern session runs: the one `tern niri` built (with Tern's patches), else the
/// system's. Check configs with this one: the system's niri refuses the patches' binds.
pub fn session_niri() -> PathBuf {
    let built = home().join(".local/bin/niri-tern");
    if built.exists() { built } else { PathBuf::from("niri") }
}

/// Made by tern-lock once every output shows the lock screen, removed when it unlocks.
/// tern-shell waits for it before letting the computer sleep, so waking never shows the desktop.
pub fn lock_ready_file() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join("tern-lock.ready")
}

/// Parse a hex colour: `#rrggbb`, `rrggbb`, `#rgb` or `rgb`.
pub fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match h.len() {
        6 => u32::from_str_radix(h, 16).ok(),
        3 => {
            let v = u32::from_str_radix(h, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            Some((r * 0x11) << 16 | (g * 0x11) << 8 | b * 0x11)
        }
        _ => None,
    }
}
pub mod power;
pub mod weather;
pub mod account;
pub mod osk;
pub mod gestures;
pub mod equalizer;
pub mod spectrum;
pub mod cast;
pub mod sonos;
