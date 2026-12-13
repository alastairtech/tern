//! Tern's touchscreen gestures (Tern Settings > Touchscreen gestures): what a swipe in from each
//! edge of the screen does, and three or four fingers swiping or tapping, saved in gestures.toml.
//! They're niri binds in touch.kdl; Tern's patched niri has the triggers (niri/patches).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A gesture: its key in gestures.toml, its niri trigger, its name, and what it does unless set.
#[derive(Debug)]
pub struct Gesture {
    pub key: &'static str,
    pub trigger: &'static str,
    pub name: &'static str,
    pub default: Action,
}

const fn g(key: &'static str, trigger: &'static str, name: &'static str, default: Action) -> Gesture {
    Gesture { key, trigger, name, default }
}

/// A finger swiping in from each edge.
pub const EDGES: [Gesture; 4] = [
    g("edge-bottom", "TouchEdgeSwipeUp", "Up from the bottom", Action::Keyboard),
    g("edge-top", "TouchEdgeSwipeDown", "Down from the top", Action::Nothing),
    g("edge-left", "TouchEdgeSwipeRight", "In from the left", Action::Nothing),
    g("edge-right", "TouchEdgeSwipeLeft", "In from the right", Action::Nothing),
];

/// Three fingers together. Windows follow the fingers: swiping left goes to the column on the right.
pub const THREE: [Gesture; 5] = [
    g("three-up", "TouchSwipe3Up", "Swipe up", Action::WorkspaceDown),
    g("three-down", "TouchSwipe3Down", "Swipe down", Action::WorkspaceUp),
    g("three-left", "TouchSwipe3Left", "Swipe left", Action::ColumnRight),
    g("three-right", "TouchSwipe3Right", "Swipe right", Action::ColumnLeft),
    g("three-tap", "TouchTap3", "Tap", Action::Nothing),
];

/// Four fingers together.
pub const FOUR: [Gesture; 5] = [
    g("four-up", "TouchSwipe4Up", "Swipe up", Action::Overview),
    g("four-down", "TouchSwipe4Down", "Swipe down", Action::Nothing),
    g("four-left", "TouchSwipe4Left", "Swipe left", Action::Nothing),
    g("four-right", "TouchSwipe4Right", "Swipe right", Action::Nothing),
    g("four-tap", "TouchTap4", "Tap", Action::Nothing),
];

pub fn all() -> impl Iterator<Item = &'static Gesture> {
    EDGES.iter().chain(THREE.iter()).chain(FOUR.iter())
}

/// What a gesture does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    #[default]
    Nothing,
    /// Show the on-screen keyboard.
    Keyboard,
    /// Tern's overview (Super+Tab).
    Overview,
    /// UniBar's search (Super+Space).
    Search,
    Clipboard,
    Screenshot,
    CloseWindow,
    Fullscreen,
    WorkspaceUp,
    WorkspaceDown,
    ColumnLeft,
    ColumnRight,
    Lock,
    Settings,
    Terminal,
    /// A shell command (the choice's `value`).
    Command,
}

impl Action {
    pub const ALL: [Action; 16] = [
        Action::Nothing,
        Action::Keyboard,
        Action::Overview,
        Action::Search,
        Action::Clipboard,
        Action::Screenshot,
        Action::CloseWindow,
        Action::Fullscreen,
        Action::WorkspaceUp,
        Action::WorkspaceDown,
        Action::ColumnLeft,
        Action::ColumnRight,
        Action::Lock,
        Action::Settings,
        Action::Terminal,
        Action::Command,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Action::Nothing => "Nothing",
            Action::Keyboard => "Show the keyboard",
            Action::Overview => "Overview",
            Action::Search => "UniBar search",
            Action::Clipboard => "Clipboard history",
            Action::Screenshot => "Screenshot",
            Action::CloseWindow => "Close window",
            Action::Fullscreen => "Fullscreen window",
            Action::WorkspaceUp => "Workspace above",
            Action::WorkspaceDown => "Workspace below",
            Action::ColumnLeft => "Column to the left",
            Action::ColumnRight => "Column to the right",
            Action::Lock => "Lock the screen",
            Action::Settings => "Tern Settings",
            Action::Terminal => "Terminal",
            Action::Command => "Command…",
        }
    }

    /// The niri action, in KDL (`None`: no bind).
    fn kdl(self, value: &str) -> Option<String> {
        let spawn = |args: &[&str]| format!("spawn {};", args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "));
        let shell = |what: &str, how: &str| spawn(&["tern-shell", "msg", what, how]);
        Some(match self {
            Action::Nothing => return None,
            Action::Keyboard => spawn(&["tern-osk", "show"]),
            Action::Overview => shell("switcher", "show"),
            Action::Search => shell("search", "toggle"),
            Action::Clipboard => shell("clipboard", "toggle"),
            Action::Screenshot => shell("screenshot", "toggle"),
            Action::CloseWindow => "close-window;".into(),
            Action::Fullscreen => "fullscreen-window;".into(),
            Action::WorkspaceUp => "focus-workspace-up;".into(),
            Action::WorkspaceDown => "focus-workspace-down;".into(),
            Action::ColumnLeft => "focus-column-left;".into(),
            Action::ColumnRight => "focus-column-right;".into(),
            Action::Lock => spawn(&["sh", "-c", "pgrep -u \"$(id -u)\" -x tern-lock >/dev/null || exec tern-lock"]),
            Action::Settings => spawn(&["tern-settings"]),
            Action::Terminal => spawn(&["tern-terminal"]),
            Action::Command if value.trim().is_empty() => return None,
            Action::Command => spawn(&["sh", "-c", value.trim()]),
        })
    }
}

impl std::fmt::Display for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// A KDL string, quoted.
fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What one gesture is set to.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub does: Action,
    /// The command, for `Action::Command`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// By gesture key; one not here does its default.
    pub gestures: BTreeMap<String, Choice>,
}

pub fn path() -> PathBuf {
    crate::config_dir().join("gestures.toml")
}

impl Settings {
    pub fn load() -> Settings {
        if let Ok(t) = std::fs::read_to_string(path()) {
            return toml::from_str(&t).unwrap_or_default();
        }
        // from before this page: swiping up from the bottom was the keyboard's, and could be off
        let mut s = Settings::default();
        let off = std::fs::read_to_string(crate::osk::path()).is_ok_and(|t| t.lines().any(|l| l.replace(' ', "") == "swipe=false"));
        if off {
            s.set("edge-bottom", Choice::default());
        }
        s
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(crate::config_dir())?;
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path(), format!("# Tern's touchscreen gestures (Tern Settings > Touchscreen gestures).\n{text}"))
    }

    /// What a gesture does.
    pub fn get(&self, key: &str) -> Choice {
        self.gestures.get(key).cloned().unwrap_or_else(|| Choice { does: all().find(|g| g.key == key).map(|g| g.default).unwrap_or_default(), value: String::new() })
    }

    pub fn set(&mut self, key: &str, c: Choice) {
        self.gestures.insert(key.to_string(), c);
    }

    /// The binds, for touch.kdl.
    pub fn binds(&self) -> String {
        let mut out = String::new();
        for g in all() {
            let c = self.get(g.key);
            if let Some(action) = c.does.kdl(&c.value) {
                out.push_str(&format!("    {} {{ {action} }}\n", g.trigger));
            }
        }
        out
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

/// Whether the session's niri has Tern's touch gestures (`TouchTap4`, the newest of them), and so
/// does the niri running now, if one is: an older one refuses the whole config while it runs.
pub fn niri_has_gestures() -> bool {
    let niri = session_niri();
    let p = std::env::temp_dir().join(format!("tern-touch-check-{}.kdl", std::process::id()));
    if std::fs::write(&p, "binds {\n    TouchTap4 { spawn \"true\"; }\n}\n").is_err() {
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

/// `touch.kdl` (included by the Tern session's niri config): the gestures' binds, if niri can.
/// Tern Settings writes it, and tern-osk as it starts (after logging in to a niri that has just
/// gained the gestures).
pub fn write_touch() -> Result<(), String> {
    let binds = Settings::load().binds();
    let text = if binds.is_empty() {
        "// Written by Tern: no touchscreen gestures are set (Tern Settings, Touchscreen gestures).\n".to_string()
    } else if niri_has_gestures() {
        format!("// Written by Tern (Tern Settings, Touchscreen gestures); changes made here are overwritten.\nbinds {{\n{binds}}}\n")
    } else {
        "// Written by Tern: touchscreen gestures need the niri 'tern niri' builds, running.\n".to_string()
    };
    let p = touch_kdl_path();
    if std::fs::read_to_string(&p).is_ok_and(|t| t == text) {
        return Ok(());
    }
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(bracketed("niri 26.04 (v26.04-352-gcdd93aa1-modified)\n"), Some("v26.04-352-gcdd93aa1-modified"));
        assert_eq!(bracketed("Compositor version: 26.04 (v26.04-352-gcdd93aa1)"), Some("v26.04-352-gcdd93aa1"));
        assert_eq!(bracketed("niri 26.04"), None);
    }

    #[test]
    fn binds() {
        let mut s = Settings::default();
        let b = s.binds();
        assert!(b.contains("    TouchEdgeSwipeUp { spawn \"tern-osk\" \"show\"; }\n"));
        assert!(b.contains("    TouchSwipe3Left { focus-column-right; }\n"));
        assert!(!b.contains("TouchTap3"));
        s.set("three-tap", Choice { does: Action::Command, value: "notify-send \"hi\"".into() });
        s.set("edge-bottom", Choice::default());
        // a command not typed yet: no bind
        s.set("four-tap", Choice { does: Action::Command, value: " ".into() });
        let b = s.binds();
        assert!(b.contains("    TouchTap3 { spawn \"sh\" \"-c\" \"notify-send \\\"hi\\\"\"; }\n"));
        assert!(!b.contains("TouchEdgeSwipeUp"));
        assert!(!b.contains("TouchTap4"));
    }

    #[test]
    fn round_trip() {
        let mut s = Settings::default();
        s.set("edge-top", Choice { does: Action::Search, value: String::new() });
        s.set("four-tap", Choice { does: Action::Command, value: "foot".into() });
        assert_eq!(toml::from_str::<Settings>(&toml::to_string(&s).unwrap()).unwrap(), s);
        assert_eq!(s.get("edge-top").does, Action::Search);
        assert_eq!(s.get("three-up").does, Action::WorkspaceDown);
        assert!(all().all(|g| all().filter(|h| h.key == g.key || h.trigger == g.trigger).count() == 1));
    }
}
