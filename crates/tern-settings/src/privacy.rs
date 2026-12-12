//! The Privacy page: which apps may use the camera, microphone, location and more, and the
//! firewall.
//!
//! Only sandboxed (Flatpak) apps can be held back. They get things two ways:
//! - by asking when they need them (through xdg-desktop-portal, which remembers the answer in its
//!   permission store; Tern's own prompt asks, see tern-shell's access.rs), and
//! - by what they were installed with (their manifest's sandbox holes), which your own Flatpak
//!   overrides (~/.local/share/flatpak/overrides) can take away again.
//!
//! Apps from the package manager aren't sandboxed: nothing here can limit them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use iced::widget::{button, column, container, image, row, svg, text, text_input};
use iced::{Alignment, Border, Color, Length, Task};

use crate::firewall::{self, Firewall};
use crate::ui::{self, El};
use crate::{Message, apps, term};

const ACCESS: &str = "org.freedesktop.impl.portal.Access";
/// Where xdg-desktop-portal finds backends; tern.portal says Tern's prompts are one.
const PORTAL_FILE: &str = "/usr/share/xdg-desktop-portal/portals/tern.portal";
const PORTAL_TEXT: &str = include_str!("../../../session/tern.portal");
/// The Access backend used when Tern's prompts are off.
const FALLBACK: &str = "gtk";

/// A kind of thing apps can be allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cat {
    Camera,
    Microphone,
    Location,
    Screenshots,
    Files,
    Network,
    Background,
    Notifications,
}

impl Cat {
    const ALL: [Cat; 8] = [Cat::Camera, Cat::Microphone, Cat::Location, Cat::Screenshots, Cat::Files, Cat::Network, Cat::Background, Cat::Notifications];

    fn name(self) -> &'static str {
        match self {
            Cat::Camera => "Camera",
            Cat::Microphone => "Microphone",
            Cat::Location => "Location",
            Cat::Screenshots => "Screenshots",
            Cat::Files => "Files and folders",
            Cat::Network => "Network",
            Cat::Background => "Running in the background",
            Cat::Notifications => "Notifications",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Cat::Camera => "Apps that asked to use the camera, and apps with direct access to your devices",
            Cat::Microphone => "Apps that asked for the microphone, and apps with sound access, which can also record",
            Cat::Location => "Apps that asked where you are",
            Cat::Screenshots => "Apps that asked to take screenshots without showing you first",
            Cat::Files => "Folders apps can open without you picking a file",
            Cat::Network => "Apps that can use the internet and your local network",
            Cat::Background => "Apps that asked to keep running after their windows close, or to start when you log in",
            Cat::Notifications => "Apps that send notifications through the portal",
        }
    }

    /// The permission store's table and entry for answers to "may this app…?"
    fn store(self) -> Option<(&'static str, &'static str)> {
        match self {
            Cat::Camera => Some(("devices", "camera")),
            Cat::Microphone => Some(("devices", "microphone")),
            Cat::Location => Some(("location", "location")),
            Cat::Screenshots => Some(("screenshot", "screenshot")),
            Cat::Background => Some(("background", "background")),
            Cat::Notifications => Some(("notifications", "notification")),
            Cat::Files | Cat::Network => None,
        }
    }

    /// Whether an app's sandbox hole (a [Context] key and its value) belongs here.
    fn holds(self, key: &str, token: &str) -> bool {
        let t = bare(token);
        match self {
            Cat::Camera => (key == "devices" && t == "all") || (key == "filesystems" && t == "xdg-run/pipewire-0"),
            Cat::Microphone => (key == "sockets" && t == "pulseaudio") || (key == "filesystems" && t == "xdg-run/pipewire-0"),
            Cat::Network => key == "shared" && t == "network",
            Cat::Files => key == "filesystems" && is_folder(t),
            _ => false,
        }
    }
}

/// A filesystem token without its `:ro`/`:rw`/`:create`.
fn bare(token: &str) -> &str {
    token.split(':').next().unwrap_or(token)
}

/// A filesystem entry that's somewhere you keep things, not an app's own data or a socket.
fn is_folder(t: &str) -> bool {
    !(t.starts_with("xdg-run") || t.starts_with("xdg-config") || t.starts_with("xdg-data") || t.starts_with("xdg-cache") || (t.starts_with("/run/") && !t.starts_with("/run/media")) || t.starts_with("/tmp") || t.starts_with("~/.var"))
}

/// What a sandbox hole lets the app at, in words.
fn hole_label(key: &str, token: &str) -> String {
    let t = bare(token);
    let ro = token.ends_with(":ro");
    let name = match (key, t) {
        ("devices", "all") => "Every device (cameras, game controllers, security keys)".to_string(),
        ("sockets", "pulseaudio") => "Sound: speakers and microphone".to_string(),
        ("shared", "network") => "Internet and local network".to_string(),
        (_, "xdg-run/pipewire-0") => "PipeWire: sound, and cameras it shares".to_string(),
        (_, t) => folder_name(t),
    };
    if ro { format!("{name} (read only)") } else { name }
}

fn folder_name(t: &str) -> String {
    let (head, rest) = t.split_once('/').unwrap_or((t, ""));
    let named = match head {
        "home" => Some("Home folder"),
        "host" => Some("All files"),
        "host-os" => Some("System files"),
        "host-etc" => Some("System settings (/etc)"),
        "host-root" => Some("The whole system"),
        "xdg-desktop" => Some("Desktop"),
        "xdg-documents" => Some("Documents"),
        "xdg-download" => Some("Downloads"),
        "xdg-music" => Some("Music"),
        "xdg-pictures" => Some("Pictures"),
        "xdg-videos" => Some("Videos"),
        "xdg-public-share" => Some("Public"),
        "xdg-templates" => Some("Templates"),
        _ => None,
    };
    match named {
        Some(n) if rest.is_empty() => n.to_string(),
        Some(n) => format!("{n}/{rest}"),
        None => t.to_string(),
    }
}

/// What an app answered, as the permission store keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub app: String,
    pub perms: Vec<String>,
}

impl Stored {
    fn allowed(&self, cat: Cat) -> bool {
        let first = self.perms.first().map(String::as_str).unwrap_or("");
        if cat == Cat::Location { !first.is_empty() && first != "NONE" } else { first == "yes" }
    }
}

/// A Flatpak's sandbox: its holes (manifest, system overrides and your additions), and the ones
/// your overrides take away.
#[derive(Debug, Clone, PartialEq)]
pub struct Sandbox {
    pub id: String,
    /// [Context] key → its tokens (as written, with any `:ro`).
    pub holes: Vec<(String, String)>,
    /// (key, bare token) you've taken away.
    pub revoked: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppInfo {
    pub name: String,
    pub icon: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Data {
    pub stored: HashMap<Cat, Vec<Stored>>,
    pub sandboxes: Vec<Sandbox>,
    pub apps: HashMap<String, AppInfo>,
    /// The portal backend file is there, and the portals config picks it.
    pub prompts_installed: bool,
    pub prompts_on: bool,
    pub store_error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Box<Data>),
    Firewall(Box<Firewall>),
    Open(Cat),
    /// Allow (or not) what an app asked for.
    StoreSet(Cat, String, bool),
    /// Forget the answer, so the app asks again.
    StoreForget(Cat, String),
    /// Give back (true) or take away a sandbox hole: (app, key, token).
    Hole(String, String, String, bool),
    Prompts(bool),
    SetupPrompts,
    Done(Result<String, String>),
    FwPower(bool),
    FwZone(String),
    FwAllow(String, bool),
    FwPick(String),
    FwInput(String),
    FwAdd,
    UfwIncoming(bool),
    UfwShowRules,
    UfwRules(Result<Vec<(usize, String)>, String>),
    UfwDelete(usize),
    InstallFirewall,
}

fn m(msg: Msg) -> Message {
    Message::Privacy(msg)
}

pub struct Privacy {
    data: Option<Data>,
    firewall: Option<Firewall>,
    open: Option<Cat>,
    fw_input: String,
    fw_pick: Option<String>,
    ufw_rules: Option<Vec<(usize, String)>>,
    busy: bool,
    status: Option<Result<String, String>>,
}

impl Privacy {
    /// Whether the firewall is on; None when there is none (or it isn't read yet).
    pub fn firewall_on(&self) -> Option<bool> {
        match self.firewall.as_ref()? {
            crate::firewall::Firewall::None(_) => None,
            crate::firewall::Firewall::Firewalld(f) => Some(f.running),
            crate::firewall::Firewall::Ufw(u) => Some(u.active),
        }
    }

    pub fn new() -> Privacy {
        Privacy { data: None, firewall: None, open: Some(Cat::Camera), fw_input: String::new(), fw_pick: None, ufw_rules: None, busy: false, status: None }
    }

    /// Read everything again (on opening the page and after a change).
    pub fn refresh(&self) -> Task<Message> {
        Task::batch([self.reload(), Task::perform(async { tokio::task::spawn_blocking(firewall::read).await.unwrap_or(Firewall::None(None)) }, |f| m(Msg::Firewall(Box::new(f))))])
    }

    /// The permissions only (cheap: for the page's periodic refresh, as apps ask while it's open).
    pub fn reload(&self) -> Task<Message> {
        Task::perform(load(), |d| m(Msg::Loaded(Box::new(d))))
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Loaded(d) => self.data = Some(*d),
            Msg::Firewall(f) => {
                if let Firewall::Firewalld(fd) = f.as_ref()
                    && self.fw_pick.as_ref().is_some_and(|p| fd.services.contains(p))
                {
                    self.fw_pick = None;
                }
                self.firewall = Some(*f);
            }
            Msg::Open(c) => self.open = if self.open == Some(c) { None } else { Some(c) },
            Msg::StoreSet(cat, app, allow) => {
                let Some((table, id)) = cat.store() else { return Task::none() };
                let old = self.data.as_ref().and_then(|d| d.stored.get(&cat)?.iter().find(|s| s.app == app).cloned());
                let perms = store_value(cat, old.as_ref(), allow);
                return self.after(async move { store_set(table, id, &app, perms).await.map(|_| String::new()) });
            }
            Msg::StoreForget(cat, app) => {
                let Some((table, id)) = cat.store() else { return Task::none() };
                return self.after(async move { store_forget(table, id, &app).await.map(|_| String::new()) });
            }
            Msg::Hole(app, key, token, allow) => {
                let r = set_hole(&app, &key, &token, allow).map(|_| {
                    let name = self.data.as_ref().and_then(|d| d.apps.get(&app)).map_or(app.clone(), |a| a.name.clone());
                    format!("{name} gets the change the next time it starts.")
                });
                self.status = Some(r);
                return self.reload();
            }
            Msg::Prompts(on) => {
                let r = apps::set_portal_for(ACCESS, if on { "tern" } else { FALLBACK });
                self.status = Some(r.map(|_| if on { "Apps now ask with Tern's prompt.".into() } else { "Apps now ask with GTK's prompt.".into() }));
                return self.reload();
            }
            Msg::SetupPrompts => {
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "tern-settings".into());
                let script = format!(
                    "echo 'Adding {PORTAL_FILE} (needs your password):'; printf '%s' \"$1\" | sudo tee {PORTAL_FILE} >/dev/null && \"$2\" --privacy-prompts on && echo && echo 'Done: apps now ask with Tern.'"
                );
                self.status = Some(term::run(&script, &[PORTAL_TEXT, &exe]).map(|_| "Finish in the terminal; this page notices when it's done.".into()));
            }
            Msg::Done(r) => {
                self.busy = false;
                self.status = match r {
                    Ok(s) if s.is_empty() => None,
                    r => Some(r),
                };
                return self.refresh();
            }
            Msg::FwPower(on) => {
                let cmds = match &self.firewall {
                    Some(Firewall::Ufw(_)) => firewall::ufw_power(on),
                    _ => firewall::firewalld_power(on),
                };
                return self.run(cmds);
            }
            Msg::FwZone(z) => return self.run(firewall::firewalld_zone(&z)),
            Msg::FwAllow(what, allow) => {
                let Some(Firewall::Firewalld(f)) = &self.firewall else { return Task::none() };
                return self.run(firewall::firewalld_allow(&f.zone, &what, allow));
            }
            Msg::FwPick(s) => self.fw_pick = Some(s),
            Msg::FwInput(s) => self.fw_input = s,
            Msg::FwAdd => {
                let typed = self.fw_input.trim().to_string();
                match &self.firewall {
                    Some(Firewall::Firewalld(f)) => {
                        let what = if firewall::valid_rule(&typed) { normalise_port(&typed) } else { self.fw_pick.clone().unwrap_or_default() };
                        if what.is_empty() {
                            return Task::none();
                        }
                        self.fw_input.clear();
                        return self.run(firewall::firewalld_allow(&f.zone, &what, true));
                    }
                    Some(Firewall::Ufw(_)) if firewall::valid_rule(&typed) => {
                        self.fw_input.clear();
                        self.ufw_rules = None;
                        return self.run(firewall::ufw_allow(&typed));
                    }
                    _ => {}
                }
            }
            Msg::UfwIncoming(block) => return self.run(firewall::ufw_incoming(block)),
            Msg::UfwShowRules => return Task::perform(firewall::ufw_rules(), |r| m(Msg::UfwRules(r))),
            Msg::UfwRules(r) => match r {
                Ok(rules) => self.ufw_rules = Some(rules),
                Err(e) => self.status = Some(Err(e)),
            },
            Msg::UfwDelete(n) => {
                self.ufw_rules = None;
                return self.run(firewall::ufw_delete(n));
            }
            Msg::InstallFirewall => {
                if let Some(script) = firewall::install_script() {
                    self.status = Some(term::run(&script, &[]).map(|_| "Finish in the terminal, then come back to this page.".into()));
                }
            }
        }
        Task::none()
    }

    fn after(&mut self, f: impl std::future::Future<Output = Result<String, String>> + Send + 'static) -> Task<Message> {
        self.busy = true;
        Task::perform(f, |r| m(Msg::Done(r)))
    }

    /// Run firewall commands in turn, stopping at the first that fails.
    fn run(&mut self, cmds: Vec<Vec<String>>) -> Task<Message> {
        self.after(async move {
            for c in cmds {
                firewall::run(c).await?;
            }
            Ok(String::new())
        })
    }

    pub fn view(&self) -> El {
        let mut col = column![text(
            "Apps from Flatpak run in a sandbox: they ask before using the camera, your location and more, and reach only what they were installed with. Apps from your package manager aren't sandboxed and can use all of it."
        )
        .size(ui::SIZE - 1.0)
        .color(ui::dim())]
        .spacing(12);
        let Some(d) = &self.data else {
            return col.push(text("Reading permissions…").color(ui::dim())).into();
        };

        col = col.push(ui::section("ASKING"));
        let prompts: El = if d.prompts_installed {
            ui::toggle_row(
                "Ask with Tern",
                "When an app asks for something, Tern shows the question and remembers your answer here. Off: GTK's dialog asks",
                d.prompts_on,
                |b| m(Msg::Prompts(b)),
            )
        } else {
            ui::row_with(
                "Ask with Tern",
                "Tern can show the question when an app asks for something. Setting it up adds one small file to the system (needs your password)",
                ui::action("Set up", Some(m(Msg::SetupPrompts))),
            )
        };
        col = col.push(ui::card(prompts));

        col = col.push(ui::section("PERMISSIONS"));
        if let Some(e) = &d.store_error {
            col = col.push(text(format!("Couldn't read the portal's answers: {e}")).size(ui::SIZE - 1.0).color(ui::error()));
        }
        let mut cats = column![];
        for (i, cat) in Cat::ALL.into_iter().enumerate() {
            if i > 0 {
                cats = cats.push(ui::divider());
            }
            let asked = d.stored.get(&cat).map_or(&[][..], Vec::as_slice);
            let holders: Vec<&Sandbox> = d.sandboxes.iter().filter(|s| s.holes.iter().any(|(k, t)| cat.holds(k, t))).collect();
            let allowed = asked.iter().filter(|s| s.allowed(cat)).count() + holders.iter().filter(|s| s.holes.iter().any(|(k, t)| cat.holds(k, t) && !s.is_revoked(k, t))).count();
            let open = self.open == Some(cat);
            let count = match allowed {
                0 => "None".to_string(),
                1 => "1 app".to_string(),
                n => format!("{n} apps"),
            };
            let head = button(
                row![
                    column![text(cat.name()).color(ui::text_colour()), text(cat.about()).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::Fill),
                    text(count).size(ui::SIZE - 1.0).color(if allowed > 0 { ui::text_colour() } else { ui::dim() }),
                    text(if open { "▾" } else { "▸" }).color(ui::dim()).width(14),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([10, 0])
            .width(Length::Fill)
            .on_press(m(Msg::Open(cat)))
            .style(|_, _| button::Style::default());
            cats = cats.push(head);
            if open {
                cats = cats.push(self.category(d, cat, asked, &holders));
            }
        }
        col = col.push(ui::card(cats));

        col = col.push(ui::section("FIREWALL"));
        col = col.push(self.firewall_view());
        if let Some(s) = &self.status {
            col = col.push(match s {
                Ok(t) => text(t.clone()).size(ui::SIZE - 1.0).color(ui::dim()),
                Err(e) => text(e.clone()).size(ui::SIZE - 1.0).color(ui::error()),
            });
        }
        col.into()
    }

    /// An open category: the apps that asked, then the apps installed with it.
    fn category(&self, d: &Data, cat: Cat, asked: &[Stored], holders: &[&Sandbox]) -> El {
        let mut col = column![].spacing(4).padding(iced::Padding { bottom: 10.0, ..Default::default() });
        if cat.store().is_some() {
            col = col.push(sub("ASKED"));
            if asked.is_empty() {
                col = col.push(text("No app has asked yet.").size(ui::SIZE - 1.0).color(ui::dim()));
            }
            for s in asked {
                let on = s.allowed(cat);
                let controls = row![
                    small_button("Ask again", m(Msg::StoreForget(cat, s.app.clone()))),
                    pill(if on { "Allowed" } else { "Not allowed" }, on, (!self.busy).then(|| m(Msg::StoreSet(cat, s.app.clone(), !on)))),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                col = col.push(app_row(d, &s.app, None, controls.into()));
            }
        }
        if !holders.is_empty() || cat.store().is_none() {
            col = col.push(sub("FROM INSTALL"));
            if holders.is_empty() {
                col = col.push(text("No sandboxed app was installed with this.").size(ui::SIZE - 1.0).color(ui::dim()));
            }
            for s in holders {
                let holes: Vec<&(String, String)> = s.holes.iter().filter(|(k, t)| cat.holds(k, t)).collect();
                if cat == Cat::Files || holes.len() > 1 {
                    // one chip per folder (or per kind of access)
                    let chips = row(holes.iter().map(|(k, t)| {
                        let on = !s.is_revoked(k, t);
                        pill_owned(hole_label(k, t), on, Some(m(Msg::Hole(s.id.clone(), k.clone(), t.clone(), !on))))
                    }))
                    .spacing(4)
                    .wrap()
                    .vertical_spacing(4);
                    col = col.push(app_row(d, &s.id, None, nothing()));
                    col = col.push(container(chips).padding(iced::Padding { left: 34.0, bottom: 6.0, ..Default::default() }));
                } else {
                    for (k, t) in holes {
                        let on = !s.is_revoked(k, t);
                        col = col.push(app_row(d, &s.id, Some(hole_label(k, t)), pill(if on { "Allowed" } else { "Taken away" }, on, Some(m(Msg::Hole(s.id.clone(), k.clone(), t.clone(), !on))))));
                    }
                }
            }
            col = col.push(text("Taking these away changes the app's Flatpak settings; it applies the next time the app starts.").size(ui::SIZE - 2.0).color(ui::dim()));
        }
        col.into()
    }

    fn firewall_view(&self) -> El {
        let Some(fw) = &self.firewall else {
            return ui::card(text("Looking for a firewall…").color(ui::dim()).height(40).align_y(Alignment::Center));
        };
        match fw {
            Firewall::None(install) => {
                let hint = "A firewall stops other computers on the network from reaching this one, except what you allow. firewalld is the usual choice; Tern also works with ufw";
                ui::card(match install {
                    Some(_) => ui::row_with("No firewall installed", hint, ui::action("Install firewalld", Some(m(Msg::InstallFirewall)))),
                    None => ui::row_with("No firewall installed", hint, text("")),
                })
            }
            Firewall::Firewalld(f) => {
                let mut c = column![ui::toggle_row(
                    "Firewall",
                    if f.running { "firewalld is on, and starts with the computer" } else { "firewalld is installed but off" },
                    f.running,
                    |b| m(Msg::FwPower(b)),
                )];
                if f.running {
                    let zones: Vec<&str> = ["public", "home", "work", "trusted", "block", "drop"].into_iter().filter(|z| f.zones.iter().any(|x| x == z) || f.zone == *z).collect();
                    c = c.push(ui::divider()).push(ui::choice(
                        "Protection",
                        firewall::zone_about(&f.zone),
                        zones.into_iter().map(|z| (zone_title(z), f.zone == z, m(Msg::FwZone(z.to_string())))).collect(),
                    ));
                    c = c.push(ui::divider()).push(text("ALLOWED IN").font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim())).push(iced::widget::Space::new().height(4));
                    let allowed: Vec<String> = f.services.iter().chain(&f.ports).cloned().collect();
                    if allowed.is_empty() {
                        c = c.push(text("Nothing: other computers can't reach this one.").size(ui::SIZE - 1.0).color(ui::dim()));
                    }
                    for a in allowed {
                        c = c.push(
                            row![text(a.clone()).font(ui::mono()).color(ui::text_colour()).width(Length::Fill), small_button("Remove", m(Msg::FwAllow(a, false)))]
                                .align_y(Alignment::Center)
                                .padding([4, 0]),
                        );
                    }
                    let known: Vec<String> = f.known.iter().filter(|s| !f.services.contains(s)).cloned().collect();
                    let can_add = !self.busy && (firewall::valid_rule(&self.fw_input) || self.fw_pick.is_some());
                    c = c.push(
                        row![
                            ui::pick(known, self.fw_pick.clone(), |s| m(Msg::FwPick(s)), 200.0, ui::font()),
                            text("or").color(ui::dim()),
                            text_input("port, e.g. 8080/tcp", &self.fw_input).on_input(|s| m(Msg::FwInput(s))).on_submit(m(Msg::FwAdd)).padding([6, 8]).width(Length::Fill).style(ui::input_style(false)),
                            ui::action("Allow", can_add.then(|| m(Msg::FwAdd))),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .padding([10, 0]),
                    );
                }
                ui::card(c)
            }
            Firewall::Ufw(u) => {
                let mut c = column![ui::toggle_row("Firewall", if u.active { "ufw is on" } else { "ufw is installed but off" }, u.active, |b| m(Msg::FwPower(b)))];
                if u.active {
                    let block = u.incoming != "ACCEPT";
                    c = c.push(ui::divider()).push(ui::toggle_row(
                        "Block incoming connections",
                        "Other computers can reach only what's allowed below",
                        block,
                        |b| m(Msg::UfwIncoming(b)),
                    ));
                    c = c.push(ui::divider());
                    match &self.ufw_rules {
                        None => c = c.push(ui::row_with("Allowed in", "Reading ufw's rules needs your password", ui::action("Show", Some(m(Msg::UfwShowRules))))),
                        Some(rules) => {
                            c = c.push(text("ALLOWED IN").font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim()));
                            if rules.is_empty() {
                                c = c.push(text("No rules.").size(ui::SIZE - 1.0).color(ui::dim()));
                            }
                            for (n, r) in rules {
                                c = c.push(row![text(r.clone()).font(ui::mono()).color(ui::text_colour()).width(Length::Fill), small_button("Remove", m(Msg::UfwDelete(*n)))].align_y(Alignment::Center).padding([4, 0]));
                            }
                        }
                    }
                    c = c.push(
                        row![
                            text_input("port or app, e.g. 8080/tcp or ssh", &self.fw_input).on_input(|s| m(Msg::FwInput(s))).on_submit(m(Msg::FwAdd)).padding([6, 8]).width(Length::Fill).style(ui::input_style(false)),
                            ui::action("Allow", (!self.busy && firewall::valid_rule(&self.fw_input)).then(|| m(Msg::FwAdd))),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .padding([10, 0]),
                    );
                }
                ui::card(c)
            }
        }
    }
}

fn zone_title(z: &str) -> &'static str {
    match z {
        "public" => "Public",
        "home" => "Home",
        "work" => "Work",
        "trusted" => "Off",
        "block" => "Block all",
        "drop" => "Stealth",
        _ => "Other",
    }
}

/// `8080` alone means TCP to firewalld.
fn normalise_port(s: &str) -> String {
    if s.chars().next().is_some_and(|c| c.is_ascii_digit()) && !s.contains('/') { format!("{s}/tcp") } else { s.to_string() }
}

impl Sandbox {
    fn is_revoked(&self, key: &str, token: &str) -> bool {
        self.revoked.iter().any(|(k, t)| k == key && t == bare(token))
    }
}

fn nothing() -> El {
    iced::widget::Space::new().width(0).into()
}

fn sub(t: &str) -> El {
    container(text(t.to_string()).font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim())).padding(iced::Padding { top: 6.0, bottom: 2.0, ..Default::default() }).into()
}

fn small_button(t: &str, msg: Message) -> El {
    button(text(t.to_string()).size(ui::SIZE - 2.0).color(ui::dim()))
        .padding([3, 8])
        .on_press(msg)
        .style(|_, st| button::Style {
            background: matches!(st, button::Status::Hovered).then(|| ui::surface2().into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn pill(label: &str, on: bool, msg: Option<Message>) -> El {
    pill_owned(label.to_string(), on, msg)
}

fn pill_owned(label: String, on: bool, msg: Option<Message>) -> El {
    button(text(label).size(ui::SIZE - 1.0).color(if on { ui::text_colour() } else { ui::dim() }))
        .padding([3, 10])
        .on_press_maybe(msg)
        .style(move |_, st| button::Style {
            background: Some(
                if on {
                    Color { a: 0.14, ..ui::accent() }
                } else if matches!(st, button::Status::Hovered) {
                    ui::surface2()
                } else {
                    ui::panel()
                }
                .into(),
            ),
            border: Border { color: if on { Color { a: 0.6, ..ui::accent() } } else { ui::line() }, width: 1.0, radius: 6.0.into() },
            ..Default::default()
        })
        .into()
}

/// An app: its icon and name (and a detail line), with controls on the right.
fn app_row(d: &Data, id: &str, detail: Option<String>, controls: El) -> El {
    let info = d.apps.get(id);
    let name = info.map_or_else(|| id.rsplit('.').next().unwrap_or(id).to_string(), |a| a.name.clone());
    let icon: El = match info.and_then(|a| a.icon.clone()) {
        Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(24).height(24).into(),
        Some(p) => image(p).width(24).height(24).into(),
        None => container(text("▣").color(ui::dim())).center(24).into(),
    };
    let mut words = column![text(name).color(ui::text_colour())].spacing(1).width(Length::Fill);
    if let Some(dt) = detail {
        words = words.push(text(dt).size(ui::SIZE - 2.0).color(ui::dim()));
    }
    row![icon, words, controls].spacing(10).align_y(Alignment::Center).padding([4, 0]).into()
}

// ---- reading and changing ----

/// The value to store: "yes"/"no", or for location an accuracy and the time it was last used.
fn store_value(cat: Cat, old: Option<&Stored>, allow: bool) -> Vec<String> {
    if cat == Cat::Location {
        let when = old.and_then(|s| s.perms.get(1).cloned()).unwrap_or_else(|| "0".into());
        return vec![if allow { "EXACT" } else { "NONE" }.into(), when];
    }
    vec![if allow { "yes" } else { "no" }.into()]
}

async fn store() -> zbus::Result<zbus::Proxy<'static>> {
    let conn = zbus::Connection::session().await?;
    zbus::Proxy::new(&conn, "org.freedesktop.impl.portal.PermissionStore", "/org/freedesktop/impl/portal/PermissionStore", "org.freedesktop.impl.portal.PermissionStore").await
}

async fn store_set(table: &str, id: &str, app: &str, perms: Vec<String>) -> Result<(), String> {
    let p = store().await.map_err(|e| e.to_string())?;
    p.call::<_, _, ()>("SetPermission", &(table, true, id, app, perms)).await.map_err(|e| e.to_string())
}

async fn store_forget(table: &str, id: &str, app: &str) -> Result<(), String> {
    let p = store().await.map_err(|e| e.to_string())?;
    p.call::<_, _, ()>("DeletePermission", &(table, id, app)).await.map_err(|e| e.to_string())
}

/// Everything the page shows but the firewall.
async fn load() -> Data {
    let mut d = Data::default();
    match store().await {
        Ok(p) => {
            for cat in Cat::ALL {
                let Some((table, id)) = cat.store() else { continue };
                // no entry yet is an error from the store: nothing asked
                let r: zbus::Result<(HashMap<String, Vec<String>>, zbus::zvariant::OwnedValue)> = p.call("Lookup", &(table, id)).await;
                if let Ok((perms, _)) = r {
                    let mut v: Vec<Stored> = perms.into_iter().filter(|(app, _)| !app.is_empty()).map(|(app, perms)| Stored { app, perms }).collect();
                    v.sort_by(|a, b| a.app.cmp(&b.app));
                    d.stored.insert(cat, v);
                }
            }
        }
        Err(e) => d.store_error = Some(e.to_string()),
    }
    let ids: Vec<String> = d.stored.values().flatten().map(|s| s.app.clone()).collect();
    let (sandboxes, apps) = tokio::task::spawn_blocking(move || {
        let sandboxes = sandboxes();
        let mut want = ids;
        want.extend(sandboxes.iter().map(|s| s.id.clone()));
        (sandboxes, app_infos(&want))
    })
    .await
    .unwrap_or_default();
    d.sandboxes = sandboxes;
    d.apps = apps;
    d.sandboxes.sort_by_key(|s| d.apps.get(&s.id).map_or_else(|| s.id.to_lowercase(), |a| a.name.to_lowercase()));
    d.prompts_installed = Path::new(PORTAL_FILE).exists();
    d.prompts_on = d.prompts_installed && apps::portal_for(ACCESS).as_deref() == Some("tern");
    d
}

fn flatpak_roots() -> [PathBuf; 2] {
    [tern_common::home().join(".local/share/flatpak"), PathBuf::from("/var/lib/flatpak")]
}

fn user_override(id: &str) -> PathBuf {
    tern_common::home().join(".local/share/flatpak/overrides").join(id)
}

/// Every installed Flatpak app's sandbox.
fn sandboxes() -> Vec<Sandbox> {
    let mut out: Vec<Sandbox> = Vec::new();
    for root in flatpak_roots() {
        let Ok(rd) = std::fs::read_dir(root.join("app")) else { continue };
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if out.iter().any(|s| s.id == id) {
                continue;
            }
            let Ok(meta) = std::fs::read_to_string(e.path().join("current/active/metadata")) else { continue };
            let system = std::fs::read_to_string(Path::new("/var/lib/flatpak/overrides").join(&id)).unwrap_or_default();
            let user = std::fs::read_to_string(user_override(&id)).unwrap_or_default();
            out.push(sandbox(&id, &meta, &system, &user));
        }
    }
    out
}

/// The holes after the manifest and system overrides, plus what your overrides add; and what
/// your overrides take away.
fn sandbox(id: &str, meta: &str, system: &str, user: &str) -> Sandbox {
    let mut holes: Vec<(String, String)> = Vec::new();
    let mut apply = |text: &str| {
        for (k, tokens) in context(text) {
            for t in tokens {
                match t.strip_prefix('!') {
                    Some(no) => holes.retain(|(hk, ht)| !(hk == &k && bare(ht) == bare(no))),
                    None => {
                        holes.retain(|(hk, ht)| !(hk == &k && bare(ht) == bare(&t)));
                        holes.push((k.clone(), t));
                    }
                }
            }
        }
    };
    apply(meta);
    apply(system);
    let mut revoked = Vec::new();
    for (k, tokens) in context(user) {
        for t in tokens {
            match t.strip_prefix('!') {
                Some(no) => revoked.push((k.clone(), bare(no).to_string())),
                None => {
                    if !holes.iter().any(|(hk, ht)| hk == &k && bare(ht) == bare(&t)) {
                        holes.push((k.clone(), t));
                    }
                }
            }
        }
    }
    // only what there is to take away
    revoked.retain(|(k, t)| holes.iter().any(|(hk, ht)| hk == k && bare(ht) == t));
    Sandbox { id: id.to_string(), holes, revoked }
}

/// A keyfile's [Context] section: key → its `;`-separated values.
fn context(text: &str) -> Vec<(String, Vec<String>)> {
    let mut in_ctx = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_ctx = l == "[Context]";
            continue;
        }
        if !in_ctx {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            out.push((k.trim().to_string(), v.split(';').map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).collect()));
        }
    }
    out
}

/// Give back or take away one hole in your Flatpak overrides for `app` (as `flatpak override
/// --user` would write it, but able to undo a take-away without resetting everything else).
fn set_hole(app: &str, key: &str, token: &str, allow: bool) -> Result<(), String> {
    if app.is_empty() || app.contains('/') || app.starts_with('.') {
        return Err("Not an app id".into());
    }
    let path = user_override(app);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let new = with_hole(&text, key, token, allow);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, new).map_err(|e| format!("{}: {e}", path.display()))
}

/// The override file's text with the change made.
fn with_hole(text: &str, key: &str, token: &str, allow: bool) -> String {
    let b = bare(token);
    let edit = |vals: &mut Vec<String>| {
        // drop whatever this file said about it, then take it away if asked
        vals.retain(|v| bare(v.trim_start_matches('!')) != b);
        if !allow {
            vals.push(format!("!{b}"));
        }
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let start = lines.iter().position(|l| l.trim() == "[Context]");
    let start = match start {
        Some(s) => s,
        None => {
            if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[Context]".into());
            lines.len() - 1
        }
    };
    let end = lines.iter().enumerate().skip(start + 1).find(|(_, l)| l.trim().starts_with('[')).map_or(lines.len(), |(i, _)| i);
    let at = (start + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key));
    match at {
        Some(i) => {
            let mut vals: Vec<String> = lines[i].split_once('=').unwrap().1.split(';').map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).collect();
            edit(&mut vals);
            if vals.is_empty() {
                lines.remove(i);
            } else {
                lines[i] = format!("{key}={};", vals.join(";"));
            }
        }
        None => {
            let mut vals = Vec::new();
            edit(&mut vals);
            if !vals.is_empty() {
                lines.insert(end, format!("{key}={};", vals.join(";")));
            }
        }
    }
    lines.join("\n") + "\n"
}

/// Names and icons for apps, by id (cached: looking icons up is slow).
fn app_infos(ids: &[String]) -> HashMap<String, AppInfo> {
    static CACHE: LazyLock<Mutex<HashMap<String, AppInfo>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut cache = CACHE.lock().unwrap();
    if ids.iter().any(|id| !cache.contains_key(id)) {
        let entries = apps::names_and_icons();
        let theme = icon_theme();
        for id in ids {
            if cache.contains_key(id) {
                continue;
            }
            let (name, icon) = entries.get(id).cloned().unwrap_or_else(|| (id.rsplit('.').next().unwrap_or(id).to_string(), Some(id.clone())));
            let icon = icon.and_then(|i| find_icon(&i, theme.as_deref())).or_else(|| find_icon(id, theme.as_deref()));
            cache.insert(id.clone(), AppInfo { name, icon });
        }
    }
    ids.iter().filter_map(|id| Some((id.clone(), cache.get(id)?.clone()))).collect()
}

fn icon_theme() -> Option<String> {
    let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
    (!s.is_empty()).then_some(s)
}

fn find_icon(name: &str, theme: Option<&str>) -> Option<PathBuf> {
    let p = Path::new(name);
    if p.is_absolute() {
        return p.exists().then(|| p.to_path_buf());
    }
    let mut b = freedesktop_icons::lookup(name).with_size(48).with_cache();
    if let Some(t) = theme {
        b = b.with_theme(t);
    }
    b.find().or_else(|| freedesktop_icons::lookup(name).with_size(48).with_cache().find())
}

/// `tern-settings --privacy-prompts on|off`: pick Tern's prompts (or GTK's) for apps' questions.
pub fn set_prompts(on: bool) -> Result<(), String> {
    if on && !Path::new(PORTAL_FILE).exists() {
        return Err(format!("{PORTAL_FILE} is missing: install it first"));
    }
    apps::set_portal_for(ACCESS, if on { "tern" } else { FALLBACK })
}

#[cfg(test)]
mod tests {
    use super::*;

    const META: &str = "[Application]\nname=x\n\n[Context]\nshared=ipc;network;\nsockets=wayland;pulseaudio;\ndevices=all;\nfilesystems=xdg-download;xdg-run/pipewire-0:ro;xdg-pictures:ro;\n\n[Session Bus Policy]\na=talk\n";

    #[test]
    fn reads_a_sandbox() {
        let s = sandbox("x", META, "", "[Context]\ndevices=!all;\nfilesystems=!xdg-pictures;home;\n");
        assert!(s.is_revoked("devices", "all"));
        assert!(s.is_revoked("filesystems", "xdg-pictures:ro"));
        assert!(!s.is_revoked("shared", "network"));
        assert!(s.holes.iter().any(|(k, t)| k == "filesystems" && t == "home"));
        let files: Vec<_> = s.holes.iter().filter(|(k, t)| Cat::Files.holds(k, t)).map(|(_, t)| t.as_str()).collect();
        assert_eq!(files, ["xdg-download", "xdg-pictures:ro", "home"]);
        assert!(s.holes.iter().any(|(k, t)| Cat::Camera.holds(k, t)));
        // a system override taking one away
        let s = sandbox("x", META, "[Context]\nshared=!network;\n", "");
        assert!(!s.holes.iter().any(|(k, t)| Cat::Network.holds(k, t)));
    }

    #[test]
    fn edits_an_override() {
        let t = with_hole("", "devices", "all", false);
        assert_eq!(t, "[Context]\ndevices=!all;\n");
        let t = with_hole(&t, "filesystems", "xdg-pictures:ro", false);
        assert!(t.contains("filesystems=!xdg-pictures;"));
        let t = with_hole(&t, "devices", "all", true);
        assert!(!t.contains("devices"));
        let other = "[Environment]\nA=1\n";
        let t = with_hole(other, "shared", "network", false);
        assert_eq!(t, "[Environment]\nA=1\n\n[Context]\nshared=!network;\n");
        let t = with_hole("[Context]\nfilesystems=home;!xdg-download;\n[Environment]\nA=1\n", "filesystems", "xdg-download", true);
        assert_eq!(t, "[Context]\nfilesystems=home;\n[Environment]\nA=1\n");
    }

    #[test]
    fn labels_and_values() {
        assert_eq!(hole_label("filesystems", "xdg-download/Torrents:ro"), "Downloads/Torrents (read only)");
        assert_eq!(hole_label("devices", "all"), "Every device (cameras, game controllers, security keys)");
        assert!(!is_folder("xdg-run/speech-dispatcher") && is_folder("/run/media") && !is_folder("/run/.heim_org.h5l.kcm-socket"));
        let loc = Stored { app: "a".into(), perms: vec!["EXACT".into(), "123".into()] };
        assert!(loc.allowed(Cat::Location));
        assert_eq!(store_value(Cat::Location, Some(&loc), false), ["NONE", "123"]);
        assert_eq!(store_value(Cat::Camera, None, true), ["yes"]);
        assert_eq!(normalise_port("8080"), "8080/tcp");
        assert_eq!(normalise_port("53/udp"), "53/udp");
    }
}
