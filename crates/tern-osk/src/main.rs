//! tern-osk: Tern's on-screen keyboard, for touchscreens.
//!
//!   tern-osk           run it (tern-osk.service, with the Tern session): it waits, without a
//!                      window, until it's asked to show or a text field takes focus
//!   tern-osk toggle    show or hide it (UniBar's keyboard button); show, hide and status too
//!   tern-osk emoji     show it at the emoji picker (for a key binding)
//!
//! A layer along the bottom of the screen, above everything, that never takes keyboard focus (so
//! typing goes to the window you're in), with room kept for it (windows move up out of its way).
//! It types through the virtual keyboard protocol in the layout the physical keyboard has; see
//! wl.rs. It opens by itself when a text field takes focus (Tern Settings > Keyboard & mouse:
//! never, with a touchscreen, or always), with the number pad for number fields, and closes again
//! when the field loses focus, unless it was opened by hand.

#[path = "../../tern-shell/src/config.rs"]
#[allow(dead_code)]
mod config;
#[path = "../../tern-shell/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
mod emoji;
mod keys;
#[path = "../../tern-settings/src/ui.rs"]
#[allow(dead_code)]
mod ui;
mod wl;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::widget::{column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Border, Color, Element, Length, Subscription, Task, window};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use keys::{Action, Key, Layout, Page, code};
use tern_common::osk;

/// Showing, for the socket's answers.
static VISIBLE: AtomicBool = AtomicBool::new(false);

/// Emoji in colour: asked for by name, as a text font that has some of them (DejaVu, Symbola)
/// would otherwise draw those in black and white.
const EMOJI_FONT: iced::Font = iced::Font::with_name("Noto Color Emoji");
const GAP: f32 = 6.0;
const PAD: f32 = 8.0;
/// The widest an ordinary key gets, on a big screen.
const MAX_KEY: f32 = 84.0;
/// Held this long, a key starts repeating, this often.
const REPEAT_AFTER: Duration = Duration::from_millis(450);
const REPEAT_EVERY: Duration = Duration::from_millis(50);
/// A field losing focus waits this long before hiding (focus may be moving to the next one).
const HIDE_AFTER: Duration = Duration::from_millis(350);
/// Sliding in and out.
const SLIDE_IN: Duration = Duration::from_millis(240);
const SLIDE_OUT: Duration = Duration::from_millis(200);
/// Two taps of Shift this close lock it (Caps).
const DOUBLE_TAP: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Show,
    /// Show, at the emoji picker.
    Emoji,
    /// Read the settings and the look again (Tern Settings saved them).
    Reload,
    Hide,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shift {
    Off,
    /// For the next key.
    Once,
    Locked,
}

/// The keyboard sliding in or out: its offset below its place, from and to, in pixels.
#[derive(Debug, Clone, Copy)]
struct Slide {
    showing: bool,
    start: Instant,
    from: f32,
    to: f32,
    length: Duration,
}

impl Slide {
    fn offset(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / self.length.as_secs_f32()).min(1.0);
        // in: easing out (fast, then settling); out: easing in (gathering speed)
        let e = if self.showing { 1.0 - (1.0 - t).powi(3) } else { t * t * t };
        self.from + (self.to - self.from) * e
    }
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Wl(wl::Event),
    Control(Control),
    /// A key went down (row, column, and which half of a split key), and anything let go.
    Down(usize, usize, u8),
    Up,
    /// The emoji picker: a category (0 the recent ones), an emoji touched, and let go over one
    /// (it's typed then, unless the list was scrolled in between).
    EmojiTab(usize),
    EmojiDown(String),
    EmojiUp(String),
    EmojiScrolled,
    Tick,
    /// A frame of the slide in or out.
    Frame,
    /// Ask niri which layout is in use, and its answer (index and name).
    CheckGroup,
    Group(Option<(u32, String)>),
}

struct Osk {
    /// The keyboard's surface (there while it slides out too), and the spacer: an invisible
    /// surface a pixel tall that keeps the keyboard's room. Kept apart so the keyboard can slide
    /// (by its margin) while the room it takes changes only once, and niri resizes the windows
    /// with its own animation instead of on every frame.
    window: Option<window::Id>,
    spacer: Option<window::Id>,
    /// Up, or sliding in (not sliding out).
    up: bool,
    /// The keyboard surface's height.
    surface_h: u32,
    slide: Option<Slide>,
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
    focus: wl::Focus,
    /// Opened by itself for a text field (else by hand, and it stays).
    auto_shown: bool,
    /// Hidden by hand while a field had focus: not again for that field.
    dismissed: bool,
    hide_at: Option<Instant>,
    settings: osk::Settings,
    error: Option<String>,
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = args.first() {
        if !matches!(cmd.as_str(), "toggle" | "show" | "hide" | "status" | "emoji") {
            eprintln!("usage: tern-osk [toggle|show|hide|status|emoji]");
            return std::process::ExitCode::FAILURE;
        }
        let r = if cmd == "status" { osk::send(cmd) } else { osk::send_starting(cmd) };
        return match r {
            Ok(shown) => {
                println!("{}", if shown { "shown" } else { "hidden" });
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("tern-osk: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    ui::apply(&config::Config::load());
    let result = iced_layershell::daemon(Osk::new, || "tern-osk".to_string(), Osk::update, Osk::view)
        .subscription(Osk::subscription)
        // see-through, for the spacer: the keyboard draws its own background
        .style(|_: &Osk, _: &iced::Theme| iced::theme::Style { background_color: Color::TRANSPARENT, text_color: ui::text_colour() })
        .theme(|_: &Osk, _: window::Id| if ui::mode().is_light() { iced::Theme::Light } else { iced::Theme::Dark })
        .settings(Settings {
            layer_settings: LayerShellSettings { start_mode: StartMode::Background, keyboard_interactivity: KeyboardInteractivity::None, ..Default::default() },
            default_text_size: ui::SIZE.into(),
            ..Default::default()
        })
        .run();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tern-osk: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// `toggle`, `show`, `hide` and `status` on the socket; each is answered with the state after.
fn control() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(8, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Control>();
        let path = osk::socket();
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("tern-osk: can't listen on {}: {e}", path.display());
                return;
            }
        };
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut conn) = conn else { continue };
                conn.set_read_timeout(Some(Duration::from_secs(1))).ok();
                let mut line = String::new();
                if BufReader::new(&conn).read_line(&mut line).is_err() {
                    continue;
                }
                let now = VISIBLE.load(Ordering::SeqCst);
                let (cmd, after) = match line.trim() {
                    "show" => (Some(Control::Show), true),
                    "emoji" => (Some(Control::Emoji), true),
                    "reload" => (Some(Control::Reload), now),
                    "hide" => (Some(Control::Hide), false),
                    "toggle" => (Some(Control::Toggle), !now),
                    "status" => (None, now),
                    other => {
                        let _ = conn.write_all(format!("error: unknown command: {other}\n").as_bytes());
                        continue;
                    }
                };
                if let Some(c) = cmd {
                    let _ = tx.send(c);
                }
                let _ = conn.write_all(if after { b"shown\n" } else { b"hidden\n" });
            }
        });
        while let Some(c) = rx.recv().await {
            if out.send(Message::Control(c)).await.is_err() {
                break;
            }
        }
    })
}

/// niri's layout in use: its index and name.
fn niri_group() -> Option<(u32, String)> {
    let out = std::process::Command::new("niri").args(["msg", "-j", "keyboard-layouts"]).output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let idx = v.get("current_idx")?.as_u64()? as u32;
    let name = v.get("names")?.get(idx as usize)?.as_str()?.to_string();
    Some((idx, name))
}

impl Osk {
    fn new() -> (Osk, Task<Message>) {
        let mut osk = Osk {
            window: None,
            spacer: None,
            up: false,
            surface_h: 0,
            slide: None,
            handle: None,
            layout: None,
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
            recent: emoji::load_recent(),
            focus: wl::Focus::default(),
            auto_shown: false,
            dismissed: false,
            hide_at: None,
            settings: osk::Settings::load(),
            error: None,
        };
        let open = osk.open_surfaces();
        (osk, open)
    }

    fn height(&self) -> u32 {
        let rows = keys::rows(self.page).len() as f32;
        (rows * self.settings.key_height as f32 + (rows - 1.0) * GAP + PAD * 2.0).round() as u32
    }

    /// Showing, or sliding in (not sliding out).
    fn shown(&self) -> bool {
        self.up
    }

    /// How far below its place the keyboard is now, in pixels.
    fn offset(&self) -> f32 {
        match self.slide {
            Some(s) => s.offset(Instant::now()),
            None if self.up => 0.0,
            None => self.surface_h as f32,
        }
    }

    /// The keyboard, parked just below the screen, and the spacer, keeping no room yet. Made
    /// once, at the start: a new surface takes a good part of a second to draw its first frame,
    /// too long to wait each time it's shown.
    fn open_surfaces(&mut self) -> Task<Message> {
        let h = self.height();
        let (id, keyboard) = Message::layershell_open(NewLayerShellSettings {
            size: Some((0, h)),
            layer: Layer::Overlay,
            anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
            // over the spacer's room, not above it
            exclusive_zone: Some(-1),
            margin: Some((0, 0, -(h as i32), 0)),
            keyboard_interactivity: KeyboardInteractivity::None,
            output_option: OutputOption::Active,
            events_transparent: false,
            namespace: Some("tern-osk".into()),
        });
        let (spacer, room) = Message::layershell_open(NewLayerShellSettings {
            size: Some((0, 1)),
            layer: Layer::Bottom,
            anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
            exclusive_zone: Some(0),
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::None,
            output_option: OutputOption::Active,
            events_transparent: true,
            namespace: Some("tern-osk-room".into()),
        });
        self.window = Some(id);
        self.spacer = Some(spacer);
        self.surface_h = h;
        Task::batch([keyboard, room])
    }

    fn show(&mut self) -> Task<Message> {
        self.hide_at = None;
        if self.up {
            return Task::none();
        }
        let (Some(id), Some(spacer)) = (self.window, self.spacer) else { return Task::none() };
        let mut tasks = Vec::new();
        if self.slide.is_none() {
            // the look and the key height may have changed since it was last up
            ui::apply(&config::Config::load());
            self.settings = osk::Settings::load();
        }
        let h = self.height();
        if h != self.surface_h {
            self.surface_h = h;
            self.slide = None;
            tasks.push(Task::done(Message::SizeChange { id, size: (0, h) }));
            tasks.push(Task::done(Message::MarginChange { id, margin: (0, 0, -(h as i32), 0) }));
        }
        // it slides in over the windows, from where it is; they make room once it's up (niri
        // resizes windows for a change of room at once, without its animation, so making room
        // first would leave a band of wallpaper for the keyboard to slide over)
        let _ = spacer;
        tasks.push(Task::perform(async { tokio::task::spawn_blocking(niri_group).await.ok().flatten() }, Message::Group));
        self.slide = Some(Slide { showing: true, start: Instant::now(), from: self.offset(), to: 0.0, length: SLIDE_IN });
        self.up = true;
        VISIBLE.store(true, Ordering::SeqCst);
        Task::batch(tasks)
    }

    /// The room the windows make for it: all of it, or none (it covers them).
    fn room(&self) -> i32 {
        if self.settings.make_room { self.surface_h as i32 } else { 0 }
    }

    /// New settings: the look, the opacity, the key height and the room it takes, at once if
    /// it's up.
    fn reload(&mut self) -> Task<Message> {
        ui::apply(&config::Config::load());
        self.settings = osk::Settings::load();
        let h = self.height();
        let (Some(id), Some(spacer)) = (self.window, self.spacer) else { return Task::none() };
        let mut tasks = Vec::new();
        if h != self.surface_h {
            self.surface_h = h;
            tasks.push(Task::done(Message::SizeChange { id, size: (0, h) }));
            if !self.up {
                // parked: just out of sight at its new height
                self.slide = None;
                tasks.push(Task::done(Message::MarginChange { id, margin: (0, 0, -(h as i32), 0) }));
            }
        }
        // (sliding in: the room comes at the end of the slide)
        if self.up && self.slide.is_none() {
            tasks.push(Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: self.room() }));
        }
        Task::batch(tasks)
    }

    fn hide(&mut self) -> Task<Message> {
        self.hide_at = None;
        self.auto_shown = false;
        self.held = None;
        self.shift = Shift::Off;
        self.ctrl = false;
        self.alt = false;
        self.super_ = false;
        self.emoji_down = None;
        VISIBLE.store(false, Ordering::SeqCst);
        if !self.up {
            return Task::none();
        }
        // the windows get their room back (growing as the keyboard goes) as it slides out
        let from = self.offset();
        self.slide = Some(Slide { showing: false, start: Instant::now(), from, to: self.surface_h as f32, length: SLIDE_OUT });
        self.up = false;
        match self.spacer {
            Some(spacer) => Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: 0 }),
            None => Task::none(),
        }
    }

    /// The page for a kind of field.
    fn page_for(&self, purpose: wl::Purpose) -> Page {
        match purpose {
            wl::Purpose::Number => Page::Numbers,
            _ if self.page == Page::Numbers => Page::Letters,
            _ => self.page,
        }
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

    /// Type a key (or act on it); `repeat` when it's held.
    fn press(&mut self, key: Key, repeat: bool) {
        let Some(h) = self.handle.clone() else { return };
        let typed = match key.action {
            Action::Code(c) => {
                h.tap(c, &self.mods(if self.shifted() { 1 } else { 0 }));
                true
            }
            Action::Char(ch) => match self.layout.as_ref().and_then(|l| l.find(ch)) {
                Some((c, level)) => {
                    h.tap(c, &self.mods(level));
                    true
                }
                None => false,
            },
            Action::Special(c, _) => {
                // Shift held: Shift+arrow selects
                h.tap(c, &self.mods(if self.shifted() { 1 } else { 0 }));
                true
            }
            Action::Space => {
                h.tap(code::SPACE, &self.mods(0));
                true
            }
            _ if repeat => false,
            Action::Shift => {
                let quick = self.shift_at.is_some_and(|t| t.elapsed() < DOUBLE_TAP);
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once if quick => Shift::Locked,
                    _ => Shift::Off,
                };
                self.shift_at = Some(Instant::now());
                false
            }
            Action::Ctrl => {
                self.ctrl = !self.ctrl;
                false
            }
            Action::Alt => {
                self.alt = !self.alt;
                false
            }
            Action::Super => {
                self.super_ = !self.super_;
                false
            }
            Action::Page(p) => {
                if p == Page::Emoji {
                    // the recent ones, once there are some
                    self.emoji_tab = if self.recent.is_empty() { 1 } else { 0 };
                }
                self.page = p;
                false
            }
            // split keys come here as the half pressed
            Action::UpDown | Action::Hide => false,
        };
        // a one-off Shift, Ctrl, Alt or Super goes with the key it was for
        if typed && !repeat {
            self.one_offs_used();
        }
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
        let key = keys::rows(self.page).get(r)?.get(c).copied()?;
        Some(Key { action: key.action.half(sub), ..key })
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Wl(e) => match e {
                wl::Event::Ready(h) => self.handle = Some(h),
                wl::Event::Keymap(k) => {
                    let group = self.layout.as_ref().map_or(0, |l| l.group);
                    self.layout = Layout::from_string(&k).map(|mut l| {
                        l.group = group.min(l.groups().saturating_sub(1));
                        l
                    });
                }
                wl::Event::Focus(f) => {
                    let was = self.focus.active;
                    self.focus = f;
                    if f.active {
                        self.hide_at = None;
                        if !was {
                            self.dismissed = false;
                        }
                        self.settings = osk::Settings::load();
                        if !self.shown() && !self.dismissed && self.settings.opens_by_itself() {
                            self.page = self.page_for(f.purpose);
                            self.auto_shown = true;
                            return self.show();
                        }
                        if self.shown() {
                            self.page = self.page_for(f.purpose);
                        }
                    } else {
                        self.dismissed = false;
                        if self.auto_shown {
                            self.hide_at = Some(Instant::now() + HIDE_AFTER);
                        }
                    }
                }
                wl::Event::NoInputMethod => {}
                wl::Event::Failed(e) => {
                    eprintln!("tern-osk: {e}");
                    self.error = Some(e);
                }
            },
            Message::Control(Control::Reload) => return self.reload(),
            Message::Control(c) => {
                let show = match c {
                    Control::Show | Control::Emoji => true,
                    Control::Hide => false,
                    Control::Toggle => !self.shown(),
                    Control::Reload => unreachable!(),
                };
                if show {
                    self.auto_shown = false;
                    if c == Control::Emoji {
                        self.emoji_tab = if self.recent.is_empty() { 1 } else { 0 };
                        self.page = Page::Emoji;
                    } else if self.focus.active {
                        self.page = self.page_for(self.focus.purpose);
                    }
                    return self.show();
                }
                if self.focus.active {
                    self.dismissed = true;
                }
                return self.hide();
            }
            Message::Down(r, c, sub) => {
                let Some(key) = self.key_at(r, c, sub) else { return Task::none() };
                if key.action == Action::Hide {
                    if self.focus.active {
                        self.dismissed = true;
                    }
                    return self.hide();
                }
                let before = self.page;
                self.press(key, false);
                let now = Instant::now();
                self.held = Some((r, c, sub, now, now));
                // a page with more or fewer rows: a new height
                if self.page != before && keys::rows(before).len() != keys::rows(self.page).len() {
                    if let (Some(id), Some(spacer)) = (self.window, self.spacer) {
                        let h = self.height();
                        self.surface_h = h;
                        return Task::batch([Task::done(Message::SizeChange { id, size: (0, h) }), Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: self.room() })]);
                    }
                }
            }
            Message::Up => self.held = None,
            Message::Frame => {
                let (Some(slide), Some(id)) = (self.slide, self.window) else { return Task::none() };
                let now = Instant::now();
                let offset = slide.offset(now).round() as i32;
                let margin = Task::done(Message::MarginChange { id, margin: (0, 0, -offset, 0) });
                if now < slide.start + slide.length {
                    return margin;
                }
                self.slide = None;
                if slide.showing {
                    if let Some(spacer) = self.spacer {
                        return Task::batch([margin, Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: self.room() })]);
                    }
                }
                if !slide.showing && self.page == Page::Emoji {
                    // back to the letters for next time (the emoji picker is a detour)
                    self.page = Page::Letters;
                }
                return margin;
            }
            Message::EmojiTab(t) => self.emoji_tab = t,
            Message::EmojiDown(e) => self.emoji_down = Some(e),
            Message::EmojiScrolled => self.emoji_down = None,
            Message::EmojiUp(e) => {
                if self.emoji_down.take().as_deref() == Some(e.as_str()) {
                    if let Some(h) = &self.handle {
                        h.type_text(&e);
                    }
                    // the recent list changes only when you go back to it, so it doesn't move
                    // under your finger
                    emoji::used(&mut self.recent, &e);
                    self.one_offs_used();
                }
            }
            Message::Tick => {
                if self.hide_at.is_some_and(|t| Instant::now() >= t) {
                    return self.hide();
                }
                if let Some((r, c, sub, since, last)) = self.held {
                    if let Some(key) = self.key_at(r, c, sub).filter(|k| k.action.repeats()) {
                        if since.elapsed() >= REPEAT_AFTER && last.elapsed() >= REPEAT_EVERY {
                            self.press(key, true);
                            self.held = Some((r, c, sub, since, Instant::now()));
                        }
                    }
                }
            }
            Message::CheckGroup => return Task::perform(async { tokio::task::spawn_blocking(niri_group).await.ok().flatten() }, Message::Group),
            Message::Group(g) => {
                if let Some((idx, name)) = g {
                    if let Some(l) = &mut self.layout {
                        l.group = idx.min(l.groups().saturating_sub(1));
                    }
                    self.group_name = name;
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(wl::stream).map(Message::Wl),
            Subscription::run(control),
            // a key let go anywhere (a finger can slide off the key it pressed)
            iced::event::listen_with(|e, _, _| match e {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) | iced::Event::Touch(iced::touch::Event::FingerLifted { .. } | iced::touch::Event::FingerLost { .. }) => Some(Message::Up),
                _ => None,
            }),
        ];
        if self.held.is_some() || self.hide_at.is_some() {
            subs.push(iced::time::every(Duration::from_millis(25)).map(|_| Message::Tick));
        }
        if self.slide.is_some() {
            subs.push(iced::time::every(Duration::from_millis(8)).map(|_| Message::Frame));
        }
        if self.shown() {
            // the layout in use (switched with the physical keyboard's shortcut, say)
            subs.push(iced::time::every(Duration::from_secs(2)).map(|_| Message::CheckGroup));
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
            Action::Char(ch) => (ch.to_string(), None, l.is_some_and(|l| l.find(ch).is_some())),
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
    fn face(&self, key: Key, down: bool, on: bool, msg: Message) -> Element<'_, Message> {
        let key_h = self.settings.key_height as f32;
        let (label, hint, usable) = self.label(&key);
        let ordinary = matches!(key.action, Action::Code(_) | Action::Char(_) | Action::Space);
        let word = label.chars().count() > 1 && !matches!(key.action, Action::Space);
        let fg = if down || on {
            ui::on_accent()
        } else if !usable {
            Color { a: 0.3, ..ui::text_colour() }
        } else if matches!(key.action, Action::Space) {
            ui::dim()
        } else {
            ui::text_colour()
        };
        let size = if matches!(key.action, Action::Space) {
            ui::SIZE
        } else if word {
            ui::SIZE + 2.0
        } else {
            (key_h * 0.4).clamp(16.0, 26.0)
        };
        let face = text(label).font(ui::font()).size(size).color(fg).center();
        // the main label in the middle, what Shift gives small in the corner
        let main = container(face).center(Length::Fill);
        let content: Element<'_, Message> = match hint {
            Some(h) => iced::widget::stack![
                main,
                container(text(h).size(ui::SIZE - 1.0).color(if down { ui::on_accent() } else { ui::dim() }))
                    .width(Length::Fill)
                    .align_right(Length::Fill)
                    .padding([3, 7]),
            ]
            .into(),
            None => main.into(),
        };
        let bg = if down || on {
            ui::accent()
        } else if ordinary {
            ui::surface2()
        } else {
            ui::surface()
        };
        let face = container(content).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        });
        mouse_area(face).on_press(msg).into()
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        let opacity = self.settings.opacity.clamp(0, 100) as f32 / 100.0;
        if Some(id) == self.spacer {
            return iced::widget::Space::new().into();
        }
        let rows = keys::rows(self.page);
        let held = self.held.map(|(r, c, sub, ..)| (r, c, sub));
        let key_h = self.settings.key_height as f32;
        let mut col = column![].spacing(GAP);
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
                    let el: Element<'_, Message> = if key.action == Action::UpDown {
                        // ↑ over ↓
                        let half = |sub: u8| -> Element<'_, Message> {
                            let k = Key { action: key.action.half(sub), ..key };
                            container(self.face(k, held == Some((r, c, sub)), false, Message::Down(r, c, sub))).height(Length::Fill).into()
                        };
                        column![half(0), half(1)].spacing(GAP / 2.0).into()
                    } else {
                        self.face(key, held == Some((r, c, 0)), on, Message::Down(r, c, 0))
                    };
                    line = line.push(container(el).width(Length::FillPortion((key.width * 4.0) as u16)));
                }
                col = col.push(line);
            }
        }
        let max_w = keys::width(self.page) * MAX_KEY + (rows[0].len() as f32 - 1.0) * GAP;
        container(container(col).max_width(max_w))
            .center_x(Length::Fill)
            .height(Length::Fill)
            .padding(PAD)
            .align_y(Alignment::Center)
            .style(move |_| container::Style { background: Some(Color { a: opacity, ..ui::panel() }.into()), ..Default::default() })
            .into()
    }

    /// The emoji of the tab, in rows of 12 that scroll.
    fn emoji_grid(&self, height: f32) -> Element<'_, Message> {
        const ACROSS: usize = 12;
        let list: Vec<&str> = match self.emoji_tab {
            0 => self.recent.iter().map(String::as_str).collect(),
            t => emoji::CATEGORIES[t - 1].list().collect(),
        };
        let cell_h = (self.settings.key_height as f32 * 0.9).round();
        let size = (cell_h * 0.55).clamp(20.0, 36.0);
        let mut grid = column![].spacing(2);
        if list.is_empty() {
            grid = grid.push(container(text("Emoji you use show here").color(ui::dim())).center_x(Length::Fill).padding(20));
        }
        for chunk in list.chunks(ACROSS) {
            let mut line = row![].spacing(2).height(cell_h);
            for e in chunk {
                let down = self.emoji_down.as_deref() == Some(*e);
                let face = container(text(e.to_string()).font(EMOJI_FONT).size(size).center()).center(Length::Fill).style(move |_| container::Style {
                    background: down.then(|| ui::surface2().into()),
                    border: Border { radius: 8.0.into(), ..Default::default() },
                    ..Default::default()
                });
                line = line.push(mouse_area(face).on_press(Message::EmojiDown(e.to_string())).on_release(Message::EmojiUp(e.to_string())));
            }
            // a short last row keeps the cells the same size
            for _ in chunk.len()..ACROSS {
                line = line.push(iced::widget::Space::new().width(Length::Fill));
            }
            grid = grid.push(line);
        }
        scrollable(grid).on_scroll(|_| Message::EmojiScrolled).height(height).width(Length::Fill).into()
    }

    /// ABC, the category tabs (the recent ones first) and Backspace.
    fn emoji_tabs(&self, key_h: f32) -> Element<'_, Message> {
        let held = self.held.map(|(r, c, sub, ..)| (r, c, sub));
        let mut line = row![].spacing(GAP).height(key_h);
        // ABC and Backspace are the letter page's keys, by place
        let abc = Key { action: Action::Page(Page::Letters), width: 1.5 };
        line = line.push(container(self.face(abc, false, false, Message::Down(usize::MAX, 0, 0))).width(Length::FillPortion(6)));
        let tabs = std::iter::once("🕘").chain(emoji::CATEGORIES.iter().map(|c| c.icon));
        for (i, icon) in tabs.enumerate() {
            let on = self.emoji_tab == i;
            let face = container(text(icon).font(EMOJI_FONT).size((key_h * 0.4).clamp(16.0, 26.0)).center()).center(Length::Fill).style(move |_| container::Style {
                background: Some(if on { ui::accent() } else { ui::surface() }.into()),
                border: Border { radius: 8.0.into(), ..Default::default() },
                ..Default::default()
            });
            line = line.push(container(mouse_area(face).on_press(Message::EmojiTab(i))).width(Length::FillPortion(4)));
        }
        let back = Key { action: Action::Special(code::BACKSPACE, "⌫"), width: 1.0 };
        let down = held == Some((usize::MAX, 1, 0));
        line = line.push(container(self.face(back, down, false, Message::Down(usize::MAX, 1, 0))).width(Length::FillPortion(4)));
        line.into()
    }
}

