//! Finding updates, without root: pacman's through `checkupdates` (pacman-contrib, which syncs
//! a copy of the package databases of its own), Flatpak's through `flatpak remote-ls --updates`.
//! The last check is kept in ~/.cache/tern/updates.json for the app and the notifier to share;
//! how often to check and whether to notify, in ~/.config/tern/updates.toml.

use serde::{Deserialize, Serialize};

/// A system package with a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub from: String,
    pub to: String,
}

/// A Flatpak app or runtime with an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flatpak {
    /// Its name ("Zen Browser"), or its id when it has none.
    pub name: String,
    pub id: String,
    pub version: String,
    pub size: String,
}

/// One check's result: `None` for a source that couldn't be checked (its error), so a failed
/// check isn't taken for "up to date".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// Seconds since 1970.
    pub checked: i64,
    pub packages: Vec<Package>,
    pub flatpaks: Vec<Flatpak>,
    /// Why pacman's or Flatpak's check failed, if it did.
    #[serde(default)]
    pub pacman_error: Option<String>,
    #[serde(default)]
    pub flatpak_error: Option<String>,
    /// Whether this system has them at all.
    #[serde(default)]
    pub has_pacman: bool,
    #[serde(default)]
    pub has_flatpak: bool,
    /// The updates last notified about, so the same ones aren't notified twice.
    #[serde(default)]
    pub notified: Vec<String>,
}

impl Found {
    pub fn count(&self) -> usize {
        self.packages.len() + self.flatpaks.len()
    }

    /// Each update by name and new version: what's new since the last notification.
    pub fn keys(&self) -> Vec<String> {
        self.packages.iter().map(|p| format!("{}={}", p.name, p.to)).chain(self.flatpaks.iter().map(|f| format!("{}={}", f.id, f.version))).collect()
    }

    /// Packages whose update only takes full effect after a restart.
    pub fn needs_restart(&self) -> Vec<&str> {
        self.packages.iter().map(|p| p.name.as_str()).filter(|n| restart_package(n)).collect()
    }

    pub fn load() -> Found {
        std::fs::read_to_string(cache_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = cache_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            // write then rename, so a reader never sees half a file
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, t).is_ok() {
                let _ = std::fs::rename(tmp, p);
            }
        }
    }
}

/// The kernel, its firmware and drivers, the init system and the C library: running ones stay
/// the old version until a restart.
pub fn restart_package(name: &str) -> bool {
    let kernel = name == "linux" || (name.starts_with("linux-") && !name.starts_with("linux-firmware") && !name.ends_with("-headers") && !name.ends_with("-docs") && !name.starts_with("linux-api"));
    kernel
        || name.starts_with("linux-firmware")
        || name.starts_with("nvidia")
        || matches!(name, "systemd" | "systemd-libs" | "glibc" | "mesa" | "amd-ucode" | "intel-ucode" | "dbus" | "dbus-broker")
}

pub fn cache_path() -> std::path::PathBuf {
    tern_common::cache_dir().join("updates.json")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Notify when there are new updates.
    pub notify: bool,
    /// Hours between checks; 0 for none (only in the app).
    pub every_hours: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { notify: true, every_hours: 6 }
    }
}

impl Settings {
    pub fn path() -> std::path::PathBuf {
        tern_common::config_dir().join("updates.toml")
    }
    pub fn load() -> Settings {
        std::fs::read_to_string(Settings::path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(t) = toml::to_string_pretty(self) {
            let _ = std::fs::create_dir_all(tern_common::config_dir());
            let _ = std::fs::write(Settings::path(), format!("# Tern's software updates (tern-update).\n{t}"));
        }
    }
}

pub fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Check both (blocking, and slow: checkupdates downloads the package lists). Keeps what was
/// last notified about.
pub fn check() -> Found {
    let has_pacman = has("pacman");
    let has_flatpak = has("flatpak");
    let (packages, pacman_error) = if !has_pacman {
        (vec![], None)
    } else if !has("checkupdates") {
        (vec![], Some("Checking needs checkupdates: sudo pacman -S pacman-contrib".to_string()))
    } else {
        match std::process::Command::new("checkupdates").env("LC_ALL", "C").output() {
            // 0: some, 2: none
            Ok(o) if o.status.code() == Some(0) || o.status.code() == Some(2) => (parse_checkupdates(&String::from_utf8_lossy(&o.stdout)), None),
            Ok(o) => (vec![], Some(last_line(&o.stderr, "checkupdates failed (no network?)"))),
            Err(e) => (vec![], Some(e.to_string())),
        }
    };
    let (flatpaks, flatpak_error) = if !has_flatpak {
        (vec![], None)
    } else {
        match std::process::Command::new("flatpak").args(["remote-ls", "--updates", "--columns=name,application,version,download-size"]).env("LC_ALL", "C").output() {
            Ok(o) if o.status.success() => (parse_flatpak(&String::from_utf8_lossy(&o.stdout)), None),
            Ok(o) => (vec![], Some(last_line(&o.stderr, "flatpak couldn't check (no network?)"))),
            Err(e) => (vec![], Some(e.to_string())),
        }
    };
    Found {
        checked: chrono::Utc::now().timestamp(),
        packages,
        flatpaks,
        pacman_error,
        flatpak_error,
        has_pacman,
        has_flatpak,
        notified: Found::load().notified,
    }
}

fn last_line(b: &[u8], fallback: &str) -> String {
    String::from_utf8_lossy(b).lines().rev().map(str::trim).find(|l| !l.is_empty()).map(|l| l.trim_start_matches("==> ERROR: ").to_string()).unwrap_or_else(|| fallback.to_string())
}

/// `checkupdates`: "name 1.0-1 -> 1.1-1".
pub fn parse_checkupdates(t: &str) -> Vec<Package> {
    t.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            (w.len() >= 4 && w[2] == "->").then(|| Package { name: w[0].into(), from: w[1].into(), to: w[3].into() })
        })
        .collect()
}

/// `flatpak remote-ls --updates`: name, id, version and download size, tab separated.
pub fn parse_flatpak(t: &str) -> Vec<Flatpak> {
    let mut list: Vec<Flatpak> = vec![];
    for l in t.lines() {
        let c: Vec<&str> = l.split('\t').map(str::trim).collect();
        if c.len() < 2 || c[1].is_empty() || list.iter().any(|f| f.id == c[1]) {
            continue;
        }
        let name = if c[0].is_empty() { c[1] } else { c[0] };
        list.push(Flatpak { name: name.into(), id: c[1].into(), version: c.get(2).copied().unwrap_or_default().into(), size: c.get(3).copied().unwrap_or_default().into() });
    }
    list
}

/// "5 minutes ago", for when it last checked.
pub fn ago(when: i64) -> String {
    if when == 0 {
        return "Not checked yet".into();
    }
    let s = (chrono::Utc::now().timestamp() - when).max(0);
    match s {
        0..60 => "Checked just now".into(),
        60..3600 => format!("Checked {} minute{} ago", s / 60, if s / 60 == 1 { "" } else { "s" }),
        3600..86400 => format!("Checked {} hour{} ago", s / 3600, if s / 3600 == 1 { "" } else { "s" }),
        _ => format!("Checked {} day{} ago", s / 86400, if s / 86400 == 1 { "" } else { "s" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_checkupdates() {
        let p = parse_checkupdates("ada 4.0.0-1 -> 4.1.1-1\nalsa-card-profiles 1:1.6.11-2 -> 1:1.6.12-1\nnonsense\n");
        assert_eq!(p.len(), 2);
        assert_eq!(p[1], Package { name: "alsa-card-profiles".into(), from: "1:1.6.11-2".into(), to: "1:1.6.12-1".into() });
    }

    #[test]
    fn reads_flatpak() {
        let f = parse_flatpak("Zen Browser\tapp.zen_browser.zen\t1.25.1b\t170.6 MB\n\tcom.example.NoName\t2.0\t1.0 MB\n");
        assert_eq!(f[0].name, "Zen Browser");
        assert_eq!(f[1].name, "com.example.NoName");
        assert_eq!(f[0].size, "170.6 MB");
    }

    #[test]
    fn which_need_a_restart() {
        for n in ["linux", "linux-zen", "linux-lts", "linux-firmware-intel", "nvidia-utils", "systemd", "glibc", "mesa"] {
            assert!(restart_package(n), "{n}");
        }
        for n in ["linux-zen-headers", "linux-api-headers", "firefox", "lib32-glibc", "vim"] {
            assert!(!restart_package(n), "{n}");
        }
    }
}
