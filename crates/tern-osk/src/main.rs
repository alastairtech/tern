//! tern-osk: Tern's on-screen keyboard, for touchscreens.
//!
//!   tern-osk           run it (tern-osk.service, with the Tern session): it waits, without a
//!                      window, until it's asked to show or a text field takes focus
//!   tern-osk toggle    show or hide it (UniBar's keyboard button); show, hide and status too
//!   tern-osk emoji     show it at the emoji picker (for a key binding)
//!
//! A layer along the bottom of the screen, above everything, that never takes keyboard focus (so
//! typing goes to the window you're in), with room kept for it (windows move up out of its way)
//! unless set to cover them. It types through the virtual keyboard protocol in the layout the
//! physical keyboard has; see wl.rs. It opens by itself when a text field takes focus (Tern
//! Settings > Keyboard & mouse: never, with a touchscreen, or always), with the number pad for
//! number fields, and closes again when the field loses focus, unless it was opened by hand.
//! The keyboard itself is board.rs, which the lock and login screens use too. Along its top, up
//! to four shortcut keys (Tern Settings: UniBar's search and the overview to start with).

#[path = "../../tern-shell/src/config.rs"]
#[allow(dead_code)]
mod config;
#[path = "../../tern-shell/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
#[path = "../../tern-shell/src/icons.rs"]
#[allow(dead_code)]
mod icons;
#[path = "../../tern-settings/src/ui.rs"]
#[allow(dead_code)]
mod ui;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::{Color, Element, Subscription, Task, window};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use tern_common::osk;
use tern_osk::keys::Page;
use tern_osk::board::Icon;
use tern_osk::{Board, Look, Mode, Out, wl};

/// Showing, for the socket's answers.
static VISIBLE: AtomicBool = AtomicBool::new(false);

/// A field losing focus waits this long before hiding (focus may be moving to the next one).
const HIDE_AFTER: Duration = Duration::from_millis(350);
/// Sliding in and out.
const SLIDE_IN: Duration = Duration::from_millis(240);
const SLIDE_OUT: Duration = Duration::from_millis(200);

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
    Board(tern_osk::Msg),
    Control(Control),
    /// The auto-hide timer.
    Tick,
    /// A frame of the slide in or out.
    Frame,
}

struct Osk {
    /// The keyboard's surface, and the spacer: an invisible surface a pixel tall that keeps the
    /// keyboard's room. Kept apart so the keyboard can slide (by its margin) while the room it
    /// takes changes only once.
    window: Option<window::Id>,
    spacer: Option<window::Id>,
    /// Up, or sliding in (not sliding out).
    up: bool,
    /// The keyboard surface's height.
    surface_h: u32,
    slide: Option<Slide>,
    board: Board,
    focus: wl::Focus,
    /// Opened by itself for a text field (else by hand, and it stays).
    auto_shown: bool,
    /// Hidden by hand while a field had focus: not again for that field.
    dismissed: bool,
    hide_at: Option<Instant>,
    settings: osk::Settings,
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

/// `toggle`, `show`, `hide`, `emoji`, `reload` and `status` on the socket; each is answered with
/// the state after.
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

/// The look from UniBar's settings, and the opacity from the keyboard's.
fn look(settings: &osk::Settings) -> Look {
    Look {
        panel: ui::panel(),
        surface: ui::surface(),
        surface2: ui::surface2(),
        text: ui::text_colour(),
        dim: ui::dim(),
        accent: ui::accent(),
        on_accent: ui::on_accent(),
        font: ui::font(),
        opacity: settings.opacity.clamp(0, 100) as f32 / 100.0,
    }
}

/// A shortcut key's icon: one of Tern's (in UniBar's icon style), a picture, or text.
fn shortcut_icon(s: &osk::Shortcut) -> Option<Icon> {
    if s.does == osk::Does::Nothing {
        return None;
    }
    let name = s.icon();
    let set = config::Config::load().icons;
    if let Some(bytes) = icons::of(set).named(name) {
        return Some(Icon::Svg(iced::widget::svg::Handle::from_memory(bytes)));
    }
    let path = match name.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(rest)),
        None if name.starts_with('/') => Some(std::path::PathBuf::from(name)),
        None => None,
    };
    if let Some(p) = path {
        return Some(if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            Icon::Svg(iced::widget::svg::Handle::from_path(p))
        } else {
            Icon::Image(iced::widget::image::Handle::from_path(p))
        });
    }
    Some(Icon::Text(name.chars().take(3).collect()))
}

/// Run a program in the background, finding Tern's in ~/.local/bin (the service's PATH may not
/// have it).
fn run(program: &str, args: &[&str]) {
    let home = std::env::var("HOME").unwrap_or_default();
    let local = format!("{home}/.local/bin");
    let path = format!("{local}:{}", std::env::var("PATH").unwrap_or_default());
    let mut cmd = std::process::Command::new(program);
    cmd.args(args).env("PATH", path).stdin(std::process::Stdio::null());
    std::thread::spawn(move || match cmd.status() {
        Ok(_) => {}
        Err(e) => eprintln!("tern-osk: couldn't run a shortcut: {e}"),
    });
}

/// Tell UniBar how much of the bottom the keyboard covers (0: none), so its search sits above.
fn tell_unibar(height: u32) {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let path = dir.join(format!("tern-shell-{display}.sock"));
    std::thread::spawn(move || {
        if let Ok(mut s) = std::os::unix::net::UnixStream::connect(path) {
            let _ = s.write_all(format!("osk {height}\n").as_bytes());
        }
    });
}

impl Osk {
    fn new() -> (Osk, Task<Message>) {
        let settings = osk::Settings::load();
        // niri's swipe up from the bottom edge, now that this niri may have it (after a login)
        let swipe = settings.swipe;
        std::thread::spawn(move || {
            if let Err(e) = osk::write_touch(swipe) {
                eprintln!("tern-osk: {e}");
            }
        });
        let mut osk = Osk {
            window: None,
            spacer: None,
            up: false,
            surface_h: 0,
            slide: None,
            board: {
                let mut b = Board::new(Mode::Typing, look(&settings), settings.key_height);
                b.set_shortcuts(settings.shortcuts.each_ref().map(shortcut_icon));
                b
            },
            focus: wl::Focus::default(),
            auto_shown: false,
            dismissed: false,
            hide_at: None,
            settings,
        };
        let open = osk.open_surfaces();
        (osk, open)
    }

    fn height(&self) -> u32 {
        self.board.height()
    }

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

    /// The room the windows make for it: all of it, or none (it covers them).
    fn room(&self) -> i32 {
        if self.settings.make_room { self.surface_h as i32 } else { 0 }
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

    /// The settings and the look, again.
    fn load_settings(&mut self) {
        ui::apply(&config::Config::load());
        self.settings = osk::Settings::load();
        self.board.look = look(&self.settings);
        self.board.key_height = self.settings.key_height;
        self.board.set_shortcuts(self.settings.shortcuts.each_ref().map(shortcut_icon));
    }

    /// A shortcut key: what it does.
    fn shortcut(&self, i: usize) {
        let Some(s) = self.settings.shortcuts.get(i) else { return };
        let shell = |a: &str, b: &str| run("tern-shell", &["msg", a, b]);
        match s.does {
            osk::Does::Nothing => {}
            osk::Does::Search => shell("search", "toggle"),
            osk::Does::Overview => shell("switcher", "show"),
            osk::Does::Clipboard => shell("clipboard", "toggle"),
            osk::Does::Screenshot => shell("screenshot", "toggle"),
            osk::Does::CloseWindow => shell("window", "close"),
            osk::Does::Settings => run("tern-settings", &[]),
            osk::Does::Terminal => run("tern-terminal", &[]),
            osk::Does::Keys => {
                if let Err(e) = self.board.press_combo(&s.value) {
                    eprintln!("tern-osk: shortcut {}: {e}", i + 1);
                }
            }
            osk::Does::Command if !s.value.trim().is_empty() => run("sh", &["-c", s.value.trim()]),
            osk::Does::Command => {}
        }
    }

    /// The surface and its room at the board's height, if that changed.
    fn fit(&mut self) -> Task<Message> {
        let h = self.height();
        let (Some(id), Some(spacer)) = (self.window, self.spacer) else { return Task::none() };
        if h == self.surface_h {
            return Task::none();
        }
        self.surface_h = h;
        let mut tasks = vec![Task::done(Message::SizeChange { id, size: (0, h) })];
        if !self.up {
            // parked: just out of sight at its new height
            self.slide = None;
            tasks.push(Task::done(Message::MarginChange { id, margin: (0, 0, -(h as i32), 0) }));
        } else if self.slide.is_none() {
            tasks.push(Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: self.room() }));
            tell_unibar(h);
        }
        Task::batch(tasks)
    }

    fn show(&mut self) -> Task<Message> {
        self.hide_at = None;
        if self.up {
            return Task::none();
        }
        if self.slide.is_none() {
            // the look and the key height may have changed since it was last up
            self.load_settings();
        }
        let fit = self.fit();
        // it slides in over the windows, from where it is; they make room once it's up (niri
        // resizes windows for a change of room at once, without its animation, so making room
        // first would leave a band of wallpaper for the keyboard to slide over)
        self.slide = Some(Slide { showing: true, start: Instant::now(), from: self.offset(), to: 0.0, length: SLIDE_IN });
        self.up = true;
        VISIBLE.store(true, Ordering::SeqCst);
        Task::batch([fit, self.board.check_group().map(Message::Board)])
    }

    /// New settings: the look, the opacity, the key height and the room it takes, at once if
    /// it's up.
    fn reload(&mut self) -> Task<Message> {
        self.load_settings();
        let fit = self.fit();
        // (sliding in: the room comes at the end of the slide)
        let room = match self.spacer {
            Some(spacer) if self.up && self.slide.is_none() => Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: self.room() }),
            _ => Task::none(),
        };
        Task::batch([fit, room])
    }

    fn hide(&mut self) -> Task<Message> {
        self.hide_at = None;
        self.auto_shown = false;
        self.board.reset();
        VISIBLE.store(false, Ordering::SeqCst);
        if !self.up {
            return Task::none();
        }
        // the windows get their room back (growing as the keyboard goes) as it slides out
        let from = self.offset();
        self.slide = Some(Slide { showing: false, start: Instant::now(), from, to: self.surface_h as f32, length: SLIDE_OUT });
        self.up = false;
        tell_unibar(0);
        match self.spacer {
            Some(spacer) => Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: 0 }),
            None => Task::none(),
        }
    }

    /// The page for a kind of field.
    fn page_for(&self, purpose: wl::Purpose) -> Page {
        match purpose {
            wl::Purpose::Number => Page::Numbers,
            _ if self.board.page() == Page::Numbers => Page::Letters,
            _ => self.board.page(),
        }
    }

    fn focus(&mut self, f: wl::Focus) -> Task<Message> {
        let was = self.focus.active;
        self.focus = f;
        if f.active {
            self.hide_at = None;
            if !was {
                self.dismissed = false;
            }
            self.settings = osk::Settings::load();
            if !self.shown() && !self.dismissed && self.settings.opens_by_itself() {
                self.board.set_page(self.page_for(f.purpose));
                self.auto_shown = true;
                return self.show();
            }
            if self.shown() {
                self.board.set_page(self.page_for(f.purpose));
                return self.fit();
            }
        } else {
            self.dismissed = false;
            if self.auto_shown {
                self.hide_at = Some(Instant::now() + HIDE_AFTER);
            }
        }
        Task::none()
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Board(m) => {
                let (task, out) = self.board.update(m);
                let task = task.map(Message::Board);
                let more = match out {
                    Out::Hide => {
                        if self.focus.active {
                            self.dismissed = true;
                        }
                        self.hide()
                    }
                    Out::Focus(f) => self.focus(f),
                    Out::Shortcut(i) => {
                        self.shortcut(i);
                        Task::none()
                    }
                    // a page with more or fewer rows
                    Out::None | Out::Key(..) => self.fit(),
                };
                return Task::batch([task, more]);
            }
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
                        self.board.set_page(Page::Emoji);
                    } else if self.focus.active {
                        self.board.set_page(self.page_for(self.focus.purpose));
                    }
                    let fit = self.fit();
                    return Task::batch([fit, self.show()]);
                }
                if self.focus.active {
                    self.dismissed = true;
                }
                return self.hide();
            }
            Message::Tick => {
                if self.hide_at.is_some_and(|t| Instant::now() >= t) {
                    return self.hide();
                }
            }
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
                    tell_unibar(self.surface_h);
                    if let Some(spacer) = self.spacer {
                        return Task::batch([margin, Task::done(Message::ExclusiveZoneChange { id: spacer, zone_size: self.room() })]);
                    }
                }
                if !slide.showing && self.board.page() == Page::Emoji {
                    // back to the letters for next time (the emoji picker is a detour)
                    self.board.set_page(Page::Letters);
                    return Task::batch([margin, self.fit()]);
                }
                return margin;
            }
            _ => {}
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![self.board.subscription(self.shown()).map(Message::Board), Subscription::run(control)];
        if self.hide_at.is_some() {
            subs.push(iced::time::every(Duration::from_millis(25)).map(|_| Message::Tick));
        }
        if self.slide.is_some() {
            subs.push(iced::time::every(Duration::from_millis(8)).map(|_| Message::Frame));
        }
        Subscription::batch(subs)
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        if Some(id) == self.spacer {
            return iced::widget::Space::new().into();
        }
        self.board.view().map(Message::Board)
    }
}
