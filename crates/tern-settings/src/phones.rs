//! The KDE Connect page: installing and turning it on, letting it through the firewall, this
//! computer's name, pairing devices, and what each may do. The talking to KDE Connect is in
//! kdeconnect.rs, shared with the shell, which shows the devices on the bar and in the overview.

use std::path::PathBuf;

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Length, Task};

use crate::firewall::{self, Firewall};
use crate::kdeconnect::{self, Cmd, Device, Pair, State};
use crate::ui::{self, El};
use crate::{Message, Page};

/// The ports KDE Connect listens on, TCP and UDP.
const PORTS: (u32, u32) = (1714, 1764);

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(State),
    FirewallRead(Firewall),
    SetUp,
    /// Install sshfs, for browsing a phone's files.
    SetUpFiles,
    Power(bool),
    Name(String),
    SaveName,
    Address(String),
    AddAddress,
    RemoveAddress(String),
    Run(Cmd),
    /// Ask before unpairing (or, with none, don't).
    Unpair(Option<String>),
    /// Show or hide a device's features.
    Open(String),
    Features(String, Vec<(String, bool)>),
    AllowFirewall,
    Allowed(Result<(), String>),
    OpenApp,
    Done(Result<String, String>),
}

fn m(msg: Msg) -> Message {
    Message::Phones(msg)
}

#[derive(Default)]
pub struct Phones {
    now: Option<State>,
    firewall: Option<Firewall>,
    /// The name being typed; `None` until it's touched.
    name: Option<String>,
    address: String,
    busy: bool,
    unpairing: Option<String>,
    /// The device whose features are open, and each one on or off.
    open: Option<String>,
    features: Vec<(String, bool)>,
    status: Option<Result<String, String>>,
}

impl Phones {
    /// For the page's drawing: a paired device (a connected one first) and how it is.
    pub fn summary(&self) -> Option<(String, String, bool)> {
        let s = self.now.as_ref()?;
        let d = s.connected().or_else(|| s.paired().next())?;
        Some((d.name.clone(), d.status(), d.reachable))
    }

    pub fn refresh(&self) -> Task<Message> {
        Task::perform(kdeconnect::read(), |s| m(Msg::Loaded(s)))
    }

    fn read_firewall() -> Task<Message> {
        Task::perform(async { tokio::task::spawn_blocking(firewall::read).await.unwrap_or(Firewall::None(None)) }, |f| m(Msg::FirewallRead(f)))
    }

    pub fn opened(&mut self) -> Task<Message> {
        Task::batch([self.refresh(), Phones::read_firewall()])
    }

    fn run(&mut self, cmd: Cmd) -> Task<Message> {
        self.busy = true;
        self.status = None;
        Task::perform(kdeconnect::run(cmd), |r| m(Msg::Done(r)))
    }

    /// Read the open device's features again.
    fn read_features(&self) -> Task<Message> {
        let device = self.open.as_ref().and_then(|id| self.now.as_ref()?.devices.iter().find(|d| d.id == *id));
        let Some(d) = device else { return Task::none() };
        let id = d.id.clone();
        Task::perform(kdeconnect::features(d.id.clone(), d.supported.clone()), move |f| m(Msg::Features(id.clone(), f)))
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Loaded(s) => self.now = Some(s),
            Msg::FirewallRead(f) => self.firewall = Some(f),
            Msg::SetUp => {
                self.status = Some(match install("kdeconnect sshfs", "kdeconnect sshfs", "kde-connect fuse-sshfs", "kdeconnect-kde sshfs") {
                    Some(s) => crate::term::run(&s, &[]).map(|_| "Finish in the terminal, then turn KDE Connect on here".into()),
                    None => Err("Install KDE Connect with your system's package manager, then turn it on here".into()),
                })
            }
            Msg::SetUpFiles => {
                self.status = Some(match install("sshfs", "sshfs", "fuse-sshfs", "sshfs") {
                    Some(s) => crate::term::run(&s, &[]).map(|_| "Finish in the terminal; Browse files then shows with your phone".into()),
                    None => Err("Install sshfs with your system's package manager".into()),
                })
            }
            Msg::Power(on) => {
                // whether it starts with the session, then now
                if let Err(e) = set_autostart(on) {
                    self.status = Some(Err(e));
                    return Task::none();
                }
                return self.run(if on { Cmd::Start } else { Cmd::Stop });
            }
            Msg::Name(n) => self.name = Some(n),
            Msg::SaveName => {
                let Some(n) = self.name.take().map(|n| n.trim().to_string()).filter(|n| valid_name(n)) else { return Task::none() };
                return self.run(Cmd::Name(n));
            }
            Msg::Address(a) => self.address = a,
            Msg::AddAddress => {
                let a = self.address.trim().to_string();
                if !valid_address(&a) {
                    return Task::none();
                }
                self.address.clear();
                let mut all = self.now.as_ref().map(|s| s.addresses.clone()).unwrap_or_default();
                if !all.contains(&a) {
                    all.push(a);
                }
                return self.run(Cmd::Addresses(all));
            }
            Msg::RemoveAddress(a) => {
                let mut all = self.now.as_ref().map(|s| s.addresses.clone()).unwrap_or_default();
                all.retain(|x| *x != a);
                return self.run(Cmd::Addresses(all));
            }
            Msg::Run(c) => {
                if matches!(c, Cmd::Unpair(_)) {
                    self.unpairing = None;
                    self.open = None;
                }
                // show the switch where it was put straight away
                if let Cmd::Feature(_, p, on) = &c {
                    self.features.iter_mut().filter(|f| f.0 == *p).for_each(|f| f.1 = *on);
                }
                return self.run(c);
            }
            Msg::Unpair(id) => self.unpairing = id,
            Msg::Open(id) => {
                self.open = if self.open.as_deref() == Some(&id) { None } else { Some(id) };
                self.features.clear();
                return self.read_features();
            }
            Msg::Features(id, f) => {
                if self.open.as_deref() == Some(&id) {
                    self.features = f;
                }
            }
            Msg::AllowFirewall => {
                let cmds = self.firewall.as_ref().map(allow_commands).unwrap_or_default();
                self.busy = true;
                self.status = None;
                return Task::perform(
                    async move {
                        for c in cmds {
                            firewall::run(c).await?;
                        }
                        Ok(())
                    },
                    |r| m(Msg::Allowed(r)),
                );
            }
            Msg::Allowed(r) => {
                self.busy = false;
                self.status = Some(r.map(|_| "The firewall lets KDE Connect in".into()));
                return Phones::read_firewall();
            }
            Msg::OpenApp => {
                if let Err(e) = std::process::Command::new("kdeconnect-app").spawn() {
                    self.status = Some(Err(format!("Couldn't open KDE Connect's app: {e}")));
                }
            }
            Msg::Done(r) => {
                self.busy = false;
                self.status = match r {
                    Ok(s) if s.is_empty() => None,
                    r => Some(r),
                };
                return Task::batch([self.refresh(), self.read_features()]);
            }
        }
        Task::none()
    }

    pub fn view(&self) -> El {
        let Some(s) = &self.now else { return text("Asking KDE Connect…").color(ui::dim()).into() };
        let idle = !self.busy;
        let does = "Your phone and computer together: ring a lost phone, send files and the clipboard, see its notifications and battery, and read and send texts";
        let mut page = column![].spacing(12);
        if !s.installed {
            page = page.push(ui::section("KDE CONNECT")).push(ui::card(ui::row_with("KDE Connect isn't installed", does, ui::action("Set up", Some(m(Msg::SetUp))))));
            return self.with_status(page).into();
        }

        let mut main = column![ui::toggle_row("KDE Connect", if s.running { "On, and starts when you log in" } else { does }, s.running, move |b| if idle { m(Msg::Power(b)) } else { Message::Noop })];
        if !s.running {
            page = page.push(ui::section("KDE CONNECT")).push(ui::card(main));
            return self.with_status(page).into();
        }
        let name = self.name.as_ref().unwrap_or(&s.name);
        let can_save = idle && *name != s.name && valid_name(name.trim());
        main = main.push(ui::divider()).push(ui::row_with(
            "This computer's name",
            "What your phone calls it",
            row![
                text_input("My computer", name).on_input(|t| m(Msg::Name(t))).on_submit_maybe(can_save.then(|| m(Msg::SaveName))).size(ui::SIZE).width(200).padding([6, 8]).style(ui::input_style(!valid_name(name.trim()))),
                ui::action("Save", can_save.then(|| m(Msg::SaveName))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ));
        match self.firewall.as_ref().map(allowed) {
            Some(Some(false)) => {
                main = main.push(ui::divider()).push(ui::row_with("The firewall may be in the way", "It doesn't let KDE Connect in, so devices may not find this computer. Allowing it asks for your password", ui::action("Allow", idle.then(|| m(Msg::AllowFirewall)))));
            }
            // ufw's rules can't be read without a password
            Some(None) => {
                main = main.push(ui::divider()).push(ui::row_with("Firewall", "If devices don't find this computer, let KDE Connect through ufw. Asks for your password", ui::action("Allow", idle.then(|| m(Msg::AllowFirewall)))));
            }
            _ => {}
        }
        page = page.push(ui::section("KDE CONNECT")).push(ui::card(main));

        // your devices
        let paired: Vec<&Device> = s.paired().collect();
        if !paired.is_empty() {
            let mut list = column![];
            for (i, d) in paired.iter().enumerate() {
                if i > 0 {
                    list = list.push(ui::divider());
                }
                list = list.push(self.device_row(d));
                if self.open.as_deref() == Some(d.id.as_str()) {
                    list = list.push(self.features_list(d));
                }
            }
            page = page.push(ui::section("YOUR DEVICES")).push(ui::card(list));
        }

        // pairing
        let mut add = column![ui::row_with(
            "Pair a device",
            "Install KDE Connect on your phone (Google Play, F-Droid or the App Store), join the same network and open it. It shows here",
            ui::action("Look again", idle.then(|| m(Msg::Run(Cmd::Refresh)))),
        )];
        for d in s.devices.iter().filter(|d| d.pair != Pair::Yes && (d.reachable || d.pair != Pair::No)) {
            add = add.push(ui::divider()).push(self.new_row(d));
        }
        let addr_ok = idle && valid_address(self.address.trim());
        add = add.push(ui::divider()).push(ui::row_with(
            "By address",
            "For one that doesn't show, on another part of your network or a VPN: its IP address",
            row![
                text_input("192.168.1.20", &self.address).on_input(|t| m(Msg::Address(t))).on_submit_maybe(addr_ok.then(|| m(Msg::AddAddress))).font(ui::mono()).size(ui::SIZE).width(170).padding([6, 8]).style(ui::input_style(false)),
                ui::action("Add", addr_ok.then(|| m(Msg::AddAddress))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ));
        for a in &s.addresses {
            add = add.push(ui::row_with(a, "Looked for at this address", ui::action("Remove", idle.then(|| m(Msg::RemoveAddress(a.clone()))))));
        }
        if let Some(b) = s.links.iter().find(|l| l.id == "bluetooth") {
            add = add.push(ui::divider()).push(ui::toggle_row("Bluetooth too", "Reach devices over Bluetooth when they aren't on your network. KDE Connect calls this a beta", b.on, move |on| if idle { m(Msg::Run(Cmd::Link("bluetooth".into(), on))) } else { Message::Noop }));
        }
        page = page.push(ui::section("ADD A DEVICE")).push(ui::card(add));

        let mut more = column![];
        if !kdeconnect::can_browse() {
            more = more.push(ui::row_with("Browse your phone's files", "Opens its storage in the files app. Needs sshfs, which isn't installed", ui::action("Install", Some(m(Msg::SetUpFiles))))).push(ui::divider());
        }
        more = more
            .push(ui::row_with(
                "On the bar and in the overview",
                "Your phone shows on UniBar, and beside Wallpaper on the side panel's Settings card, once it's paired",
                row![ui::action("UniBar", Some(Message::Page(Page::UniBar))), ui::action("Overview", Some(Message::Page(Page::Overview)))].spacing(8),
            ))
            .push(ui::divider())
            .push(ui::row_with("KDE Connect's own app", "For commands your phone can run here, and each feature's finer settings", ui::action("Open", Some(m(Msg::OpenApp)))));
        page = page.push(ui::section("MORE")).push(ui::card(more));
        self.with_status(page).into()
    }

    fn device_row(&self, d: &Device) -> El {
        let idle = !self.busy;
        let words = column![text(d.name.clone()).color(ui::text_colour()), text(format!("{} · {}", d.kind_name(), d.status())).size(ui::SIZE - 2.0).color(if d.reachable { ui::accent() } else { ui::dim() })].spacing(2).width(Length::Fill);
        let r = row![words].spacing(8).align_y(Alignment::Center).padding([10, 0]);
        if self.unpairing.as_deref() == Some(d.id.as_str()) {
            return r.push(text("Unpair it?").size(ui::SIZE - 1.0).color(ui::dim())).push(ui::action("Keep", Some(m(Msg::Unpair(None))))).push(ui::action("Unpair", idle.then(|| m(Msg::Run(Cmd::Unpair(d.id.clone())))))).into();
        }
        let mut r = r;
        if d.has("findmyphone") {
            r = r.push(ui::action("Ring", idle.then(|| m(Msg::Run(Cmd::Ring(d.id.clone()))))));
        }
        if d.has("ping") {
            r = r.push(ui::action("Ping", idle.then(|| m(Msg::Run(Cmd::Ping(d.id.clone()))))));
        }
        r.push(ui::action(if self.open.as_deref() == Some(d.id.as_str()) { "Features ▴" } else { "Features ▾" }, Some(m(Msg::Open(d.id.clone()))))).push(ui::action("Unpair", idle.then(|| m(Msg::Unpair(Some(d.id.clone())))))).into()
    }

    /// Each feature of the open device, on or off.
    fn features_list(&self, d: &Device) -> El {
        let mut col = column![text("What this device and computer may do together").size(ui::SIZE - 2.0).color(ui::dim())].padding(iced::Padding { left: 14.0, bottom: 10.0, ..Default::default() });
        if d.supported.is_empty() {
            return col.push(text("Its features show once it's connected").size(ui::SIZE - 1.0).color(ui::dim())).into();
        }
        let mut known: Vec<(&'static str, &'static str, &(String, bool))> = self.features.iter().filter_map(|f| about(&f.0).map(|(n, h)| (n, h, f))).collect();
        known.sort_by_key(|k| k.0);
        for (name, hint, (plugin, on)) in known {
            let (id, plugin) = (d.id.clone(), plugin.clone());
            col = col.push(ui::toggle_row(name, hint, *on, move |b| m(Msg::Run(Cmd::Feature(id.clone(), plugin.clone(), b)))));
        }
        col.into()
    }

    /// A device that isn't paired.
    fn new_row(&self, d: &Device) -> El {
        let idle = !self.busy;
        let id = d.id.clone();
        let key = d.key.clone().unwrap_or_default();
        let check = if key.is_empty() { String::new() } else { format!(". Check it shows {key} too") };
        match d.pair {
            Pair::Asks => ui::row_with(
                &d.name,
                &format!("Wants to pair with this computer{check}"),
                row![ui::action("Reject", idle.then(|| m(Msg::Run(Cmd::Cancel(id.clone()))))), ui::action("Accept", idle.then(|| m(Msg::Run(Cmd::Accept(id.clone())))))].spacing(8),
            ),
            Pair::Asked => ui::row_with(&d.name, &format!("Accept it on the {}{check}", d.kind_name().to_lowercase()), ui::action("Cancel", idle.then(|| m(Msg::Run(Cmd::Cancel(id)))))),
            _ => ui::row_with(&d.name, d.kind_name(), ui::action("Pair", idle.then(|| m(Msg::Run(Cmd::Pair(id)))))),
        }
    }

    fn with_status<'a>(&self, page: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
        match &self.status {
            Some(Ok(s)) => page.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => page.push(text(e.clone()).color(ui::error())),
            None => page,
        }
    }
}

/// A feature (KDE Connect's plugin id) in words; `None` for ones with nothing to choose, or that
/// Tern doesn't know (KDE Connect's own app lists every one).
fn about(plugin: &str) -> Option<(&'static str, &'static str)> {
    Some(match plugin.strip_prefix("kdeconnect_")? {
        "battery" => ("Battery", "Show its battery level here"),
        "clipboard" => ("Clipboard", "Share what you copy between the two"),
        "connectivity_report" => ("Signal", "Show its mobile network"),
        "contacts" => ("Contacts", "Names from its contacts, for messages and calls"),
        "findmyphone" => ("Ring it", "Make it ring when you can't find it"),
        "findthisdevice" => ("Ring this computer", "Let it make this computer play a sound"),
        "lockdevice" => ("Lock", "Lock and unlock each other"),
        "mousepad" => ("Mouse and keyboard", "Let it move the pointer and type here"),
        "mpriscontrol" => ("Control music here", "Let it play, pause and skip what's playing here"),
        "mprisremote" => ("Its music", "Show and control what it's playing"),
        "notifications" => ("Its notifications", "Show its notifications here"),
        "pausemusic" => ("Pause for calls", "Pause music here while it's on a call"),
        "ping" => ("Ping", "Send each other a test message"),
        "presenter" => ("Presentation remote", "Let it change slides and point here"),
        "remotecontrol" => ("Control it", "Move its pointer from here"),
        "remotekeyboard" => ("Type on it", "Use this keyboard to type on it"),
        "runcommand" => ("Run commands here", "Let it run the commands you've set up in KDE Connect's app"),
        "sendnotifications" => ("Notifications from here", "Show this computer's notifications on it"),
        "sftp" => ("Browse its files", "Open its storage in the files app"),
        "share" => ("Files and links", "Send files, links and text to each other"),
        "sms" => ("Messages", "Read and send its texts from here"),
        "systemvolume" => ("Volume", "Let it change the volume here"),
        "telephony" => ("Calls", "Show who's calling"),
        _ => return None,
    })
}

fn valid_name(n: &str) -> bool {
    // the rules KDE Connect's devices hold names to
    (1..=32).contains(&n.chars().count()) && !n.chars().any(|c| "\"',;:.!?()[]<>".contains(c) || c.is_control())
}

/// An IP address or a host name.
fn valid_address(a: &str) -> bool {
    a.parse::<std::net::IpAddr>().is_ok() || (a.len() <= 253 && a.chars().any(|c| c.is_ascii_alphabetic()) && !a.contains(':') && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && !a.starts_with(['-', '.']))
}

/// The script that installs packages by each package manager's names (in a terminal: it needs
/// your password).
fn install(pacman: &str, apt: &str, dnf: &str, zypper: &str) -> Option<String> {
    let has = |cmd: &str| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()));
    let (cmd, names) = [("pacman -S --needed", pacman), ("apt-get install", apt), ("dnf install", dnf), ("zypper install", zypper)].into_iter().find(|(c, _)| has(c.split(' ').next().unwrap_or_default()))?;
    Some(format!("sudo {cmd} {names} && echo && echo 'Installed.'"))
}

/// Whether the firewall lets KDE Connect in; `None` when that can't be told.
fn allowed(f: &Firewall) -> Option<bool> {
    match f {
        Firewall::Firewalld(f) if f.running => Some(f.zone == "trusted" || f.services.iter().any(|s| s == "kdeconnect" || s == "kde-connect") || ["tcp", "udp"].iter().all(|p| f.ports.iter().any(|x| covers(x, p)))),
        Firewall::Ufw(u) if u.active && !u.incoming.eq_ignore_ascii_case("ACCEPT") => None,
        _ => Some(true),
    }
}

/// Does "1025-65535/tcp" cover KDE Connect's ports for `proto`?
fn covers(rule: &str, proto: &str) -> bool {
    let Some((ports, p)) = rule.split_once('/') else { return false };
    let (a, b) = ports.split_once('-').unwrap_or((ports, ports));
    p == proto && a.parse::<u32>().is_ok_and(|a| a <= PORTS.0) && b.parse::<u32>().is_ok_and(|b| b >= PORTS.1)
}

fn allow_commands(f: &Firewall) -> Vec<Vec<String>> {
    let (a, b) = PORTS;
    match f {
        Firewall::Firewalld(f) if f.known.iter().any(|s| s == "kdeconnect") => firewall::firewalld_allow(&f.zone, "kdeconnect", true),
        Firewall::Firewalld(f) => ["tcp", "udp"].iter().flat_map(|p| firewall::firewalld_allow(&f.zone, &format!("{a}-{b}/{p}"), true)).collect(),
        Firewall::Ufw(_) => ["tcp", "udp"].iter().flat_map(|p| firewall::ufw_allow(&format!("{a}:{b}/{p}"))).collect(),
        Firewall::None(_) => vec![],
    }
}

const MARK: &str = "# Written by Tern Settings: KDE Connect is turned off";

/// Your autostart file for KDE Connect with it on or off: `None` for no file, which leaves the
/// system's one to start it.
fn autostart_text(old: Option<&str>, on: bool) -> Option<String> {
    let old = old.filter(|t| !t.starts_with(MARK));
    match (old, on) {
        (None, true) => None,
        (None, false) => Some(format!("{MARK}\n[Desktop Entry]\nType=Application\nName=KDE Connect\nExec=kdeconnectd\nHidden=true\n")),
        // one of your own: just the line that turns it off
        (Some(t), on) => {
            let mut out: Vec<&str> = t.lines().filter(|l| !l.trim_start().starts_with("Hidden=")).collect();
            if !on {
                let at = out.iter().position(|l| l.trim() == "[Desktop Entry]").map_or(out.len(), |i| i + 1);
                out.insert(at, "Hidden=true");
            }
            Some(out.join("\n") + "\n")
        }
    }
}

/// Start KDE Connect with the session, or don't.
fn set_autostart(on: bool) -> Result<(), String> {
    let conf = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| tern_common::home().join(".config"));
    let file = conf.join("autostart/org.kde.kdeconnect.daemon.desktop");
    let old = std::fs::read_to_string(&file).ok();
    let done = match autostart_text(old.as_deref(), on) {
        Some(t) => std::fs::create_dir_all(conf.join("autostart")).and_then(|_| std::fs::write(&file, t)),
        None if old.is_some() => std::fs::remove_file(&file),
        None => Ok(()),
    };
    done.map_err(|e| format!("Couldn't write {}: {e}", file.display()))
}

/// `tern-settings --send-files DEVICE`: ask for files and send them, for the shell (which has no
/// file dialog of its own). Says so in a notification when it can't.
pub fn send_files(device: &str) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let r = rt.block_on(async {
        let files = crate::portal::pick_files("Send to your device").await?;
        if files.is_empty() {
            return Ok(());
        }
        kdeconnect::run(Cmd::Send(device.to_string(), files)).await.map(|_| ())
    });
    if let Err(e) = &r {
        let _ = std::process::Command::new("notify-send").args(["--app-name=KDE Connect", "--icon=kdeconnect", "Couldn't send the files", e]).status();
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firewall::{Firewalld, Ufw};

    #[test]
    fn firewall_lets_it_in() {
        let f = |services: &[&str], ports: &[&str]| Firewall::Firewalld(Firewalld { running: true, zone: "public".into(), services: services.iter().map(|s| s.to_string()).collect(), ports: ports.iter().map(|s| s.to_string()).collect(), ..Default::default() });
        assert_eq!(allowed(&f(&["ssh"], &[])), Some(false));
        assert_eq!(allowed(&f(&["ssh", "kdeconnect"], &[])), Some(true));
        assert_eq!(allowed(&f(&[], &["1025-65535/tcp", "1025-65535/udp"])), Some(true));
        assert_eq!(allowed(&f(&[], &["1714-1764/tcp"])), Some(false));
        assert_eq!(allowed(&Firewall::Firewalld(Firewalld::default())), Some(true));
        assert_eq!(allowed(&Firewall::Ufw(Ufw { active: true, incoming: "DROP".into() })), None);
        // by its service when firewalld knows it, else its ports
        assert_eq!(allow_commands(&f(&[], &[])).len(), 4);
        let known = Firewall::Firewalld(Firewalld { running: true, zone: "home".into(), known: vec!["kdeconnect".into()], ..Default::default() });
        assert_eq!(allow_commands(&known)[0], ["firewall-cmd", "--zone=home", "--add-service=kdeconnect"]);
        assert_eq!(allow_commands(&Firewall::Ufw(Ufw::default()))[1], ["pkexec", "ufw", "allow", "1714:1764/udp"]);
    }

    #[test]
    fn autostart_on_and_off() {
        let off = autostart_text(None, false).unwrap();
        assert!(off.contains("Hidden=true"));
        assert_eq!(autostart_text(Some(&off), true), None);
        assert_eq!(autostart_text(None, true), None);
        // a file of yours is kept, with only that line changed
        let own = "[Desktop Entry]\nExec=mine\n";
        let off = autostart_text(Some(own), false).unwrap();
        assert_eq!(off, "[Desktop Entry]\nHidden=true\nExec=mine\n");
        assert_eq!(autostart_text(Some(&off), true).unwrap(), own);
    }

    #[test]
    fn names_and_addresses() {
        assert!(valid_name("Alex's laptop".replace('\'', "").as_str()) && !valid_name("") && !valid_name("a:b") && !valid_name(&"x".repeat(33)));
        assert!(valid_address("192.168.1.20") && valid_address("fe80::1") && valid_address("phone.lan"));
        assert!(!valid_address("") && !valid_address("192.168.1") && !valid_address("a b") && !valid_address("-x"));
    }
}
