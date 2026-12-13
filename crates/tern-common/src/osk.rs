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

/// What a shortcut key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Does {
    /// No key.
    #[default]
    Nothing,
    /// UniBar's search (Super+Space).
    Search,
    /// The overview (Super+Tab).
    Overview,
    Clipboard,
    Screenshot,
    Settings,
    Terminal,
    CloseWindow,
    /// Keys pressed together, as in "Super+T" (the shortcut's `value`).
    Keys,
    /// A shell command (the shortcut's `value`).
    Command,
}

impl Does {
    pub const ALL: [Does; 10] =
        [Does::Nothing, Does::Search, Does::Overview, Does::Clipboard, Does::Screenshot, Does::Settings, Does::Terminal, Does::CloseWindow, Does::Keys, Does::Command];

    pub fn name(self) -> &'static str {
        match self {
            Does::Nothing => "Nothing",
            Does::Search => "UniBar search",
            Does::Overview => "Overview",
            Does::Clipboard => "Clipboard history",
            Does::Screenshot => "Screenshot",
            Does::Settings => "Tern Settings",
            Does::Terminal => "Terminal",
            Does::CloseWindow => "Close window",
            Does::Keys => "Keys…",
            Does::Command => "Command…",
        }
    }

    /// The icon it has unless another is chosen (a name in tern-shell's icons::NAMED, or text).
    pub fn icon(self) -> &'static str {
        match self {
            Does::Nothing => "",
            Does::Search => "search",
            Does::Overview => "overview",
            Does::Clipboard => "clipboard",
            Does::Screenshot => "camera",
            Does::Settings => "settings",
            Does::Terminal | Does::Command => "terminal",
            Does::CloseWindow => "✕",
            Does::Keys => "keyboard",
        }
    }
}

impl std::fmt::Display for Does {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// One of the keyboard's shortcut keys, along its top.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    pub does: Does,
    /// The keys ("Super+T") or the command.
    pub value: String,
    /// Empty: the action's own. Else an icon's name (tern-shell's icons::NAMED), a picture's
    /// path (SVG or PNG; ~ for home), or text (an emoji, a letter or two).
    pub icon: String,
}

impl Shortcut {
    pub fn new(does: Does) -> Shortcut {
        Shortcut { does, ..Default::default() }
    }

    /// The icon to show: the one chosen, or the action's.
    pub fn icon(&self) -> &str {
        if self.icon.trim().is_empty() { self.does.icon() } else { self.icon.trim() }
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
    /// The four shortcut keys along its top (those doing nothing aren't shown).
    pub shortcuts: [Shortcut; 4],
    /// A finger swiping up from the bottom edge of the screen shows it (a niri bind in touch.kdl,
    /// which Tern Settings writes; Tern's patched niri has the gesture).
    pub swipe: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            auto: Auto::Touchscreen, key_height: 54,
            opacity: 100,
            make_room: true,
            shortcuts: [Shortcut::new(Does::Search), Shortcut::new(Does::Overview), Shortcut::default(), Shortcut::default()],
            swipe: true,
        }
    }
}

/// The niri the Tern session runs: the one `tern niri` built, else the system's.
fn session_niri() -> PathBuf {
    let built = crate::home().join(".local/bin/niri-tern");
    if built.exists() { built } else { PathBuf::from("niri") }
}

/// The version in brackets in `niri --version` or `niri msg version`'s compositor line.
fn bracketed(s: &str) -> Option<&str> {
    let (_, rest) = s.split_once('(')?;
    rest.split_once(')').map(|(v, _)| v.trim())
}

/// Whether the session's niri has Tern's touch patch (the `TouchEdgeSwipeUp` bind), and so does
/// the niri running now, if one is: an older one refuses the whole config while it runs.
fn has_touch_swipe() -> bool {
    let niri = session_niri();
    let p = std::env::temp_dir().join(format!("tern-touch-check-{}.kdl", std::process::id()));
    if std::fs::write(&p, "binds {\n    TouchEdgeSwipeUp { spawn \"true\"; }\n}\n").is_err() {
        return false;
    }
    let ok = std::process::Command::new(&niri).arg("validate").arg("-c").arg(&p).output().is_ok_and(|o| o.status.success());
    let _ = std::fs::remove_file(&p);
    if !ok {
        return false;
    }
    if std::env::var_os("NIRI_SOCKET").is_none() {
        return true;
    }
    let out = |args: &[&str]| std::process::Command::new(&niri).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let installed = out(&["--version"]);
    let running = out(&["msg", "version"]);
    let running = running.lines().find(|l| l.starts_with("Compositor")).unwrap_or("");
    match (bracketed(&installed), bracketed(running)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn touch_kdl_path() -> PathBuf {
    crate::config_dir().join("touch.kdl")
}

/// `touch.kdl` (included by the Tern session's niri config): swiping up from the bottom edge of
/// the screen shows the keyboard, if that's on and niri can. Tern Settings writes it, and
/// tern-osk as it starts (after logging in to a niri that has just gained the gesture).
pub fn write_touch(swipe: bool) -> Result<(), String> {
    let text = if !swipe {
        "// Written by Tern: swiping up from the bottom edge is off (Tern Settings, Keyboard & mouse).\n".to_string()
    } else if has_touch_swipe() {
        "// Written by Tern (Tern Settings, Keyboard & mouse: On-screen keyboard); changes made here are overwritten.\n\
         binds {\n    TouchEdgeSwipeUp { spawn \"tern-osk\" \"show\"; }\n}\n"
            .to_string()
    } else {
        "// Written by Tern: swiping up from the bottom edge needs the niri 'tern niri' builds, running.\n".to_string()
    };
    let p = touch_kdl_path();
    if std::fs::read_to_string(&p).is_ok_and(|t| t == text) {
        return Ok(());
    }
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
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
    fn versions() {
        assert_eq!(bracketed("niri 26.04 (v26.04-352-gcdd93aa1-modified)\n"), Some("v26.04-352-gcdd93aa1-modified"));
        assert_eq!(bracketed("Compositor version: 26.04 (v26.04-352-gcdd93aa1)"), Some("v26.04-352-gcdd93aa1"));
        assert_eq!(bracketed("niri 26.04"), None);
    }

    #[test]
    fn settings_round_trip() {
        let mut s = Settings { auto: Auto::Always, key_height: 60, opacity: 70, make_room: false, swipe: false, ..Default::default() };
        s.shortcuts[2] = Shortcut { does: Does::Keys, value: "Super+T".into(), icon: "🦊".into() };
        s.shortcuts[3] = Shortcut { does: Does::Command, value: "notify-send hi".into(), icon: "~/pics/x.svg".into() };
        assert_eq!(toml::from_str::<Settings>(&toml::to_string(&s).unwrap()).unwrap(), s);
        assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
        // a file from before shortcut keys: the first two are search and the overview
        let old: Settings = toml::from_str("auto = \"never\"\nkey_height = 54\n").unwrap();
        assert_eq!(old.shortcuts[0].does, Does::Search);
        assert_eq!(old.shortcuts[1].icon(), "overview");
        assert_eq!(old.shortcuts[2].does, Does::Nothing);
        assert!(old.swipe);
    }
}
