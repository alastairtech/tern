//! tern-lock: Tern's lock screen.
//!
//! Locks the session with ext-session-lock-v1 (one surface per output) and unlocks when PAM
//! accepts the user's password, or (unless turned off on the Users page) when fprintd matches an
//! enrolled fingerprint. If this program dies, the compositor keeps the session locked;
//! run `tern-lock` again (from a TTY: with WAYLAND_DISPLAY set) to unlock it.
//!
//! It reads UniBar's settings (~/.config/tern/unibar.toml) for the accent colour, fonts and clock.
//!
//! With a touchscreen it has the on-screen keyboard (tern-osk's, built in: while locked, niri
//! shows only the lock screen, so tern-osk's own can't appear), open from the start if the
//! keyboard opens by itself (Tern Settings > Keyboard & mouse).

#[allow(dead_code)]
#[path = "../../tern-shell/src/config.rs"]
mod config;
#[allow(dead_code)]
#[path = "../../tern-shell/src/fonts.rs"]
mod fonts;
mod fingerprint;
mod pam;

use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, image, row, stack, text};
use tern_common::wallpaper::{self, LockSource, Source, Wallpaper};
use iced::{Alignment, Border, Color, Element, Event, Font, Length, Subscription, Task, keyboard};
use iced_sessionlock::application;
use iced_sessionlock::to_session_message;

const PANEL: Color = Color::from_rgb(0x0d as f32 / 255.0, 0x11 as f32 / 255.0, 0x17 as f32 / 255.0);
const SURFACE: Color = Color::from_rgb(0x1b as f32 / 255.0, 0x22 as f32 / 255.0, 0x2c as f32 / 255.0);
const TEXT: Color = Color::from_rgb(0xc9 as f32 / 255.0, 0xd2 as f32 / 255.0, 0xde as f32 / 255.0);
const DIM: Color = Color::from_rgb(0x6f as f32 / 255.0, 0x7d as f32 / 255.0, 0x8f as f32 / 255.0);
const ERROR: Color = Color::from_rgb(0xe8 as f32 / 255.0, 0x68 as f32 / 255.0, 0x68 as f32 / 255.0);

/// Tern's logo, made once (a new handle each frame flickers).
static TERN_LOGO: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| image::Handle::from_bytes(&include_bytes!("../../../assets/logo/tern-128.png")[..]));

fn rgb(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn main() -> Result<(), iced_sessionlock::Error> {
    let _ = std::fs::remove_file(tern_common::lock_ready_file());
    let result = application(Lock::new, Lock::update, Lock::view).subscription(Lock::subscription).style(Lock::style).run();
    let _ = std::fs::remove_file(tern_common::lock_ready_file());
    result
}

struct Lock {
    accent: Color,
    font: Font,
    mono: Font,
    time_format: &'static str,
    user: String,
    password: String,
    checking: bool,
    error: Option<String>,
    failures: u32,
    /// Your photo, shown above your name.
    avatar: Option<image::Handle>,
    full_name: String,
    /// The fingerprint check: `None` when off or unavailable.
    finger: Option<fingerprint::Event>,
    finger_on: bool,
    /// The reader is listening until then (see `wake_finger`), since `finger_since`; each
    /// listen is a new `finger_wake`. `finger_rest` holds it off after it stopped working.
    finger_until: Option<Instant>,
    finger_since: Instant,
    finger_wake: u64,
    finger_rest: Option<Instant>,
    /// The clocks at the last tick: the wall clock running ahead of the monotonic one means
    /// the computer slept in between.
    clocks: (Instant, std::time::SystemTime),
    background: Background,
    /// Darkening over the background, 0–0.9.
    dim: f32,
    /// Lock surfaces (one per output) that have opened, and those drawn at least once.
    opened: std::collections::HashSet<iced::window::Id>,
    drawn: std::collections::HashSet<iced::window::Id>,
    /// The ready file is written (see `tern_common::lock_ready_file`).
    ready: bool,
    /// The on-screen keyboard, whether it's up, and whether to offer it (a touchscreen).
    osk: tern_osk::Board,
    osk_up: bool,
    osk_offered: bool,
}

#[derive(Debug, PartialEq)]
enum Listen {
    /// Already listening: on until then.
    Longer(Instant),
    /// Start listening afresh, until then.
    Start(Instant),
    /// Resting: not yet.
    Not,
}

/// Someone's there at `now`: how the fingerprint reader should listen, given until when it's
/// listening (and since when), and when it last stopped working.
fn listen_until(until: Option<Instant>, since: Instant, rest: Option<Instant>, now: Instant) -> Listen {
    if until.is_some() {
        return Listen::Longer((now + fingerprint::LISTEN).min(since + fingerprint::MOST));
    }
    if rest.is_some_and(|t| now - t < Duration::from_secs(60)) {
        return Listen::Not;
    }
    Listen::Start(now + fingerprint::LISTEN)
}

/// What is behind the clock (from ~/.config/tern/wallpaper.toml).
#[derive(Debug, Clone)]
enum Background {
    Colour(Color),
    Gradient(Color, Color, f32),
    /// A picture, once its blurred copy is ready (until then, the colour).
    Image(Option<std::path::PathBuf>, Color),
}

fn hex_colour(s: &str) -> Color {
    rgb(tern_common::parse_hex(s).unwrap_or(0x0d1117))
}

/// The background the settings call for, and the picture to prepare (with its blur), if any.
fn background(w: &Wallpaper) -> (Background, f32, Option<(std::path::PathBuf, u32)>) {
    let (l, d) = (&w.lock, &w.desktop);
    let dim = l.dim.min(90) as f32 / 100.0;
    let picture = match l.source {
        LockSource::Colour => None,
        LockSource::Image => Some(std::path::PathBuf::from(&l.image)).filter(|p| p.is_file()),
        LockSource::Desktop => wallpaper::desktop_image(d),
    };
    if let Some(p) = picture {
        let base = if l.source == LockSource::Desktop { hex_colour(&d.colour) } else { hex_colour(&l.colour) };
        return (Background::Image(None, base), dim, Some((p, l.blur)));
    }
    let bg = match (l.source, d.source) {
        (LockSource::Desktop, Source::Gradient) => Background::Gradient(hex_colour(&d.gradient_from), hex_colour(&d.gradient_to), d.gradient_angle as f32),
        (LockSource::Desktop, _) => Background::Colour(hex_colour(&d.colour)),
        _ => Background::Colour(hex_colour(&l.colour)),
    };
    (bg, dim, None)
}

#[to_session_message]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    /// The mouse or a touch (keys wake the reader through `Key`).
    Activity,
    Key(keyboard::Key, Option<String>, keyboard::Modifiers),
    Checked(Result<(), String>),
    Prepared(Option<std::path::PathBuf>),
    Finger(fingerprint::Event),
    Opened(iced::window::Id),
    Drawn(iced::window::Id),
    /// A moment after every output drew: the compositor has shown it by now.
    Ready,
    Osk(tern_osk::Msg),
    ToggleOsk,
}

/// Ask PAM whether `password` is `user`'s. Uses the `tern-lock` PAM service if it is
/// installed, otherwise `login` (the same checks as logging in on a console).
fn authenticate(user: &str, password: String) -> Result<(), String> {
    let service = if std::path::Path::new("/etc/pam.d/tern-lock").exists() { "tern-lock" } else { "login" };
    pam::authenticate(service, user, password).map_err(|e| {
        // "Authentication failure" is the usual wrong-password answer
        if e.contains("Authentication failure") { "Wrong password".to_string() } else { e }
    })
}

impl Lock {
    fn new() -> (Self, Task<Message>) {
        let cfg = config::Config::load();
        let osk = tern_common::osk::Settings::load();
        let accent = rgb(cfg.accent_rgb());
        let board_look = tern_osk::Look {
            panel: PANEL,
            surface: SURFACE,
            surface2: rgb(tern_common::palette::DARK.surface2),
            text: TEXT,
            dim: DIM,
            accent,
            on_accent: PANEL,
            font: fonts::font(&cfg.font, Font::DEFAULT),
            opacity: osk.opacity.clamp(0, 100) as f32 / 100.0,
        };
        let lock = Lock {
            accent: rgb(cfg.accent_rgb()),
            font: fonts::font(&cfg.font, Font::DEFAULT),
            mono: fonts::font(&cfg.mono_font, Font::MONOSPACE),
            time_format: cfg.time_format(),
            user: std::env::var("USER").unwrap_or_default(),
            password: String::new(),
            checking: false,
            error: None,
            failures: 0,
            avatar: None,
            full_name: String::new(),
            finger: None,
            finger_on: tern_common::account::Settings::load().fingerprint_unlock,
            finger_until: None,
            finger_since: Instant::now(),
            finger_wake: 0,
            finger_rest: None,
            clocks: (Instant::now(), std::time::SystemTime::now()),
            background: Background::Colour(PANEL),
            dim: 0.0,
            opened: Default::default(),
            drawn: Default::default(),
            ready: false,
            osk: tern_osk::Board::new(tern_osk::Mode::InApp, board_look, osk.key_height),
            osk_up: osk.opens_by_itself(),
            osk_offered: tern_common::osk::has_touchscreen() || osk.auto == tern_common::osk::Auto::Always,
        };
        let mut lock = lock;
        if let Some(me) = tern_common::account::me() {
            // by bytes: AccountsService's photos have no extension to tell the format by
            lock.avatar = me.avatar().and_then(|p| std::fs::read(p).ok()).map(image::Handle::from_bytes);
            lock.full_name = me.full_name.clone();
        }
        let (bg, dim, prepare) = background(&Wallpaper::load());
        lock.background = bg;
        lock.dim = dim;
        // listen for a finger at once: whoever locked or woke the computer is likely there
        lock.wake_finger();
        // blurring takes a moment unless it is cached (Tern Settings prepares it); show the
        // plain colour meanwhile
        let task = match prepare {
            Some((src, blur)) => Task::perform(
                async move { tokio::task::spawn_blocking(move || wallpaper::blurred(&src, blur)).await.ok().flatten() },
                Message::Prepared,
            ),
            None => Task::none(),
        };
        (lock, task)
    }

    /// Someone's there: listen for a finger, or keep listening a while longer (not past
    /// `fingerprint::MOST` in one go, and not while the reader rests).
    fn wake_finger(&mut self) {
        if !self.finger_on || matches!(self.finger, Some(fingerprint::Event::GaveUp)) {
            return;
        }
        let now = Instant::now();
        match listen_until(self.finger_until, self.finger_since, self.finger_rest, now) {
            Listen::Longer(t) => self.finger_until = Some(t),
            Listen::Start(t) => {
                self.finger_rest = None;
                self.finger_wake += 1;
                self.finger_since = now;
                self.finger_until = Some(t);
            }
            Listen::Not => {}
        }
    }

    fn all_drawn(&self) -> bool {
        !self.opened.is_empty() && self.opened.iter().all(|id| self.drawn.contains(id))
    }

    fn style(&self, _: &iced::Theme) -> iced::theme::Style {
        iced::theme::Style { background_color: PANEL, text_color: TEXT }
    }

    fn subscription(&self) -> Subscription<Message> {
        let finger = if self.finger_on && self.finger_until.is_some() { Subscription::run_with(self.finger_wake, |_| fingerprint::stream()).map(Message::Finger) } else { Subscription::none() };
        Subscription::batch([
            finger,
            if self.osk_offered { self.osk.subscription(self.osk_up).map(Message::Osk) } else { Subscription::none() },
            iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick),
            // when the lock screen is on every output, so tern-shell can let the computer sleep
            iced::event::listen_raw(|event, _status, id| match event {
                Event::Window(iced::window::Event::Opened { .. }) => Some(Message::Opened(id)),
                Event::Window(iced::window::Event::RedrawRequested(_)) => Some(Message::Drawn(id)),
                _ => None,
            }),
            // keys straight from the keyboard, so typing works whichever output has focus
            iced::event::listen_with(|event, _status, _id| match event {
                Event::Keyboard(keyboard::Event::KeyPressed { key, text, modifiers, .. }) => {
                    Some(Message::Key(key, text.map(|t| t.to_string()), modifiers))
                }
                // someone's there: wake the fingerprint reader
                Event::Mouse(iced::mouse::Event::CursorMoved { .. } | iced::mouse::Event::ButtonPressed(_) | iced::mouse::Event::WheelScrolled { .. }) | Event::Touch(_) => Some(Message::Activity),
                _ => None,
            }),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        use keyboard::key::Named;
        match message {
            Message::Tick => {
                let (mono, wall) = (Instant::now(), std::time::SystemTime::now());
                let slept = wall.duration_since(self.clocks.1).unwrap_or_default().saturating_sub(mono - self.clocks.0) > Duration::from_secs(5);
                self.clocks = (mono, wall);
                if slept {
                    // back from sleep: the reader starts afresh, as fprintd may have lost it
                    self.finger_until = None;
                    self.finger_rest = None;
                    self.wake_finger();
                } else if self.finger_until.is_some_and(|t| mono >= t) {
                    self.finger_until = None;
                    if !matches!(self.finger, Some(fingerprint::Event::GaveUp)) {
                        self.finger = Some(fingerprint::Event::Asleep);
                    }
                }
            }
            Message::Activity => self.wake_finger(),
            Message::Opened(id) => {
                self.opened.insert(id);
            }
            Message::Drawn(id) => {
                if !self.ready && self.drawn.insert(id) && self.all_drawn() {
                    return Task::perform(tokio::time::sleep(Duration::from_millis(150)), |_| Message::Ready);
                }
            }
            Message::Ready => {
                if !self.ready && self.all_drawn() {
                    self.ready = true;
                    let _ = std::fs::write(tern_common::lock_ready_file(), b"");
                }
            }
            Message::ToggleOsk => {
                self.osk_up = !self.osk_up;
                self.osk.reset();
                if self.osk_up {
                    return self.osk.check_group().map(Message::Osk);
                }
            }
            Message::Osk(m) => {
                let (task, out) = self.osk.update(m);
                let task = task.map(Message::Osk);
                return match out {
                    tern_osk::Out::Hide => {
                        self.osk_up = false;
                        self.osk.reset();
                        task
                    }
                    // as if from the keyboard
                    tern_osk::Out::Key(key, typed) => Task::batch([task, self.update(Message::Key(key, typed, keyboard::Modifiers::default()))]),
                    _ => task,
                };
            }
            Message::Prepared(file) => {
                if let Background::Image(slot, _) = &mut self.background {
                    *slot = file;
                }
            }
            Message::Key(key, typed, mods) => {
                self.wake_finger();
                if self.checking {
                    return Task::none();
                }
                match key {
                    keyboard::Key::Named(Named::Enter) => {
                        if self.password.is_empty() {
                            return Task::none();
                        }
                        self.checking = true;
                        self.error = None;
                        let (user, password) = (self.user.clone(), std::mem::take(&mut self.password));
                        return Task::perform(
                            async move { tokio::task::spawn_blocking(move || authenticate(&user, password)).await.unwrap_or(Err("Could not check".into())) },
                            Message::Checked,
                        );
                    }
                    keyboard::Key::Named(Named::Backspace) => {
                        if mods.control() {
                            self.password.clear();
                        } else {
                            self.password.pop();
                        }
                    }
                    keyboard::Key::Named(Named::Escape) => {
                        self.password.clear();
                        self.error = None;
                    }
                    _ => {
                        if let Some(t) = typed.filter(|t| !mods.control() && !mods.alt() && !mods.logo() && t.chars().all(|c| !c.is_control())) {
                            self.password.push_str(&t);
                            self.error = None;
                        }
                    }
                }
            }
            Message::Checked(result) => {
                self.checking = false;
                match result {
                    Ok(()) => return Task::done(Message::UnLock),
                    Err(e) => {
                        self.failures += 1;
                        self.error = Some(e);
                    }
                }
            }
            Message::Finger(e) => {
                if matches!(e, fingerprint::Event::Match | fingerprint::Event::GaveUp | fingerprint::Event::Asleep | fingerprint::Event::Resting | fingerprint::Event::Unavailable) {
                    self.finger_until = None;
                }
                match e {
                    fingerprint::Event::Resting => {
                        self.finger_rest = Some(Instant::now());
                        self.finger = Some(e);
                    }
                    fingerprint::Event::Match => {
                        self.password.clear();
                        return Task::done(Message::UnLock);
                    }
                    fingerprint::Event::Unavailable => {
                        self.finger = None;
                        self.finger_on = false;
                    }
                    fingerprint::Event::NoMatch => {
                        self.failures += 1;
                        self.error = Some("Fingerprint not recognised".into());
                        self.finger = Some(e);
                    }
                    e => self.finger = Some(e),
                }
            }
            Message::UnLock => {
                let _ = std::fs::remove_file(tern_common::lock_ready_file());
            }
        }
        Task::none()
    }

    fn view(&self, _id: iced::window::Id) -> Element<'_, Message> {
        let now = chrono::Local::now();
        let accent = self.accent;
        let dots = if self.password.is_empty() {
            text("Type your password").font(self.font).size(15).color(DIM)
        } else {
            text("●".repeat(self.password.chars().count().min(24))).font(self.mono).size(15).color(TEXT)
        };
        let border = if self.error.is_some() { ERROR } else { accent };
        let field = container(dots).center_x(Length::Fixed(340.0)).center_y(Length::Fixed(44.0)).style(move |_| container::Style {
            background: Some(SURFACE.into()),
            border: Border { color: border, width: 1.5, radius: 22.0.into() },
            ..Default::default()
        });
        let status: Element<'_, Message> = if self.checking {
            text("Checking…").font(self.font).size(13).color(accent).into()
        } else if let Some(e) = &self.error {
            let e = if self.failures > 1 { format!("{e} ({} tries)", self.failures) } else { e.clone() };
            text(e).font(self.font).size(13).color(ERROR).into()
        } else {
            let hint = match &self.finger {
                Some(fingerprint::Event::Ready | fingerprint::Event::NoMatch) => "Touch the fingerprint reader, or type your password",
                Some(fingerprint::Event::Retry) => "Didn't catch that: touch the reader again",
                Some(fingerprint::Event::NextFinger) => "Touch the reader again to try your other fingers",
                Some(fingerprint::Event::GaveUp) => "Too many tries with your finger: type your password",
                Some(fingerprint::Event::Asleep) => "Press a key or move the mouse to use your fingerprint",
                Some(fingerprint::Event::Resting) => "The fingerprint reader is resting: type your password, or try it again in a minute",
                _ => "Enter to unlock · Esc to clear",
            };
            text(hint).font(self.font).size(13).color(DIM).into()
        };
        let osk_button: Element<'_, Message> = if self.osk_offered {
            let label = if self.osk_up { "Hide keyboard" } else { "Keyboard" };
            button(text(label).font(self.font).size(13).color(TEXT))
                .padding([6, 16])
                .on_press(Message::ToggleOsk)
                .style(move |_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered | button::Status::Pressed) { rgb(tern_common::palette::DARK.surface2) } else { SURFACE }.into()),
                    text_color: TEXT,
                    border: Border { radius: 16.0.into(), ..Default::default() },
                    ..Default::default()
                })
                .into()
        } else {
            Space::new().into()
        };
        let photo: Element<'_, Message> = match &self.avatar {
            Some(h) => image(h.clone()).width(88).height(88).border_radius(44.0).content_fit(iced::ContentFit::Cover).into(),
            // no photo: Tern's logo stands in
            None => image(TERN_LOGO.clone()).width(88).height(88).into(),
        };

        let centre = column![
            text(now.format(self.time_format).to_string()).font(self.mono).size(96).color(accent),
            text(now.format("%A %-d %B").to_string()).font(self.font).size(20).color(DIM),
            Space::new().height(36),
            photo,
            text(if self.full_name.is_empty() { self.user.clone() } else { self.full_name.clone() }).font(self.font).size(16).color(TEXT),
            field,
            status,
            osk_button,
        ]
        .spacing(10)
        .align_x(Alignment::Center);

        let content = container(column![Space::new().height(Length::Fill), row![centre], Space::new().height(Length::FillPortion(2))].align_x(Alignment::Center))
            .center_x(Length::Fill)
            .height(Length::Fill);
        let fill = |c: Color| container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(c));
        let base: Element<'_, Message> = match &self.background {
            Background::Colour(c) => fill(*c).into(),
            Background::Gradient(a, b, angle) => {
                let g = iced::gradient::Linear::new(iced::Radians(angle.to_radians())).add_stop(0.0, *a).add_stop(1.0, *b);
                container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(g)).into()
            }
            Background::Image(Some(p), c) => stack![
                fill(*c),
                image(image::Handle::from_path(p)).content_fit(iced::ContentFit::Cover).width(Length::Fill).height(Length::Fill)
            ]
            .into(),
            Background::Image(None, c) => fill(*c).into(),
        };
        let dim = self.dim;
        // the keyboard along the bottom, the rest above it
        let content: Element<'_, Message> = if self.osk_up {
            column![content, self.osk.view().map(Message::Osk)].into()
        } else {
            content.into()
        };
        stack![base, fill(Color { a: dim, ..Color::BLACK }), content].into()
    }
}

#[cfg(test)]
mod listen_tests {
    use super::*;

    #[test]
    fn listens_a_while_then_rests() {
        let t0 = Instant::now();
        let s = |n: u64| Duration::from_secs(n);
        // nothing going: start, for LISTEN
        assert_eq!(listen_until(None, t0, None, t0), Listen::Start(t0 + fingerprint::LISTEN));
        // moving the mouse keeps it going, but never past MOST since it started
        assert_eq!(listen_until(Some(t0 + s(45)), t0, None, t0 + s(30)), Listen::Longer(t0 + s(75)));
        assert_eq!(listen_until(Some(t0 + s(80)), t0, None, t0 + s(70)), Listen::Longer(t0 + fingerprint::MOST));
        // a reader that stopped working is left alone a minute
        assert_eq!(listen_until(None, t0, Some(t0), t0 + s(30)), Listen::Not);
        assert_eq!(listen_until(None, t0, Some(t0), t0 + s(61)), Listen::Start(t0 + s(61) + fingerprint::LISTEN));
    }
}
