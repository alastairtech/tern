//! The keyboard itself: its keys, their state (Shift, the page, a key held) and how it looks.
//! tern-osk shows it in a layer of its own and types with it through the virtual keyboard; the
//! lock screen and the login screen show it inside their own window and get each key back to put
//! in their password field (`Mode::InApp`).

use std::time::{Duration, Instant};

use iced::widget::{Space, column, container, image, mouse_area, row, scrollable, svg, text};
use iced::{Alignment, Border, Color, Element, Font, Length, Subscription, Task, keyboard};

use crate::emoji;
use crate::keys::{self, Action, Key, Layout, Page, code};
use crate::wl;

/// Emoji in colour: asked for by name, as a text font that has some of them (DejaVu, Symbola)
/// would otherwise draw those in black and white.
const EMOJI_FONT: Font = Font::with_name("Noto Color Emoji");
pub const GAP: f32 = 6.0;
pub const PAD: f32 = 8.0;
/// The widest an ordinary key gets, on a big screen.
const MAX_KEY: f32 = 84.0;
/// Held this long, a key starts repeating, this often.
const REPEAT_AFTER: Duration = Duration::from_millis(450);
const REPEAT_EVERY: Duration = Duration::from_millis(50);
/// Two taps of Shift this close lock it (Caps).
const DOUBLE_TAP: Duration = Duration::from_millis(400);
const TEXT_SIZE: f32 = 13.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Types into the focused window, through the virtual keyboard (tern-osk).
    Typing,
    /// Gives each key back to the app it's in (the lock and login screens): no Ctrl, Alt, Super,
    /// arrows or emoji, as a password field has no use for them.
    InApp,
}

/// Its colours and font.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub panel: Color,
    pub surface: Color,
    pub surface2: Color,
    pub text: Color,
    pub dim: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub font: Font,
    /// How solid the background behind the keys is, 0–1.
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shift {
    Off,
    /// For the next key.
    Once,
    Locked,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Wl(wl::Event),
    /// A key went down (row, column, and which half of a split key), and anything let go.
    Down(usize, usize, u8),
    Up,
    Tick,
    /// The emoji picker: a category (0 the recent ones), an emoji touched, and let go over one
    /// (it's typed then, unless the list was scrolled in between).
    EmojiTab(usize),
    EmojiDown(String),
    EmojiUp(String),
    EmojiScrolled,
    /// Ask niri which layout is in use, and its answer (index and name).
    CheckGroup,
    Group(Option<(u32, String)>),
    /// A shortcut key was tapped (let go over it).
    Shortcut(usize),
}

/// A shortcut key's icon.
#[derive(Debug, Clone)]
pub enum Icon {
    Svg(svg::Handle),
    Image(image::Handle),
    /// An emoji, a letter or two.
    Text(String),
}

/// What the app it's in has to do.
#[derive(Debug, Clone)]
pub enum Out {
    /// A shortcut key (0–3).
    Shortcut(usize),
    None,
    /// The Hide key.
    Hide,
    /// A text field took focus or lost it (Typing).
    Focus(wl::Focus),
    /// A key, as a physical keyboard's would come (InApp): Backspace, Enter, a character…
    Key(keyboard::Key, Option<String>),
}

pub struct Board {
    mode: Mode,
    pub look: Look,
    /// The height of a row of keys.
    pub key_height: u32,
    handle: Option<wl::Handle>,
    layout: Option<Layout>,
    group_name: String,
    page: Page,
    shift: Shift,
    shift_at: Option<Instant>,
    ctrl: bool,
    alt: bool,
    super_: bool,
    /// The key held down (row, column, half), since when, and when it last typed.
    held: Option<(usize, usize, u8, Instant, Instant)>,
    /// The emoji picker's tab (0: recent), what's being touched, and the recent ones.
    emoji_tab: usize,
    emoji_down: Option<String>,
    recent: Vec<String>,
    /// The four shortcut keys along the top: None for those doing nothing (Typing).
    shortcuts: [Option<Icon>; 4],
}

/// niri's layout in use: its index and name.
fn niri_group() -> Option<(u32, String)> {
    let out = std::process::Command::new("niri").args(["msg", "-j", "keyboard-layouts"]).output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let idx = v.get("current_idx")?.as_u64()? as u32;
    let name = v.get("names")?.get(idx as usize)?.as_str()?.to_string();
    Some((idx, name))
}

/// Keys pressed together, as in "Super+T": the key, and the keys to hold around it.
pub fn parse_combo(combo: &str, layout: &Layout) -> Result<(u32, Vec<u32>), String> {
    let parts: Vec<&str> = combo.split('+').map(str::trim).collect();
    // "Ctrl++": the key is the plus
    let (mods, key) = match parts.as_slice() {
        [.., "", ""] => (&parts[..parts.len() - 2], "+"),
        [mods @ .., key] => (mods, *key),
        [] => return Err("no keys".into()),
    };
    let mut held = Vec::new();
    for m in mods {
        held.push(match m.to_lowercase().as_str() {
            "ctrl" | "control" => code::LEFTCTRL,
            "alt" => code::LEFTALT,
            "shift" => code::LEFTSHIFT,
            "super" | "mod" | "meta" | "win" | "logo" => code::LEFTMETA,
            "altgr" => code::RIGHTALT,
            other => return Err(format!("unknown modifier: {other}")),
        });
    }
    let lower = key.to_lowercase();
    let named = match lower.as_str() {
        "enter" | "return" => Some(code::ENTER),
        "tab" => Some(code::TAB),
        "esc" | "escape" => Some(code::ESC),
        "space" => Some(code::SPACE),
        "backspace" => Some(code::BACKSPACE),
        "delete" | "del" => Some(code::DELETE),
        "home" => Some(code::HOME),
        "end" => Some(code::END),
        "pageup" | "pgup" => Some(code::PAGEUP),
        "pagedown" | "pgdn" => Some(code::PAGEDOWN),
        "up" => Some(code::UP),
        "down" => Some(code::DOWN),
        "left" => Some(code::LEFT),
        "right" => Some(code::RIGHT),
        "insert" => Some(110),
        "print" => Some(99),
        f if f.len() > 1 && f.starts_with('f') => match f[1..].parse::<u32>() {
            Ok(n @ 1..=10) => Some(58 + n),
            Ok(11) => Some(87),
            Ok(12) => Some(88),
            _ => None,
        },
        _ => None,
    };
    let code = match named {
        Some(c) => c,
        None => {
            let mut chars = key.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else { return Err(format!("unknown key: {key}")) };
            // a letter by its lower case, so Shift is only there when asked for
            let ch = ch.to_lowercase().next().unwrap_or(ch);
            let (c, level) = layout.find(ch).ok_or_else(|| format!("{ch} isn't in the keyboard layout"))?;
            held.extend_from_slice(keys::level_mods(level));
            c
        }
    };
    Ok((code, held))
}

/// The key a physical keyboard's named key would be, for InApp.
fn named(c: u32) -> Option<keyboard::key::Named> {
    use keyboard::key::Named as N;
    Some(match c {
        code::BACKSPACE => N::Backspace,
        code::ENTER => N::Enter,
        code::TAB => N::Tab,
        code::ESC => N::Escape,
        code::LEFT => N::ArrowLeft,
        code::RIGHT => N::ArrowRight,
        code::UP => N::ArrowUp,
        code::DOWN => N::ArrowDown,
        code::HOME => N::Home,
        code::END => N::End,
        code::PAGEUP => N::PageUp,
        code::PAGEDOWN => N::PageDown,
        code::DELETE => N::Delete,
        _ => return None,
    })
}

impl Board {
    pub fn new(mode: Mode, look: Look, key_height: u32) -> Board {
        Board {
            mode,
            look,
            key_height,
            handle: None,
            // until the seat's keymap comes (or if it doesn't): a US layout
            layout: Layout::from_names("us", ""),
            group_name: String::new(),
            page: Page::Letters,
            shift: Shift::Off,
            shift_at: None,
            ctrl: false,
            alt: false,
            super_: false,
            held: None,
            emoji_tab: 1,
            emoji_down: None,
            recent: if mode == Mode::Typing { emoji::load_recent() } else { Vec::new() },
            shortcuts: Default::default(),
        }
    }

    pub fn set_shortcuts(&mut self, keys: [Option<Icon>; 4]) {
        self.shortcuts = keys;
    }

    /// The strip of shortcut keys along the top, if any: its height, with the gap under it.
    fn strip_height(&self) -> f32 {
        if self.mode == Mode::Typing && self.shortcuts.iter().any(Option::is_some) { (self.key_height as f32 * 0.8).round() + GAP } else { 0.0 }
    }

    /// Press keys together, as in "Super+T", "Ctrl+Alt+Delete" or "F5" (Typing).
    pub fn press_combo(&self, combo: &str) -> Result<(), String> {
        let (Some(h), Some(layout)) = (&self.handle, &self.layout) else { return Err("the keyboard isn't ready".into()) };
        let (code, held) = parse_combo(combo, layout)?;
        h.tap(code, &held);
        Ok(())
    }

    fn rows(&self) -> Vec<Vec<Key>> {
        keys::rows_in(self.page, self.mode == Mode::InApp)
    }

    /// Its height, in pixels.
    pub fn height(&self) -> u32 {
        let rows = self.rows().len() as f32;
        (rows * self.key_height as f32 + (rows - 1.0) * GAP + PAD * 2.0 + self.strip_height()).round() as u32
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn set_page(&mut self, page: Page) {
        if page == Page::Emoji {
            // the recent ones, once there are some
            self.emoji_tab = if self.recent.is_empty() { 1 } else { 0 };
        }
        self.page = page;
    }

    /// Shift, Ctrl, Alt and Super off, nothing held: as it goes.
    pub fn reset(&mut self) {
        self.held = None;
        self.shift = Shift::Off;
        self.ctrl = false;
        self.alt = false;
        self.super_ = false;
        self.emoji_down = None;
    }

    /// Ask niri for the layout in use (when it's shown).
    pub fn check_group(&self) -> Task<Msg> {
        Task::perform(async { tokio::task::spawn_blocking(niri_group).await.ok().flatten() }, Msg::Group)
    }

    /// The modifier keys to hold for a key: Ctrl, Alt and Super as set, and the level's.
    fn mods(&self, level: u32) -> Vec<u32> {
        let mut m = Vec::new();
        if self.ctrl {
            m.push(code::LEFTCTRL);
        }
        if self.alt {
            m.push(code::LEFTALT);
        }
        if self.super_ {
            m.push(code::LEFTMETA);
        }
        m.extend_from_slice(keys::level_mods(level));
        m
    }

    fn shifted(&self) -> bool {
        self.shift != Shift::Off
    }

    /// Type a key (or act on it); `repeat` when it's held. InApp, the key comes back.
    fn press(&mut self, key: Key, repeat: bool) -> Out {
        let level = if self.shifted() { 1 } else { 0 };
        let mut out = Out::None;
        let typed = match (self.mode, key.action) {
            (Mode::Typing, Action::Code(c)) => self.handle.as_ref().map(|h| h.tap(c, &self.mods(level))).is_some(),
            (Mode::Typing, Action::Char(ch)) => match (self.handle.as_ref(), self.layout.as_ref().and_then(|l| l.find(ch))) {
                (Some(h), Some((c, level))) => {
                    h.tap(c, &self.mods(level));
                    true
                }
                _ => false,
            },
            // Shift held: Shift+arrow selects
            (Mode::Typing, Action::Special(c, _)) => self.handle.as_ref().map(|h| h.tap(c, &self.mods(level))).is_some(),
            (Mode::Typing, Action::Space) => self.handle.as_ref().map(|h| h.tap(code::SPACE, &self.mods(0))).is_some(),
            (Mode::InApp, Action::Code(c)) => {
                let t = self.layout.as_ref().map(|l| l.label(c, level)).unwrap_or_default();
                if !t.is_empty() {
                    out = Out::Key(keyboard::Key::Character(t.as_str().into()), Some(t));
                }
                true
            }
            (Mode::InApp, Action::Char(ch)) => {
                out = Out::Key(keyboard::Key::Character(ch.to_string().into()), Some(ch.to_string()));
                true
            }
            (Mode::InApp, Action::Special(c, _)) => {
                if let Some(n) = named(c) {
                    out = Out::Key(keyboard::Key::Named(n), None);
                }
                true
            }
            (Mode::InApp, Action::Space) => {
                out = Out::Key(keyboard::Key::Named(keyboard::key::Named::Space), Some(" ".into()));
                true
            }
            (_, _) if repeat => false,
            (_, Action::Shift) => {
                let quick = self.shift_at.is_some_and(|t| t.elapsed() < DOUBLE_TAP);
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once if quick => Shift::Locked,
                    _ => Shift::Off,
                };
                self.shift_at = Some(Instant::now());
                false
            }
            (_, Action::Ctrl) => {
                self.ctrl = !self.ctrl;
                false
            }
            (_, Action::Alt) => {
                self.alt = !self.alt;
                false
            }
            (_, Action::Super) => {
                self.super_ = !self.super_;
                false
            }
            (_, Action::Page(p)) => {
                self.set_page(p);
                false
            }
            // split keys come here as the half pressed
            (_, Action::UpDown | Action::Hide) => false,
        };
        // a one-off Shift, Ctrl, Alt or Super goes with the key it was for
        if typed && !repeat {
            self.one_offs_used();
        }
        out
    }

    fn one_offs_used(&mut self) {
        if self.shift == Shift::Once {
            self.shift = Shift::Off;
        }
        self.ctrl = false;
        self.alt = false;
        self.super_ = false;
    }

    /// The key at a place on the page (the half pressed, for a split key). The emoji page's ABC
    /// and Backspace are at row usize::MAX.
    fn key_at(&self, r: usize, c: usize, sub: u8) -> Option<Key> {
        if r == usize::MAX {
            return Some(match c {
                0 => Key { action: Action::Page(Page::Letters), width: 1.5 },
                _ => Key { action: Action::Special(code::BACKSPACE, "⌫"), width: 1.0 },
            });
        }
        let key = self.rows().get(r)?.get(c).copied()?;
        Some(Key { action: key.action.half(sub), ..key })
    }

    pub fn update(&mut self, msg: Msg) -> (Task<Msg>, Out) {
        let out = match msg {
            Msg::Wl(e) => match e {
                wl::Event::Ready(h) => {
                    self.handle = Some(h);
                    Out::None
                }
                wl::Event::Keymap(k) => {
                    let group = self.layout.as_ref().map_or(0, |l| l.group);
                    if let Some(mut l) = Layout::from_string(&k) {
                        l.group = group.min(l.groups().saturating_sub(1));
                        self.layout = Some(l);
                    }
                    Out::None
                }
                wl::Event::Focus(f) => Out::Focus(f),
                wl::Event::NoInputMethod => Out::None,
                wl::Event::Failed(e) => {
                    eprintln!("on-screen keyboard: {e}");
                    Out::None
                }
            },
            Msg::Down(r, c, sub) => {
                let Some(key) = self.key_at(r, c, sub) else { return (Task::none(), Out::None) };
                if key.action == Action::Hide {
                    return (Task::none(), Out::Hide);
                }
                let out = self.press(key, false);
                let now = Instant::now();
                self.held = Some((r, c, sub, now, now));
                out
            }
            Msg::Up => {
                self.held = None;
                Out::None
            }
            Msg::Tick => {
                let mut out = Out::None;
                if let Some((r, c, sub, since, last)) = self.held {
                    if let Some(key) = self.key_at(r, c, sub).filter(|k| k.action.repeats()) {
                        if since.elapsed() >= REPEAT_AFTER && last.elapsed() >= REPEAT_EVERY {
                            out = self.press(key, true);
                            self.held = Some((r, c, sub, since, Instant::now()));
                        }
                    }
                }
                out
            }
            Msg::EmojiTab(t) => {
                self.emoji_tab = t;
                Out::None
            }
            Msg::EmojiDown(e) => {
                self.emoji_down = Some(e);
                Out::None
            }
            Msg::EmojiScrolled => {
                self.emoji_down = None;
                Out::None
            }
            Msg::EmojiUp(e) => {
                if self.emoji_down.take().as_deref() == Some(e.as_str()) {
                    if let Some(h) = &self.handle {
                        h.type_text(&e);
                    }
                    // the recent list changes only when you go back to it, so it doesn't move
                    // under your finger
                    emoji::used(&mut self.recent, &e);
                    self.one_offs_used();
                }
                Out::None
            }
            Msg::CheckGroup => return (self.check_group(), Out::None),
            Msg::Shortcut(i) => Out::Shortcut(i),
            Msg::Group(g) => {
                if let Some((idx, name)) = g {
                    if let Some(l) = &mut self.layout {
                        l.group = idx.min(l.groups().saturating_sub(1));
                    }
                    self.group_name = name;
                }
                Out::None
            }
        };
        (Task::none(), out)
    }

    /// Its Wayland connection (the keymap; Typing: the virtual keyboard and text fields' focus),
    /// keys let go, repeats while one's held, and the layout in use while `shown`.
    pub fn subscription(&self, shown: bool) -> Subscription<Msg> {
        let mut subs = vec![
            Subscription::run_with(self.mode == Mode::Typing, |typing| wl::stream(*typing)).map(Msg::Wl),
            // a key let go anywhere (a finger can slide off the key it pressed)
            iced::event::listen_with(|e, _, _| match e {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) | iced::Event::Touch(iced::touch::Event::FingerLifted { .. } | iced::touch::Event::FingerLost { .. }) => Some(Msg::Up),
                _ => None,
            }),
        ];
        if self.held.is_some() {
            subs.push(iced::time::every(Duration::from_millis(25)).map(|_| Msg::Tick));
        }
        if shown {
            // the layout in use (switched with the physical keyboard's shortcut, say)
            subs.push(iced::time::every(Duration::from_secs(2)).map(|_| Msg::CheckGroup));
        }
        Subscription::batch(subs)
    }

    /// A key's label, and a smaller one for what Shift gives (for keys that aren't letters).
    fn label(&self, key: &Key) -> (String, Option<String>, bool) {
        let l = self.layout.as_ref();
        match key.action {
            Action::Code(c) => {
                let Some(l) = l else { return (String::new(), None, false) };
                let (plain, shifted) = (l.label(c, 0), l.label(c, 1));
                let main = if self.shifted() { shifted.clone() } else { plain.clone() };
                let hint = (!self.shifted() && !shifted.is_empty() && shifted != plain.to_uppercase()).then_some(shifted);
                let usable = !main.is_empty();
                (main, hint, usable)
            }
            // InApp, any character goes straight in
            Action::Char(ch) => (ch.to_string(), None, self.mode == Mode::InApp || l.is_some_and(|l| l.find(ch).is_some())),
            Action::Special(_, name) => (name.to_string(), None, true),
            Action::Shift => ((if self.shift == Shift::Locked { "⇪" } else { "⇧" }).into(), None, true),
            Action::Ctrl => ("Ctrl".into(), None, true),
            Action::Alt => ("Alt".into(), None, true),
            Action::Super => ("Super".into(), None, true),
            Action::UpDown => ("↑↓".into(), None, true),
            Action::Page(Page::Emoji) => ("☺".into(), None, true),
            Action::Space => (self.group_name.clone(), None, true),
            Action::Page(Page::Letters) => ("ABC".into(), None, true),
            Action::Page(Page::Symbols) => ("?123".into(), None, true),
            Action::Page(Page::More) => ("=\\<".into(), None, true),
            Action::Page(Page::Numbers) => ("123".into(), None, true),
            Action::Hide => ("Hide".into(), None, true),
        }
    }

    /// A key's face: its label (and Shift's, small), coloured for down or on.
    fn face(&self, key: Key, down: bool, on: bool, msg: Msg) -> Element<'_, Msg> {
        let lk = self.look;
        let key_h = self.key_height as f32;
        let (label, hint, usable) = self.label(&key);
        let ordinary = matches!(key.action, Action::Code(_) | Action::Char(_) | Action::Space);
        let word = label.chars().count() > 1 && !matches!(key.action, Action::Space);
        let fg = if down || on {
            lk.on_accent
        } else if !usable {
            Color { a: 0.3, ..lk.text }
        } else if matches!(key.action, Action::Space) {
            lk.dim
        } else {
            lk.text
        };
        let size = if matches!(key.action, Action::Space) {
            TEXT_SIZE
        } else if word {
            TEXT_SIZE + 2.0
        } else {
            (key_h * 0.4).clamp(16.0, 26.0)
        };
        let face = text(label).font(lk.font).size(size).color(fg).center();
        // the main label in the middle, what Shift gives small in the corner
        let main = container(face).center(Length::Fill);
        let content: Element<'_, Msg> = match hint {
            Some(h) => iced::widget::stack![
                main,
                container(text(h).font(lk.font).size(TEXT_SIZE - 1.0).color(if down { lk.on_accent } else { lk.dim }))
                    .width(Length::Fill)
                    .align_right(Length::Fill)
                    .padding([3, 7]),
            ]
            .into(),
            None => main.into(),
        };
        let bg = if down || on {
            lk.accent
        } else if ordinary {
            lk.surface2
        } else {
            lk.surface
        };
        let face = container(content).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        });
        mouse_area(face).on_press(msg).into()
    }

    /// The keyboard, on its background, filling the width it's given.
    pub fn view(&self) -> Element<'_, Msg> {
        let rows = self.rows();
        let held = self.held.map(|(r, c, sub, ..)| (r, c, sub));
        let key_h = self.key_height as f32;
        let mut col = column![].spacing(GAP);
        if self.strip_height() > 0.0 {
            col = col.push(self.strip());
        }
        if self.page == Page::Emoji {
            col = col.push(self.emoji_grid(3.0 * key_h + 2.0 * GAP)).push(self.emoji_tabs(key_h));
        } else {
            for (r, keys_row) in rows.iter().enumerate() {
                let mut line = row![].spacing(GAP).height(key_h);
                for (c, key) in keys_row.iter().copied().enumerate() {
                    let on = match key.action {
                        Action::Shift => self.shift != Shift::Off,
                        Action::Ctrl => self.ctrl,
                        Action::Alt => self.alt,
                        Action::Super => self.super_,
                        _ => false,
                    };
                    let el: Element<'_, Msg> = if key.action == Action::UpDown {
                        // ↑ over ↓
                        let half = |sub: u8| -> Element<'_, Msg> {
                            let k = Key { action: key.action.half(sub), ..key };
                            container(self.face(k, held == Some((r, c, sub)), false, Msg::Down(r, c, sub))).height(Length::Fill).into()
                        };
                        column![half(0), half(1)].spacing(GAP / 2.0).into()
                    } else {
                        self.face(key, held == Some((r, c, 0)), on, Msg::Down(r, c, 0))
                    };
                    line = line.push(container(el).width(Length::FillPortion((key.width * 4.0) as u16)));
                }
                col = col.push(line);
            }
        }
        let max_w = keys::width(self.page) * MAX_KEY + (rows[0].len() as f32 - 1.0) * GAP;
        let bg = Color { a: self.look.opacity, ..self.look.panel };
        container(container(col).max_width(max_w))
            .center_x(Length::Fill)
            .height(self.height() as f32)
            .padding(PAD)
            .align_y(Alignment::Center)
            .style(move |_| container::Style { background: Some(bg.into()), ..Default::default() })
            .into()
    }

    /// The shortcut keys: the first two at the left, the others at the right.
    fn strip(&self) -> Element<'_, Msg> {
        let lk = self.look;
        let h = (self.key_height as f32 * 0.8).round();
        let size = (h * 0.5).clamp(16.0, 28.0);
        let key = |i: usize, icon: &Icon| -> Element<'_, Msg> {
            let glyph: Element<'_, Msg> = match icon {
                Icon::Svg(s) => svg(s.clone()).width(size).height(size).style(move |_, _| svg::Style { color: Some(lk.text) }).into(),
                Icon::Image(p) => image(p.clone()).width(size).height(size).into(),
                Icon::Text(t) => text(t.clone()).font(lk.font).size(size * 0.9).color(lk.text).center().into(),
            };
            let face = container(glyph).center(Length::Fill).style(move |_| container::Style {
                background: Some(lk.surface.into()),
                border: Border { radius: 8.0.into(), ..Default::default() },
                ..Default::default()
            });
            // on letting go, as a button: a finger brushing it on the way to the keys doesn't
            // set it off
            container(mouse_area(face).on_release(Msg::Shortcut(i))).width(Length::FillPortion(6)).into()
        };
        let mut line = row![].spacing(GAP).height(h);
        let mut used = 0;
        for (i, icon) in self.shortcuts.iter().enumerate().take(2) {
            if let Some(icon) = icon {
                line = line.push(key(i, icon));
                used += 6;
            }
        }
        let right: Vec<(usize, &Icon)> = self.shortcuts.iter().enumerate().skip(2).filter_map(|(i, s)| s.as_ref().map(|s| (i, s))).collect();
        // the rest of the width between (the strip is as wide as a row of keys: 50 parts)
        line = line.push(Space::new().width(Length::FillPortion((50 - used - 6 * right.len() as u16).max(1))));
        for (i, icon) in right {
            line = line.push(key(i, icon));
        }
        line.into()
    }

    /// The emoji of the tab, in rows of 12 that scroll.
    fn emoji_grid(&self, height: f32) -> Element<'_, Msg> {
        const ACROSS: usize = 12;
        let lk = self.look;
        let list: Vec<&str> = match self.emoji_tab {
            0 => self.recent.iter().map(String::as_str).collect(),
            t => emoji::CATEGORIES[t - 1].list().collect(),
        };
        let cell_h = (self.key_height as f32 * 0.9).round();
        let size = (cell_h * 0.55).clamp(20.0, 36.0);
        let mut grid = column![].spacing(2);
        if list.is_empty() {
            grid = grid.push(container(text("Emoji you use show here").font(lk.font).color(lk.dim)).center_x(Length::Fill).padding(20));
        }
        for chunk in list.chunks(ACROSS) {
            let mut line = row![].spacing(2).height(cell_h);
            for e in chunk {
                let down = self.emoji_down.as_deref() == Some(*e);
                let face = container(text(e.to_string()).font(EMOJI_FONT).size(size).center()).center(Length::Fill).style(move |_| container::Style {
                    background: down.then(|| lk.surface2.into()),
                    border: Border { radius: 8.0.into(), ..Default::default() },
                    ..Default::default()
                });
                line = line.push(mouse_area(face).on_press(Msg::EmojiDown(e.to_string())).on_release(Msg::EmojiUp(e.to_string())));
            }
            // a short last row keeps the cells the same size
            for _ in chunk.len()..ACROSS {
                line = line.push(iced::widget::Space::new().width(Length::Fill));
            }
            grid = grid.push(line);
        }
        scrollable(grid).on_scroll(|_| Msg::EmojiScrolled).height(height).width(Length::Fill).into()
    }

    /// ABC, the category tabs (the recent ones first) and Backspace.
    fn emoji_tabs(&self, key_h: f32) -> Element<'_, Msg> {
        let lk = self.look;
        let held = self.held.map(|(r, c, sub, ..)| (r, c, sub));
        let mut line = row![].spacing(GAP).height(key_h);
        // ABC and Backspace are the letter page's keys, by place
        let abc = Key { action: Action::Page(Page::Letters), width: 1.5 };
        line = line.push(container(self.face(abc, false, false, Msg::Down(usize::MAX, 0, 0))).width(Length::FillPortion(6)));
        let tabs = std::iter::once("🕘").chain(emoji::CATEGORIES.iter().map(|c| c.icon));
        for (i, icon) in tabs.enumerate() {
            let on = self.emoji_tab == i;
            let face = container(text(icon).font(EMOJI_FONT).size((key_h * 0.4).clamp(16.0, 26.0)).center()).center(Length::Fill).style(move |_| container::Style {
                background: Some(if on { lk.accent } else { lk.surface }.into()),
                border: Border { radius: 8.0.into(), ..Default::default() },
                ..Default::default()
            });
            line = line.push(container(mouse_area(face).on_press(Msg::EmojiTab(i))).width(Length::FillPortion(4)));
        }
        let back = Key { action: Action::Special(code::BACKSPACE, "⌫"), width: 1.0 };
        let down = held == Some((usize::MAX, 1, 0));
        line = line.push(container(self.face(back, down, false, Msg::Down(usize::MAX, 1, 0))).width(Length::FillPortion(4)));
        line.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        let Some(us) = Layout::from_names("us", "") else { return };
        assert_eq!(parse_combo("Super+T", &us), Ok((20, vec![code::LEFTMETA])));
        assert_eq!(parse_combo("ctrl + alt + Delete", &us), Ok((code::DELETE, vec![code::LEFTCTRL, code::LEFTALT])));
        assert_eq!(parse_combo("F5", &us), Ok((63, vec![])));
        assert_eq!(parse_combo("F12", &us), Ok((88, vec![])));
        // a character Shift gives brings Shift along
        assert_eq!(parse_combo("Ctrl+?", &us), Ok((53, vec![code::LEFTCTRL, code::LEFTSHIFT])));
        // "Ctrl++": the plus (the number pad's, which needs no Shift)
        assert_eq!(parse_combo("Ctrl++", &us), Ok((78, vec![code::LEFTCTRL])));
        assert!(parse_combo("Hyper+T", &us).is_err());
        assert!(parse_combo("Super+Banana", &us).is_err());
    }
}
