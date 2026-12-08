//! Tern Settings: wallpaper and lock screen, UniBar, windows, shortcuts, default apps, and credits.
//!
//! `tern-settings [system|displays|wallpaper|unibar|windows|overview|notifications|power|time|users|privacy|shortcuts|apps|about]` opens on that page.
//! `tern-settings --apply-niri` rewrites the Tern session's niri files from the saved choices.
//! `tern-settings --privacy-prompts on|off` picks Tern's (or GTK's) prompt for apps' permission questions.

#[allow(dead_code)]
#[path = "../../tern-shell/src/config.rs"]
mod config;
#[allow(dead_code)]
#[path = "../../tern-shell/src/fonts.rs"]
mod fonts;
#[allow(dead_code)]
#[path = "../../tern-shell/src/hw.rs"]
mod hw;
#[allow(dead_code)]
#[path = "../../tern-shell/src/icons.rs"]
mod icons;

mod apps;
mod credits;
mod keys;
mod look;
mod niri;
mod overview;
mod firewall;
mod input;
mod privacy;
mod portal;
mod displays;
mod system;
mod notifications;
mod term;
mod users;
mod timeweather;
mod powerpage;
mod rules;
mod ui;
mod unibar;
mod wall;

use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};

/// Tern's logo: a tern in flight in a red-ringed circle (assets/logo).
/// Made once: a new handle each frame is a new image to iced, decoded and uploaded again, and
/// the logo flickers while that happens.
pub(crate) static LOGO: std::sync::LazyLock<iced::widget::image::Handle> =
    std::sync::LazyLock::new(|| iced::widget::image::Handle::from_bytes(&include_bytes!("../../../assets/logo/tern-256.png")[..]));
use iced::{Alignment, Border, Color, Element, Length, Subscription, Task};

use ui::El;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The summary Tern Settings opens on (the sidebar's title, not one of the list).
    System,
    Displays,
    Input,
    Wallpaper,
    UniBar,
    Windows,
    Overview,
    Notifications,
    Power,
    TimeWeather,
    Users,
    Privacy,
    Shortcuts,
    Apps,
    About,
}

impl Page {
    const ALL: [Page; 14] = [Page::Displays, Page::Input, Page::Wallpaper, Page::UniBar, Page::Windows, Page::Overview, Page::Notifications, Page::Power, Page::TimeWeather, Page::Users, Page::Privacy, Page::Shortcuts, Page::Apps, Page::About];

    fn name(self) -> &'static str {
        match self {
            Page::System => "System",
            Page::Displays => "Displays",
            Page::Input => "Keyboard & mouse",
            Page::Wallpaper => "Wallpaper",
            Page::UniBar => "UniBar",
            Page::Windows => "Windows",
            Page::Overview => "Overview",
            Page::Notifications => "Notifications",
            Page::Power => "Power",
            Page::TimeWeather => "Time & weather",
            Page::Users => "Users",
            Page::Privacy => "Privacy",
            Page::Shortcuts => "Shortcuts",
            Page::Apps => "Default apps",
            Page::About => "About",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Page::System => "This computer at a glance",
            Page::Displays => "Arrangement, resolution, refresh rate and scale",
            Page::Input => "Keyboard layout and repeat, the mouse and the touchpad",
            Page::Wallpaper => "The desktop and lock screen backgrounds",
            Page::UniBar => "The bar, its items, look and search",
            Page::Windows => "Borders, gaps, shadows and app rules",
            Page::Overview => "The Super+Tab window overview",
            Page::Notifications => "Toasts, do not disturb, and the volume and brightness level",
            Page::Power => "Idle, sleep, battery and power profiles",
            Page::TimeWeather => "Timezone, location and the weather",
            Page::Users => "Your account, fingerprints and other users",
            Page::Privacy => "What apps may use, and the firewall",
            Page::Shortcuts => "Key bindings for the Tern session",
            Page::Apps => "Which apps open your links and files",
            Page::About => "Tern and the work it's built on",
        }
    }

    /// The blurb cut down to one line for the sidebar (it is about 26 characters wide).
    fn short(self) -> &'static str {
        match self {
            Page::System => "This computer at a glance",
            Page::Displays => "Layout, resolution, scale",
            Page::Input => "Keyboard, mouse, touchpad",
            Page::Wallpaper => "Desktop and lock screen",
            Page::UniBar => "Bar items, look and search",
            Page::Windows => "Borders, gaps, app rules",
            Page::Overview => "The Super+Tab overview",
            Page::Notifications => "Toasts and do not disturb",
            Page::Power => "Idle, sleep and battery",
            Page::TimeWeather => "Timezone and weather",
            Page::Users => "Accounts and fingerprints",
            Page::Privacy => "App permissions, firewall",
            Page::Shortcuts => "Key bindings for Tern",
            Page::Apps => "Apps for links and files",
            Page::About => "Tern and its credits",
        }
    }

    fn from_arg(s: &str) -> Option<Page> {
        match s.to_lowercase().as_str() {
            "system" | "home" | "summary" => Some(Page::System),
            "displays" | "display" | "monitors" | "screens" => Some(Page::Displays),
            "input" | "keyboard" | "mouse" | "touchpad" | "trackpad" => Some(Page::Input),
            "wallpaper" | "background" | "lock" => Some(Page::Wallpaper),
            "unibar" | "bar" => Some(Page::UniBar),
            "windows" | "appearance" | "niri" | "look" => Some(Page::Windows),
            "overview" | "switcher" => Some(Page::Overview),
            "notifications" | "notification" | "osd" | "dnd" => Some(Page::Notifications),
            "power" | "battery" | "idle" | "sleep" => Some(Page::Power),
            "time" | "timezone" | "location" | "weather" => Some(Page::TimeWeather),
            "users" | "user" | "account" | "fingerprint" => Some(Page::Users),
            "privacy" | "permissions" | "firewall" => Some(Page::Privacy),
            "shortcuts" | "keys" | "keybindings" | "bindings" | "binds" => Some(Page::Shortcuts),
            "apps" | "default-apps" | "defaults" => Some(Page::Apps),
            "about" | "credits" => Some(Page::About),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Page(Page),
    SystemInfo(system::Info),
    Displays(displays::Msg),
    Wall(wall::Msg),
    Bar(unibar::Msg),
    Look(look::Msg),
    Input(input::Msg),
    Overview(overview::Msg),
    Notifications(notifications::Msg),
    Power(powerpage::Msg),
    TimeWeather(timeweather::Msg),
    Users(users::Msg),
    Privacy(privacy::Msg),
    Keys(keys::Msg),
    AppsLoaded(Box<apps::Apps>),
    SetApp(&'static str, apps::App),
    SetPortal(String),
    AppSet(Result<String, String>),
    ShowCrates(bool),
    Open(String),
    /// UniBar's settings file may have changed elsewhere.
    Tick,
    /// Look for a request from another `tern-settings` to open an app's rule.
    CheckRequest,
    Noop,
}

struct Settings {
    page: Page,
    wall: wall::Wall,
    bar: unibar::UniBar,
    windows: look::Windows,
    input: input::InputPage,
    keys: keys::Keys,
    power: powerpage::PowerPage,
    timeweather: timeweather::TimeWeather,
    users: users::Users,
    privacy: privacy::Privacy,
    system: Option<system::Info>,
    displays: displays::Displays,
    apps: Option<apps::Apps>,
    apps_status: Option<Result<String, String>>,
    overview_status: Option<Result<String, String>>,
    /// The Overview page's side panel list: the card being dragged, and the one whose settings are open.
    overview: overview::State,
    show_crates: bool,
    bar_modified: Option<std::time::SystemTime>,
}

fn bar_modified() -> Option<std::time::SystemTime> {
    std::fs::metadata(config::path()).and_then(|m| m.modified()).ok()
}

fn load_system() -> Task<Message> {
    Task::perform(async { tokio::task::spawn_blocking(system::read).await.unwrap_or_default() }, Message::SystemInfo)
}

fn load_apps() -> Task<Message> {
    Task::perform(async { tokio::task::spawn_blocking(apps::load).await.unwrap_or_default() }, |a| Message::AppsLoaded(Box::new(a)))
}

impl Settings {
    /// Open on an app's window rule: the Windows page, the rule open, scrolled down to it.
    fn open_rule(&mut self, app_id: &str) -> Task<Message> {
        self.page = Page::Windows;
        self.windows.rules.open_for(app_id);
        // the rules are the page's last section
        iced::widget::operation::snap_to_end(CONTENT_ID)
    }

    fn new(page: Page, rule: Option<String>) -> (Settings, Task<Message>) {
        let (wall, wall_task) = wall::Wall::new();
        let (timeweather, tw_task) = timeweather::TimeWeather::new();
        let (users, users_task) = users::Users::new();
        let (displays, displays_task) = displays::Displays::new();
        let mut s = Settings { page, wall, bar: unibar::UniBar::new(), windows: look::Windows::new(), input: input::InputPage::new(), keys: keys::Keys::new(), power: powerpage::PowerPage::new(), timeweather, users, privacy: privacy::Privacy::new(), system: None, displays, apps: None, apps_status: None, overview_status: None, overview: overview::State::default(), show_crates: false, bar_modified: bar_modified() };
        let rule = rule.map(|r| s.open_rule(&r)).unwrap_or_else(Task::none);
        let privacy = s.privacy.refresh();
        (s, Task::batch([wall_task, tw_task, users_task, displays_task, load_apps(), load_system(), rule, privacy]))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SystemInfo(i) => self.system = Some(i),
            Message::Displays(m) => return self.displays.update(m),
            Message::Page(p) => {
                self.page = p;
                if p == Page::Windows {
                    // the open windows may have changed
                    self.windows.rules.refresh_choices();
                }
                if p != Page::Shortcuts {
                    self.keys.update(keys::Msg::Cancel);
                }
                if p == Page::System {
                    // memory, battery and uptime move on: read them again
                    return load_system();
                }
                if p == Page::Displays {
                    return self.displays.refresh();
                }
                if p == Page::Privacy {
                    return self.privacy.refresh();
                }
            }
            Message::Look(m) => self.windows.update(m),
            Message::Input(m) => self.input.update(m),
            Message::Notifications(m) => {
                if notifications::update(&mut self.bar.cfg, m) {
                    self.bar.cfg.save();
                    self.bar_modified = bar_modified();
                }
            }
            Message::Power(m) => self.power.update(m),
            Message::TimeWeather(m) => return self.timeweather.update(m),
            Message::Users(m) => return self.users.update(m),
            Message::Privacy(m) => return self.privacy.update(m),
            Message::Overview(m) => {
                let binds = (self.bar.cfg.overview_on_super, self.bar.cfg.switcher_super_q);
                if overview::update(&mut self.bar.cfg, &mut self.overview, m) {
                    self.bar.cfg.save();
                    self.bar_modified = bar_modified();
                    let now = (self.bar.cfg.overview_on_super, self.bar.cfg.switcher_super_q);
                    if now.1 != binds.1 || (now.0 != binds.0 && niri::release_binds()) {
                        self.overview_status = Some(overview::rebind().map(|_| String::new()));
                    }
                }
            }
            Message::Keys(m) => self.keys.update(m),
            Message::Wall(m) => return self.wall.update(m),
            Message::Bar(m) => {
                self.bar.update(m);
                self.bar_modified = bar_modified();
            }
            Message::AppsLoaded(a) => self.apps = Some(*a),
            Message::SetApp(kind, app) => {
                if let Some(a) = &mut self.apps {
                    a.current.insert(kind, Some(app.clone()));
                }
                let name = app.name.clone();
                return Task::perform(
                    async move { tokio::task::spawn_blocking(move || apps::set(kind, &app).map(|_| format!("{name} is the default now"))).await.unwrap_or_else(|e| Err(e.to_string())) },
                    Message::AppSet,
                );
            }
            Message::SetPortal(p) => {
                let name = p.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || apps::set_portal(&p).map(|_| format!("File dialogs now come from {name}: apps opened from now on use it")))
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::AppSet,
                );
            }
            Message::AppSet(r) => {
                self.apps_status = Some(r);
                return load_apps();
            }
            Message::ShowCrates(b) => self.show_crates = b,
            Message::Open(url) => {
                let _ = std::process::Command::new("xdg-open").arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            }
            Message::CheckRequest => {
                // another `tern-settings windows --rule APP` while this one is open
                if let Ok(app) = std::fs::read_to_string(request_path()) {
                    let _ = std::fs::remove_file(request_path());
                    let app = app.trim();
                    if !app.is_empty() {
                        return self.open_rule(app);
                    }
                }
            }
            Message::Tick => {
                self.timeweather.tick();
                let users = self.users.tick();
                let slide = Task::batch([self.wall.tick(), users]);
                let m = bar_modified();
                if m != self.bar_modified && !self.bar.dragging() {
                    self.bar_modified = m;
                    self.bar.reload();
                    ui::apply(&self.bar.cfg);
                }
                // apps may ask while the page is open
                if self.page == Page::Privacy {
                    return Task::batch([slide, self.privacy.reload()]);
                }
                return slide;
            }
            Message::Noop => {}
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let tick = Subscription::batch([
            iced::time::every(std::time::Duration::from_secs(2)).map(|_| Message::Tick),
            iced::time::every(std::time::Duration::from_millis(300)).map(|_| Message::CheckRequest),
        ]);
        // the Displays page's "keep these settings?" countdown
        let tick = if self.displays.confirming() {
            Subscription::batch([tick, iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::Displays(displays::Msg::Tick))])
        } else {
            tick
        };
        if !self.keys.capturing() {
            return tick;
        }
        // catching the keys for a shortcut
        let keys = iced::keyboard::listen().filter_map(|e| match e {
            iced::keyboard::Event::KeyPressed { key, modifiers, repeat: false, .. } => Some(Message::Keys(keys::Msg::Pressed(key, modifiers))),
            _ => None,
        });
        Subscription::batch([tick, keys])
    }

    fn sidebar(&self) -> El {
        // the title is its own item: the System summary, where Tern Settings opens
        let home = self.page == Page::System;
        let title = button(
            row![
                iced::widget::image(LOGO.clone()).width(40).height(40),
                column![text("Tern").size(22).font(ui::mono()).color(ui::accent()), text("Settings · System").size(ui::SIZE - 1.0).color(if home { ui::TEXT } else { ui::DIM })].spacing(1),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 10])
        .on_press(Message::Page(Page::System))
        .style(move |_, st| button::Style {
            background: Some(
                if home {
                    Color { a: 0.14, ..ui::accent() }
                } else if matches!(st, button::Status::Hovered) {
                    ui::SURFACE
                } else {
                    Color::TRANSPARENT
                }
                .into(),
            ),
            border: Border { color: if home { Color { a: 0.5, ..ui::accent() } } else { ui::LINE }, width: 1.0, radius: 12.0.into() },
            ..Default::default()
        });
        let mut list = column![container(title).padding(iced::Padding { top: 0.0, right: 0.0, bottom: 14.0, left: 0.0 })].spacing(4);
        for p in Page::ALL {
            let chosen = self.page == p;
            list = list.push(
                button(column![text(p.name()).color(if chosen { ui::TEXT } else { ui::DIM }), text(p.short()).size(ui::SIZE - 2.0).color(ui::DIM).wrapping(iced::widget::text::Wrapping::None)].spacing(2).clip(true))
                    .width(Length::Fill)
                    .padding([9, 12])
                    .on_press(Message::Page(p))
                    .style(move |_, st| button::Style {
                        background: Some(
                            if chosen {
                                Color { a: 0.14, ..ui::accent() }
                            } else if matches!(st, button::Status::Hovered) {
                                ui::SURFACE
                            } else {
                                Color::TRANSPARENT
                            }
                            .into(),
                        ),
                        border: Border { color: if chosen { Color { a: 0.5, ..ui::accent() } } else { Color::TRANSPARENT }, width: 1.0, radius: 8.0.into() },
                        ..Default::default()
                    }),
            );
        }
        container(list)
            .width(230)
            .height(Length::Fill)
            .padding(16)
            .style(|_| container::Style { background: Some(ui::SIDEBAR.into()), border: Border { color: ui::LINE, width: 0.0, radius: 0.0.into() }, ..Default::default() })
            .into()
    }

    fn view_apps(&self) -> El {
        let Some(a) = &self.apps else { return text("Looking for installed apps…").color(ui::DIM).into() };
        let mut rows = column![];
        for (i, k) in apps::KINDS.iter().enumerate() {
            if i > 0 {
                rows = rows.push(ui::divider());
            }
            let opts = a.options.get(k.key).cloned().unwrap_or_default();
            let current = a.current.get(k.key).cloned().flatten();
            let key = k.key;
            let control: El = if opts.is_empty() {
                text("None installed").color(ui::DIM).into()
            } else {
                ui::pick(opts, current, move |app| Message::SetApp(key, app), 260.0, ui::font())
            };
            rows = rows.push(ui::row_with(k.title, k.hint, control));
        }
        let mut body = column![ui::section("OPEN WITH"), ui::card(rows)].spacing(12);
        if !a.portals.is_empty() {
            let hint = if a.portal_set {
                "Open and save dialogs in apps. Applies to every niri session, DMS too"
            } else {
                "Open and save dialogs in apps (the system default for now). Applies to every niri session, DMS too"
            };
            let names: Vec<(&str, bool, Message)> = a
                .portals
                .iter()
                .map(|p| {
                    let label = match p.as_str() {
                        "cosmic" => "COSMIC",
                        "gnome" => "GNOME",
                        "gtk" => "GTK",
                        "kde" => "KDE",
                        other => other,
                    };
                    (label, *p == a.portal, Message::SetPortal(p.clone()))
                })
                .collect();
            body = body.push(ui::section("FILE DIALOGS")).push(ui::card(ui::choice("File dialogs", hint, names)));
        }
        match &self.apps_status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::DIM)),
            Some(Err(e)) => body = body.push(text(format!("Couldn't change it: {e}")).color(ui::ERROR)),
            None => {}
        }
        body.push(
            text("Defaults are saved in ~/.config/mimeapps.list, which every desktop shares. The terminal is saved in ~/.config/xdg-terminals.list.")
                .size(ui::SIZE - 2.0)
                .color(ui::DIM),
        )
        .into()
    }

    fn view_about(&self) -> El {
        let link = |label: String, url: &'static str| -> El {
            button(text(label).size(ui::SIZE - 1.0).color(ui::accent()))
                .padding(0)
                .on_press(Message::Open(url.to_string()))
                .style(|_, st| button::Style {
                    background: None,
                    text_color: if matches!(st, button::Status::Hovered) { ui::TEXT } else { ui::accent() },
                    ..Default::default()
                })
                .into()
        };
        let mut body = column![
            ui::card(
                row![
                    iced::widget::image(LOGO.clone()).width(112).height(112),
                    column![
                        text("Tern").size(28).font(ui::mono()).color(ui::accent()),
                        text("A small Wayland desktop: UniBar, its search and menus, a lock screen, wallpapers and these settings, on niri for now.").color(ui::TEXT),
                        text(format!("tern-settings {}", env!("CARGO_PKG_VERSION"))).font(ui::mono()).size(ui::SIZE - 1.0).color(ui::DIM),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                ]
                .spacing(20)
                .align_y(Alignment::Center)
                .padding([16, 0])
            ),
            text("Tern is put together from other people's work. Thank you to everyone behind these projects.").color(ui::DIM),
        ]
        .spacing(12);
        for (heading, credits) in credits::GROUPS {
            let mut rows = column![];
            for (i, c) in credits.iter().enumerate() {
                if i > 0 {
                    rows = rows.push(ui::divider());
                }
                rows = rows.push(
                    row![
                        column![text(c.name).color(ui::TEXT), text(c.role).size(ui::SIZE - 2.0).color(ui::DIM)].spacing(2).width(Length::Fill),
                        column![text(c.licence).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::DIM), link("Website".into(), c.link)]
                            .spacing(2)
                            .align_x(Alignment::End),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center)
                    .padding([10, 0]),
                );
            }
            body = body.push(ui::section(heading)).push(ui::card(rows));
        }
        let n = credits::CRATES.len();
        body = body.push(ui::section("RUST CRATES"));
        let mut crates = column![ui::row_with(
            &format!("{n} crates"),
            "Every library compiled into Tern's programs, with its licence",
            ui::action(if self.show_crates { "Hide" } else { "Show all" }, Some(Message::ShowCrates(!self.show_crates))),
        )];
        if self.show_crates {
            let mut list = column![].spacing(4).padding(iced::Padding { bottom: 10.0, ..Default::default() });
            for (name, version, licence, url) in credits::CRATES {
                let name_el: El = if url.is_empty() {
                    text(format!("{name} {version}")).size(ui::SIZE - 1.0).color(ui::TEXT).into()
                } else {
                    link(format!("{name} {version}"), url)
                };
                list = list.push(row![container(name_el).width(Length::Fill), text(*licence).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::DIM)].spacing(10));
            }
            crates = crates.push(ui::divider()).push(Space::new().height(8)).push(list);
        }
        body.push(ui::card(crates)).into()
    }

    fn view(&self) -> Element<'_, Message> {
        let body: El = match self.page {
            Page::System => system::view(&self.system),
            Page::Displays => self.displays.view(),
            Page::Input => self.input.view(),
            Page::Wallpaper => self.wall.view(),
            Page::UniBar => self.bar.view(),
            Page::Windows => self.windows.view(),
            Page::Overview => overview::view(&self.bar.cfg, &self.overview, &self.overview_status),
            Page::Notifications => notifications::view(&self.bar.cfg),
            Page::Power => self.power.view(),
            Page::TimeWeather => self.timeweather.view(),
            Page::Users => self.users.view(),
            Page::Privacy => self.privacy.view(),
            Page::Shortcuts => self.keys.view(),
            Page::Apps => self.view_apps(),
            Page::About => self.view_about(),
        };
        let header = column![
            text(self.page.name()).size(22).color(ui::TEXT),
            text(self.page.blurb()).color(ui::DIM),
        ]
        .spacing(4);
        let content = scrollable(container(column![header, body].spacing(18).max_width(820)).padding([24, 28]).center_x(Length::Fill))
            .id(CONTENT_ID)
            .height(Length::Fill)
            .style(|_, _| scrollable::Style {
                container: container::Style::default(),
                vertical_rail: scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller { background: ui::LINE.into(), border: Border { radius: 3.0.into(), ..Default::default() } },
                },
                horizontal_rail: scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller { background: ui::LINE.into(), border: Border::default() },
                },
                gap: None,
                auto_scroll: scrollable::AutoScroll {
                    background: ui::SURFACE.into(),
                    border: Border::default(),
                    shadow: Default::default(),
                    icon: ui::DIM,
                },
            });
        let page = row![self.sidebar(), container(content).width(Length::Fill).height(Length::Fill).style(|_| container::background(ui::PANEL))];
        // letting go anywhere ends a drag of UniBar's items (leaving the window too)
        let mut page = mouse_area(page);
        if self.bar.dragging() {
            page = page.on_release(Message::Bar(unibar::Msg::DragEnd)).on_exit(Message::Bar(unibar::Msg::DragEnd)).interaction(iced::mouse::Interaction::Grabbing);
        }
        page.into()
    }
}

/// The pages' scrolling area, to scroll it from code.
const CONTENT_ID: &str = "tern-settings-content";

/// Where `tern-settings windows --rule APP` leaves the app for the copy already open.
fn request_path() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("tern-settings-rule")
}

/// If Tern Settings is already open, focus it (on niri) and say so.
fn focus_running() -> bool {
    let Ok(out) = std::process::Command::new("niri").args(["msg", "-j", "windows"]).output() else { return false };
    let Ok(windows) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else { return false };
    let id = windows.as_array().into_iter().flatten().find(|w| w["app_id"].as_str() == Some("tern-settings")).and_then(|w| w["id"].as_u64());
    match id {
        Some(id) => std::process::Command::new("niri").args(["msg", "action", "focus-window", "--id", &id.to_string()]).status().is_ok_and(|s| s.success()),
        None => false,
    }
}

fn main() -> iced::Result {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("-h" | "--help" | "help")) {
        println!("usage: tern-settings [system|displays|wallpaper|unibar|windows|overview|notifications|power|time|users|privacy|shortcuts|apps|about] | windows --rule APP_ID | --apply-niri | --privacy-prompts on|off");
        return Ok(());
    }
    if arg.as_deref() == Some("--privacy-prompts") {
        let on = match std::env::args().nth(2).as_deref() {
            Some("on") => true,
            Some("off") => false,
            _ => {
                eprintln!("usage: tern-settings --privacy-prompts on|off");
                std::process::exit(2);
            }
        };
        if let Err(e) = privacy::set_prompts(on) {
            eprintln!("tern-settings: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if arg.as_deref() == Some("--apply-niri") {
        if let Err(e) = niri::apply_saved() {
            eprintln!("tern-settings: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let page = arg.as_deref().and_then(Page::from_arg).unwrap_or(Page::System);
    // `windows --rule APP`: open on that app's window rule
    let args: Vec<String> = std::env::args().collect();
    let rule = args.iter().position(|a| a == "--rule").and_then(|i| args.get(i + 1)).filter(|a| !a.is_empty()).cloned();
    let page = if rule.is_some() { Page::Windows } else { page };
    if let Some(r) = &rule {
        // for the copy that's open, if one is (it looks for this)
        let _ = std::fs::write(request_path(), r);
    }
    if focus_running() {
        return Ok(());
    }
    if rule.is_some() {
        // none open: this one opens on it
        let _ = std::fs::remove_file(request_path());
    }
    let cfg = config::Config::load();
    ui::apply(&cfg);
    iced::application(move || Settings::new(page, rule.clone()), Settings::update, Settings::view)
        .title("Tern Settings")
        .subscription(Settings::subscription)
        .theme(|_: &Settings| iced::Theme::Dark)
        .default_font(ui::font())
        .window(iced::window::Settings {
            size: iced::Size::new(1060.0, 780.0),
            min_size: Some(iced::Size::new(760.0, 520.0)),
            platform_specific: iced::window::settings::PlatformSpecific { application_id: "tern-settings".into(), ..Default::default() },
            ..Default::default()
        })
        .run()
}
