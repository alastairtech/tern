//! Right-hand pane of the Super+Tab switcher: media, sliders and quick toggles.
//! Reads go through small command-line tools for now (playerctl, nmcli, bluetoothctl).

use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// playerctl's name for the player (`spotify`, `firefox.instance_1_64`), for its controls.
    pub player: String,
    pub album: String,
    /// Cover art: `https://…` or `file://…`.
    pub art_url: String,
    /// Track length and where it's at, in microseconds (when the player says).
    pub length_us: Option<u64>,
    pub position_us: Option<u64>,
}

impl Media {
    /// The player's app, to find its icon by: `firefox.instance_1_64` is `firefox`.
    pub fn app_id(&self) -> &str {
        self.player.split(".instance").next().unwrap_or(&self.player)
    }

    /// "Spotify", "Firefox": the app playing it.
    pub fn source(&self) -> String {
        let name = self.player.split('.').next().unwrap_or("");
        let mut c = name.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    }
}

/// Of every player, the one to show: something playing, else something paused, else anything
/// with a title (the first listed is often a paused browser tab).
pub fn pick(lines: &str) -> Option<Media> {
    let all: Vec<(String, Media)> = lines
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let get = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
            let num = |i: usize| get(i).parse::<u64>().ok().filter(|n| *n > 0);
            let status = get(1).to_string();
            let m = Media {
                player: get(0).into(),
                playing: status == "Playing",
                artist: get(2).into(),
                title: get(3).into(),
                album: get(4).into(),
                art_url: get(5).into(),
                length_us: num(6),
                position_us: get(7).parse().ok(),
            };
            (!m.title.is_empty() && !m.player.is_empty()).then_some((status, m))
        })
        .collect();
    ["Playing", "Paused"].iter().find_map(|s| all.iter().find(|(st, _)| st == s)).or(all.first()).map(|(_, m)| m.clone())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pane {
    pub media: Option<Media>,
    pub brightness: Option<u8>,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

async fn run(prog: &str, args: &[&str]) -> Option<String> {
    let out = tokio::time::timeout(Duration::from_millis(800), tokio::process::Command::new(prog).args(args).kill_on_drop(true).output())
        .await
        .ok()?
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub async fn read() -> Pane {
    let (media, wifi, bt) = tokio::join!(
        run("playerctl", &["--all-players", "metadata", "--format", "{{playerInstance}}\t{{status}}\t{{artist}}\t{{title}}\t{{album}}\t{{mpris:artUrl}}\t{{mpris:length}}\t{{position}}"]),
        run("nmcli", &["radio", "wifi"]),
        run("bluetoothctl", &["show"]),
    );
    Pane {
        media: media.as_deref().and_then(pick),
        brightness: brightness(),
        wifi: wifi.map(|s| s.trim() == "enabled"),
        bluetooth: bt.and_then(|s| s.lines().find(|l| l.trim_start().starts_with("Powered:")).map(|l| l.contains("yes"))),
    }
}

/// Cover art's bytes: a local file, or downloaded once into ~/.cache/tern/art.
pub async fn art(url: String) -> Option<Vec<u8>> {
    if let Some(path) = url.strip_prefix("file://") {
        return tokio::fs::read(path).await.ok();
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let dir = tern_common::home().join(".cache/tern/art");
    let file = dir.join(format!("{:016x}", h.finish()));
    if let Ok(b) = tokio::fs::read(&file).await {
        return Some(b);
    }
    let _ = tokio::fs::create_dir_all(&dir).await;
    let out = tokio::time::timeout(Duration::from_secs(8), tokio::process::Command::new("curl").args(["-fsSL", "--max-time", "8", &url]).kill_on_drop(true).output()).await.ok()?.ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let _ = tokio::fs::write(&file, &out.stdout).await;
    Some(out.stdout)
}

/// "3:05", or "1:02:09" past an hour.
pub fn clock(us: u64) -> String {
    let s = us / 1_000_000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn brightness() -> Option<u8> {
    let dev = std::fs::read_dir("/sys/class/backlight").ok()?.next()?.ok()?;
    let read = |f: &str| std::fs::read_to_string(dev.path().join(f)).ok()?.trim().parse::<u64>().ok();
    let (cur, max) = (read("brightness")?, read("max_brightness")?);
    Some((cur * 100 / max.max(1)) as u8)
}

#[cfg(test)]
mod tests {
    #[test]
    fn shows_what_is_playing() {
        let m = super::pick("firefox.instance_1_64\tPaused\tTim Tense\tRunning Water\t\tfile:///x.png\t1772000000\t1759000000\nspotify\tPlaying\tRoyal Headache\tAnother World\tWhat Went Down\thttps://i.scdn.co/image/ab\t300720000\t47121019\n").unwrap();
        assert_eq!((m.player.as_str(), m.title.as_str(), m.playing), ("spotify", "Another World", true));
        assert_eq!((m.album.as_str(), m.length_us, m.position_us), ("What Went Down", Some(300720000), Some(47121019)));
        assert_eq!((super::clock(47_121_019), super::clock(3_725_000_000)), ("0:47".to_string(), "1:02:05".to_string()));
        assert_eq!(m.source(), "Spotify");
        let paused = super::pick("a\tStopped\t\t\nfirefox.instance_1\tPaused\tX\tY\n").unwrap();
        assert_eq!(paused.source(), "Firefox");
        assert!(super::pick("").is_none());
    }
}
