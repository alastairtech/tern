//! The Keyboard & mouse page: keyboard layout and repeat, the mouse, the touchpad, and focus
//! following the pointer. Saved in `~/.config/tern/input.toml` and written to
//! `~/.config/tern/input.kdl`, which the Tern session's niri config includes.
//!
//! niri can't switch a setting like `tap` off from a later file once an earlier one switched it
//! on, so the page takes over the whole `input` section: input.kdl holds your niri config's
//! `input` block with these settings put in, and the copy of your config in the Tern session's
//! niri.kdl leaves its `input` block out (`tern update` does the same each time it makes it).
//! Your own niri config isn't changed. Until something is changed here, the page shows what your
//! niri config already sets and changes nothing.

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Length};
use serde::{Deserialize, Serialize};

use crate::Message;
use crate::niri::{self, Node};
use crate::ui::{self, El};

pub fn toml_path() -> std::path::PathBuf {
    niri::dir().join("input.toml")
}
pub fn kdl_path() -> std::path::PathBuf {
    niri::dir().join("input.kdl")
}

const EMPTY_KDL: &str = "// Written by Tern Settings (Keyboard & mouse page). Nothing is set here yet: your niri config decides.\n";

/// What Caps Lock does: the XKB option for it, and its name. Empty: plain Caps Lock.
const CAPS: [(&str, &str); 4] = [("", "Caps Lock"), ("ctrl:nocaps", "Ctrl"), ("caps:escape", "Escape"), ("caps:backspace", "Backspace")];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mouse {
    pub natural_scroll: bool,
    pub left_handed: bool,
    /// libinput's pointer speed, -100 to 100 (niri's accel-speed times 100).
    pub speed: i32,
    /// No acceleration: the pointer moves as far as the hand, however fast.
    pub flat: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Touchpad {
    pub tap: bool,
    /// Tap, then hold and move to drag.
    pub drag: bool,
    /// Off while typing.
    pub dwt: bool,
    pub natural_scroll: bool,
    pub speed: i32,
    pub flat: bool,
    /// two-finger, edge, or empty for the touchpad's own.
    pub scroll_method: String,
    /// button-areas, clickfinger, or empty for the touchpad's own.
    pub click_method: String,
    pub off_with_mouse: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    /// XKB layout, or several with commas ("us,ru"); empty: the system's (localectl).
    pub layout: String,
    pub variant: String,
    /// The XKB option for Caps Lock (one of [`CAPS`]).
    pub caps: String,
    /// Any other XKB options, with commas.
    pub options: String,
    pub repeat_delay: u32,
    pub repeat_rate: u32,
    pub numlock: bool,
    pub focus_follows_mouse: bool,
    pub warp_mouse: bool,
    pub mouse: Mouse,
    pub touchpad: Touchpad,
}

// niri's and libinput's defaults
impl Default for Mouse {
    fn default() -> Mouse {
        Mouse { natural_scroll: false, left_handed: false, speed: 0, flat: false }
    }
}
impl Default for Touchpad {
    fn default() -> Touchpad {
        Touchpad { tap: false, drag: true, dwt: false, natural_scroll: false, speed: 0, flat: false, scroll_method: String::new(), click_method: String::new(), off_with_mouse: false }
    }
}
impl Default for Input {
    fn default() -> Input {
        Input {
            layout: String::new(),
            variant: String::new(),
            caps: String::new(),
            options: String::new(),
            repeat_delay: 600,
            repeat_rate: 25,
            numlock: false,
            focus_follows_mouse: false,
            warp_mouse: false,
            mouse: Mouse::default(),
            touchpad: Touchpad::default(),
        }
    }
}

/// A flag: there means on, unless it says false (only some take a value).
fn flag(n: &Node) -> bool {
    n.arg() != Some("false")
}

fn speed(n: &Node) -> Option<i32> {
    n.arg()?.parse::<f64>().ok().map(|v| (v * 100.0).round().clamp(-100.0, 100.0) as i32)
}

/// Caps Lock's option, and the rest, from an XKB options list.
fn split_options(all: &str) -> (String, String) {
    let mut caps = String::new();
    let mut rest = Vec::new();
    for o in all.split(',').map(str::trim).filter(|o| !o.is_empty()) {
        if caps.is_empty() && CAPS.iter().any(|(c, _)| !c.is_empty() && *c == o) {
            caps = o.to_string();
        } else {
            rest.push(o);
        }
    }
    (caps, rest.join(","))
}

impl Input {
    /// What the page saved, if anything has been changed on it.
    pub fn saved() -> Option<Input> {
        toml::from_str(&std::fs::read_to_string(toml_path()).ok()?).ok()
    }

    /// The saved choices, or else what the niri config sets now.
    pub fn load() -> (Input, bool) {
        match Input::saved() {
            Some(i) => (i, true),
            None => (Input::from_config(&niri::load_tree(&niri::root())), false),
        }
    }

    /// Read the values niri ends up with from a config's nodes, later ones winning.
    pub fn from_config(tree: &[Node]) -> Input {
        let mut i = Input::default();
        for n in tree.iter().filter(|n| n.name == "input") {
            for c in &n.children {
                match c.name.as_str() {
                    "keyboard" => {
                        for k in &c.children {
                            match k.name.as_str() {
                                "xkb" => {
                                    for x in &k.children {
                                        let v = x.arg().unwrap_or_default().to_string();
                                        match x.name.as_str() {
                                            "layout" => i.layout = v,
                                            "variant" => i.variant = v,
                                            "options" => (i.caps, i.options) = split_options(&v),
                                            _ => {}
                                        }
                                    }
                                }
                                "repeat-delay" => i.repeat_delay = k.arg().and_then(|v| v.parse().ok()).unwrap_or(i.repeat_delay),
                                "repeat-rate" => i.repeat_rate = k.arg().and_then(|v| v.parse().ok()).unwrap_or(i.repeat_rate),
                                "numlock" => i.numlock = flag(k),
                                _ => {}
                            }
                        }
                    }
                    "mouse" => {
                        let m = &mut i.mouse;
                        for k in &c.children {
                            match k.name.as_str() {
                                "natural-scroll" => m.natural_scroll = true,
                                "left-handed" => m.left_handed = true,
                                "accel-speed" => m.speed = speed(k).unwrap_or(m.speed),
                                "accel-profile" => m.flat = k.arg() == Some("flat"),
                                _ => {}
                            }
                        }
                    }
                    "touchpad" => {
                        let t = &mut i.touchpad;
                        for k in &c.children {
                            match k.name.as_str() {
                                "tap" => t.tap = true,
                                "drag" => t.drag = flag(k),
                                "dwt" => t.dwt = true,
                                "natural-scroll" => t.natural_scroll = true,
                                "disabled-on-external-mouse" => t.off_with_mouse = true,
                                "accel-speed" => t.speed = speed(k).unwrap_or(t.speed),
                                "accel-profile" => t.flat = k.arg() == Some("flat"),
                                "scroll-method" => t.scroll_method = k.arg().unwrap_or_default().to_string(),
                                "click-method" => t.click_method = k.arg().unwrap_or_default().to_string(),
                                _ => {}
                            }
                        }
                    }
                    "focus-follows-mouse" => i.focus_follows_mouse = true,
                    "warp-mouse-to-focus" => i.warp_mouse = true,
                    _ => {}
                }
            }
        }
        i
    }

    /// input.kdl: `user`'s `input` block (the inside of its braces, from your niri config) with
    /// these settings in place of its own. Whatever else it has (a trackpoint, a tablet…) is kept
    /// as written.
    pub fn to_kdl(&self, user: &str) -> String {
        let q = niri::quote;
        let b = |on: bool| if on { "true" } else { "false" };
        let mut kb = Vec::new();
        if !self.layout.is_empty() {
            let options: Vec<&str> = [self.caps.as_str(), self.options.as_str()].into_iter().filter(|o| !o.is_empty()).collect();
            let xkb = vec![format!("layout {}", q(&self.layout)), format!("variant {}", q(&self.variant)), format!("options {}", q(&options.join(",")))];
            kb.push(block("xkb", &xkb, &kept(&children(user, "keyboard").iter().flat_map(|k| children(k, "xkb")).collect::<Vec<_>>(), &["layout", "variant", "options"])));
        }
        kb.push(format!("repeat-delay {}", self.repeat_delay));
        kb.push(format!("repeat-rate {}", self.repeat_rate));
        kb.push(format!("numlock {}", b(self.numlock)));
        // a system layout leaves the xkb block as your config has it
        let kb_managed: &[&str] = if self.layout.is_empty() { &["repeat-delay", "repeat-rate", "numlock"] } else { &["xkb", "repeat-delay", "repeat-rate", "numlock"] };

        let pointer = |speed: i32, flat: bool, natural: bool| {
            let mut v = Vec::new();
            if natural {
                v.push("natural-scroll".to_string());
            }
            v.push(format!("accel-speed {:.2}", speed as f64 / 100.0));
            v.push(format!("accel-profile {}", q(if flat { "flat" } else { "adaptive" })));
            v
        };
        let mut mouse = pointer(self.mouse.speed, self.mouse.flat, self.mouse.natural_scroll);
        if self.mouse.left_handed {
            mouse.push("left-handed".into());
        }
        let t = &self.touchpad;
        let mut pad = pointer(t.speed, t.flat, t.natural_scroll);
        for (on, name) in [(t.tap, "tap"), (t.dwt, "dwt"), (t.off_with_mouse, "disabled-on-external-mouse")] {
            if on {
                pad.push(name.into());
            }
        }
        pad.push(format!("drag {}", b(t.drag)));
        if !t.scroll_method.is_empty() {
            pad.push(format!("scroll-method {}", q(&t.scroll_method)));
        }
        if !t.click_method.is_empty() {
            pad.push(format!("click-method {}", q(&t.click_method)));
        }

        let one = |name: &str| children(user, name);
        let mut top = vec![
            block("keyboard", &kb, &kept(&one("keyboard"), kb_managed)),
            block("touchpad", &pad, &kept(&one("touchpad"), &["tap", "drag", "dwt", "natural-scroll", "disabled-on-external-mouse", "accel-speed", "accel-profile", "scroll-method", "click-method"])),
            block("mouse", &mouse, &kept(&one("mouse"), &["natural-scroll", "left-handed", "accel-speed", "accel-profile"])),
        ];
        // these two keep their settings (max-scroll-amount, mode) as your config writes them
        for (on, name) in [(self.focus_follows_mouse, "focus-follows-mouse"), (self.warp_mouse, "warp-mouse-to-focus")] {
            if on {
                top.push(node_text(user, name).unwrap_or_else(|| name.to_string()));
            }
        }
        let rest = kept(&[user], &["keyboard", "touchpad", "mouse", "focus-follows-mouse", "warp-mouse-to-focus"]);
        format!(
            "// Written by Tern Settings (Keyboard & mouse page); changes made here are overwritten.\n// Your niri config's input section, with the page's settings in it. Use my niri config on the\n// page to go back to it.\n\n{}\n",
            block("input", &top, &rest)
        )
    }
}

/// The insides of `parent`'s child blocks called `name`.
fn children<'a>(parent: &'a str, name: &str) -> Vec<&'a str> {
    niri::spans(parent).into_iter().filter(|s| s.name == name).filter_map(|s| s.body.map(|r| &parent[r])).collect()
}

/// The text of the last child node called `name`.
fn node_text(parent: &str, name: &str) -> Option<String> {
    niri::spans(parent).into_iter().rev().find(|s| s.name == name).map(|s| parent[s.range].to_string())
}

/// The nodes in `bodies` that aren't one of `managed`, as written (commented-out ones included).
fn kept(bodies: &[&str], managed: &[&str]) -> Vec<String> {
    bodies
        .iter()
        .flat_map(|body| {
            niri::spans(body).into_iter().filter(|s| !managed.contains(&s.name.as_str()) && !managed.iter().any(|m| s.name == format!("/-{m}"))).map(|s| {
                // its later lines lose the indent it had, so it sits where it's put
                let col = body[..s.range.start].rsplit('\n').next().map_or(0, |l| l.chars().count());
                let mut lines = body[s.range].lines();
                let first = lines.next().unwrap_or_default().to_string();
                lines.fold(first, |acc, l| {
                    let cut = l.chars().take(col).take_while(|c| c.is_whitespace()).map(char::len_utf8).sum::<usize>();
                    acc + "\n" + &l[cut..]
                })
            })
        })
        .collect()
}

/// `name { … }`, each line of `nodes` and then `kept` indented inside it.
fn block(name: &str, nodes: &[String], kept: &[String]) -> String {
    let mut out = format!("{name} {{\n");
    for n in nodes.iter().chain(kept) {
        for line in n.lines() {
            out += &if line.trim().is_empty() { "\n".to_string() } else { format!("    {line}\n") };
        }
    }
    out + "}"
}

/// The inside of the `input` blocks in a config's own text (not its includes).
fn input_body(src: &str) -> String {
    niri::spans(src).into_iter().filter(|s| s.name == "input").filter_map(|s| s.body.map(|r| src[r].to_string())).collect::<Vec<_>>().join("\n")
}

/// What niri.kdl has in place of its input block.
const STRIPPED: &str = "// (input: in input.kdl, from Tern Settings' Keyboard & mouse page)";

/// The text without its top-level `input` blocks.
fn strip_input(src: &str) -> String {
    let mut out = src.to_string();
    for s in niri::spans(src).into_iter().rev().filter(|s| s.name == "input") {
        out.replace_range(s.range, STRIPPED);
    }
    out
}

/// The files to write for these settings: input.kdl, and the Tern session's niri.kdl without its
/// own input block and with input.kdl included. With None, input.kdl is your config's input block
/// as it is.
pub fn files(input: Option<&Input>) -> Vec<(std::path::PathBuf, String)> {
    let user = input_body(&std::fs::read_to_string(niri::user_config()).unwrap_or_default());
    let main = niri::dir().join("niri.kdl");
    let Ok(text) = std::fs::read_to_string(&main) else {
        // no Tern session config yet: tern update makes it, and runs this again
        return vec![(kdl_path(), input.map_or_else(|| EMPTY_KDL.to_string(), |i| i.to_kdl(&user)))];
    };
    let Some(input) = input else {
        // nothing set here: leave niri.kdl as tern update made it
        return vec![(kdl_path(), EMPTY_KDL.to_string())];
    };
    let mut text = strip_input(&text);
    if !text.contains("\"input.kdl\"") {
        text += "\ninclude optional=true \"input.kdl\"\n";
    }
    vec![(kdl_path(), input.to_kdl(&user)), (main, text)]
}

/// Other files that set input, which this page can't override: an `include` in your niri config.
fn other_sources() -> Vec<std::path::PathBuf> {
    let main = niri::dir().join("niri.kdl");
    let mut v: Vec<std::path::PathBuf> = niri::load_tree_sourced(&niri::root())
        .into_iter()
        .filter(|(n, p)| n.name == "input" && *p != main && *p != kdl_path() && *p != niri::user_config())
        .map(|(_, p)| p)
        .collect();
    v.dedup();
    v
}

/// XKB layouts and their variants, from the system's list: (code, name) and (layout, code, name).
fn xkb_lists() -> (Vec<(String, String)>, Vec<(String, String, String)>) {
    let Ok(s) = std::fs::read_to_string("/usr/share/X11/xkb/rules/evdev.lst") else { return Default::default() };
    let (mut layouts, mut variants) = (Vec::new(), Vec::new());
    let mut section = "";
    for line in s.lines() {
        if let Some(h) = line.strip_prefix("! ") {
            section = if h.trim() == "layout" { "layout" } else if h.trim() == "variant" { "variant" } else { "" };
            continue;
        }
        let t = line.trim();
        let Some((code, rest)) = t.split_once(char::is_whitespace) else { continue };
        let rest = rest.trim();
        match section {
            "layout" => layouts.push((code.to_string(), rest.to_string())),
            "variant" => {
                if let Some((layout, name)) = rest.split_once(':') {
                    variants.push((layout.trim().to_string(), code.to_string(), name.trim().to_string()));
                }
            }
            _ => {}
        }
    }
    layouts.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    (layouts, variants)
}

/// Is there a touchpad?
fn has_touchpad() -> bool {
    std::fs::read_to_string("/proc/bus/input/devices").is_ok_and(|s| s.lines().any(|l| l.starts_with("N: Name=") && { let l = l.to_lowercase(); l.contains("touchpad") || l.contains("trackpad") }))
}

/// A choice in a list: what's saved, and what's shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Opt {
    value: String,
    label: String,
}

impl std::fmt::Display for Opt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Num {
    RepeatDelay,
    RepeatRate,
    MouseSpeed,
    PadSpeed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Numlock,
    FocusFollows,
    Warp,
    MouseNatural,
    MouseLeft,
    MouseFlat,
    Tap,
    Drag,
    Dwt,
    PadNatural,
    PadFlat,
    OffWithMouse,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Layout(Opt),
    Variant(Opt),
    Caps(&'static str),
    /// The other XKB options being typed; saved on Enter.
    Options(String),
    Flag(Flag, bool),
    /// A slider moved; saved on release.
    Num(Num, f32),
    ScrollMethod(&'static str),
    ClickMethod(&'static str),
    Save,
    Reset,
    /// The on-screen keyboard: when it opens by itself, and its key height (saved on release).
    OskAuto(tern_common::osk::Auto),
    OskKeys(f32),
    OskOpacity(f32),
    OskRoom(bool),
    OskSwipe(bool),
    /// A shortcut key: what it does, its keys or command (saved on Enter), its icon.
    OskDoes(usize, tern_common::osk::Does),
    OskValue(usize, String),
    OskIcon(usize, IconChoice),
    OskIconText(usize, String),
    OskSave,
}

fn m(msg: Msg) -> Message {
    Message::Input(msg)
}

pub struct InputPage {
    input: Input,
    /// Saved in input.toml (false: shown from the niri config).
    managed: bool,
    layouts: Vec<(String, String)>,
    variants: Vec<(String, String, String)>,
    touchpad: bool,
    others: Vec<std::path::PathBuf>,
    status: Option<Result<String, String>>,
    tern_session: bool,
    osk: tern_common::osk::Settings,
    touchscreen: bool,
    /// UniBar's icon style, for the shortcut keys' icons.
    icon_set: crate::config::IconSet,
}

/// A shortcut key's icon, as picked: the action's own, one of Tern's, or text or a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconChoice {
    Own,
    Named(&'static str),
    Custom,
}

impl std::fmt::Display for IconChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IconChoice::Own => f.write_str("Its own"),
            IconChoice::Named(n) => {
                let mut c = n.chars();
                let first = c.next().map(|x| x.to_uppercase().collect::<String>()).unwrap_or_default();
                write!(f, "{first}{}", c.as_str())
            }
            IconChoice::Custom => f.write_str("Custom…"),
        }
    }
}

impl IconChoice {
    fn of(s: &tern_common::osk::Shortcut) -> IconChoice {
        let icon = s.icon.trim();
        if icon.is_empty() {
            IconChoice::Own
        } else if let Some(n) = crate::icons::NAMED.iter().find(|n| **n == icon) {
            IconChoice::Named(n)
        } else {
            IconChoice::Custom
        }
    }
}

impl InputPage {
    pub fn layout(&self) -> &str {
        &self.input.layout
    }

    pub fn has_touchpad(&self) -> bool {
        self.touchpad
    }

    pub fn new() -> InputPage {
        let (input, managed) = Input::load();
        let (layouts, variants) = xkb_lists();
        InputPage { input, managed, layouts, variants, touchpad: has_touchpad(), others: other_sources(), status: None, tern_session: niri::in_tern_session(), osk: tern_common::osk::Settings::load(), touchscreen: tern_common::osk::has_touchscreen(), icon_set: crate::config::Config::load().icons }
    }

    fn save(&mut self) {
        let toml = match toml::to_string_pretty(&self.input) {
            Ok(t) => format!("# Tern Settings' Keyboard & mouse page. Written to input.kdl for niri.\n{t}"),
            Err(e) => {
                self.status = Some(Err(e.to_string()));
                return;
            }
        };
        let mut files = files(Some(&self.input));
        files.push((toml_path(), toml));
        match niri::commit(&files) {
            Ok(()) => {
                self.managed = true;
                self.status = Some(Ok(if self.tern_session { "Applied".into() } else { "Saved: it applies in the Tern session".into() }));
            }
            Err(e) => {
                let (input, managed) = Input::load();
                self.input = input;
                self.managed = managed;
                self.status = Some(Err(e));
            }
        }
    }

    /// tern-osk reads it each time it opens.
    fn save_osk(&mut self) {
        self.status = match self.osk.save() {
            Ok(()) => {
                // a running keyboard takes it now (one that isn't running reads it when it starts)
                let _ = tern_common::osk::send("reload");
                // swiping up from the bottom edge: niri's
                match tern_common::osk::write_touch(self.osk.swipe) {
                    Ok(()) => Some(Ok("Saved".into())),
                    Err(e) => Some(Err(e)),
                }
            }
            Err(e) => Some(Err(format!("Couldn't save {}: {e}", tern_common::osk::path().display()))),
        };
    }

    pub fn update(&mut self, msg: Msg) {
        let i = &mut self.input;
        match msg {
            Msg::Layout(o) => {
                if o.value != i.layout {
                    i.variant.clear();
                }
                i.layout = o.value;
            }
            Msg::Variant(o) => i.variant = o.value,
            Msg::Caps(c) => i.caps = c.into(),
            Msg::Options(t) => {
                i.options = t;
                return;
            }
            Msg::Flag(f, on) => {
                let t = &mut i.touchpad;
                match f {
                    Flag::Numlock => i.numlock = on,
                    Flag::FocusFollows => i.focus_follows_mouse = on,
                    Flag::Warp => i.warp_mouse = on,
                    Flag::MouseNatural => i.mouse.natural_scroll = on,
                    Flag::MouseLeft => i.mouse.left_handed = on,
                    Flag::MouseFlat => i.mouse.flat = on,
                    Flag::Tap => t.tap = on,
                    Flag::Drag => t.drag = on,
                    Flag::Dwt => t.dwt = on,
                    Flag::PadNatural => t.natural_scroll = on,
                    Flag::PadFlat => t.flat = on,
                    Flag::OffWithMouse => t.off_with_mouse = on,
                }
            }
            Msg::Num(n, v) => {
                match n {
                    Num::RepeatDelay => i.repeat_delay = ((v / 10.0).round() * 10.0) as u32,
                    Num::RepeatRate => i.repeat_rate = v.round() as u32,
                    Num::MouseSpeed => i.mouse.speed = v.round() as i32,
                    Num::PadSpeed => i.touchpad.speed = v.round() as i32,
                }
                return;
            }
            Msg::ScrollMethod(s) => i.touchpad.scroll_method = s.into(),
            Msg::ClickMethod(c) => i.touchpad.click_method = c.into(),
            Msg::Save => {}
            Msg::OskAuto(a) => {
                self.osk.auto = a;
                self.save_osk();
                return;
            }
            Msg::OskKeys(v) => {
                self.osk.key_height = v.round() as u32;
                return;
            }
            Msg::OskDoes(i, d) => {
                self.osk.shortcuts[i].does = d;
                self.save_osk();
                return;
            }
            Msg::OskValue(i, v) => {
                self.osk.shortcuts[i].value = v;
                return;
            }
            Msg::OskIcon(i, c) => {
                self.osk.shortcuts[i].icon = match c {
                    IconChoice::Own => String::new(),
                    IconChoice::Named(n) => n.to_string(),
                    // something to change: a star, until it's typed over
                    IconChoice::Custom => "★".into(),
                };
                self.save_osk();
                return;
            }
            Msg::OskIconText(i, t) => {
                self.osk.shortcuts[i].icon = t;
                return;
            }
            Msg::OskSwipe(on) => {
                self.osk.swipe = on;
                self.save_osk();
                return;
            }
            Msg::OskRoom(r) => {
                self.osk.make_room = r;
                self.save_osk();
                return;
            }
            Msg::OskOpacity(v) => {
                self.osk.opacity = v.round() as u32;
                return;
            }
            Msg::OskSave => {
                self.save_osk();
                return;
            }
            Msg::Reset => {
                let _ = std::fs::remove_file(toml_path());
                // niri.kdl has no input block of its own now (until tern update makes it again), so
                // input.kdl becomes your config's, as it is
                let user = input_body(&std::fs::read_to_string(niri::user_config()).unwrap_or_default());
                let stripped = std::fs::read_to_string(niri::dir().join("niri.kdl")).is_ok_and(|t| t.contains(STRIPPED));
                let kdl = if stripped && !user.trim().is_empty() {
                    format!("// Written by Tern Settings (Keyboard & mouse page): your niri config's input section, as it is.\n\ninput {{{user}}}\n")
                } else {
                    EMPTY_KDL.to_string()
                };
                let r = niri::commit(&[(kdl_path(), kdl)]);
                let (input, managed) = Input::load();
                self.input = input;
                self.managed = managed;
                self.status = Some(r.map(|_| "Back to your niri config".into()));
                return;
            }
        }
        self.save();
    }

    pub fn view(&self) -> El {
        let i = &self.input;
        let toggle = |title: &str, hint: &str, on: bool, f: Flag| ui::toggle_row(title, hint, on, move |b| m(Msg::Flag(f, b)));

        // keyboard
        let mut layout_opts = vec![Opt { value: String::new(), label: "The system's (localectl)".into() }];
        layout_opts.extend(self.layouts.iter().map(|(c, n)| Opt { value: c.clone(), label: format!("{n} ({c})") }));
        if !i.layout.is_empty() && !layout_opts.iter().any(|o| o.value == i.layout) {
            layout_opts.insert(1, Opt { value: i.layout.clone(), label: format!("{} (from your config)", i.layout) });
        }
        let layout_sel = layout_opts.iter().find(|o| o.value == i.layout).cloned();
        let mut keyboard = column![ui::row_with(
            "Layout",
            "What the keys type. The system's is what localectl set-x11-keymap chose",
            ui::pick(layout_opts, layout_sel, |o: Opt| m(Msg::Layout(o)), 300.0, ui::font()),
        )];
        if !i.layout.is_empty() && !i.layout.contains(',') {
            let mut variant_opts = vec![Opt { value: String::new(), label: "Standard".into() }];
            variant_opts.extend(self.variants.iter().filter(|(l, _, _)| *l == i.layout).map(|(_, c, n)| Opt { value: c.clone(), label: n.clone() }));
            if !i.variant.is_empty() && !variant_opts.iter().any(|o| o.value == i.variant) {
                variant_opts.push(Opt { value: i.variant.clone(), label: i.variant.clone() });
            }
            if variant_opts.len() > 1 {
                let sel = variant_opts.iter().find(|o| o.value == i.variant).cloned();
                keyboard = keyboard.push(ui::divider()).push(ui::row_with("Variant", "", ui::pick(variant_opts, sel, |o: Opt| m(Msg::Variant(o)), 300.0, ui::font())));
            }
        }
        if i.layout.is_empty() {
            keyboard = keyboard.push(text("Pick a layout to change Caps Lock or other XKB options: with the system's layout, niri takes all of them from the system").size(ui::SIZE - 2.0).color(ui::dim()));
        } else {
            keyboard = keyboard
                .push(ui::divider())
                .push(ui::choice("Caps Lock key", "What the Caps Lock key does", CAPS.iter().map(|(v, n)| (*n, i.caps == *v, m(Msg::Caps(v)))).collect()))
                .push(ui::divider())
                .push(ui::row_with(
                    "Other XKB options",
                    "Comma-separated, as in xkeyboard-config(7): compose:ralt, grp:win_space_toggle… Press Enter to save",
                    text_input("none", &i.options).on_input(|t| m(Msg::Options(t))).on_submit(m(Msg::Save)).font(ui::mono()).width(260).padding([6, 8]).style(ui::input_style(false)),
                ));
        }
        keyboard = keyboard
            .push(ui::divider())
            .push(ui::slider_row("Repeat delay", i.repeat_delay, 150.0..=1000.0, " ms", |x| m(Msg::Num(Num::RepeatDelay, x)), m(Msg::Save)))
            .push(text("How long a key is held before it starts repeating").size(ui::SIZE - 2.0).color(ui::dim()))
            .push(ui::divider())
            .push(ui::slider_row("Repeat rate", i.repeat_rate, 5.0..=80.0, " /s", |x| m(Msg::Num(Num::RepeatRate, x)), m(Msg::Save)))
            .push(text("Characters a second while a key is held").size(ui::SIZE - 2.0).color(ui::dim()))
            .push(ui::divider())
            .push(toggle("Num Lock on at login", "", i.numlock, Flag::Numlock));

        // the speed slider: -100…100, shown with its sign
        let speed = |title: &'static str, v: i32, n: Num| -> El {
            row![
                text(title).color(ui::text_colour()).width(Length::FillPortion(2)),
                iced::widget::slider(-100.0..=100.0, v as f32, move |x| m(Msg::Num(n, x)))
                    .step(1.0_f32)
                    .on_release(m(Msg::Save))
                    .width(Length::FillPortion(3))
                    .style(|_, _| iced::widget::slider::Style {
                        rail: iced::widget::slider::Rail { backgrounds: (ui::accent().into(), ui::line().into()), width: 4.0, border: iced::Border { radius: 2.0.into(), ..Default::default() } },
                        handle: iced::widget::slider::Handle { shape: iced::widget::slider::HandleShape::Circle { radius: 7.0 }, background: ui::accent().into(), border_width: 2.0, border_color: ui::surface() },
                    }),
                text(if v == 0 { "0".to_string() } else { format!("{v:+}") }).font(ui::mono()).color(ui::dim()).width(64).align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(14)
            .align_y(Alignment::Center)
            .padding([12, 0])
            .into()
        };

        let pointer = ui::card(column![
            toggle("Focus follows the pointer", "Moving the pointer onto a window focuses it, without a click", i.focus_follows_mouse, Flag::FocusFollows),
            ui::divider(),
            toggle("Pointer jumps to the focused window", "Focusing a window with the keyboard moves the pointer into it", i.warp_mouse, Flag::Warp),
        ]);

        let mouse = ui::card(column![
            speed("Speed", i.mouse.speed, Num::MouseSpeed),
            ui::divider(),
            toggle("No acceleration", "The pointer moves as far as your hand, however fast you move it. Often preferred for games", i.mouse.flat, Flag::MouseFlat),
            ui::divider(),
            toggle("Natural scrolling", "The page follows your finger on the wheel, like a touchscreen", i.mouse.natural_scroll, Flag::MouseNatural),
            ui::divider(),
            toggle("Left-handed", "Swap the left and right buttons", i.mouse.left_handed, Flag::MouseLeft),
        ]);

        let t = &i.touchpad;
        let mut pad = column![toggle("Tap to click", "Tap with one finger to click, two to right-click, three to middle-click", t.tap, Flag::Tap)];
        if t.tap {
            pad = pad.push(ui::divider()).push(toggle("Tap and drag", "Tap, then keep your finger down and move it to drag", t.drag, Flag::Drag));
        }
        pad = pad
            .push(ui::divider())
            .push(toggle("Natural scrolling", "Content moves the way your fingers do", t.natural_scroll, Flag::PadNatural))
            .push(ui::divider())
            .push(toggle("Off while typing", "Ignore the touchpad for a moment after a key press, so a palm doesn't move the pointer", t.dwt, Flag::Dwt))
            .push(ui::divider())
            .push(toggle("Off when a mouse is plugged in", "", t.off_with_mouse, Flag::OffWithMouse))
            .push(ui::divider())
            .push(speed("Speed", t.speed, Num::PadSpeed))
            .push(ui::divider())
            .push(toggle("No acceleration", "The pointer moves as far as your finger, however fast you move it", t.flat, Flag::PadFlat))
            .push(ui::divider())
            .push(ui::choice(
                "Scrolling",
                "",
                [("Touchpad's own", ""), ("Two fingers", "two-finger"), ("Along the edge", "edge")].into_iter().map(|(n, v)| (n, t.scroll_method == v, m(Msg::ScrollMethod(v)))).collect(),
            ))
            .push(ui::divider())
            .push(ui::choice(
                "Right-click",
                "Clicking in the bottom right corner, or clicking with two fingers (three for a middle click)",
                [("Touchpad's own", ""), ("Bottom right corner", "button-areas"), ("Two fingers", "clickfinger")].into_iter().map(|(n, v)| (n, t.click_method == v, m(Msg::ClickMethod(v)))).collect(),
            ));

        let mut body = column![].spacing(12);
        if !self.tern_session {
            body = body.push(text("You're not in the Tern session: these settings are saved for it, and this session's niri isn't changed.").size(ui::SIZE - 1.0).color(ui::dim()));
        }
        for p in &self.others {
            body = body.push(
                text(format!("{} also sets input. Anything it switches on (tap to click, natural scrolling…) can't be switched off here: niri only adds to it.", p.display()))
                    .size(ui::SIZE - 1.0)
                    .color(ui::error()),
            );
        }
        body = body.push(ui::section("KEYBOARD")).push(ui::card(keyboard)).push(ui::section("POINTER")).push(pointer).push(ui::section("MOUSE")).push(mouse).push(ui::section("TOUCHPAD"));
        if !self.touchpad {
            body = body.push(text("No touchpad found. These apply when one is connected.").size(ui::SIZE - 1.0).color(ui::dim()));
        }
        body = body.push(ui::card(pad));
        let o = &self.osk;
        let osk = column![
            ui::choice(
                "Opens by itself",
                "When a text field is tapped or clicked. UniBar's keyboard button shows or hides it any time",
                tern_common::osk::Auto::ALL.iter().map(|a| (a.name(), o.auto == *a, m(Msg::OskAuto(*a)))).collect(),
            ),
            ui::divider(),
            ui::toggle_row(
                "Swipe up to open",
                "A finger swiping up from the bottom edge of the screen opens it (needs the niri “tern niri” builds)",
                o.swipe,
                |on| m(Msg::OskSwipe(on)),
            ),
            ui::divider(),
            ui::choice(
                "Windows",
                "Whether windows move up out of its way, or it covers their bottom",
                vec![("Move up", o.make_room, m(Msg::OskRoom(true))), ("Stay under it", !o.make_room, m(Msg::OskRoom(false)))],
            ),
            ui::divider(),
            ui::slider_row("Key height", o.key_height, 40.0..=80.0, " px", |x| m(Msg::OskKeys(x)), m(Msg::OskSave)),
            ui::divider(),
            ui::slider_row("Background opacity", o.opacity, 30.0..=100.0, "%", |x| m(Msg::OskOpacity(x)), m(Msg::OskSave)),
            text("How much shows through behind the keys").size(ui::SIZE - 2.0).color(ui::dim()),
        ];
        let mut keys = column![
            text("Shortcut keys").color(ui::text_colour()),
            text("Along the keyboard's top: the first two at the left, the others at the right. Keys are pressed together, as in Super+T or Ctrl+Alt+Delete. An icon can be an emoji, a letter or two, or a picture's path (SVG or PNG). Text is saved on Enter")
                .size(ui::SIZE - 2.0)
                .color(ui::dim()),
        ]
        .spacing(6)
        .padding([10, 0]);
        let glyphs = crate::icons::of(self.icon_set);
        let mut icon_choices = vec![IconChoice::Own];
        icon_choices.extend(crate::icons::NAMED.iter().map(|n| IconChoice::Named(n)));
        icon_choices.push(IconChoice::Custom);
        for (i, s) in o.shortcuts.iter().enumerate() {
            let mut line = row![
                text(format!("Key {}", i + 1)).color(ui::dim()).width(48),
                ui::pick(tern_common::osk::Does::ALL.to_vec(), Some(s.does), move |d| m(Msg::OskDoes(i, d)), 170.0, ui::font()),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if matches!(s.does, tern_common::osk::Does::Keys | tern_common::osk::Does::Command) {
                let hint = if s.does == tern_common::osk::Does::Keys { "Super+T" } else { "a command" };
                line = line.push(
                    text_input(hint, &s.value)
                        .on_input(move |t| m(Msg::OskValue(i, t)))
                        .on_submit(m(Msg::OskSave))
                        .font(ui::mono())
                        .width(Length::Fill)
                        .padding([6, 8])
                        .style(ui::input_style(false)),
                );
            } else {
                line = line.push(iced::widget::Space::new().width(Length::Fill));
            }
            if s.does != tern_common::osk::Does::Nothing {
                let choice = IconChoice::of(s);
                line = line.push(ui::pick(icon_choices.clone(), Some(choice), move |c| m(Msg::OskIcon(i, c)), 150.0, ui::font()));
                if choice == IconChoice::Custom {
                    line = line.push(text_input("★", &s.icon).on_input(move |t| m(Msg::OskIconText(i, t))).on_submit(m(Msg::OskSave)).width(140).padding([6, 8]).style(ui::input_style(false)));
                }
                // what it'll look like (pictures and text are shown as they are on the keyboard)
                let shown: El = match glyphs.named(s.icon()) {
                    Some(bytes) => iced::widget::svg(iced::widget::svg::Handle::from_memory(bytes))
                        .width(20)
                        .height(20)
                        .style(|_, _| iced::widget::svg::Style { color: Some(ui::text_colour()) })
                        .into(),
                    None if s.icon().starts_with('/') || s.icon().starts_with("~/") => text("🖼").into(),
                    None => text(s.icon().chars().take(3).collect::<String>()).size(16).into(),
                };
                line = line.push(iced::widget::container(shown).center_x(28));
            }
            keys = keys.push(line);
        }
        let osk = osk.push(ui::divider()).push(keys);
        body = body.push(ui::section("ON-SCREEN KEYBOARD"));
        if !self.touchscreen {
            body = body.push(text("No touchscreen found: “With a touchscreen” keeps it closed until one is connected.").size(ui::SIZE - 1.0).color(ui::dim()));
        }
        body = body.push(ui::card(osk));
        match &self.status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        let where_ = if self.managed {
            format!("Saved in {}, applied through {}", toml_path().display(), kdl_path().display())
        } else {
            "Showing what your niri config sets. Changing anything saves all of these for the Tern session.".to_string()
        };
        body.push(
            row![
                text(where_).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                ui::action("Use my niri config", self.managed.then(|| m(Msg::Reset))),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([8, 0]),
        )
        .into()
    }
}

/// For `tern update` (after it has made niri.kdl): write input.kdl and take the input block out of
/// niri.kdl again, if anything is set on the page.
pub fn apply_saved() -> Result<(), String> {
    for (p, t) in files(Input::saved().as_ref()) {
        std::fs::write(&p, t).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "\n    keyboard {\n        xkb {\n            layout \"us\"\n            model \"pc105\"\n        }\n        numlock\n        track-layout \"window\"\n    }\n    touchpad {\n        tap\n        // dwt\n        natural-scroll\n    }\n    trackpoint {\n        off\n    }\n    focus-follows-mouse max-scroll-amount=\"0%\"\n";

    #[test]
    fn reads_config() {
        let i = Input::from_config(&niri::parse(&format!("input {{{USER}}}")));
        assert_eq!(i.layout, "us");
        assert!(i.numlock && i.touchpad.tap && i.touchpad.natural_scroll && !i.touchpad.dwt && i.focus_follows_mouse);
        assert_eq!(split_options("grp:alt_shift_toggle,ctrl:nocaps,compose:ralt"), ("ctrl:nocaps".into(), "grp:alt_shift_toggle,compose:ralt".into()));
    }

    #[test]
    fn writes_over_config() {
        let mut i = Input::from_config(&niri::parse(&format!("input {{{USER}}}")));
        i.layout = "gb".into();
        i.caps = "ctrl:nocaps".into();
        i.touchpad.tap = false;
        i.mouse.speed = -30;
        let k = i.to_kdl(USER);
        let tree = niri::parse(&k);
        assert_eq!(tree.len(), 1);
        let back = Input::from_config(&tree);
        assert_eq!(back, i);
        // kept as written
        assert!(k.contains("model \"pc105\"") && k.contains("track-layout \"window\"") && k.contains("trackpoint {") && k.contains("max-scroll-amount=\"0%\""));
        assert!(!k.contains("    tap\n") && k.contains("accel-speed -0.30"));
        assert!(k.contains("\n    trackpoint {\n        off\n    }\n"));
        // the system layout leaves xkb as it was
        i.layout.clear();
        let k = i.to_kdl(USER);
        assert!(k.contains("layout \"us\"") && k.contains("model \"pc105\""));
    }

    #[test]
    fn strips_input() {
        let s = "// mine\ninput {\n    touchpad { tap; }\n}\nlayout { gaps 4; }\n";
        let out = strip_input(s);
        assert!(!out.contains("tap") && out.contains("layout { gaps 4; }"));
        assert_eq!(input_body(s), "\n    touchpad { tap; }\n");
    }
}
