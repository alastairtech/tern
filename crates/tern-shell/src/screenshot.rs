//! Screenshots, taken by niri (it saves them and copies them to the clipboard), and the latest
//! ones from niri's screenshot folder, as thumbnails.

use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Screen,
    Window,
    /// niri's picker: drag out an area (or pick the screen or a window there).
    Area,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Screen => "Screen",
            Kind::Window => "Window",
            Kind::Area => "Area",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Kind::Screen => "screenshot-screen",
            Kind::Window => "screenshot-window",
            Kind::Area => "screenshot",
        }
    }
}

/// A screenshot and its small copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub file: PathBuf,
    pub thumb: PathBuf,
}

/// Take one, after `delay` (for the overview or a menu to get out of the way).
pub async fn take(kind: Kind, delay: Duration) {
    tokio::time::sleep(delay).await;
    let _ = tokio::process::Command::new("niri").args(["msg", "action", kind.action()]).status().await;
}

/// Where niri saves screenshots: its `screenshot-path` setting's folder (from the Tern session's
/// config), else niri's default.
pub fn folder() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    let conf = std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| Path::new(&home).join(".config"));
    let set = ["tern/niri.kdl", "niri/config.kdl"].iter().find_map(|f| screenshot_path(&std::fs::read_to_string(conf.join(f)).ok()?));
    let path = set.unwrap_or_else(|| "~/Pictures/Screenshots/Screenshot.png".into());
    let path = match path.strip_prefix("~/") {
        Some(rest) => Path::new(&home).join(rest),
        None => PathBuf::from(path),
    };
    path.parent().map(Path::to_path_buf).unwrap_or(path)
}

/// The `screenshot-path "…"` line in a niri config (not a commented-out one).
fn screenshot_path(kdl: &str) -> Option<String> {
    kdl.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("screenshot-path")?.trim();
        Some(rest.strip_prefix('"')?.split('"').next()?.to_string())
    })
}

/// The newest `n` screenshots, newest first, with thumbnails (made once, then cached).
pub async fn recent(n: usize) -> Vec<Shot> {
    tokio::task::spawn_blocking(move || {
        let Ok(dir) = std::fs::read_dir(folder()) else { return Vec::new() };
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = dir
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let png = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"));
                Some((e.metadata().ok()?.modified().ok()?, p)).filter(|_| png)
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        files.into_iter().take(n).filter_map(|(_, file)| Some(Shot { thumb: tern_common::wallpaper::thumbnail(&file)?, file })).collect()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_screenshot_path() {
        let kdl = "// screenshot-path \"/old\"\nscreenshot-path \"~/Pictures/Screenshots/Screenshot from %Y-%m-%d.png\"\n";
        assert_eq!(screenshot_path(kdl).as_deref(), Some("~/Pictures/Screenshots/Screenshot from %Y-%m-%d.png"));
        assert_eq!(screenshot_path("screenshot-path null"), None);
    }
}
