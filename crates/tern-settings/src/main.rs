//! Tern Settings: wallpaper and lock screen, UniBar, windows, shortcuts, default apps, and credits.
//!
//! `tern-settings [home|system|displays|sound|input|power|theme|wallpaper|unibar|windows|overview|notifications|users|privacy|shortcuts|apps|time|kdeconnect|about]` opens on that page.
//! `tern-settings --apply-niri` rewrites the Tern session's niri files from the saved choices.
//! `tern-settings --send-files DEVICE` asks for files and sends them with KDE Connect.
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
#[path = "../../tern-shell/src/kdeconnect.rs"]
#[allow(dead_code)]
mod kdeconnect;

mod apps;
mod credits;
mod keys;
mod look;
mod niri;
mod overview;
mod sound;
mod spectrum;
mod firewall;
mod enroll;
mod finger_dialog;
mod hero;
mod home;
mod laptop;
mod input;
mod privacy;
mod portal;
mod displays;
mod system;
mod nightlight;
mod notifications;
mod term;
mod users;
mod timeweather;
mod powerpage;
mod network;
mod phones;
mod printers;
mod gestures;
mod region;
mod rules;
mod themes;
mod ui;
mod unibar;
mod wall;

use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};

/// Tern's logo: a tern in flight in a red-ringed circle (assets/logo).
/// Made once: a new handle each frame is a new image to iced, decoded and uploaded again, and
/// the logo flickers while that happens.
pub(crate) static LOGO: std::sync::LazyLock<iced::widget::image::Handle> =
    std::sync::LazyLock::new(|| iced::widget::image::Handle::from_bytes(&include_bytes!("../../../assets/logo/tern-256.png")[..]));
use iced::{Alignment, Border, Element, Length, Subscription, Task};

use ui::El;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Where Tern Settings opens: the search and every page, in their groups.
    Home,
    System,
    Displays,
    Sound,
    Network,
    Input,
    Gestures,
    Power,
    Printers,
    Theme,
    Wallpaper,
    UniBar,
    Windows,
    Overview,
    Notifications,
    Users,
    Privacy,
    Shortcuts,
    Apps,
    TimeWeather,
    Region,
    KdeConnect,
    About,
}

impl Page {
    /// Its name in `tern-settings <page>` and in tern_common's settings index.
    fn arg(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::System => "system",
            Page::Displays => "displays",
            Page::Sound => "sound",
            Page::Input => "input",
            Page::Gestures => "gestures",
            Page::Power => "power",
            Page::Printers => "printers",
            Page::KdeConnect => "kdeconnect",
            Page::Network => "network",
            Page::Theme => "theme",
            Page::Wallpaper => "wallpaper",
            Page::UniBar => "unibar",
            Page::Windows => "windows",
            Page::Overview => "overview",
            Page::Notifications => "notifications",
            Page::Users => "users",
            Page::Privacy => "privacy",
            Page::Shortcuts => "shortcuts",
            Page::Apps => "apps",
            Page::TimeWeather => "time",
            Page::Region => "region",
            Page::About => "about",
        }
    }

    /// Its entry in the settings index (Home has none).
    fn info(self) -> Option<&'static tern_common::settings_index::Page> {
        tern_common::settings_index::page(self.arg())
    }

    fn name(self) -> &'static str {
        self.info().map(|i| i.name).unwrap_or("Tern Settings")
    }

    fn blurb(self) -> &'static str {
        self.info().map(|i| i.blurb).unwrap_or("")
    }

    fn from_arg(s: &str) -> Option<Page> {
        match s.to_lowercase().as_str() {
            "home" | "search" => Some(Page::Home),
            "system" | "summary" | "computer" => Some(Page::System),
            "displays" | "display" | "monitors" | "screens" => Some(Page::Displays),
            "sound" | "audio" | "volume" | "speakers" | "microphone" | "mic" => Some(Page::Sound),
            "input" | "keyboard" | "mouse" | "touchpad" | "trackpad" => Some(Page::Input),
            "gestures" | "gesture" | "touch" | "touchscreen" | "swipe" => Some(Page::Gestures),
            "theme" | "accent" | "colour" | "color" | "icons" | "fonts" | "cursor" => Some(Page::Theme),
            "wallpaper" | "background" | "lock" => Some(Page::Wallpaper),
            "unibar" | "bar" => Some(Page::UniBar),
            "windows" | "appearance" | "niri" | "look" => Some(Page::Windows),
            "overview" | "switcher" => Some(Page::Overview),
            "notifications" | "notification" | "osd" | "dnd" => Some(Page::Notifications),
            "power" | "battery" | "idle" | "sleep" => Some(Page::Power),
            "printers" | "printer" | "printing" | "print" | "cups" => Some(Page::Printers),
            "network" | "networks" | "internet" | "wifi" | "wi-fi" | "wired" | "ethernet" | "vpn" | "hotspot" => Some(Page::Network),
            "time" | "timezone" | "location" | "weather" => Some(Page::TimeWeather),
            "region" | "language" | "languages" | "locale" | "formats" => Some(Page::Region),
            "users" | "user" | "account" | "fingerprint" => Some(Page::Users),
            "privacy" | "permissions" | "firewall" => Some(Page::Privacy),
            "shortcuts" | "keys" | "keybindings" | "bindings" | "binds" => Some(Page::Shortcuts),
            "apps" | "default-apps" | "defaults" => Some(Page::Apps),
            "kdeconnect" | "kde-connect" | "phone" | "phones" => Some(Page::KdeConnect),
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
    Printers(printers::Msg),
    Phones(phones::Msg),
    Network(network::Msg),
    Region(region::Msg),
    Themes(themes::Msg),
    Look(look::Msg),
    Input(input::Msg),
    Gestures(gestures::Msg),
    Overview(overview::Msg),
    Sound(sound::Msg),
    Notifications(notifications::Msg),
    Night(nightlight::Msg),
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
    /// The search's text changed.
    Search(String),
    /// Enter in the search: open the first hit.
    SearchSubmit,
    /// Esc: clear the search, or go back Home.
    Escape,
    /// UniBar's settings file may have changed elsewhere.
    Tick,
    /// Look for a request from another `tern-settings` to open a page or an app's rule.
    CheckRequest,
    Noop,
}

struct Settings {
    page: Page,
    /// Home's search.
    query: String,
    wall: wall::Wall,
    bar: unibar::UniBar,
    windows: look::Windows,
    themes: themes::Themes,
    printers: printers::Printers,
    phones: phones::Phones,
    network: network::Network,
    region: region::Region,
    input: input::InputPage,
    gestures: gestures::Gestures,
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
    sound: sound::Sound,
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
        let mut s = Settings { page, query: String::new(), wall, bar: unibar::UniBar::new(), windows: look::Windows::new(), themes: themes::Themes::new(), printers: printers::Printers::new(), phones: phones::Phones::default(), network: network::Network::new(), region: region::Region::new(), input: input::InputPage::new(), gestures: gestures::Gestures::new(), keys: keys::Keys::new(), power: powerpage::PowerPage::new(), timeweather, users, privacy: privacy::Privacy::new(), system: None, displays, apps: None, apps_status: None, overview_status: None, overview: overview::State::default(), sound: sound::Sound::new(), show_crates: false, bar_modified: bar_modified() };
        let rule = rule.map(|r| s.open_rule(&r)).unwrap_or_else(Task::none);
        let privacy = s.privacy.refresh();
        let focus = if page == Page::Home { iced::widget::operation::focus(home::SEARCH_ID) } else { Task::none() };
        // pages that load when opened, opened from the start (`tern-settings region`)
        let first = match page {
            Page::Printers => s.printers.opened(),
            Page::KdeConnect => s.phones.opened(),
            Page::Network => s.network.opened(),
            Page::Region => s.region.opened(),
            Page::Sound => s.sound.opened(),
            _ => Task::none(),
        };
        (s, Task::batch([wall_task, tw_task, users_task, displays_task, load_apps(), load_system(), rule, privacy, focus, first]))
    }

    /// What opening a page refreshes.
    fn page_opened(&mut self, p: Page) -> Task<Message> {
        if p == Page::Windows {
            // the open windows may have changed
            self.windows.rules.refresh_choices();
        }
        if p != Page::Shortcuts {
            self.keys.update(keys::Msg::Cancel);
        }
        if p != Page::Sound {
            // stop listening to the microphone
            self.sound.close();
        }
        match p {
            // memory, battery and uptime move on: read them again
            Page::System | Page::Home => load_system(),
            Page::Displays => self.displays.refresh(),
            Page::Privacy => self.privacy.refresh(),
            Page::Printers => self.printers.opened(),
            Page::KdeConnect => self.phones.opened(),
            Page::Network => self.network.opened(),
            Page::Region => self.region.opened(),
            Page::Sound => self.sound.opened(),
            _ => Task::none(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SystemInfo(i) => self.system = Some(i),
            Message::Displays(m) => return self.displays.update(m),
            Message::Printers(m) => return self.printers.update(m),
            Message::Phones(m) => return self.phones.update(m),
            Message::Network(m) => return self.network.update(m),
            Message::Region(m) => return self.region.update(m),
            Message::Page(p) => {
                let changed = self.page != p;
                self.page = p;
                let mut tasks = vec![];
                if changed {
                    // a new page starts at its top
                    tasks.push(iced::widget::operation::snap_to(CONTENT_ID, iced::widget::scrollable::RelativeOffset::START));
                }
                if p == Page::Home {
                    tasks.push(iced::widget::operation::focus(home::SEARCH_ID));
                } else {
                    self.query.clear();
                }
                return Task::batch(tasks).chain(self.page_opened(p));
            }
            Message::Search(q) => {
                self.query = q;
                if self.page != Page::Home && !self.query.trim().is_empty() {
                    // typed in a page's bar: the hits show on Home
                    self.page = Page::Home;
                    return Task::batch([iced::widget::operation::snap_to(CONTENT_ID, iced::widget::scrollable::RelativeOffset::START), iced::widget::operation::focus(home::SEARCH_ID)]);
                }
            }
            Message::SearchSubmit => {
                if let Some(h) = home::hits(&self.query).first() {
                    return self.update(Message::Page(home::page_of(h)));
                }
            }
            Message::Escape => {
                if self.page == Page::Users && self.users.close_dialog() {
                    // just the dialog
                } else if !self.query.is_empty() {
                    self.query.clear();
                } else if self.page != Page::Home {
                    return self.update(Message::Page(Page::Home));
                }
            }
            Message::Look(look::Msg::GetCursors) => {
                self.windows.update(look::Msg::GetCursors);
                return look::get_cursors();
            }
            Message::Look(m) => self.windows.update(m),
            Message::Input(m) => self.input.update(m),
            Message::Gestures(m) => self.gestures.update(m),
            Message::Night(m) => {
                if nightlight::update(&mut self.bar.cfg, m) {
                    self.bar.cfg.save();
                    self.bar_modified = bar_modified();
                }
            }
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
            Message::Overview(overview::Msg::ChoosePanelPicture) => return overview::choose_panel_picture(&self.bar.cfg),
            Message::Overview(m) => {
                let binds = (self.bar.cfg.overview_on_super, self.bar.cfg.switcher_super_q, self.bar.cfg.overview_super_double);
                if overview::update(&mut self.bar.cfg, &mut self.overview, m) {
                    self.bar.cfg.save();
                    self.bar_modified = bar_modified();
                    let now = (self.bar.cfg.overview_on_super, self.bar.cfg.switcher_super_q, self.bar.cfg.overview_super_double);
                    if now.1 != binds.1 || ((now.0, now.2) != (binds.0, binds.2) && niri::release_binds()) {
                        self.overview_status = Some(overview::rebind().map(|_| String::new()));
                    }
                }
            }
            Message::Sound(m) => {
                let (task, save) = self.sound.update(&mut self.bar.cfg, m);
                if save {
                    self.bar.cfg.save();
                    self.bar_modified = bar_modified();
                    // the volume keys follow (and a new sound theme brings its own click)
                    if let Err(e) = overview::rebind() {
                        eprintln!("tern-settings: writing the volume keys: {e}");
                    }
                }
                return task;
            }
            Message::Keys(m) => self.keys.update(m),
            Message::Wall(m) => return self.wall.update(m),
            Message::Bar(m) => {
                self.bar.update(m);
                self.bar_modified = bar_modified();
            }
            Message::Themes(m) => {
                let now = themes::Theme::current("", &self.bar.cfg, &self.windows.look);
                if let Some(t) = self.themes.update(m, now) {
                    self.bar.use_theme(&t);
                    self.windows.use_cursor(&t.cursor_theme, t.cursor_size);
                    self.bar_modified = bar_modified();
                }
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
                // another `tern-settings PAGE`, as from UniBar's search
                if let Ok(page) = std::fs::read_to_string(page_request_path()) {
                    let _ = std::fs::remove_file(page_request_path());
                    if let Some(p) = Page::from_arg(page.trim()) {
                        return self.update(Message::Page(p));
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
                // jobs come and go, and setting printing up finishes in a terminal
                if self.page == Page::Printers {
                    return Task::batch([slide, self.printers.refresh()]);
                }
                // devices come and go, and ask to pair
                if self.page == Page::KdeConnect {
                    return Task::batch([slide, self.phones.refresh()]);
                }
                // cables, VPNs and networks come and go
                if self.page == Page::Network {
                    return Task::batch([slide, self.network.refresh()]);
                }
                // devices plugged in, apps starting and stopping sound
                if self.page == Page::Sound {
                    return Task::batch([slide, self.sound.refresh()]);
                }
                return slide;
            }
            Message::Noop => {}
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let tick = Subscription::batch([
            self.users.subscription(),
            iced::time::every(std::time::Duration::from_secs(2)).map(|_| Message::Tick),
            iced::time::every(std::time::Duration::from_millis(300)).map(|_| Message::CheckRequest),
        ]);
        // the microphone's level meter
        let tick = if self.sound.metering() {
            Subscription::batch([tick, iced::time::every(std::time::Duration::from_millis(33)).map(|_| Message::Sound(sound::Msg::Meter))])
        } else {
            tick
        };
        // the Displays page's "keep these settings?" countdown
        let tick = if self.displays.confirming() {
            Subscription::batch([tick, iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::Displays(displays::Msg::Tick))])
        } else {
            tick
        };
        if !self.keys.capturing() {
            let esc = iced::keyboard::listen().filter_map(|e| match e {
                iced::keyboard::Event::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. } => Some(Message::Escape),
                _ => None,
            });
            return Subscription::batch([tick, esc]);
        }
        // catching the keys for a shortcut
        let keys = iced::keyboard::listen().filter_map(|e| match e {
            iced::keyboard::Event::KeyPressed { key, modifiers, repeat: false, .. } => Some(Message::Keys(keys::Msg::Pressed(key, modifiers))),
            _ => None,
        });
        Subscription::batch([tick, keys])
    }

    fn view_apps(&self) -> El {
        let Some(a) = &self.apps else { return text("Looking for installed apps…").color(ui::dim()).into() };
        let mut rows = column![];
        for (i, k) in apps::KINDS.iter().enumerate() {
            if i > 0 {
                rows = rows.push(ui::divider());
            }
            let opts = a.options.get(k.key).cloned().unwrap_or_default();
            let current = a.current.get(k.key).cloned().flatten();
            let key = k.key;
            let control: El = if opts.is_empty() {
                text("None installed").color(ui::dim()).into()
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
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(format!("Couldn't change it: {e}")).color(ui::error())),
            None => {}
        }
        body.push(
            text("Defaults are saved in ~/.config/mimeapps.list, which every desktop shares. The terminal is saved in ~/.config/xdg-terminals.list.")
                .size(ui::SIZE - 2.0)
                .color(ui::dim()),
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
                    text_color: if matches!(st, button::Status::Hovered) { ui::text_colour() } else { ui::accent() },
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
                        text("A small Wayland desktop: UniBar, its search and menus, a lock screen, wallpapers and these settings, on niri for now.").color(ui::text_colour()),
                        text(format!("tern-settings {}", env!("CARGO_PKG_VERSION"))).font(ui::mono()).size(ui::SIZE - 1.0).color(ui::dim()),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                ]
                .spacing(20)
                .align_y(Alignment::Center)
                .padding([16, 0])
            ),
            text("Tern is put together from other people's work. Thank you to everyone behind these projects.").color(ui::dim()),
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
                        column![text(c.name).color(ui::text_colour()), text(c.role).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::Fill),
                        column![text(c.licence).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()), link("Website".into(), c.link)]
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
                    text(format!("{name} {version}")).size(ui::SIZE - 1.0).color(ui::text_colour()).into()
                } else {
                    link(format!("{name} {version}"), url)
                };
                list = list.push(row![container(name_el).width(Length::Fill), text(*licence).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())].spacing(10));
            }
            crates = crates.push(ui::divider()).push(Space::new().height(8)).push(list);
        }
        body.push(ui::card(crates)).into()
    }

    /// The drawing at the top of the page: this computer on System, else the page's diagram.
    fn hero(&self) -> El {
        let drawing: El = if self.page == Page::System {
            iced::widget::canvas(laptop::Laptop { spec: laptop::Spec::of(&self.system) }).width(Length::Fill).height(laptop::HEIGHT).into()
        } else if self.page == Page::Sound {
            self.sound.spectrum(&self.bar.cfg, hero::HEIGHT)
        } else {
            iced::widget::canvas(hero::Hero { page: self.page, data: self.hero_data() }).width(Length::Fill).height(hero::HEIGHT).into()
        };
        container(drawing)
            .padding([12, 16])
            .width(Length::Fill)
            .style(|_| container::Style { background: Some(ui::sidebar().into()), border: Border { color: ui::line(), width: 1.0, radius: 12.0.into() }, ..Default::default() })
            .into()
    }

    /// What the page's drawing shows.
    fn hero_data(&self) -> hero::Data {
        let c = &self.bar.cfg;
        let l = &self.windows.look;
        let items = c.items();
        let ((lock, off, sleep), on_battery) = self.power.idle_now();
        let (name, fingers, others) = self.users.summary();
        let (printer, print_jobs) = self.printers.summary();
        let (net, vpn) = self.network.summary();
        let (language, region_date) = self.region.summary();
        let accent = ui::accent();
        let hex = |v: f32| (v * 255.0).round() as u8;
        hero::Data {
            net,
            vpn,
            printer,
            print_jobs,
            phone: self.phones.summary(),
            language,
            region_date,
            displays: self.system.as_ref().map(|i| i.displays.clone()).unwrap_or_default(),
            battery: self.system.as_ref().and_then(|i| i.battery.clone()),
            idle: (lock, off, sleep),
            on_battery,
            layout: self.input.layout().to_string(),
            touchpad: self.input.has_touchpad(),
            gestures: self.gestures.summary(),
            accent_hex: format!("#{:02x}{:02x}{:02x}", hex(accent.r), hex(accent.g), hex(accent.b)),
            icons: c.icons.name().to_string(),
            font: if c.font.is_empty() { "Default".into() } else { c.font.clone() },
            mono_font: if c.mono_font.is_empty() { "Default".into() } else { c.mono_font.clone() },
            cursor: (if l.cursor_theme.is_empty() { "System".into() } else { l.cursor_theme.clone() }, l.cursor_size),
            items: items.iter().filter(|i| i.show).map(|i| i.item.name().to_string()).collect(),
            hidden: items.iter().filter(|i| !i.show).count(),
            bar_top: c.bar_position == config::BarPosition::Top,
            gaps: l.gaps,
            radius: l.corner_radius,
            ring: l.focus_ring.on.then_some(l.focus_ring.width),
            border: l.border.on.then_some(l.border.width),
            shadow: l.shadow.on,
            dnd: c.notify_dnd,
            osd: c.osd,
            name,
            fingers,
            others,
            firewall: self.privacy.firewall_on(),
            apps: ["web", "mail", "files", "images", "pdf"]
                .iter()
                .filter_map(|k| {
                    let kind = apps::KINDS.iter().find(|x| x.key == *k)?;
                    let app = self.apps.as_ref().and_then(|a| a.current.get(k).cloned().flatten()).map(|a| a.name).unwrap_or_default();
                    Some((kind.title.to_string(), app))
                })
                .collect(),
            zone: self.timeweather.zone().to_string(),
            clock_24h: c.clock_24h,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let body: El = match self.page {
            Page::Home => home::view(&self.query, &self.system),
            Page::Theme => column![self.themes.view(&themes::Theme::current("", &self.bar.cfg, &self.windows.look)), self.bar.view_theme(), self.windows.view_cursor()].spacing(12).into(),
            Page::System => system::view(&self.system),
            Page::Displays => self.displays.view(nightlight::view(&self.bar.cfg)),
            Page::Sound => self.sound.view(&self.bar.cfg),
            Page::Input => self.input.view(),
            Page::Gestures => self.gestures.view(),
            Page::Wallpaper => self.wall.view(),
            Page::UniBar => self.bar.view(),
            Page::Windows => self.windows.view(),
            Page::Overview => overview::view(&self.bar.cfg, &self.overview, &self.overview_status),
            Page::Notifications => notifications::view(&self.bar.cfg),
            Page::Power => self.power.view(),
            Page::Printers => self.printers.view(),
            Page::KdeConnect => self.phones.view(),
            Page::Network => self.network.view(),
            Page::TimeWeather => self.timeweather.view(),
            Page::Region => self.region.view(),
            Page::Users => self.users.view(),
            Page::Privacy => self.privacy.view(),
            Page::Shortcuts => self.keys.view(),
            Page::Apps => self.view_apps(),
            Page::About => self.view_about(),
        };
        let inner = if self.page == Page::Home {
            column![body].max_width(1000)
        } else {
            let header = column![text(self.page.name()).size(22).color(ui::text_colour()), text(self.page.blurb()).color(ui::dim())].spacing(4);
            column![self.hero(), header, body].spacing(18).max_width(820)
        };
        let content = scrollable(container(inner).padding([24, 28]).center_x(Length::Fill))
            .id(CONTENT_ID)
            .height(Length::Fill)
            .style(|_, _| scrollable::Style {
                container: container::Style::default(),
                vertical_rail: scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller { background: ui::line().into(), border: Border { radius: 3.0.into(), ..Default::default() } },
                },
                horizontal_rail: scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller { background: ui::line().into(), border: Border::default() },
                },
                gap: None,
                auto_scroll: scrollable::AutoScroll {
                    background: ui::surface().into(),
                    border: Border::default(),
                    shadow: Default::default(),
                    icon: ui::dim(),
                },
            });
        let content = container(content).width(Length::Fill).height(Length::Fill).style(|_| container::background(ui::panel()));
        let page: El = if self.page == Page::Home { content.into() } else { column![home::top_bar(self.page, &self.query), content].into() };
        // letting go anywhere ends a drag of UniBar's items (leaving the window too)
        let page: El = match self.users.dialog().filter(|_| self.page == Page::Users) {
            Some(d) => finger_dialog::over(page, d),
            None => page,
        };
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

/// Where `tern-settings PAGE` leaves the page for the copy already open.
fn page_request_path() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("tern-settings-page")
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
        println!("usage: tern-settings [home|system|displays|sound|input|power|theme|wallpaper|unibar|windows|overview|notifications|users|privacy|shortcuts|apps|time|kdeconnect|about] | windows --rule APP_ID | --apply-niri | --privacy-prompts on|off");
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
    if arg.as_deref() == Some("--send-files") {
        let Some(device) = std::env::args().nth(2) else {
            eprintln!("usage: tern-settings --send-files DEVICE");
            std::process::exit(2);
        };
        if let Err(e) = phones::send_files(&device) {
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
    let asked = arg.as_deref().and_then(Page::from_arg);
    let page = asked.unwrap_or(Page::Home);
    // `windows --rule APP`: open on that app's window rule
    let args: Vec<String> = std::env::args().collect();
    let rule = args.iter().position(|a| a == "--rule").and_then(|i| args.get(i + 1)).filter(|a| !a.is_empty()).cloned();
    let page = if rule.is_some() { Page::Windows } else { page };
    if let Some(r) = &rule {
        // for the copy that's open, if one is (it looks for this)
        let _ = std::fs::write(request_path(), r);
    }
    if let Some(p) = asked.filter(|_| rule.is_none()) {
        // for the copy that's open, if one is
        let _ = std::fs::write(page_request_path(), p.arg());
    }
    if focus_running() {
        return Ok(());
    }
    let _ = std::fs::remove_file(page_request_path());
    if rule.is_some() {
        // none open: this one opens on it
        let _ = std::fs::remove_file(request_path());
    }
    let cfg = config::Config::load();
    ui::apply(&cfg);
    iced::application(move || Settings::new(page, rule.clone()), Settings::update, Settings::view)
        .title("Tern Settings")
        .subscription(Settings::subscription)
        .theme(|_: &Settings| if ui::mode().is_light() { iced::Theme::Light } else { iced::Theme::Dark })
        .default_font(ui::font())
        .window(iced::window::Settings {
            size: iced::Size::new(1060.0, 780.0),
            min_size: Some(iced::Size::new(760.0, 520.0)),
            platform_specific: iced::window::settings::PlatformSpecific { application_id: "tern-settings".into(), ..Default::default() },
            ..Default::default()
        })
        .run()
}
