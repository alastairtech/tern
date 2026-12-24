//! The Shortcuts page: the Tern session's key bindings. Tern's defaults (`session/binds.kdl`,
//! installed as `~/.config/tern/binds.default.kdl`) can be moved to other keys or turned off,
//! and shortcuts of your own added that run a command. The changes are saved in
//! `~/.config/tern/keybinds.toml`, and `binds.kdl` is written from the defaults with them applied.

use std::collections::BTreeMap;

use iced::keyboard::{self, Key, key::Named};
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Length};
use serde::{Deserialize, Serialize};

use crate::Message;
use crate::niri;
use crate::ui::{self, El};

pub fn kdl_path() -> std::path::PathBuf {
    niri::dir().join("binds.kdl")
}
fn toml_path() -> std::path::PathBuf {
    niri::dir().join("keybinds.toml")
}

/// Tern's default bindings: the copy `tern update` installed, or the one built in.
pub fn defaults_text() -> String {
    std::fs::read_to_string(niri::dir().join("binds.default.kdl")).unwrap_or_else(|_| include_str!("../../../session/binds.kdl").to_string())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Custom {
    pub key: String,
    pub title: String,
    pub command: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overrides {
    /// Default key to the key it was moved to.
    pub rebind: BTreeMap<String, String>,
    /// Default keys turned off.
    pub disabled: Vec<String>,
    pub custom: Vec<Custom>,
}

impl Overrides {
    pub fn load() -> Overrides {
        std::fs::read_to_string(toml_path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
}

/// One of Tern's default bindings.
#[derive(Debug, Clone, PartialEq)]
pub struct Bind {
    pub key: String,
    pub title: String,
    pub section: String,
    /// Line in the defaults file.
    line: usize,
}

/// The bindings in a binds.kdl, in order, with the `// === Section ===` they're under.
pub fn parse_defaults(src: &str) -> Vec<Bind> {
    let mut out = Vec::new();
    let mut section = String::from("General");
    let mut depth = 0;
    for (i, line) in src.lines().enumerate() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix("// ===").and_then(|s| s.strip_suffix("===")) {
            section = s.trim().to_string();
            continue;
        }
        if t.starts_with("//") || t.is_empty() {
            continue;
        }
        if depth == 1 {
            if let Some(b) = parse_bind_line(t) {
                out.push(Bind { line: i, section: section.clone(), ..b });
            }
        }
        depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
    }
    out
}

fn parse_bind_line(t: &str) -> Option<Bind> {
    let open = t.find('{')?;
    let close = t.rfind('}')?;
    let head = &t[..open];
    let key = head.split_whitespace().next()?.to_string();
    let nodes = niri::parse(&format!("x {}", &t[open..=close]));
    let action = nodes.first()?.children.first()?.clone();
    let node = niri::parse(head).into_iter().next();
    let title = node.as_ref().and_then(|n| n.prop("hotkey-overlay-title")).map(str::to_string).unwrap_or_else(|| describe(&key, &action));
    Some(Bind { key, title, section: String::new(), line: 0 })
}

/// A name for people from a niri action.
fn describe(key: &str, action: &niri::Node) -> String {
    let base = key.rsplit('+').next().unwrap_or(key);
    let player = key.contains("Ctrl+");
    let named = match base {
        "XF86AudioRaiseVolume" if player => Some("Player volume up"),
        "XF86AudioLowerVolume" if player => Some("Player volume down"),
        "XF86AudioRaiseVolume" => Some("Volume up"),
        "XF86AudioLowerVolume" => Some("Volume down"),
        "XF86AudioMute" => Some("Mute"),
        "XF86AudioMicMute" => Some("Mute microphone"),
        "XF86AudioPlay" | "XF86AudioPause" => Some("Play or pause"),
        "XF86AudioPrev" => Some("Previous track"),
        "XF86AudioNext" => Some("Next track"),
        "XF86MonBrightnessUp" => Some("Brightness up"),
        "XF86MonBrightnessDown" => Some("Brightness down"),
        _ => None,
    };
    if let Some(n) = named {
        return n.into();
    }
    match action.name.as_str() {
        "spawn" | "spawn-sh" => format!("Run {}", action.args.join(" ")),
        "quit" => "Quit niri (log out)".into(),
        "screenshot" => "Screenshot (choose an area)".into(),
        "screenshot-screen" => "Screenshot of the screen".into(),
        "screenshot-window" => "Screenshot of the window".into(),
        "toggle-keyboard-shortcuts-inhibit" => "Let the app have every key".into(),
        name => {
            let mut s = name.replace('-', " ");
            if let Some(f) = s.get(..1) {
                s = f.to_uppercase() + &s[1..];
            }
            for a in &action.args {
                s.push(' ');
                s.push_str(a);
            }
            s
        }
    }
}

/// The key, with its modifiers in one order and spelling, to compare two keys.
pub fn normalise(key: &str) -> String {
    let parts: Vec<&str> = key.split('+').collect();
    let (mods, k) = parts.split_at(parts.len().saturating_sub(1));
    let mut ms: Vec<&str> = mods
        .iter()
        .map(|m| match m.to_lowercase().as_str() {
            "mod" | "super" | "win" | "mod4" => "mod",
            "ctrl" | "control" => "ctrl",
            "alt" | "mod1" => "alt",
            "shift" => "shift",
            "iso_level3_shift" | "mod5" => "l3",
            _ => "?",
        })
        .collect();
    ms.sort();
    ms.dedup();
    format!("{}+{}", ms.join("+"), k.first().map(|k| k.to_lowercase()).unwrap_or_default())
}

/// How a key reads for people: Super instead of Mod, arrows, and plain names for media keys.
pub fn display(key: &str) -> String {
    key.split('+')
        .map(|p| match p {
            "Mod" => "Super".to_string(),
            "Left" => "←".into(),
            "Right" => "→".into(),
            "Up" => "↑".into(),
            "Down" => "↓".into(),
            "Page_Up" => "Page Up".into(),
            "Page_Down" => "Page Down".into(),
            "Comma" => ",".into(),
            "Period" => ".".into(),
            "Minus" => "-".into(),
            "Equal" => "=".into(),
            "Slash" => "/".into(),
            "BracketLeft" => "[".into(),
            "BracketRight" => "]".into(),
            "Escape" => "Esc".into(),
            "Print" => "Print Screen".into(),
            p if p.starts_with("XF86") => {
                let mut s = String::new();
                for (i, ch) in p["XF86".len()..].chars().enumerate() {
                    if i > 0 && (ch.is_uppercase() || ch.is_ascii_digit() && !s.ends_with(|c: char| c.is_ascii_digit())) {
                        s.push(' ');
                    }
                    s.push(ch);
                }
                s.replace("Mon ", "").replace("Audio ", "")
            }
            p if p.starts_with("WheelScroll") => format!("Scroll {}", &p["WheelScroll".len()..].to_lowercase()),
            p => p.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// binds.kdl from the defaults with the changes applied.
pub fn generate(src: &str, o: &Overrides) -> String {
    let binds = parse_defaults(src);
    let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
    for b in &binds {
        let line = &mut lines[b.line];
        if o.disabled.contains(&b.key) {
            *line = format!("    // turned off in Tern Settings: {}", line.trim());
        } else if let Some(new) = o.rebind.get(&b.key) {
            let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            let rest = line.trim_start().strip_prefix(b.key.as_str()).unwrap_or("").to_string();
            *line = format!("{indent}{new}{rest} // was {}, changed in Tern Settings", b.key);
        }
    }
    if !o.custom.is_empty() {
        // before the binds block closes
        let close = lines.iter().rposition(|l| l.trim() == "}").unwrap_or(lines.len());
        let mut add = vec![String::new(), "    // === Your shortcuts (Tern Settings) ===".to_string()];
        for c in &o.custom {
            let title = if c.title.trim().is_empty() { c.command.trim() } else { c.title.trim() };
            add.push(format!("    {} hotkey-overlay-title={} {{ spawn-sh {}; }}", c.key, niri::quote(title), niri::quote(c.command.trim())));
        }
        lines.splice(close..close, add);
    }
    let mut out = String::from("// Written by Tern Settings from binds.default.kdl and keybinds.toml; changes made here are overwritten.\n");
    out += &lines.join("\n");
    out.push('\n');
    out
}

/// binds.kdl for the Tern session: the defaults with your changes, and a tap of Super for the
/// overview when the Overview page asks for it and niri can bind it.
pub fn binds_kdl(o: &Overrides) -> String {
    let cfg = crate::config::Config::load();
    let mut out = generate(&defaults_text(), o);
    if cfg.switcher_super_q {
        out = with_overview_close(&out);
    }
    out = with_volume(&out, &cfg);
    out = with_overview_escape(&out);
    if cfg.overview_on_super && niri::release_binds() { with_super_tap(&out, cfg.overview_super_double) } else { out }
}

/// The volume keys as the Sound page sets them: the step, how loud they go, and a click from
/// the sound theme after each press. Either key also unmutes, once the volume has changed (so
/// nothing plays at the old one).
fn with_volume(binds: &str, cfg: &crate::config::Config) -> String {
    let step = cfg.volume_step.clamp(1, 10);
    let limit = format!("{:.2}", cfg.volume_max.clamp(100, 150) as f32 / 100.0);
    let click = cfg.volume_feedback.then(|| crate::sound::theme_sound("audio-volume-change")).flatten();
    let mut out = String::new();
    for line in binds.lines() {
        let t = line.trim_start();
        let action = line.find("{ spawn \"wpctl\" \"set-volume\"").filter(|_| !t.starts_with("//") && line.contains("@DEFAULT_AUDIO_SINK@"));
        let dir = if line.contains("%+\"") { Some('+') } else if line.contains("%-\"") { Some('-') } else { None };
        match (action, dir, line.rfind('}')) {
            (Some(at), Some(dir), Some(end)) if end > at => {
                let wpctl = format!("wpctl set-volume -l {limit} @DEFAULT_AUDIO_SINK@ {step}%{dir} && wpctl set-mute @DEFAULT_AUDIO_SINK@ 0");
                let sh = match &click {
                    Some(f) => format!("{wpctl} && pw-play {}", sh_quote(f)),
                    None => wpctl,
                };
                let new = format!("{{ spawn-sh {}; }}", niri::quote(&sh));
                out += &line[..at];
                out += &new;
                out += &line[end + 1..];
            }
            _ => out += line,
        }
        out.push('\n');
    }
    out
}

/// A path quoted for sh.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The close-window binding (Super+Q unless moved), sent to tern-shell so that with the
/// overview open it closes the selected window. niri closes the window itself if the shell is gone.
/// Super+Escape (the shortcut inhibitor toggle) sent to tern-shell, so that with Super still held
/// from Super+Tab it closes the overview; otherwise tern-shell toggles the inhibitor as before,
/// and niri does it itself if the shell is gone.
fn with_overview_escape(binds: &str) -> String {
    let mut out = String::new();
    for line in binds.lines() {
        let t = line.trim_start();
        let on_escape = t.split([' ', '{']).next().is_some_and(|k| k.ends_with("+Escape"));
        if !t.starts_with("//") && on_escape && line.contains("{ toggle-keyboard-shortcuts-inhibit; }") {
            let action = format!("{{ spawn-sh {}; }}", niri::quote("tern-shell msg switcher escape || niri msg action toggle-keyboard-shortcuts-inhibit"));
            out += &line.replacen("{ toggle-keyboard-shortcuts-inhibit; }", &action, 1);
        } else {
            out += line;
        }
        out.push('\n');
    }
    out
}

fn with_overview_close(binds: &str) -> String {
    let mut out = String::new();
    for line in binds.lines() {
        let t = line.trim_start();
        if !t.starts_with("//") && line.contains("{ close-window; }") {
            let action = format!("{{ spawn-sh {}; }}", niri::quote("tern-shell msg window close || niri msg action close-window"));
            let new = line.replacen("{ close-window; }", &action, 1);
            out += &format!("{new} {}", crate::config::SUPER_Q_MARK);
        } else {
            out += line;
        }
        out.push('\n');
    }
    out
}

/// Super by itself opens the overview: tern-shell opens it at once, or for a double tap at the
/// second tap that comes soon enough after the first.
fn with_super_tap(binds: &str, double: bool) -> String {
    let mut lines: Vec<&str> = binds.lines().collect();
    let close = lines.iter().rposition(|l| l.trim() == "}").unwrap_or(lines.len());
    let how = if double { "super-tap" } else { "show" };
    // on lines of their own: niri's KDL wants a newline (or `;`) before a block's closing brace
    let bind = format!("    Mod {{ {}\n        release {{ spawn \"tern-shell\" \"msg\" \"switcher\" \"{how}\"; }}\n    }}", crate::config::SUPER_TAP_MARK);
    lines.insert(close, &bind);
    lines.join("\n") + "\n"
}

/// niri's name for a key pressed in the window, with its modifiers; `None` for a modifier alone.
pub fn key_name(key: &Key, mods: keyboard::Modifiers) -> Option<String> {
    let k = match key {
        Key::Named(n) => match n {
            Named::Enter => "Return",
            Named::Tab => "Tab",
            Named::Space => "Space",
            Named::ArrowDown => "Down",
            Named::ArrowLeft => "Left",
            Named::ArrowRight => "Right",
            Named::ArrowUp => "Up",
            Named::End => "End",
            Named::Home => "Home",
            Named::PageDown => "Page_Down",
            Named::PageUp => "Page_Up",
            Named::Backspace => "BackSpace",
            Named::Delete => "Delete",
            Named::Insert => "Insert",
            Named::Escape => "Escape",
            Named::PrintScreen => "Print",
            Named::BrightnessUp => "XF86MonBrightnessUp",
            Named::BrightnessDown => "XF86MonBrightnessDown",
            Named::AudioVolumeUp => "XF86AudioRaiseVolume",
            Named::AudioVolumeDown => "XF86AudioLowerVolume",
            Named::AudioVolumeMute => "XF86AudioMute",
            Named::MediaPlayPause | Named::MediaPlay => "XF86AudioPlay",
            Named::MediaPause => "XF86AudioPause",
            Named::MediaTrackNext => "XF86AudioNext",
            Named::MediaTrackPrevious => "XF86AudioPrev",
            Named::F1 => "F1",
            Named::F2 => "F2",
            Named::F3 => "F3",
            Named::F4 => "F4",
            Named::F5 => "F5",
            Named::F6 => "F6",
            Named::F7 => "F7",
            Named::F8 => "F8",
            Named::F9 => "F9",
            Named::F10 => "F10",
            Named::F11 => "F11",
            Named::F12 => "F12",
            _ => return None,
        }
        .to_string(),
        Key::Character(c) => {
            let ch = c.chars().next()?;
            match ch {
                ',' => "Comma".into(),
                '.' => "Period".into(),
                '-' => "Minus".into(),
                '=' => "Equal".into(),
                '/' => "Slash".into(),
                '\\' => "Backslash".into(),
                '[' => "BracketLeft".into(),
                ']' => "BracketRight".into(),
                ';' => "Semicolon".into(),
                '\'' => "Apostrophe".into(),
                '`' => "Grave".into(),
                c if c.is_alphanumeric() => c.to_uppercase().to_string(),
                _ => return None,
            }
        }
        Key::Unidentified => return None,
    };
    let mut parts = Vec::new();
    if mods.logo() {
        parts.push("Mod");
    }
    if mods.control() {
        parts.push("Ctrl");
    }
    if mods.alt() {
        parts.push("Alt");
    }
    if mods.shift() {
        parts.push("Shift");
    }
    parts.push(&k);
    Some(parts.join("+"))
}

/// What a key press is being caught for.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Default(String),
    Custom(usize),
    New,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Capture(Target),
    Pressed(Key, keyboard::Modifiers),
    Cancel,
    Disable(String, bool),
    Reset(String),
    NewTitle(String),
    NewCommand(String),
    Add,
    Remove(usize),
    Filter(String),
    ResetAll,
}

pub struct Keys {
    defaults: Vec<Bind>,
    o: Overrides,
    capturing: Option<Target>,
    /// The key picked for a new shortcut.
    new_key: String,
    new_title: String,
    new_command: String,
    filter: String,
    status: Option<Result<String, String>>,
    tern_session: bool,
}

fn m(msg: Msg) -> Message {
    Message::Keys(msg)
}

impl Keys {
    pub fn new() -> Keys {
        Keys {
            defaults: parse_defaults(&defaults_text()),
            o: Overrides::load(),
            capturing: None,
            new_key: String::new(),
            new_title: String::new(),
            new_command: String::new(),
            filter: String::new(),
            status: None,
            tern_session: niri::in_tern_session(),
        }
    }

    pub fn capturing(&self) -> bool {
        self.capturing.is_some()
    }

    /// The key a default is on now.
    fn key_of(&self, b: &Bind) -> String {
        self.o.rebind.get(&b.key).cloned().unwrap_or_else(|| b.key.clone())
    }

    /// What already uses this key, other than `except`.
    fn used_by(&self, key: &str, except: &Target) -> Option<String> {
        let n = normalise(key);
        for b in &self.defaults {
            if *except == Target::Default(b.key.clone()) || self.o.disabled.contains(&b.key) {
                continue;
            }
            if normalise(&self.key_of(b)) == n {
                return Some(b.title.clone());
            }
        }
        for (i, c) in self.o.custom.iter().enumerate() {
            if *except != Target::Custom(i) && normalise(&c.key) == n {
                return Some(if c.title.is_empty() { c.command.clone() } else { c.title.clone() });
            }
        }
        if *except != Target::New && !self.new_key.is_empty() && normalise(&self.new_key) == n {
            return Some("the new shortcut".into());
        }
        None
    }

    fn save(&mut self, done: &str) {
        let toml = match toml::to_string_pretty(&self.o) {
            Ok(t) => format!("# Tern Settings' Shortcuts page: changes to Tern's default key bindings, and your own.\n{t}"),
            Err(e) => {
                self.status = Some(Err(e.to_string()));
                return;
            }
        };
        match niri::commit(&[(kdl_path(), binds_kdl(&self.o)), (toml_path(), toml)]) {
            Ok(()) => self.status = Some(Ok(if self.tern_session { done.to_string() } else { format!("{done}. It applies in the Tern session") })),
            Err(e) => {
                self.o = Overrides::load();
                self.status = Some(Err(e));
            }
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Capture(t) => {
                self.capturing = Some(t);
                self.status = None;
            }
            Msg::Cancel => self.capturing = None,
            Msg::Pressed(key, mods) => {
                let Some(target) = self.capturing.clone() else { return };
                if matches!(key, Key::Named(Named::Escape)) && mods.is_empty() {
                    self.capturing = None;
                    return;
                }
                let Some(name) = key_name(&key, mods) else { return };
                if let Some(other) = self.used_by(&name, &target) {
                    self.status = Some(Err(format!("{} is already used by “{other}”. Press another, or Esc to cancel.", display(&name))));
                    return;
                }
                self.capturing = None;
                match target {
                    Target::Default(k) => {
                        if normalise(&name) == normalise(&k) {
                            self.o.rebind.remove(&k);
                        } else {
                            self.o.rebind.insert(k.clone(), name.clone());
                        }
                        self.o.disabled.retain(|d| *d != k);
                        self.save(&format!("Moved to {}", display(&name)));
                    }
                    Target::Custom(i) => {
                        if let Some(c) = self.o.custom.get_mut(i) {
                            c.key = name.clone();
                            self.save(&format!("Moved to {}", display(&name)));
                        }
                    }
                    Target::New => {
                        self.new_key = name;
                        self.status = None;
                    }
                }
            }
            Msg::Disable(k, off) => {
                self.o.disabled.retain(|d| *d != k);
                if off {
                    self.o.disabled.push(k);
                    self.save("Turned off");
                } else {
                    let b = self.defaults.iter().find(|b| b.key == k).cloned();
                    if let Some(other) = b.and_then(|b| self.used_by(&self.key_of(&b), &Target::Default(k.clone()))) {
                        self.o.disabled.push(k);
                        self.status = Some(Err(format!("Its key is used by “{other}” now. Change one of them first.")));
                    } else {
                        self.save("Turned back on");
                    }
                }
            }
            Msg::Reset(k) => {
                if let Some(other) = self.used_by(&k, &Target::Default(k.clone())) {
                    self.status = Some(Err(format!("{} is used by “{other}” now. Change that one first.", display(&k))));
                    return;
                }
                self.o.rebind.remove(&k);
                self.o.disabled.retain(|d| *d != k);
                self.save(&format!("Back on {}", display(&k)));
            }
            Msg::NewTitle(t) => self.new_title = t,
            Msg::NewCommand(t) => self.new_command = t,
            Msg::Add => {
                if self.new_key.is_empty() || self.new_command.trim().is_empty() {
                    return;
                }
                self.o.custom.push(Custom { key: std::mem::take(&mut self.new_key), title: self.new_title.trim().to_string(), command: self.new_command.trim().to_string() });
                self.new_title.clear();
                self.new_command.clear();
                self.save("Shortcut added");
            }
            Msg::Remove(i) => {
                if i < self.o.custom.len() {
                    self.o.custom.remove(i);
                    self.capturing = None;
                    self.save("Shortcut removed");
                }
            }
            Msg::Filter(f) => self.filter = f,
            Msg::ResetAll => {
                self.o = Overrides::default();
                self.capturing = None;
                self.save("All shortcuts are back to Tern's defaults");
            }
        }
    }

    fn keycap(&self, key: &str, state: KeyState) -> El {
        let (fg, bg, line) = match state {
            KeyState::Normal => (ui::text_colour(), ui::panel(), ui::line()),
            KeyState::Changed => (ui::text_colour(), Color { a: 0.14, ..ui::accent() }, Color { a: 0.6, ..ui::accent() }),
            KeyState::Off => (ui::dim(), ui::panel(), ui::line()),
            KeyState::Listening => (ui::accent(), Color { a: 0.14, ..ui::accent() }, ui::accent()),
        };
        container(text(key.to_string()).font(ui::mono()).size(ui::SIZE - 1.0).color(fg))
            .padding([4, 10])
            .style(move |_| container::Style { background: Some(bg.into()), border: Border { color: line, width: 1.0, radius: 6.0.into() }, ..Default::default() })
            .into()
    }

    fn small(label: &str, msg: Message) -> El {
        button(text(label.to_string()).size(ui::SIZE - 2.0).color(ui::dim()))
            .padding([4, 9])
            .on_press(msg)
            .style(|_, st| button::Style {
                background: Some(if matches!(st, button::Status::Hovered) { ui::surface2() } else { Color::TRANSPARENT }.into()),
                text_color: ui::dim(),
                border: Border { color: if matches!(st, button::Status::Hovered) { ui::line() } else { Color::TRANSPARENT }, width: 1.0, radius: 6.0.into() },
                ..Default::default()
            })
            .into()
    }

    pub fn view(&self) -> El {
        let mut body = column![].spacing(12);
        if !self.tern_session {
            body = body.push(text("You're not in the Tern session: changes are saved for it, and this session's shortcuts stay as they are.").size(ui::SIZE - 1.0).color(ui::dim()));
        }
        body = body.push(
            text("Click a shortcut, then press the keys you want. Keys niri already uses do their job instead of being picked up here, so turn that shortcut off first. Esc cancels.")
                .size(ui::SIZE - 1.0)
                .color(ui::dim()),
        );
        if let Some(s) = &self.status {
            body = body.push(match s {
                Ok(s) => text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim()),
                Err(e) => text(e.clone()).color(ui::error()),
            });
        }

        // your own shortcuts, and the form for a new one
        let listening_new = self.capturing == Some(Target::New);
        let mut mine = column![];
        for (i, c) in self.o.custom.iter().enumerate() {
            let listening = self.capturing == Some(Target::Custom(i));
            let title = if c.title.is_empty() { c.command.clone() } else { c.title.clone() };
            mine = mine.push(
                row![
                    column![text(title).color(ui::text_colour()), text(c.command.clone()).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::Fill),
                    button(self.keycap(&if listening { "Press keys…".into() } else { display(&c.key) }, if listening { KeyState::Listening } else { KeyState::Changed }))
                        .padding(0)
                        .on_press(if listening { m(Msg::Cancel) } else { m(Msg::Capture(Target::Custom(i))) })
                        .style(|_, _| button::Style::default()),
                    Self::small("Remove", m(Msg::Remove(i))),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .padding([8, 0]),
            );
            mine = mine.push(ui::divider());
        }
        let field = |ph: &str, v: &str, f: fn(String) -> Msg, mono: bool| {
            text_input(ph, v).on_input(move |t| m(f(t))).font(if mono { ui::mono() } else { ui::font() }).size(ui::SIZE).padding([6, 8]).style(ui::input_style(false))
        };
        let new_key_label = if listening_new {
            "Press keys…".to_string()
        } else if self.new_key.is_empty() {
            "Choose keys".to_string()
        } else {
            display(&self.new_key)
        };
        let can_add = !self.new_key.is_empty() && !self.new_command.trim().is_empty();
        mine = mine.push(
            column![
                row![field("Name, like Browser", &self.new_title, Msg::NewTitle, false).width(Length::FillPortion(2)), field("Command, like firefox", &self.new_command, Msg::NewCommand, true).width(Length::FillPortion(3))]
                    .spacing(8),
                row![
                    button(self.keycap(&new_key_label, if listening_new { KeyState::Listening } else if self.new_key.is_empty() { KeyState::Off } else { KeyState::Changed }))
                        .padding(0)
                        .on_press(if listening_new { m(Msg::Cancel) } else { m(Msg::Capture(Target::New)) })
                        .style(|_, _| button::Style::default()),
                    text("The command runs with sh, so pipes and && work").size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                    ui::action("Add shortcut", can_add.then(|| m(Msg::Add))),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .padding([12, 0]),
        );
        body = body.push(ui::section("YOUR SHORTCUTS")).push(ui::card(mine));

        // Tern's defaults, by section
        body = body.push(
            row![
                container(ui::section("TERN'S SHORTCUTS")).width(Length::Fill),
                text_input("Filter…", &self.filter).on_input(|t| m(Msg::Filter(t))).size(ui::SIZE).width(220).padding([5, 8]).style(ui::input_style(false)),
            ]
            .align_y(Alignment::Center),
        );
        let f = self.filter.to_lowercase();
        let mut sections: Vec<(String, Vec<&Bind>)> = Vec::new();
        for b in &self.defaults {
            if !f.is_empty() && !b.title.to_lowercase().contains(&f) && !display(&self.key_of(b)).to_lowercase().contains(&f) && !b.section.to_lowercase().contains(&f) {
                continue;
            }
            match sections.last_mut() {
                Some((s, v)) if *s == b.section => v.push(b),
                _ => sections.push((b.section.clone(), vec![b])),
            }
        }
        if sections.is_empty() {
            body = body.push(text("No shortcuts match").color(ui::dim()));
        }
        for (name, binds) in sections {
            let mut rows = column![container(text(name).size(ui::SIZE - 1.0).color(ui::accent())).padding(iced::Padding { top: 10.0, bottom: 4.0, ..Default::default() })];
            for b in binds {
                let off = self.o.disabled.contains(&b.key);
                let moved = self.o.rebind.contains_key(&b.key);
                let listening = self.capturing == Some(Target::Default(b.key.clone()));
                let state = if listening {
                    KeyState::Listening
                } else if off {
                    KeyState::Off
                } else if moved {
                    KeyState::Changed
                } else {
                    KeyState::Normal
                };
                let label = if listening { "Press keys…".to_string() } else { display(&self.key_of(b)) };
                let mut actions = row![].spacing(2).align_y(Alignment::Center);
                if moved || off {
                    actions = actions.push(Self::small("Reset", m(Msg::Reset(b.key.clone()))));
                }
                actions = actions.push(Self::small(if off { "Turn on" } else { "Turn off" }, m(Msg::Disable(b.key.clone(), !off))));
                let mut desc = column![text(b.title.clone()).color(if off { ui::dim() } else { ui::text_colour() })].spacing(2).width(Length::Fill);
                if moved {
                    desc = desc.push(text(format!("Was {}", display(&b.key))).size(ui::SIZE - 2.0).color(ui::dim()));
                } else if off {
                    desc = desc.push(text("Off").size(ui::SIZE - 2.0).color(ui::dim()));
                }
                rows = rows.push(
                    row![
                        desc,
                        button(self.keycap(&label, state))
                            .padding(0)
                            .on_press(if listening { m(Msg::Cancel) } else { m(Msg::Capture(Target::Default(b.key.clone()))) })
                            .style(|_, _| button::Style::default()),
                        actions,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .padding([5, 0]),
                );
            }
            body = body.push(ui::card(container(rows).padding(iced::Padding { bottom: 8.0, ..Default::default() })));
        }

        let changed = !self.o.rebind.is_empty() || !self.o.disabled.is_empty() || !self.o.custom.is_empty();
        body.push(
            row![
                text(format!("Saved in {}, applied through {}", toml_path().display(), kdl_path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                ui::action("Reset all shortcuts", changed.then(|| m(Msg::ResetAll))),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([8, 0]),
        )
        .into()
    }
}

#[derive(Clone, Copy)]
enum KeyState {
    Normal,
    Changed,
    Off,
    Listening,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "binds {\n    // === Apps ===\n    Mod+T hotkey-overlay-title=\"Open Terminal\" { spawn \"foot\"; }\n    //Mod+X { quit; }\n    Mod+Q repeat=false { close-window; }\n\n    // === Workspaces ===\n    Mod+1 { focus-workspace 1; }\n    XF86AudioMute allow-when-locked=true { spawn \"wpctl\"; }\n}\n";

    #[test]
    fn volume_keys_follow_the_sound_page() {
        let src = "binds {\n    XF86AudioRaiseVolume allow-when-locked=true { spawn \"wpctl\" \"set-volume\" \"-l\" \"1.5\" \"@DEFAULT_AUDIO_SINK@\" \"3%+\"; }\n    XF86AudioLowerVolume allow-when-locked=true { spawn \"wpctl\" \"set-volume\" \"@DEFAULT_AUDIO_SINK@\" \"3%-\"; }\n    // XF86AudioRaiseVolume { spawn \"wpctl\" \"set-volume\" \"@DEFAULT_AUDIO_SINK@\" \"3%+\"; }\n    Ctrl+XF86AudioRaiseVolume { spawn \"playerctl\" \"volume\" \"0.03+\"; }\n}\n";
        let cfg = crate::config::Config { volume_max: 100, volume_step: 5, volume_feedback: false, ..Default::default() };
        let out = with_volume(src, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[1], "    XF86AudioRaiseVolume allow-when-locked=true { spawn-sh \"wpctl set-volume -l 1.00 @DEFAULT_AUDIO_SINK@ 5%+ && wpctl set-mute @DEFAULT_AUDIO_SINK@ 0\"; }");
        assert_eq!(lines[2], "    XF86AudioLowerVolume allow-when-locked=true { spawn-sh \"wpctl set-volume -l 1.00 @DEFAULT_AUDIO_SINK@ 5%- && wpctl set-mute @DEFAULT_AUDIO_SINK@ 0\"; }");
        // turned off lines and the player's volume stay as they were
        assert!(lines[3].contains("3%+") && lines[4].contains("playerctl"));
        // still parses as the same keys
        assert_eq!(parse_defaults(&out).len(), parse_defaults(src).len());
    }

    #[test]
    fn reads_defaults() {
        let b = parse_defaults(SRC);
        let keys: Vec<&str> = b.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(keys, ["Mod+T", "Mod+Q", "Mod+1", "XF86AudioMute"]);
        assert_eq!(b[0].title, "Open Terminal");
        assert_eq!(b[0].section, "Apps");
        assert_eq!(b[1].title, "Close window");
        assert_eq!(b[2].title, "Focus workspace 1");
        assert_eq!(b[2].section, "Workspaces");
        assert_eq!(b[3].title, "Mute");
    }

    #[test]
    fn applies_changes() {
        let o = Overrides {
            rebind: [("Mod+Q".to_string(), "Mod+Shift+Q".to_string())].into(),
            disabled: vec!["Mod+1".into()],
            custom: vec![Custom { key: "Mod+B".into(), title: "Browser".into(), command: "firefox \"x\"".into() }],
        };
        let out = generate(SRC, &o);
        assert!(out.contains("    Mod+Shift+Q repeat=false { close-window; } // was Mod+Q"));
        assert!(out.contains("// turned off in Tern Settings: Mod+1 { focus-workspace 1; }"));
        assert!(out.contains("    Mod+B hotkey-overlay-title=\"Browser\" { spawn-sh \"firefox \\\"x\\\"\"; }\n}"));
        assert_eq!(parse_defaults(&out).len(), 4);
    }

    #[test]
    fn keys() {
        assert_eq!(normalise("Shift+Mod+q"), normalise("Super+Shift+Q"));
        assert_ne!(normalise("Mod+Q"), normalise("Mod+Shift+Q"));
        assert_eq!(display("Mod+Shift+Left"), "Super + Shift + ←");
        assert_eq!(display("XF86AudioRaiseVolume"), "Raise Volume");
        assert_eq!(key_name(&Key::Character("q".into()), keyboard::Modifiers::LOGO | keyboard::Modifiers::SHIFT).as_deref(), Some("Mod+Shift+Q"));
        assert_eq!(key_name(&Key::Character(",".into()), keyboard::Modifiers::LOGO).as_deref(), Some("Mod+Comma"));
        assert_eq!(key_name(&Key::Named(Named::Super), keyboard::Modifiers::LOGO), None);
    }

    #[test]
    fn close_goes_to_the_shell() {
        let out = with_overview_close(&generate(SRC, &Overrides::default()));
        assert!(out.contains(r#"Mod+Q repeat=false { spawn-sh "tern-shell msg window close || niri msg action close-window"; }"#), "{out}");
        let tree = niri::parse(&out);
        let q = tree[0].children.iter().find(|n| n.name == "Mod+Q").unwrap();
        assert_eq!(q.children[0].name, "spawn-sh");
    }

    #[test]
    fn super_escape_goes_to_the_shell() {
        let out = with_overview_escape("binds {\n    Mod+Escape allow-inhibiting=false { toggle-keyboard-shortcuts-inhibit; }\n    Mod+I { toggle-keyboard-shortcuts-inhibit; }\n}\n");
        assert!(out.contains(r#"Mod+Escape allow-inhibiting=false { spawn-sh "tern-shell msg switcher escape || niri msg action toggle-keyboard-shortcuts-inhibit"; }"#), "{out}");
        assert!(out.contains("Mod+I { toggle-keyboard-shortcuts-inhibit; }"), "{out}");
    }

    #[test]
    fn super_tap_goes_inside_binds() {
        let out = with_super_tap("binds {\n    Mod+T { spawn \"foot\"; }\n}\n", false);
        let tree = niri::parse(&out);
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].children[1].name, "Mod");
        assert!(out.contains(crate::config::SUPER_TAP_MARK));
        assert!(out.contains(r#""switcher" "show""#));
        let out = with_super_tap("binds {\n}\n", true);
        assert!(out.contains(r#""switcher" "super-tap""#) && out.contains(crate::config::SUPER_TAP_MARK));
    }
}
