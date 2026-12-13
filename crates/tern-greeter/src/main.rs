//! tern-greeter: Tern's login screen, a greeter for greetd.
//!
//! greetd runs it as the `greeter` account inside a niri of its own (/etc/greetd/tern/niri.kdl,
//! written by `tern greeter install`), which quits when this exits. It looks like Tern's lock
//! screen: the clock, the person logging in and their password, the others below. Along the
//! bottom: the computer's details for administrators (behind the Tern logo), and the session,
//! Wi-Fi, keyboard layout and power. With a touchscreen, the on-screen keyboard (tern-osk's,
//! built in) opens along the bottom, and a button there shows or hides it.
//!
//!   tern-greeter          as greetd runs it ($GREETD_SOCK)
//!   tern-greeter --demo   in your session, to try it: any password but "wrong" logs in; Esc quits
//!
//! Its look (accent colour, 24-hour clock, fonts) is in /etc/tern/greeter.toml; the last person
//! and session in /var/cache/tern-greeter/state.json.

#[path = "../../tern-shell/src/config.rs"]
#[allow(dead_code)]
mod config;
mod greetd;
mod info;
#[path = "../../tern-shell/src/network.rs"]
#[allow(dead_code)]
mod network;
mod sessions;

use std::sync::Arc;

use iced::widget::{Space, button, canvas, column, container, image, mouse_area, qr_code, row, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Event, Font, Length, Padding, Point, Rectangle, Subscription, Task, keyboard, mouse};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};
use iced_layershell::to_layer_message;
use serde::Deserialize;

use greetd::{AuthKind, Greetd, Reply};
use tern_common::account::User;

const PW_ID: &str = "tern-greeter-password";
const NAME_ID: &str = "tern-greeter-name";
const WIFI_PW_ID: &str = "tern-greeter-wifi-password";

static LOGO: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| image::Handle::from_bytes(&include_bytes!("../../../assets/logo/tern-128.png")[..]));

fn rgb(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Tern's dark palette.
struct Pal {
    panel: Color,
    sidebar: Color,
    surface: Color,
    surface2: Color,
    line: Color,
    card: Color,
    text: Color,
    dim: Color,
    soft: Color,
    error: Color,
    warn: Color,
}

fn pal() -> Pal {
    let p = &tern_common::palette::DARK;
    Pal {
        panel: rgb(p.panel),
        sidebar: rgb(p.sidebar),
        surface: rgb(p.surface),
        surface2: rgb(p.surface2),
        line: rgb(p.line),
        card: rgb(p.card),
        text: rgb(p.text),
        dim: rgb(p.dim),
        soft: rgb(p.soft),
        error: rgb(p.error),
        warn: rgb(0xe6a356),
    }
}

/// /etc/tern/greeter.toml.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
struct Look {
    accent: String,
    clock_24h: bool,
    font: String,
    mono_font: String,
    /// The details behind the Tern logo.
    device_info: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { accent: "#b48cf0".into(), clock_24h: true, font: String::new(), mono_font: String::new(), device_info: true }
    }
}

impl Look {
    fn load() -> Look {
        std::fs::read_to_string("/etc/tern/greeter.toml").ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
}

fn font_named(name: &str, fallback: Font) -> Font {
    if name.trim().is_empty() {
        return fallback;
    }
    Font { family: iced::font::Family::Name(Box::leak(name.trim().to_string().into_boxed_str())), ..fallback }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Popup {
    None,
    Info,
    Wifi,
    Session,
    Power,
}

/// Where the login is.
#[derive(Debug, Clone, PartialEq)]
enum Phase {
    /// Asking greetd to start a login for the person (PAM may be waiting on the fingerprint
    /// reader meanwhile).
    Starting,
    /// PAM asks for this: the password, mostly.
    Asking { secret: bool },
    /// The answer is with PAM.
    Checking,
    /// Logged in: starting the session.
    Launching,
    /// greetd couldn't be reached, or the person can't log in.
    Stopped,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    /// A reply from greetd, for the login numbered so (older ones are ignored).
    Greetd(u32, Result<Reply, String>),
    Pick(usize),
    SomeoneElse,
    Name(String),
    NameDone,
    Password(String),
    Submit,
    Popup(Popup),
    Session(usize),
    Power(&'static str),
    Info(Box<info::Info>),
    ShowQr(bool),
    Wifi(Box<network::Details>),
    WifiPick(String),
    WifiPassword(String),
    WifiConnect,
    WifiDone(Result<(), String>),
    Layouts(Option<(Vec<String>, usize)>),
    NextLayout,
    Escape,
    Osk(tern_osk::Msg),
    ToggleOsk,
}

struct Greeter {
    look: Look,
    accent: Color,
    font: Font,
    mono: Font,
    host: String,
    greetd: Arc<Greetd>,
    users: Vec<User>,
    avatars: Vec<Option<image::Handle>>,
    /// The person chosen; None while typing a name ("Someone else").
    chosen: Option<usize>,
    name: String,
    typing_name: bool,
    password: String,
    phase: Phase,
    /// Which login a greetd reply belongs to.
    attempt: u32,
    /// Enter pressed before PAM asked (it was checking the fingerprint reader first).
    queued: bool,
    hint: Option<String>,
    error: Option<String>,
    sessions: Vec<sessions::Session>,
    session: usize,
    popup: Popup,
    info: Option<info::Info>,
    qr: Option<qr_code::Data>,
    show_qr: bool,
    wifi: Option<network::Details>,
    wifi_ask: Option<String>,
    wifi_password: String,
    wifi_busy: bool,
    wifi_error: Option<String>,
    layouts: Option<(Vec<String>, usize)>,
    /// The on-screen keyboard, whether it's up, and whether to offer it (a touchscreen).
    osk: tern_osk::Board,
    osk_up: bool,
    osk_offered: bool,
}

/// Which field the on-screen keyboard types into.
#[derive(Clone, Copy)]
enum Target {
    Name,
    Password,
    WifiPassword,
}

impl Greeter {
    fn new(greetd: Arc<Greetd>) -> (Greeter, Task<Message>) {
        let look = Look::load();
        let accent = tern_common::parse_hex(&look.accent).map(rgb).unwrap_or(rgb(0xb48cf0));
        let users = tern_common::account::users();
        let avatars = users.iter().map(|u| u.avatar().and_then(|p| std::fs::read(p).ok()).map(image::Handle::from_bytes)).collect();
        let remembered = sessions::Remembered::load();
        let list = sessions::list();
        let session = list.iter().position(|s| s.id == remembered.session).unwrap_or(0);
        let chosen = users.iter().position(|u| u.name == remembered.user).or(if users.is_empty() { None } else { Some(0) });
        // the greeter account's keyboard settings: the defaults, mostly (open by itself with a
        // touchscreen)
        let osk = tern_common::osk::Settings::load();
        let p = pal();
        let board_look = tern_osk::Look {
            panel: p.panel,
            surface: p.surface,
            surface2: p.surface2,
            text: p.text,
            dim: p.dim,
            accent,
            on_accent: p.panel,
            font: font_named(&look.font, Font::DEFAULT),
            opacity: osk.opacity.clamp(0, 100) as f32 / 100.0,
        };
        let mut g = Greeter {
            font: font_named(&look.font, Font::DEFAULT),
            mono: font_named(&look.mono_font, Font::MONOSPACE),
            look,
            accent,
            host: info::hostname(),
            greetd,
            typing_name: chosen.is_none(),
            users,
            avatars,
            chosen,
            name: String::new(),
            password: String::new(),
            phase: Phase::Stopped,
            attempt: 0,
            queued: false,
            hint: None,
            error: None,
            sessions: list,
            session,
            popup: Popup::None,
            info: None,
            qr: None,
            show_qr: false,
            wifi: None,
            wifi_ask: None,
            wifi_password: String::new(),
            wifi_busy: false,
            wifi_error: None,
            layouts: None,
            osk: tern_osk::Board::new(tern_osk::Mode::InApp, board_look, osk.key_height),
            osk_up: osk.opens_by_itself(),
            osk_offered: tern_common::osk::has_touchscreen() || osk.auto == tern_common::osk::Auto::Always,
        };
        let start = match g.chosen {
            Some(i) => {
                let name = g.users[i].name.clone();
                g.begin(name, false)
            }
            None => iced_runtime::widget::operation::focus(NAME_ID),
        };
        // the demo can open on a popout (TERN_GREETER_POPUP=info|wifi|session|power), to look at it
        let popup = match std::env::var("TERN_GREETER_POPUP").ok().filter(|_| g.greetd.is_demo()).as_deref() {
            Some("info") => Task::done(Message::Popup(Popup::Info)),
            Some("wifi") => Task::done(Message::Popup(Popup::Wifi)),
            Some("session") => Task::done(Message::Popup(Popup::Session)),
            Some("power") => Task::done(Message::Popup(Popup::Power)),
            _ => Task::none(),
        };
        (g, Task::batch([start, popup, Task::perform(layouts(), Message::Layouts), Task::perform(network::details(false), |d| Message::Wifi(Box::new(d)))]))
    }

    fn login_name(&self) -> String {
        match self.chosen {
            Some(i) => self.users[i].name.clone(),
            None => self.name.trim().to_string(),
        }
    }

    /// Start a login for this person (after ending any other), and put the cursor in the
    /// password field.
    fn begin(&mut self, user: String, cancel_first: bool) -> Task<Message> {
        self.attempt += 1;
        self.phase = Phase::Starting;
        self.password.clear();
        self.queued = false;
        self.hint = None;
        let g = self.greetd.clone();
        let n = self.attempt;
        let ask = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    if cancel_first {
                        let _ = g.cancel();
                    }
                    g.create_session(&user)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Message::Greetd(n, r),
        );
        Task::batch([ask, iced_runtime::widget::operation::focus(PW_ID)])
    }

    /// A key from the on-screen keyboard, into the field in use: the Wi-Fi password while one's
    /// asked for, else the name or the password. Back in it afterwards (a tap on the keyboard
    /// takes the cursor out of the field).
    fn osk_key(&mut self, key: keyboard::Key, typed: Option<String>) -> Task<Message> {
        use keyboard::key::Named;
        let target = if self.popup == Popup::Wifi && self.wifi_ask.is_some() {
            Target::WifiPassword
        } else if self.typing_name {
            Target::Name
        } else if self.chosen.is_some() && !matches!(self.phase, Phase::Checking | Phase::Launching) {
            Target::Password
        } else {
            return Task::none();
        };
        let (value, id, set, submit): (&str, &'static str, fn(String) -> Message, Message) = match target {
            Target::Name => (&self.name, NAME_ID, Message::Name, Message::NameDone),
            Target::Password => (&self.password, PW_ID, Message::Password, Message::Submit),
            Target::WifiPassword => (&self.wifi_password, WIFI_PW_ID, Message::WifiPassword, Message::WifiConnect),
        };
        let msg = match (&key, typed) {
            (keyboard::Key::Named(Named::Enter), _) => submit,
            (keyboard::Key::Named(Named::Backspace), _) => {
                let mut v = value.to_string();
                v.pop();
                set(v)
            }
            (keyboard::Key::Named(Named::Escape), _) => Message::Escape,
            (_, Some(t)) => set(format!("{value}{t}")),
            _ => return Task::none(),
        };
        let done = self.update(msg);
        Task::batch([done, iced_runtime::widget::operation::focus(id)])
    }

    fn send(&self, f: impl FnOnce(&Greetd) -> Result<Reply, String> + Send + 'static) -> Task<Message> {
        let g = self.greetd.clone();
        let n = self.attempt;
        Task::perform(async move { tokio::task::spawn_blocking(move || f(&g)).await.unwrap_or_else(|e| Err(e.to_string())) }, move |r| Message::Greetd(n, r))
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Greetd(n, r) if n == self.attempt => return self.from_greetd(r),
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
                    tern_osk::Out::Key(key, typed) => Task::batch([task, self.osk_key(key, typed)]),
                    _ => task,
                };
            }
            Message::Greetd(..) => {}
            Message::Pick(i) => {
                self.popup = Popup::None;
                if self.chosen == Some(i) && !self.typing_name {
                    return iced_runtime::widget::operation::focus(PW_ID);
                }
                self.chosen = Some(i);
                self.typing_name = false;
                self.error = None;
                let name = self.users[i].name.clone();
                return self.begin(name, true);
            }
            Message::SomeoneElse => {
                self.popup = Popup::None;
                self.chosen = None;
                self.typing_name = true;
                self.name.clear();
                self.password.clear();
                self.error = None;
                self.attempt += 1;
                self.phase = Phase::Stopped;
                let cancel = self.send(|g| g.cancel());
                return Task::batch([cancel, iced_runtime::widget::operation::focus(NAME_ID)]);
            }
            Message::Name(s) => self.name = s,
            Message::NameDone => {
                let name = self.login_name();
                if !name.is_empty() {
                    self.typing_name = false;
                    return self.begin(name, false);
                }
            }
            Message::Password(s) => {
                self.password = s;
                self.error = None;
            }
            Message::Submit => {
                if self.password.is_empty() {
                    return Task::none();
                }
                match self.phase {
                    Phase::Asking { .. } => {
                        self.phase = Phase::Checking;
                        let pw = self.password.clone();
                        return self.send(move |g| g.respond(Some(&pw)));
                    }
                    Phase::Starting => {
                        self.queued = true;
                        self.hint = Some("Checking the fingerprint reader first: your password goes in after".into());
                    }
                    Phase::Stopped => {
                        let name = self.login_name();
                        if !name.is_empty() {
                            let t = self.begin(name, true);
                            self.queued = true;
                            return t;
                        }
                    }
                    _ => {}
                }
            }
            Message::Popup(p) => {
                self.popup = if self.popup == p { Popup::None } else { p };
                self.show_qr = false;
                match self.popup {
                    Popup::Info => return Task::perform(async { tokio::task::spawn_blocking(info::gather).await.unwrap_or_default() }, |i| Message::Info(Box::new(i))),
                    Popup::Wifi => {
                        self.wifi_error = None;
                        return Task::perform(network::details(true), |d| Message::Wifi(Box::new(d)));
                    }
                    _ => {}
                }
            }
            Message::Session(i) => {
                self.session = i;
                self.popup = Popup::None;
            }
            Message::Power(what) => {
                let _ = std::process::Command::new("systemctl").arg(what).spawn();
                self.popup = Popup::None;
            }
            Message::Info(i) => {
                self.qr = qr_code::Data::new(i.text()).ok();
                self.info = Some(*i);
            }
            Message::ShowQr(b) => self.show_qr = b,
            Message::Wifi(d) => self.wifi = Some(*d),
            Message::WifiPick(ssid) => {
                let Some(d) = &self.wifi else { return Task::none() };
                let Some(n) = d.networks.iter().find(|n| n.ssid == ssid) else { return Task::none() };
                if n.in_use {
                    return Task::none();
                }
                self.wifi_error = None;
                if n.secure && !n.saved {
                    self.wifi_ask = if self.wifi_ask.as_deref() == Some(&ssid) { None } else { Some(ssid) };
                    self.wifi_password.clear();
                    return iced_runtime::widget::operation::focus(WIFI_PW_ID);
                }
                self.wifi_busy = true;
                return Task::perform(network::run(network::Cmd::Connect { ssid, password: None }), Message::WifiDone);
            }
            Message::WifiPassword(s) => self.wifi_password = s,
            Message::WifiConnect => {
                let Some(ssid) = self.wifi_ask.clone() else { return Task::none() };
                if self.wifi_password.is_empty() {
                    return Task::none();
                }
                self.wifi_busy = true;
                let pw = std::mem::take(&mut self.wifi_password);
                return Task::perform(network::run(network::Cmd::Connect { ssid, password: Some(pw) }), Message::WifiDone);
            }
            Message::WifiDone(r) => {
                self.wifi_busy = false;
                match r {
                    Ok(()) => self.wifi_ask = None,
                    Err(e) => self.wifi_error = Some(e),
                }
                return Task::perform(network::details(false), |d| Message::Wifi(Box::new(d)));
            }
            Message::Layouts(l) => self.layouts = l,
            Message::NextLayout => {
                let _ = std::process::Command::new("niri").args(["msg", "action", "switch-layout", "next"]).status();
                return Task::perform(layouts(), Message::Layouts);
            }
            Message::Escape => {
                if self.popup != Popup::None {
                    self.popup = Popup::None;
                } else if self.greetd.is_demo() {
                    std::process::exit(0);
                } else {
                    self.password.clear();
                }
            }
            Message::Tick => {
                if self.popup == Popup::Wifi && !self.wifi_busy {
                    return Task::perform(network::details(false), |d| Message::Wifi(Box::new(d)));
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn from_greetd(&mut self, r: Result<Reply, String>) -> Task<Message> {
        match r {
            Err(e) => {
                self.phase = Phase::Stopped;
                self.error = Some(e);
            }
            Ok(Reply::AuthMessage { auth_message_type: AuthKind::Secret | AuthKind::Visible, auth_message }) => {
                self.phase = Phase::Asking { secret: true };
                // PAM's own words for anything but the password
                let m = auth_message.trim().trim_end_matches(':').to_string();
                self.hint = (!m.eq_ignore_ascii_case("password") && !m.is_empty()).then_some(m);
                if self.queued && !self.password.is_empty() {
                    self.queued = false;
                    self.phase = Phase::Checking;
                    let pw = self.password.clone();
                    return self.send(move |g| g.respond(Some(&pw)));
                }
            }
            // a line to show (the fingerprint reader's): show it and carry on
            Ok(Reply::AuthMessage { auth_message_type: AuthKind::Info, auth_message }) => {
                self.hint = Some(finger_words(&auth_message));
                return self.send(|g| g.respond(None));
            }
            Ok(Reply::AuthMessage { auth_message_type: AuthKind::Error, auth_message }) => {
                self.error = Some(auth_message.trim().to_string());
                return self.send(|g| g.respond(None));
            }
            Ok(Reply::Success) if self.phase == Phase::Launching => {
                sessions::Remembered { user: self.login_name(), session: self.sessions.get(self.session).map(|s| s.id.clone()).unwrap_or_default() }.save();
                // niri quits when this does, and greetd starts the session
                std::process::exit(0);
            }
            Ok(Reply::Success) => {
                let Some(s) = self.sessions.get(self.session).cloned() else {
                    self.phase = Phase::Stopped;
                    self.error = Some("No sessions to start: Tern's isn't installed in /usr/share/wayland-sessions".into());
                    return self.send(|g| g.cancel());
                };
                self.phase = Phase::Launching;
                self.hint = Some(format!("Starting {}…", s.name));
                let cmd = sessions::command(&sessions::shell_of(&self.login_name()), &s.exec);
                let mut env = vec!["XDG_SESSION_TYPE=wayland".to_string(), format!("XDG_SESSION_DESKTOP={}", s.id)];
                if !s.desktops.is_empty() {
                    env.push(format!("XDG_CURRENT_DESKTOP={}", s.desktops));
                }
                return self.send(move |g| g.start_session(&cmd, &env));
            }
            Ok(Reply::Error { error_type, description }) => {
                self.error = Some(if error_type == "auth_error" { "That password isn't right".to_string() } else { description });
                let name = self.login_name();
                let err = self.error.clone();
                let t = self.begin(name, true);
                self.error = err;
                return t;
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            if self.osk_offered { self.osk.subscription(self.osk_up).map(Message::Osk) } else { Subscription::none() },
            iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::Tick),
            iced::event::listen_with(|e, _, _| match e {
                Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => Some(Message::Escape),
                _ => None,
            }),
        ])
    }

    // ---- the screen ----

    fn view(&self) -> Element<'_, Message> {
        let p = pal();
        let background = canvas(Hills).width(Length::Fill).height(Length::Fill);
        let centre = container(self.centre(&p)).center_x(Length::Fill).padding(Padding { top: 150.0, ..Padding::ZERO }).height(Length::Fill);

        // bottom left: the computer, opening its details
        let host_btn = button(row![image(LOGO.clone()).width(28).height(28), text(self.host.clone()).font(self.font).size(14).color(p.dim)].spacing(10).align_y(Alignment::Center))
            .padding([8, 12])
            .on_press_maybe(self.look.device_info.then_some(Message::Popup(Popup::Info)))
            .style(self.open_style(self.popup == Popup::Info, false));
        let left = container(host_btn).align_left(Length::Fill).align_bottom(Length::Fill).padding([20, 22]);

        // bottom right: session, Wi-Fi, keyboard, power
        let session_name = self.sessions.get(self.session).map(|s| s.name.clone()).unwrap_or_else(|| "No sessions".into());
        let wifi_label = match &self.wifi {
            Some(d) if d.wifi.wired => "Wired".to_string(),
            Some(d) => d.wifi.connected.as_ref().map(|(s, _)| s.clone()).unwrap_or_else(|| if d.wifi.enabled { "Not connected".into() } else { "Wi-Fi off".into() }),
            None => "Wi-Fi".into(),
        };
        let layout = self.layouts.as_ref().and_then(|(n, i)| n.get(*i)).map(|s| short_layout(s)).unwrap_or_else(|| "Keyboard".into());
        let many_layouts = self.layouts.as_ref().is_some_and(|(n, _)| n.len() > 1);
        let mut bar = row![].spacing(8);
        if self.osk_offered {
            // the on-screen keyboard, lit while it's up
            bar = bar.push(button(keyboard_icon(if self.osk_up { p.panel } else { p.text })).padding([11, 14]).on_press(Message::ToggleOsk).style({
                let (accent, up, open) = (self.accent, self.osk_up, self.open_style(false, true));
                move |t, st| if up { button::Style { background: Some(accent.into()), border: Border { radius: 9.0.into(), ..Default::default() }, ..Default::default() } } else { open(t, st) }
            }));
        }
        let bar = bar.extend([
            self.bottom_btn(text(format!("{session_name}  ▾")).font(self.font).size(13).into(), Message::Popup(Popup::Session), self.popup == Popup::Session),
            self.bottom_btn(row![wifi_icon(p.text), text(wifi_label).font(self.font).size(13)].spacing(8).align_y(Alignment::Center).into(), Message::Popup(Popup::Wifi), self.popup == Popup::Wifi),
            button(text(layout).font(self.mono).size(13).color(p.text)).padding([11, 14]).on_press_maybe(many_layouts.then_some(Message::NextLayout)).style(self.open_style(false, true)).into(),
            self.bottom_btn(power_icon(p.text), Message::Popup(Popup::Power), self.popup == Popup::Power),
        ]);
        let right = container(bar).align_right(Length::Fill).align_bottom(Length::Fill).padding([22, 28]);

        let mut layers: Vec<Element<'_, Message>> = vec![background.into(), centre.into(), left.into(), right.into()];
        if self.popup != Popup::None {
            // a click outside closes it
            layers.push(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::Popup(self.popup)).into());
            let (panel, at_left) = match self.popup {
                Popup::Info => (self.info_panel(&p), true),
                Popup::Wifi => (self.wifi_panel(&p), false),
                Popup::Session => (self.session_panel(&p), false),
                Popup::Power => (self.power_panel(&p), false),
                Popup::None => unreachable!(),
            };
            let placed = container(panel).align_bottom(Length::Fill).padding(Padding { bottom: 76.0, left: 22.0, right: 28.0, top: 20.0 });
            layers.push(if at_left { placed.align_left(Length::Fill).into() } else { placed.align_right(Length::Fill).into() });
        }
        let screen = stack(layers).width(Length::Fill).height(Length::Fill);
        if self.osk_up {
            // the keyboard along the bottom, everything else above it
            return column![screen, self.osk.view().map(Message::Osk)].into();
        }
        screen.into()
    }

    fn centre(&self, p: &Pal) -> Element<'_, Message> {
        let now = chrono::Local::now();
        let clock = now.format(if self.look.clock_24h { "%H:%M" } else { "%-I:%M" }).to_string();
        let mut col = column![
            text(clock).font(Font { weight: iced::font::Weight::Light, ..self.mono }).size(120).color(self.accent),
            text(now.format("%A %-d %B").to_string()).font(self.font).size(22).color(p.dim),
            Space::new().height(66),
        ]
        .spacing(6)
        .align_x(Alignment::Center);

        if self.typing_name {
            col = col
                .push(avatar(None, "?", 96.0, self.accent, p))
                .push(text("Who's logging in?").font(self.font).size(18).color(p.text))
                .push(field(text_input("User name", &self.name).id(NAME_ID).on_input(Message::Name).on_submit(Message::NameDone).font(self.font).size(15), self.accent, p, None));
        } else if let Some(i) = self.chosen {
            let u = &self.users[i];
            let can_type = !matches!(self.phase, Phase::Checking | Phase::Launching);
            let mut input = text_input("Type your password", &self.password).id(PW_ID).secure(true).font(self.font).size(15);
            if can_type {
                input = input.on_input(Message::Password).on_submit(Message::Submit);
            }
            let go = button(container(arrow_icon(p.panel)).center(36)).padding(0).on_press_maybe((!self.password.is_empty() && can_type).then_some(Message::Submit)).style({
                let accent = self.accent;
                move |_, _| button::Style { background: Some(accent.into()), border: Border { radius: 9.0.into(), ..Default::default() }, ..Default::default() }
            });
            col = col
                .push(avatar(self.avatars[i].clone(), &u.initials(), 96.0, self.accent, p))
                .push(text(u.display().to_string()).font(Font { weight: iced::font::Weight::Medium, ..self.font }).size(18).color(p.text))
                .push(field(input, if self.error.is_some() { p.error } else { self.accent }, p, Some(go.into())));
        }
        // under the field: what's happening, or what went wrong
        let (line, colour) = match (&self.error, &self.phase) {
            (Some(e), _) => (e.clone(), p.error),
            (None, Phase::Checking) => ("Checking…".to_string(), self.accent),
            (None, _) if self.hint.is_some() => (self.hint.clone().unwrap_or_default(), p.dim),
            (None, Phase::Starting) => ("Getting ready…".into(), p.dim),
            (None, _) => ("Touch the fingerprint reader, or type your password".into(), p.dim),
        };
        col = col.push(text(line).font(self.font).size(13).color(colour));

        // the others
        let mut others = row![].spacing(10);
        for (i, u) in self.users.iter().enumerate() {
            if Some(i) == self.chosen && !self.typing_name {
                continue;
            }
            let first = u.display().split_whitespace().next().unwrap_or(&u.name).to_string();
            others = others.push(
                button(row![avatar(self.avatars[i].clone(), &u.initials(), 22.0, p.line, p), text(first).font(self.font).size(13).color(p.dim)].spacing(8).align_y(Alignment::Center))
                    .padding([10, 14])
                    .on_press(Message::Pick(i))
                    .style(pill(p)),
            );
        }
        if !self.typing_name {
            others = others.push(button(text("Someone else…").font(self.font).size(13).color(p.dim)).padding([13, 14]).on_press(Message::SomeoneElse).style(pill(p)));
        }
        col.push(Space::new().height(20)).push(others).into()
    }

    fn bottom_btn<'a>(&self, content: Element<'a, Message>, m: Message, open: bool) -> Element<'a, Message> {
        button(content).padding([11, 14]).on_press(m).style(self.open_style(open, true)).into()
    }

    fn open_style(&self, open: bool, framed: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + use<> {
        let p = pal();
        let accent = self.accent;
        move |_, st| {
            let hover = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(if open || hover { p.sidebar } else if framed { p.sidebar } else { Color::TRANSPARENT }.into()),
                text_color: p.text,
                border: Border {
                    color: if open { accent } else if framed || hover { p.line } else { Color::TRANSPARENT },
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            }
        }
    }

    fn panel<'a>(&self, width: f32, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        let p = pal();
        // clicks inside don't reach the close-on-click layer behind
        mouse_area(
            container(content).width(width).padding(16).style(move |_| container::Style {
                background: Some(p.sidebar.into()),
                border: Border { color: p.line, width: 1.0, radius: 14.0.into() },
                ..Default::default()
            }),
        )
        .on_press(Message::Tick)
        .into()
    }

    fn heading<'a>(&self, t: &'a str, p: &Pal) -> Element<'a, Message> {
        text(t).font(self.mono).size(11).color(p.dim).into()
    }

    fn info_panel(&self, p: &Pal) -> Element<'_, Message> {
        let Some(info) = &self.info else {
            return self.panel(420.0, text("Reading this computer's details…").font(self.font).size(13).color(p.dim));
        };
        let mut col = column![row![
            image(LOGO.clone()).width(40).height(40),
            column![
                text(info.host.clone()).font(Font { weight: iced::font::Weight::Medium, ..self.font }).size(16).color(p.text),
                text(if info.model.is_empty() { "Computer".to_string() } else { info.model.clone() }).font(self.font).size(12).color(p.dim)
            ]
            .spacing(2)
        ]
        .spacing(12)
        .align_y(Alignment::Center)]
        .spacing(12);
        if self.show_qr {
            if let Some(q) = &self.qr {
                col = col.push(container(qr_code(q).cell_size(4)).center_x(Length::Fill).padding(8));
                col = col.push(text("Scan to copy these details to your phone").font(self.font).size(12).color(p.dim));
            }
        } else {
            for (title, rows) in &info.groups {
                let mut card = column![];
                for r in rows {
                    card = card.push(
                        row![
                            text(r.key.clone()).font(self.font).size(13).color(p.soft).width(Length::Fill),
                            text(r.value.clone()).font(self.mono).size(12).color(if r.warn { p.warn } else { p.text })
                        ]
                        .spacing(16)
                        .padding([5, 0]),
                    );
                }
                col = col.push(column![self.heading(title, p), container(card).padding([4, 12]).style(move |_| card_style())].spacing(6));
            }
        }
        if self.qr.is_some() {
            col = col.push(
                button(container(text(if self.show_qr { "Show details" } else { "Show QR code" }).font(self.font).size(13).color(p.text)).center_x(Length::Fill))
                    .padding(11)
                    .width(Length::Fill)
                    .on_press(Message::ShowQr(!self.show_qr))
                    .style(self.open_style(false, true)),
            );
        }
        self.panel(420.0, col)
    }

    fn wifi_panel(&self, p: &Pal) -> Element<'_, Message> {
        let mut col = column![row![self.heading("WI-FI", p), Space::new().width(Length::Fill), text("Shared with everyone on this computer").font(self.font).size(12).color(p.dim)].align_y(Alignment::Center)].spacing(4);
        match &self.wifi {
            None => col = col.push(text("Looking for networks…").font(self.font).size(13).color(p.dim)),
            Some(d) if !d.wifi.enabled => col = col.push(text("Wi-Fi is off").font(self.font).size(13).color(p.dim)),
            Some(d) if d.networks.is_empty() => col = col.push(text("No networks found yet").font(self.font).size(13).color(p.dim)),
            Some(d) => {
                for n in d.networks.iter().take(8) {
                    let note = if n.in_use {
                        "Connected"
                    } else if n.saved {
                        "Saved"
                    } else if n.secure {
                        "Password"
                    } else {
                        "Open"
                    };
                    let asking = self.wifi_ask.as_deref() == Some(&n.ssid);
                    let accent = self.accent;
                    let line = button(
                        row![
                            bars(n.signal, if n.in_use { accent } else { p.text }, p.line),
                            text(n.ssid.clone()).font(self.font).size(14).color(p.text).width(Length::Fill),
                            text(note).font(self.font).size(12).color(if n.in_use { accent } else { p.dim })
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .padding([12, 10])
                    .width(Length::Fill)
                    .on_press_maybe((!self.wifi_busy).then(|| Message::WifiPick(n.ssid.clone())))
                    .style(move |_, st| button::Style {
                        background: Some(if asking || matches!(st, button::Status::Hovered) { pal().surface } else { Color::TRANSPARENT }.into()),
                        border: Border { radius: 10.0.into(), ..Default::default() },
                        ..Default::default()
                    });
                    col = col.push(line);
                    if asking {
                        let input = text_input("Network password", &self.wifi_password).id(WIFI_PW_ID).secure(true).on_input(Message::WifiPassword).on_submit(Message::WifiConnect).font(self.font).size(14).padding([10, 12]).style(input_style(accent));
                        let connect = button(text(if self.wifi_busy { "Connecting…" } else { "Connect" }).font(self.font).size(13).color(p.panel))
                            .padding([11, 14])
                            .on_press_maybe((!self.wifi_busy && !self.wifi_password.is_empty()).then_some(Message::WifiConnect))
                            .style(move |_, _| button::Style { background: Some(accent.into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() });
                        col = col.push(row![input, connect].spacing(8).padding(Padding { left: 10.0, right: 10.0, bottom: 10.0, top: 0.0 }));
                    }
                }
            }
        }
        if self.wifi_busy && self.wifi_ask.is_none() {
            col = col.push(text("Connecting…").font(self.font).size(13).color(self.accent));
        }
        if let Some(e) = &self.wifi_error {
            col = col.push(text(e.clone()).font(self.font).size(13).color(p.error));
        }
        self.panel(380.0, col)
    }

    fn session_panel(&self, p: &Pal) -> Element<'_, Message> {
        let mut col = column![self.heading("SESSION", p)].spacing(4);
        for (i, s) in self.sessions.iter().enumerate() {
            col = col.push(self.menu_row(&s.name, i == self.session, Message::Session(i), p));
        }
        self.panel(260.0, col)
    }

    fn power_panel(&self, p: &Pal) -> Element<'_, Message> {
        self.panel(220.0, column![self.menu_row("Sleep", false, Message::Power("suspend"), p), self.menu_row("Restart", false, Message::Power("reboot"), p), self.menu_row("Shut down", false, Message::Power("poweroff"), p)].spacing(4))
    }

    fn menu_row(&self, label: &str, chosen: bool, m: Message, p: &Pal) -> Element<'_, Message> {
        let accent = self.accent;
        button(row![text(label.to_string()).font(self.font).size(14).color(p.text).width(Length::Fill), text(if chosen { "●" } else { "" }).size(10).color(accent)].align_y(Alignment::Center))
            .padding([12, 10])
            .width(Length::Fill)
            .on_press(m)
            .style(move |_, st| button::Style {
                background: Some(if matches!(st, button::Status::Hovered) { pal().surface } else { Color::TRANSPARENT }.into()),
                border: Border { radius: 10.0.into(), ..Default::default() },
                ..Default::default()
            })
            .into()
    }
}

fn card_style() -> container::Style {
    let p = pal();
    container::Style { background: Some(p.card.into()), border: Border { color: p.surface2, width: 1.0, radius: 10.0.into() }, ..Default::default() }
}

fn pill(p: &Pal) -> impl Fn(&iced::Theme, button::Status) -> button::Style + use<> {
    let (bg, hover, line) = (p.card, p.surface, p.line);
    move |_, st| button::Style {
        background: Some(if matches!(st, button::Status::Hovered) { hover } else { bg }.into()),
        border: Border { color: line, width: 1.0, radius: 22.0.into() },
        ..Default::default()
    }
}

fn input_style(accent: Color) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, _| {
        let p = pal();
        text_input::Style { background: p.panel.into(), border: Border { color: accent, width: 1.0, radius: 8.0.into() }, icon: p.dim, placeholder: p.dim, value: p.text, selection: alpha(accent, 0.35) }
    }
}

/// The password (or name) field: 340 wide, with a button at its end.
fn field<'a>(input: text_input::TextInput<'a, Message>, edge: Color, p: &Pal, end: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let p_text = p.text;
    let p_dim = p.dim;
    let input = input.padding([12, 0]).style(move |_, _| text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: p_dim,
        placeholder: p_dim,
        value: p_text,
        selection: alpha(edge, 0.35),
    });
    let mut r = row![input].spacing(8).align_y(Alignment::Center);
    if let Some(e) = end {
        r = r.push(e);
    }
    let surface = p.surface;
    container(r)
        .width(340)
        .height(48)
        .padding(Padding { left: 16.0, right: 6.0, top: 0.0, bottom: 0.0 })
        .align_y(Alignment::Center)
        .style(move |_| container::Style { background: Some(surface.into()), border: Border { color: edge, width: 1.0, radius: 12.0.into() }, ..Default::default() })
        .into()
}

/// A photo in a circle, else initials.
fn avatar<'a>(photo: Option<image::Handle>, initials: &str, size: f32, edge: Color, p: &Pal) -> Element<'a, Message> {
    let ring = if size > 40.0 { 2.0 } else { 0.0 };
    let inner: Element<'a, Message> = match photo {
        Some(h) => image(h).width(size - ring * 2.0).height(size - ring * 2.0).border_radius((size - ring * 2.0) / 2.0).content_fit(iced::ContentFit::Cover).into(),
        None => text(initials.to_string()).size(size * 0.36).color(p.text).into(),
    };
    let bg = p.surface2;
    container(inner)
        .center(size)
        .style(move |_| container::Style { background: Some(bg.into()), border: Border { color: edge, width: ring, radius: (size / 2.0).into() }, ..Default::default() })
        .into()
}

/// Three bars, lit by signal strength.
fn bars<'a>(signal: u8, lit: Color, off: Color) -> Element<'a, Message> {
    let level = match signal {
        0..35 => 1,
        35..65 => 2,
        _ => 3,
    };
    let bar = move |k: u8, h: f32| container(Space::new()).width(4).height(h).style(move |_| container::Style { background: Some(if level >= k { lit } else { off }.into()), border: Border { radius: 1.0.into(), ..Default::default() }, ..Default::default() });
    row![bar(1, 5.0), bar(2, 9.0), bar(3, 13.0)].spacing(2).align_y(Alignment::End).into()
}

fn svg_icon<'a>(path: &'static str, colour: Color) -> Element<'a, Message> {
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#);
    iced::widget::svg(iced::widget::svg::Handle::from_memory(svg.into_bytes())).width(17).height(17).style(move |_, _| iced::widget::svg::Style { color: Some(colour) }).into()
}

fn wifi_icon<'a>(c: Color) -> Element<'a, Message> {
    svg_icon(r#"<path d="M2 8.5a15 15 0 0 1 20 0M5 12a10 10 0 0 1 14 0M8.5 15.5a5 5 0 0 1 7 0"/><circle cx="12" cy="19" r="1" fill="white"/>"#, c)
}
fn power_icon<'a>(c: Color) -> Element<'a, Message> {
    svg_icon(r#"<path d="M12 3v9"/><path d="M6.3 7.3a8 8 0 1 0 11.4 0"/>"#, c)
}
fn keyboard_icon<'a>(c: Color) -> Element<'a, Message> {
    svg_icon(r#"<rect width="20" height="14" x="2" y="5" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M8 12h.01M12 12h.01M16 12h.01M7 15h10"/>"#, c)
}
fn arrow_icon<'a>(c: Color) -> Element<'a, Message> {
    svg_icon(r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#, c)
}

/// "English (US)" → "US"; others as niri names them, shortened.
fn short_layout(name: &str) -> String {
    if let (Some(a), Some(b)) = (name.find('('), name.find(')')) {
        if b > a + 1 && b - a <= 8 {
            return name[a + 1..b].to_string();
        }
    }
    name.chars().take(14).collect()
}

/// niri's keyboard layouts and the one in use.
async fn layouts() -> Option<(Vec<String>, usize)> {
    let out = tokio::process::Command::new("niri").args(["msg", "-j", "keyboard-layouts"]).output().await.ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let names: Vec<String> = v["names"].as_array()?.iter().filter_map(|n| n.as_str().map(str::to_string)).collect();
    Some((names, v["current_idx"].as_u64().unwrap_or(0) as usize))
}

/// pam_fprintd's words, in Tern's.
fn finger_words(m: &str) -> String {
    let l = m.to_lowercase();
    if l.contains("place") || l.contains("swipe") || l.contains("touch") {
        "Touch the fingerprint reader, or wait to type your password".into()
    } else if l.contains("failed to match") || l.contains("no match") {
        "That finger didn't match: try again".into()
    } else {
        m.trim().to_string()
    }
}

/// The background: two quiet hills and a moon, in the panel's colours.
struct Hills;

impl<Message> canvas::Program<Message> for Hills {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let p = pal();
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        f.fill_rectangle(Point::ORIGIN, bounds.size(), p.panel);
        f.fill(&canvas::Path::circle(Point::new(w * 0.75, h * 0.68), h * 0.17), p.card);
        let hill = |top: f32, dip: f32, colour: Color, f: &mut canvas::Frame| {
            let path = canvas::Path::new(|b| {
                b.move_to(Point::new(0.0, h * top));
                b.bezier_curve_to(Point::new(w * 0.17, h * (top - dip)), Point::new(w * 0.3, h * (top + dip)), Point::new(w * 0.5, h * top));
                b.bezier_curve_to(Point::new(w * 0.7, h * (top - dip)), Point::new(w * 0.85, h * (top - dip / 2.0)), Point::new(w, h * (top - 0.01)));
                b.line_to(Point::new(w, h));
                b.line_to(Point::new(0.0, h));
                b.close();
            });
            f.fill(&path, colour);
        };
        hill(0.71, 0.045, p.sidebar, &mut f);
        hill(0.8, 0.035, Color::from_rgb8(0x0b, 0x0f, 0x15), &mut f);
        vec![f.into_geometry()]
    }
}

fn main() -> Result<(), iced_layershell::Error> {
    let demo = std::env::args().any(|a| a == "--demo");
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!("tern-greeter          the login screen, as greetd runs it\ntern-greeter --demo   try it in your session (any password but \"wrong\"; Esc quits)");
        return Ok(());
    }
    // your Tern look as greeter.toml, for `tern greeter install` to put in /etc/tern (the
    // greeter can't read your home folder)
    if std::env::args().any(|a| a == "--look") {
        let c = config::Config::load();
        println!("# Tern's login screen: its look, from your Tern settings (tern greeter install).");
        println!("accent = \"#{:06x}\"", c.accent_rgb());
        println!("clock_24h = {}", !c.time_format().contains("%p"));
        println!("font = {:?}", c.font);
        println!("mono_font = {:?}", c.mono_font);
        println!("# false hides the computer's details behind the Tern logo");
        println!("device_info = true");
        return Ok(());
    }
    // the same details as behind the logo, for a terminal
    if std::env::args().any(|a| a == "--info") {
        print!("{}", info::gather().text());
        return Ok(());
    }
    let greetd = match Greetd::connect(demo) {
        Ok(g) => Arc::new(g),
        Err(e) => {
            eprintln!("tern-greeter: {e} (try --demo)");
            std::process::exit(1);
        }
    };
    iced_layershell::application(move || Greeter::new(greetd.clone()), "tern-greeter", Greeter::update, Greeter::view)
        .subscription(Greeter::subscription)
        .style(|_: &Greeter, _: &iced::Theme| iced::theme::Style { background_color: pal().panel, text_color: pal().text })
        .settings(Settings {
            layer_settings: LayerShellSettings {
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Overlay,
                exclusive_zone: -1,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                size: Some((0, 0)),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}
