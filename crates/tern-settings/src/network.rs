//! The Network page: Wi-Fi (on or off, and the networks it remembers), wired connections, VPNs
//! (WireGuard and NetworkManager's VPN plugins, imported from a file; ones another app runs,
//! like Tailscale, shown as they are), sharing the connection as a hotspot, and a connection's
//! IP address and DNS. All through NetworkManager's `nmcli`. Picking a new Wi-Fi network stays
//! in the bar's Wi-Fi menu, which lists what's in range.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Length, Task};

use crate::Message;
use crate::ui::{self, El};

/// The connection nmcli's hotspot command makes, found again by this name.
const HOTSPOT: &str = "Hotspot";

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Wifi,
    Wired,
    WireGuard,
    /// A VPN plugin's, with the plugin's short name ("openvpn").
    Vpn(String),
    Other(String),
}

impl Kind {
    fn from_nm(t: &str) -> Kind {
        match t {
            "802-11-wireless" | "wifi" => Kind::Wifi,
            "802-3-ethernet" | "ethernet" => Kind::Wired,
            "wireguard" => Kind::WireGuard,
            "vpn" => Kind::Vpn(String::new()),
            t => Kind::Other(t.to_string()),
        }
    }

    fn is_vpn(&self) -> bool {
        matches!(self, Kind::WireGuard | Kind::Vpn(_))
    }

    fn label(&self) -> String {
        match self {
            Kind::Wifi => "Wi-Fi".into(),
            Kind::Wired => "Wired".into(),
            Kind::WireGuard => "WireGuard".into(),
            Kind::Vpn(p) if p.is_empty() => "VPN".into(),
            Kind::Vpn(p) => vpn_plugin_name(p),
            Kind::Other(t) => t.clone(),
        }
    }
}

/// "openvpn" → "OpenVPN".
fn vpn_plugin_name(p: &str) -> String {
    match p {
        "openvpn" => "OpenVPN".into(),
        "openconnect" => "OpenConnect".into(),
        "vpnc" => "Cisco (vpnc)".into(),
        "strongswan" | "libreswan" => "IPsec".into(),
        "l2tp" => "L2TP".into(),
        "pptp" => "PPTP".into(),
        "fortisslvpn" => "Fortinet".into(),
        p => p.to_string(),
    }
}

/// A connection NetworkManager keeps.
#[derive(Debug, Clone, PartialEq)]
pub struct Conn {
    pub name: String,
    pub uuid: String,
    pub kind: Kind,
    /// The device it's up on.
    pub device: Option<String>,
    pub active: bool,
    pub autoconnect: bool,
}

/// A network device and what it has now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub name: String,
    /// nmcli's type: "wifi", "ethernet", "tun"…
    pub kind: String,
    /// nmcli's state: "connected", "disconnected", "unavailable", "connected (externally)"…
    pub state: String,
    pub connection: Option<String>,
    pub addresses: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    pub mac: String,
    /// Ethernet's link speed, in Mb/s.
    pub speed: Option<u32>,
}

impl Device {
    fn connected(&self) -> bool {
        self.state.starts_with("connected")
    }
}

/// What NetworkManager says now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub installed: bool,
    pub running: bool,
    pub wifi_on: bool,
    pub devices: Vec<Device>,
    pub conns: Vec<Conn>,
    /// The hotspot's name and password, when one has been set up.
    pub hotspot: Option<(String, String)>,
    /// VPN plugins installed ("openvpn", …).
    pub plugins: Vec<String>,
}

impl Snapshot {
    fn hotspot_on(&self) -> bool {
        self.conns.iter().any(|c| c.name == HOTSPOT && c.active)
    }

    fn wifi_device(&self) -> Option<&Device> {
        self.devices.iter().find(|d| d.kind == "wifi")
    }

    /// The connection in use, for the page's drawing: its name, kind and address.
    fn main(&self) -> Option<(String, String, String)> {
        let d = self.devices.iter().filter(|d| d.connected() && (d.kind == "ethernet" || d.kind == "wifi")).min_by_key(|d| d.kind != "ethernet")?;
        let conn = d.connection.clone().unwrap_or_else(|| d.name.clone());
        let kind = if d.kind == "ethernet" { "Wired" } else if conn == HOTSPOT { "Hotspot" } else { "Wi-Fi" };
        Some((conn, kind.into(), d.addresses.first().map(|a| a.split('/').next().unwrap_or(a).to_string()).unwrap_or_default()))
    }
}

/// A connection's IPv4 settings, being edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ip {
    pub uuid: String,
    pub name: String,
    /// Read from NetworkManager yet.
    pub loaded: bool,
    pub manual: bool,
    /// address/prefix
    pub address: String,
    pub gateway: String,
    /// Space or comma separated; empty uses the network's.
    pub dns: String,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Box<Snapshot>),
    WifiOn(bool),
    Up(String),
    Down(String),
    AutoConnect(String, bool),
    /// Ask before forgetting or removing; `ForgetSure` does it.
    Forget(String),
    ForgetSure(String),
    DeviceConnect(String),
    Import,
    Imported(Result<Option<PathBuf>, String>),
    HotspotName(String),
    HotspotPassword(String),
    Hotspot(bool),
    /// Open (or close, when it's open) a connection's IP settings.
    EditIp(String, String),
    IpLoaded(Ip),
    IpManual(bool),
    IpAddress(String),
    IpGateway(String),
    IpDns(String),
    IpSave,
    MoreSettings,
    Done(Result<String, String>),
}

fn m(msg: Msg) -> Message {
    Message::Network(msg)
}

pub struct Network {
    now: Option<Snapshot>,
    busy: Option<String>,
    status: Option<Result<String, String>>,
    forgetting: Option<String>,
    hotspot_name: String,
    hotspot_password: String,
    ip: Option<Ip>,
}

impl Network {
    pub fn new() -> Network {
        Network { now: None, busy: None, status: None, forgetting: None, hotspot_name: String::new(), hotspot_password: String::new(), ip: None }
    }

    /// For the page's drawing: the connection in use (name, kind, address) and the VPN that's up.
    pub fn summary(&self) -> (Option<(String, String, String)>, Option<String>) {
        let Some(s) = &self.now else { return (None, None) };
        let vpn = s.conns.iter().find(|c| c.active && c.kind.is_vpn()).map(|c| c.name.clone()).or_else(|| s.devices.iter().find(|d| external_vpn(d)).map(|d| vpn_device_name(&d.name)));
        (s.main(), vpn)
    }

    pub fn refresh(&self) -> Task<Message> {
        Task::perform(async { tokio::task::spawn_blocking(read).await.unwrap_or_default() }, |s| m(Msg::Loaded(Box::new(s))))
    }

    pub fn opened(&mut self) -> Task<Message> {
        self.status = None;
        self.refresh()
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Loaded(s) => {
                // the hotspot's saved name and password, until they're being typed
                if let Some((name, pass)) = &s.hotspot {
                    if self.hotspot_name.is_empty() {
                        self.hotspot_name = name.clone();
                    }
                    if self.hotspot_password.is_empty() {
                        self.hotspot_password = pass.clone();
                    }
                }
                if self.hotspot_name.is_empty() {
                    self.hotspot_name = format!("{} hotspot", hostname());
                }
                if self.hotspot_password.is_empty() {
                    self.hotspot_password = new_password();
                }
                // a connection whose settings are open was removed
                if self.ip.as_ref().is_some_and(|ip| !s.conns.iter().any(|c| c.uuid == ip.uuid)) {
                    self.ip = None;
                }
                self.now = Some(*s);
            }
            Msg::WifiOn(on) => {
                if let Some(s) = &mut self.now {
                    s.wifi_on = on;
                }
                return self.run(if on { "Turning Wi-Fi on" } else { "Turning Wi-Fi off" }, vec![v(&["nmcli", "radio", "wifi", if on { "on" } else { "off" }])], if on { "Wi-Fi is on" } else { "Wi-Fi is off" });
            }
            Msg::Up(uuid) => {
                let name = self.name_of(&uuid);
                return self.run(&format!("Connecting to {name}"), vec![v(&["nmcli", "connection", "up", "uuid", &uuid])], &format!("Connected to {name}"));
            }
            Msg::Down(uuid) => {
                let name = self.name_of(&uuid);
                return self.run(&format!("Disconnecting {name}"), vec![v(&["nmcli", "connection", "down", "uuid", &uuid])], &format!("Disconnected {name}"));
            }
            Msg::AutoConnect(uuid, on) => {
                if let Some(c) = self.now.as_mut().and_then(|s| s.conns.iter_mut().find(|c| c.uuid == uuid)) {
                    c.autoconnect = on;
                }
                let name = self.name_of(&uuid);
                let said = if on { format!("{name} connects by itself") } else { format!("{name} only connects when you pick it") };
                return self.run("Saving", vec![v(&["nmcli", "connection", "modify", "uuid", &uuid, "connection.autoconnect", if on { "yes" } else { "no" }])], &said);
            }
            Msg::Forget(uuid) => self.forgetting = (!uuid.is_empty()).then_some(uuid),
            Msg::ForgetSure(uuid) => {
                self.forgetting = None;
                let name = self.name_of(&uuid);
                return self.run(&format!("Removing {name}"), vec![v(&["nmcli", "connection", "delete", "uuid", &uuid])], &format!("Removed {name}"));
            }
            Msg::DeviceConnect(dev) => return self.run(&format!("Connecting {dev}"), vec![v(&["nmcli", "device", "connect", &dev])], &format!("{dev} is connected")),
            Msg::Import => return Task::perform(crate::portal::pick_vpn(), |r| m(Msg::Imported(r))),
            Msg::Imported(Ok(None)) => {}
            Msg::Imported(Err(e)) => self.status = Some(Err(format!("No file dialog: {e}"))),
            Msg::Imported(Ok(Some(file))) => {
                let plugins = self.now.as_ref().map(|s| s.plugins.clone()).unwrap_or_default();
                match import_command(&file, &plugins) {
                    Ok(cmd) => {
                        let name = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        return self.run(&format!("Adding {name}"), vec![cmd], &format!("Added {name}. Connect it below"));
                    }
                    Err(e) => self.status = Some(Err(e)),
                }
            }
            Msg::HotspotName(t) => self.hotspot_name = t,
            Msg::HotspotPassword(t) => self.hotspot_password = t,
            Msg::Hotspot(true) => {
                let Some(dev) = self.now.as_ref().and_then(|s| s.wifi_device()).map(|d| d.name.clone()) else { return Task::none() };
                let (name, pass) = (self.hotspot_name.trim().to_string(), self.hotspot_password.clone());
                // made again each time, so the name and password typed here are the ones used
                let mut cmds = vec![];
                if self.now.as_ref().is_some_and(|s| s.hotspot.is_some()) {
                    cmds.push(v(&["nmcli", "connection", "delete", "id", HOTSPOT]));
                }
                cmds.push(v(&["nmcli", "device", "wifi", "hotspot", "ifname", &dev, "con-name", HOTSPOT, "ssid", &name, "password", &pass]));
                return self.run("Starting the hotspot", cmds, &format!("Sharing this computer's connection as {name}"));
            }
            Msg::Hotspot(false) => return self.run("Stopping the hotspot", vec![v(&["nmcli", "connection", "down", "id", HOTSPOT])], "The hotspot is off"),
            Msg::EditIp(uuid, name) => {
                if self.ip.as_ref().is_some_and(|ip| ip.uuid == uuid) {
                    self.ip = None;
                    return Task::none();
                }
                self.ip = Some(Ip { uuid: uuid.clone(), name, ..Default::default() });
                return Task::perform(async move { tokio::task::spawn_blocking(move || read_ip(&uuid)).await.ok().flatten() }, |ip| match ip {
                    Some(ip) => m(Msg::IpLoaded(ip)),
                    None => m(Msg::Done(Err("Couldn't read the connection's settings".into()))),
                });
            }
            Msg::IpLoaded(mut ip) => {
                if let Some(open) = &self.ip
                    && open.uuid == ip.uuid
                {
                    ip.name = open.name.clone();
                    self.ip = Some(ip);
                }
            }
            Msg::IpManual(b) => self.edit(|ip| ip.manual = b),
            Msg::IpAddress(t) => self.edit(|ip| ip.address = t),
            Msg::IpGateway(t) => self.edit(|ip| ip.gateway = t),
            Msg::IpDns(t) => self.edit(|ip| ip.dns = t),
            Msg::IpSave => {
                let Some(ip) = self.ip.clone() else { return Task::none() };
                match ip_command(&ip) {
                    Ok(mut cmds) => {
                        // apply it now when it's in use (a moment's reconnect)
                        if self.now.as_ref().is_some_and(|s| s.conns.iter().any(|c| c.uuid == ip.uuid && c.active)) {
                            cmds.push(v(&["nmcli", "connection", "up", "uuid", &ip.uuid]));
                        }
                        self.ip = None;
                        return self.run(&format!("Saving {}", ip.name), cmds, &format!("Saved {}'s IP settings", ip.name));
                    }
                    Err(e) => self.status = Some(Err(e)),
                }
            }
            Msg::MoreSettings => {
                let _ = std::process::Command::new("nm-connection-editor").spawn();
            }
            Msg::Done(r) => {
                self.busy = None;
                self.status = Some(r);
                return self.refresh();
            }
        }
        Task::none()
    }

    fn edit(&mut self, f: impl FnOnce(&mut Ip)) {
        if let Some(ip) = &mut self.ip {
            f(ip);
        }
    }

    fn name_of(&self, uuid: &str) -> String {
        self.now.as_ref().and_then(|s| s.conns.iter().find(|c| c.uuid == uuid)).map(|c| c.name.clone()).unwrap_or_else(|| "the connection".into())
    }

    fn run(&mut self, what: &str, cmds: Vec<Vec<String>>, said: &str) -> Task<Message> {
        self.busy = Some(format!("{what}…"));
        self.status = None;
        let said = said.to_string();
        Task::perform(
            async move {
                for c in cmds {
                    crate::firewall::run(c).await.map_err(|e| e.trim_start_matches("Error: ").to_string())?;
                }
                Ok(said)
            },
            |r| m(Msg::Done(r)),
        )
    }

    pub fn view(&self) -> El {
        let Some(s) = &self.now else {
            return text("Asking NetworkManager…").color(ui::dim()).into();
        };
        if !s.installed || !s.running {
            let hint = if s.installed { "NetworkManager isn't running: start it with sudo systemctl enable --now NetworkManager" } else { "Tern uses NetworkManager for networks: install networkmanager" };
            return column![ui::section("NETWORK"), ui::card(ui::row_with("No network service", hint, text("")))].spacing(12).into();
        }
        let idle = self.busy.is_none();
        let mut page = column![].spacing(12);

        // Wi-Fi
        let mut wifi = column![];
        match s.wifi_device() {
            None => wifi = wifi.push(ui::row_with("No Wi-Fi", "This computer has no Wi-Fi adapter", text(""))),
            Some(d) => {
                let hint = if !s.wifi_on {
                    "Off".to_string()
                } else if s.hotspot_on() {
                    "Sharing the connection as a hotspot (below)".to_string()
                } else if d.connected() {
                    format!("Connected to {}", d.connection.clone().unwrap_or_default())
                } else {
                    "Not connected. Pick a network from the bar's Wi-Fi menu".to_string()
                };
                wifi = wifi.push(ui::toggle_row("Wi-Fi", &hint, s.wifi_on, |b| m(Msg::WifiOn(b))));
                if d.connected() && s.wifi_on && !s.hotspot_on() {
                    wifi = wifi.push(ui::divider()).push(details_row(d));
                }
            }
        }
        page = page.push(ui::section("WI-FI")).push(ui::card(wifi));
        let saved: Vec<&Conn> = s.conns.iter().filter(|c| c.kind == Kind::Wifi && c.name != HOTSPOT).collect();
        if !saved.is_empty() {
            let mut list = column![];
            for (i, c) in saved.iter().enumerate() {
                if i > 0 {
                    list = list.push(ui::divider());
                }
                list = list.push(self.conn_row(c, idle));
                list = self.ip_editor(list, c);
            }
            page = page.push(ui::section("SAVED WI-FI NETWORKS")).push(ui::card(list));
        }

        // wired
        let wired: Vec<&Device> = s.devices.iter().filter(|d| d.kind == "ethernet").collect();
        let mut list = column![];
        if wired.is_empty() {
            list = list.push(ui::row_with("No wired port", "A cable adapter shows here when it's plugged in", text("")));
        }
        for (i, d) in wired.iter().enumerate() {
            if i > 0 {
                list = list.push(ui::divider());
            }
            let conn = d.connection.as_ref().and_then(|n| s.conns.iter().find(|c| &c.name == n && c.active));
            match conn {
                Some(c) => {
                    list = list.push(details_row(d));
                    list = list.push(row![iced::widget::Space::new().width(Length::Fill), ui::action("IP settings", idle.then(|| m(Msg::EditIp(c.uuid.clone(), c.name.clone())))), ui::action("Disconnect", idle.then(|| m(Msg::Down(c.uuid.clone()))))].spacing(8).padding([0, 0]));
                    list = self.ip_editor(list, c);
                }
                None => {
                    let (hint, can) = match d.state.as_str() {
                        "unavailable" => ("Cable unplugged".to_string(), false),
                        s if s.starts_with("connecting") => ("Connecting…".to_string(), false),
                        _ => ("Not connected".to_string(), true),
                    };
                    list = list.push(ui::row_with(&format!("Wired ({})", d.name), &hint, ui::action("Connect", (idle && can).then(|| m(Msg::DeviceConnect(d.name.clone()))))));
                }
            }
        }
        page = page.push(ui::section("WIRED")).push(ui::card(list));

        // VPN
        let mut vpn = column![];
        let vpns: Vec<&Conn> = s.conns.iter().filter(|c| c.kind.is_vpn()).collect();
        let others: Vec<&Device> = s.devices.iter().filter(|d| external_vpn(d)).collect();
        if vpns.is_empty() && others.is_empty() {
            vpn = vpn.push(ui::row_with("No VPNs yet", "Add one from the file your VPN provider or workplace gave you", text("")));
        }
        for (i, c) in vpns.iter().enumerate() {
            if i > 0 {
                vpn = vpn.push(ui::divider());
            }
            vpn = vpn.push(self.vpn_row(c, idle));
        }
        for (i, d) in others.iter().enumerate() {
            if i > 0 || !vpns.is_empty() {
                vpn = vpn.push(ui::divider());
            }
            let addr = d.addresses.first().map(|a| format!(" · {}", a.split('/').next().unwrap_or(a))).unwrap_or_default();
            vpn = vpn.push(ui::row_with(&vpn_device_name(&d.name), &format!("Connected, run by its own app{addr}"), text("")));
        }
        let kinds = if s.plugins.is_empty() { "WireGuard (.conf)".to_string() } else { format!("WireGuard (.conf) or {} (.ovpn)", s.plugins.iter().map(|p| vpn_plugin_name(p)).collect::<Vec<_>>().join(", ")) };
        vpn = vpn.push(ui::divider()).push(ui::row_with("Add a VPN", &format!("From a {kinds} file"), ui::action("Choose file…", idle.then(|| m(Msg::Import)))));
        page = page.push(ui::section("VPN")).push(ui::card(vpn));

        // hotspot
        if let Some(_dev) = s.wifi_device() {
            let on = s.hotspot_on();
            let pass_ok = self.hotspot_password.chars().count() >= 8 && !self.hotspot_name.trim().is_empty();
            let hint = if on {
                format!("Others join {} with the password {}", self.hotspot_name, self.hotspot_password)
            } else {
                "Share this computer's connection over Wi-Fi. Most Wi-Fi adapters leave the network they're on to do it, so share a wired or VPN connection, or a phone's".into()
            };
            let mut card = column![ui::toggle_row("Hotspot", &hint, on, move |b| if b && !pass_ok { Message::Noop } else { m(Msg::Hotspot(b)) })];
            if !on {
                let field = |value: &str, f: fn(String) -> Msg, mono: bool, bad: bool| {
                    text_input("", value).on_input(move |t| m(f(t))).font(if mono { ui::mono() } else { ui::font() }).size(ui::SIZE).width(220).padding([6, 8]).style(ui::input_style(bad))
                };
                card = card
                    .push(ui::divider())
                    .push(ui::row_with("Network name", "What others see in their Wi-Fi list", field(&self.hotspot_name, Msg::HotspotName, false, self.hotspot_name.trim().is_empty())))
                    .push(ui::divider())
                    .push(ui::row_with("Password", "At least 8 characters", field(&self.hotspot_password, Msg::HotspotPassword, true, !pass_ok)));
            }
            page = page.push(ui::section("HOTSPOT")).push(ui::card(card));
        }

        page = page.push(ui::section("MORE")).push(ui::card(ui::row_with(
            "Other settings",
            "Proxies, IPv6, mobile broadband, bridges and every other connection setting, in NetworkManager's editor",
            ui::action("Open", which("nm-connection-editor").then(|| m(Msg::MoreSettings))),
        )));
        self.with_status(page).into()
    }

    /// A saved Wi-Fi network: connect or disconnect, connect by itself, IP settings, forget.
    fn conn_row(&self, c: &Conn, idle: bool) -> El {
        let hint = if c.active { "Connected" } else if c.autoconnect { "Connects by itself when in range" } else { "Only when you pick it" };
        let mut r = row![column![text(c.name.clone()).color(ui::text_colour()), text(hint).size(ui::SIZE - 2.0).color(if c.active { ui::accent() } else { ui::dim() })].spacing(2).width(Length::Fill)]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding([10, 0]);
        if self.forgetting.as_deref() == Some(c.uuid.as_str()) {
            return r
                .push(text("Forget it and its password?").size(ui::SIZE - 1.0).color(ui::dim()))
                .push(ui::action("Keep", Some(m(Msg::Forget(String::new())))))
                .push(ui::action("Forget", idle.then(|| m(Msg::ForgetSure(c.uuid.clone())))))
                .into();
        }
        r = r.push(ui::chip("Auto-connect", c.autoconnect, m(Msg::AutoConnect(c.uuid.clone(), !c.autoconnect))));
        r = r.push(ui::action("IP settings", idle.then(|| m(Msg::EditIp(c.uuid.clone(), c.name.clone())))));
        if c.active {
            r = r.push(ui::action("Disconnect", idle.then(|| m(Msg::Down(c.uuid.clone())))));
        }
        r.push(ui::action("Forget", idle.then(|| m(Msg::Forget(c.uuid.clone()))))).into()
    }

    fn vpn_row(&self, c: &Conn, idle: bool) -> El {
        let hint = format!("{} · {}", c.kind.label(), if c.active { "Connected" } else { "Off" });
        let mut r = row![column![text(c.name.clone()).color(ui::text_colour()), text(hint).size(ui::SIZE - 2.0).color(if c.active { ui::accent() } else { ui::dim() })].spacing(2).width(Length::Fill)]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding([10, 0]);
        if self.forgetting.as_deref() == Some(c.uuid.as_str()) {
            return r
                .push(text("Remove this VPN?").size(ui::SIZE - 1.0).color(ui::dim()))
                .push(ui::action("Keep", Some(m(Msg::Forget(String::new())))))
                .push(ui::action("Remove", idle.then(|| m(Msg::ForgetSure(c.uuid.clone())))))
                .into();
        }
        r = r.push(ui::action("Remove", idle.then(|| m(Msg::Forget(c.uuid.clone())))));
        let uuid = c.uuid.clone();
        r.push(iced::widget::toggler(c.active).on_toggle_maybe(idle.then_some(move |b| m(if b { Msg::Up(uuid.clone()) } else { Msg::Down(uuid.clone()) }))).size(20.0)).into()
    }

    /// The IP settings under a connection's row, when they're open.
    fn ip_editor<'a>(&self, list: iced::widget::Column<'a, Message>, c: &Conn) -> iced::widget::Column<'a, Message> {
        let Some(ip) = self.ip.as_ref().filter(|ip| ip.uuid == c.uuid) else { return list };
        if !ip.loaded {
            return list.push(text("Reading its settings…").size(ui::SIZE - 1.0).color(ui::dim()));
        }
        let input = |placeholder: &str, value: &str, f: fn(String) -> Msg, bad: bool| {
            text_input(placeholder, value).on_input(move |t| m(f(t))).font(ui::mono()).size(ui::SIZE).width(240).padding([6, 8]).style(ui::input_style(bad))
        };
        let check = ip_command(ip);
        let mut box_ = column![ui::choice("Address", "From the network (DHCP), or one you set", vec![("Automatic", !ip.manual, m(Msg::IpManual(false))), ("Manual", ip.manual, m(Msg::IpManual(true)))])];
        if ip.manual {
            box_ = box_
                .push(ui::row_with("IP address", "With its prefix, like 192.168.1.50/24", input("192.168.1.50/24", &ip.address, Msg::IpAddress, address_with_prefix(&ip.address).is_none())))
                .push(ui::row_with("Gateway", "The router, like 192.168.1.1", input("192.168.1.1", &ip.gateway, Msg::IpGateway, !ip.gateway.trim().is_empty() && ip.gateway.trim().parse::<Ipv4Addr>().is_err())));
        }
        let dns_hint = if ip.manual { "Servers to ask for names, like 1.1.1.1 9.9.9.9" } else { "Empty uses the network's. Or your own, like 1.1.1.1 9.9.9.9" };
        box_ = box_.push(ui::row_with("DNS", dns_hint, input("The network's", &ip.dns, Msg::IpDns, dns_list(&ip.dns).is_none())));
        let note = if c.active { "Saving reconnects it for a moment" } else { "Used the next time it connects" };
        box_ = box_.push(
            row![
                text(match &check {
                    Err(e) => e.clone(),
                    Ok(_) => note.into(),
                })
                .size(ui::SIZE - 2.0)
                .color(if check.is_err() { ui::error() } else { ui::dim() })
                .width(Length::Fill),
                ui::action("Cancel", Some(m(Msg::EditIp(c.uuid.clone(), c.name.clone())))),
                ui::action("Save", (check.is_ok() && self.busy.is_none()).then(|| m(Msg::IpSave))),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding([8, 0]),
        );
        list.push(iced::widget::container(box_).padding(iced::Padding { left: 16.0, bottom: 6.0, ..Default::default() }))
    }

    fn with_status<'a>(&self, page: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
        if let Some(b) = &self.busy {
            return page.push(text(b.clone()).size(ui::SIZE - 1.0).color(ui::dim()));
        }
        match &self.status {
            Some(Ok(s)) => page.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => page.push(text(e.clone()).color(ui::error())),
            None => page,
        }
    }
}

/// A connected device's address, gateway, DNS, speed and hardware address.
fn details_row(d: &Device) -> El {
    let title = match d.kind.as_str() {
        "ethernet" => format!("Wired · {}", d.connection.clone().unwrap_or_default()),
        _ => d.connection.clone().unwrap_or_default(),
    };
    let mut bits = vec![];
    if let Some(a) = d.addresses.first() {
        bits.push(format!("IP {a}"));
    }
    if let Some(g) = &d.gateway {
        bits.push(format!("gateway {g}"));
    }
    if !d.dns.is_empty() {
        bits.push(format!("DNS {}", d.dns.join(", ")));
    }
    if let Some(sp) = d.speed {
        bits.push(if sp >= 1000 { format!("{} Gb/s", sp as f32 / 1000.0) } else { format!("{sp} Mb/s") });
    }
    let mut words = column![text(title).color(ui::text_colour()), text(bits.join(" · ")).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2);
    if !d.mac.is_empty() {
        words = words.push(text(format!("{} · hardware address {}", d.name, d.mac)).size(ui::SIZE - 2.0).color(ui::dim()));
    }
    iced::widget::container(words).padding([10, 0]).width(Length::Fill).into()
}

/// A VPN another app runs (Tailscale, a WireGuard set up by hand), connected outside
/// NetworkManager.
fn external_vpn(d: &Device) -> bool {
    matches!(d.kind.as_str(), "tun" | "wireguard") && d.state.contains("externally")
}

/// "tailscale0" → "Tailscale".
fn vpn_device_name(dev: &str) -> String {
    let base = dev.trim_end_matches(|c: char| c.is_ascii_digit());
    match base {
        "tailscale" => "Tailscale".into(),
        "zt" => "ZeroTier".into(),
        "nordlynx" => "NordVPN".into(),
        "proton" | "pvpn" => "Proton VPN".into(),
        "mullvad" | "wg-mullvad" => "Mullvad".into(),
        _ => dev.to_string(),
    }
}

fn v(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname").map(|h| h.trim().to_string()).ok().filter(|h| !h.is_empty()).unwrap_or_else(|| "Tern".into())
}

/// Ten letters and digits, easy to read out (no 0/O, 1/l/I).
fn new_password() -> String {
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 10];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes)).is_err() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos());
        bytes.iter_mut().enumerate().for_each(|(i, b)| *b = (t >> (i * 5)) as u8);
    }
    bytes.iter().map(|b| CHARS[*b as usize % CHARS.len()] as char).collect()
}

/// How to add a VPN from this file: WireGuard's .conf, or a plugin's file (.ovpn for OpenVPN).
fn import_command(file: &Path, plugins: &[String]) -> Result<Vec<String>, String> {
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let kind = match ext.as_str() {
        "conf" => "wireguard",
        "ovpn" if plugins.iter().any(|p| p == "openvpn") => "openvpn",
        "ovpn" => return Err("OpenVPN files need NetworkManager's OpenVPN plugin: sudo pacman -S networkmanager-openvpn".into()),
        "pcf" if plugins.iter().any(|p| p == "vpnc") => "vpnc",
        _ => return Err("That isn't a VPN file Tern knows: a WireGuard .conf or an OpenVPN .ovpn".into()),
    };
    Ok(v(&["nmcli", "connection", "import", "type", kind, "file", &file.to_string_lossy()]))
}

/// "192.168.1.50/24" (or without a prefix: /24), checked.
fn address_with_prefix(s: &str) -> Option<String> {
    let s = s.trim();
    let (addr, prefix) = s.split_once('/').map_or((s, "24"), |(a, p)| (a, p));
    let addr: Ipv4Addr = addr.parse().ok()?;
    let prefix: u8 = prefix.parse().ok().filter(|p| (1..=32).contains(p))?;
    Some(format!("{addr}/{prefix}"))
}

/// DNS servers from what was typed (spaces or commas between), checked. Empty is fine.
fn dns_list(s: &str) -> Option<Vec<String>> {
    s.split([' ', ',']).filter(|x| !x.is_empty()).map(|x| x.parse::<Ipv4Addr>().ok().map(|a| a.to_string())).collect()
}

/// The nmcli commands that save these IP settings, or why they can't be.
fn ip_command(ip: &Ip) -> Result<Vec<Vec<String>>, String> {
    let dns = dns_list(&ip.dns).ok_or("A DNS server isn't an address like 1.1.1.1")?.join(",");
    let mut args = v(&["nmcli", "connection", "modify", "uuid", &ip.uuid]);
    if ip.manual {
        let addr = address_with_prefix(&ip.address).ok_or("The IP address should look like 192.168.1.50/24")?;
        let gw = ip.gateway.trim();
        if !gw.is_empty() && gw.parse::<Ipv4Addr>().is_err() {
            return Err("The gateway should be an address like 192.168.1.1".into());
        }
        args.extend(v(&["ipv4.method", "manual", "ipv4.addresses", &addr, "ipv4.gateway", gw, "ipv4.dns", &dns, "ipv4.ignore-auto-dns", "no"]));
    } else {
        args.extend(v(&["ipv4.method", "auto", "ipv4.addresses", "", "ipv4.gateway", "", "ipv4.dns", &dns, "ipv4.ignore-auto-dns", if dns.is_empty() { "no" } else { "yes" }]));
    }
    Ok(vec![args])
}

/// nmcli's output, in English whatever the language (so it can be read).
fn out(args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("nmcli").args(args).env("LC_ALL", "C").output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// One line of `nmcli -t` output, where `:` separates fields and `\:` is a colon.
fn fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    out.last_mut().unwrap().push(n);
                }
            }
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// `nmcli -t -f NAME,UUID,TYPE,DEVICE,ACTIVE,AUTOCONNECT connection show`.
fn parse_conns(t: &str) -> Vec<Conn> {
    t.lines()
        .filter_map(|l| {
            let f = fields(l);
            (f.len() >= 6).then(|| Conn { name: f[0].clone(), uuid: f[1].clone(), kind: Kind::from_nm(&f[2]), device: Some(f[3].clone()).filter(|d| !d.is_empty()), active: f[4] == "yes", autoconnect: f[5] == "yes" })
        })
        .collect()
}

/// `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device`.
fn parse_devices(t: &str) -> Vec<Device> {
    t.lines()
        .filter_map(|l| {
            let f = fields(l);
            (f.len() >= 4).then(|| Device { name: f[0].clone(), kind: f[1].clone(), state: f[2].clone(), connection: Some(f[3].clone()).filter(|c| !c.is_empty()), ..Default::default() })
        })
        .collect()
}

/// `nmcli -t -f IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,GENERAL.HWADDR,CAPABILITIES.SPEED device show`:
/// "IP4.ADDRESS[1]:172.22.1.25/24" and so on, one a line.
fn add_details(d: &mut Device, t: &str) {
    for line in t.lines() {
        let Some((key, val)) = line.split_once(':') else { continue };
        let val = val.replace("\\:", ":").trim().to_string();
        if val.is_empty() || val == "--" {
            continue;
        }
        match key.split('[').next().unwrap_or(key) {
            "IP4.ADDRESS" => d.addresses.push(val),
            "IP4.GATEWAY" => d.gateway = Some(val),
            "IP4.DNS" => d.dns.push(val),
            "GENERAL.HWADDR" => d.mac = val,
            "CAPABILITIES.SPEED" => d.speed = val.split_whitespace().next().and_then(|n| n.parse().ok()).filter(|n| *n > 0),
            _ => {}
        }
    }
}

/// `nmcli -t -f ipv4.method,ipv4.addresses,ipv4.gateway,ipv4.dns connection show <uuid>`.
fn parse_ip(uuid: &str, t: &str) -> Ip {
    let mut ip = Ip { uuid: uuid.into(), loaded: true, ..Default::default() };
    for line in t.lines() {
        let Some((key, val)) = line.split_once(':') else { continue };
        let val = val.trim();
        match key {
            "ipv4.method" => ip.manual = val == "manual",
            "ipv4.addresses" => ip.address = val.split(',').next().unwrap_or("").trim().to_string(),
            "ipv4.gateway" if val != "--" => ip.gateway = val.into(),
            "ipv4.dns" if val != "--" => ip.dns = val.replace(',', " "),
            _ => {}
        }
    }
    ip
}

fn read_ip(uuid: &str) -> Option<Ip> {
    out(&["-t", "-f", "ipv4.method,ipv4.addresses,ipv4.gateway,ipv4.dns", "connection", "show", "uuid", uuid]).map(|t| parse_ip(uuid, &t))
}

/// The VPN plugins installed, from NetworkManager's VPN folder ("openvpn", …).
fn plugins() -> Vec<String> {
    let mut list: Vec<String> = ["/usr/lib/NetworkManager/VPN", "/etc/NetworkManager/VPN"]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            Some(n.strip_suffix(".name")?.trim_start_matches("nm-").trim_end_matches("-service").to_string())
        })
        .collect();
    list.sort();
    list.dedup();
    list
}

/// What NetworkManager says now (blocking: run off the UI thread).
fn read() -> Snapshot {
    if !which("nmcli") {
        return Snapshot::default();
    }
    let running = out(&["-t", "-f", "RUNNING", "general"]).is_some_and(|t| t.trim() == "running");
    if !running {
        return Snapshot { installed: true, ..Default::default() };
    }
    let wifi_on = out(&["-t", "radio", "wifi"]).is_some_and(|t| t.trim() == "enabled");
    let mut devices = parse_devices(&out(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]).unwrap_or_default());
    devices.retain(|d| !matches!(d.kind.as_str(), "loopback" | "wifi-p2p" | "bridge"));
    for d in devices.iter_mut().filter(|d| d.connected() || d.kind == "ethernet") {
        if let Some(t) = out(&["-t", "-f", "IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,GENERAL.HWADDR,CAPABILITIES.SPEED", "device", "show", &d.name]) {
            add_details(d, &t);
        }
    }
    let mut conns = parse_conns(&out(&["-t", "-f", "NAME,UUID,TYPE,DEVICE,ACTIVE,AUTOCONNECT", "connection", "show"]).unwrap_or_default());
    for c in conns.iter_mut() {
        if c.kind == Kind::Vpn(String::new())
            && let Some(service) = out(&["-g", "vpn.service-type", "connection", "show", "uuid", &c.uuid])
        {
            c.kind = Kind::Vpn(service.trim().rsplit('.').next().unwrap_or("").to_string());
        }
    }
    let hotspot = conns.iter().any(|c| c.name == HOTSPOT).then(|| out(&["-s", "-g", "802-11-wireless.ssid,802-11-wireless-security.psk", "connection", "show", "id", HOTSPOT])).flatten().map(|t| {
        let mut l = t.lines();
        (l.next().unwrap_or("").to_string(), l.next().unwrap_or("").to_string())
    });
    Snapshot { installed: true, running, wifi_on, devices, conns, hotspot, plugins: plugins() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nmcli() {
        let c = parse_conns("McKinnon SC:e294:802-11-wireless:wlp0s20f3:yes:yes\nWork\\: VPN:ab12:vpn::no:no\nHome:cd34:wireguard::no:yes\n");
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].kind.clone(), c[0].device.as_deref(), c[0].active), (Kind::Wifi, Some("wlp0s20f3"), true));
        assert_eq!((c[1].name.as_str(), c[1].kind.is_vpn(), c[1].autoconnect), ("Work: VPN", true, false));
        assert_eq!(c[2].kind, Kind::WireGuard);

        let mut d = parse_devices("wlp0s20f3:wifi:connected:McKinnon SC\ntailscale0:tun:connected (externally):tailscale0\nenp1s0:ethernet:unavailable:\n");
        assert_eq!(d.len(), 3);
        assert!(external_vpn(&d[1]));
        assert_eq!(vpn_device_name(&d[1].name), "Tailscale");
        assert_eq!(d[2].connection, None);
        add_details(&mut d[0], "IP4.ADDRESS[1]:172.22.1.25/24\nIP4.GATEWAY:172.22.1.1\nIP4.DNS[1]:10.128.16.183\nIP4.DNS[2]:10.128.16.175\nGENERAL.HWADDR:3C\\:E9\\:F7\\:F3\\:39\\:A5\nCAPABILITIES.SPEED:unknown\n");
        assert_eq!(d[0].addresses, ["172.22.1.25/24"]);
        assert_eq!(d[0].gateway.as_deref(), Some("172.22.1.1"));
        assert_eq!(d[0].dns.len(), 2);
        assert_eq!(d[0].mac, "3C:E9:F7:F3:39:A5");
        assert_eq!(d[0].speed, None);
        add_details(&mut d[2], "CAPABILITIES.SPEED:1000 Mb/s\nIP4.GATEWAY:--\n");
        assert_eq!((d[2].speed, d[2].gateway.clone()), (Some(1000), None));

        let ip = parse_ip("u", "ipv4.method:manual\nipv4.addresses:192.168.1.50/24\nipv4.gateway:192.168.1.1\nipv4.dns:1.1.1.1,9.9.9.9\n");
        assert!(ip.manual && ip.loaded);
        assert_eq!((ip.address.as_str(), ip.gateway.as_str(), ip.dns.as_str()), ("192.168.1.50/24", "192.168.1.1", "1.1.1.1 9.9.9.9"));
        let auto = parse_ip("u", "ipv4.method:auto\nipv4.addresses:\nipv4.gateway:--\nipv4.dns:\n");
        assert!(!auto.manual && auto.gateway.is_empty());
    }

    #[test]
    fn checks_ip_settings() {
        assert_eq!(address_with_prefix("192.168.1.50"), Some("192.168.1.50/24".into()));
        assert_eq!(address_with_prefix(" 10.0.0.2/8 "), Some("10.0.0.2/8".into()));
        assert_eq!(address_with_prefix("10.0.0.2/33"), None);
        assert_eq!(address_with_prefix("nope"), None);
        assert_eq!(dns_list("1.1.1.1, 9.9.9.9"), Some(vec!["1.1.1.1".into(), "9.9.9.9".into()]));
        assert_eq!(dns_list(""), Some(vec![]));
        assert_eq!(dns_list("1.1.1"), None);

        let auto = Ip { uuid: "u".into(), loaded: true, dns: "1.1.1.1".into(), ..Default::default() };
        let cmd = &ip_command(&auto).unwrap()[0];
        assert_eq!(cmd[5..].join(" "), "ipv4.method auto ipv4.addresses  ipv4.gateway  ipv4.dns 1.1.1.1 ipv4.ignore-auto-dns yes");
        let manual = Ip { manual: true, address: "192.168.1.50".into(), gateway: "192.168.1.1".into(), ..auto.clone() };
        assert!(ip_command(&manual).unwrap()[0].join(" ").contains("ipv4.method manual ipv4.addresses 192.168.1.50/24 ipv4.gateway 192.168.1.1"));
        assert!(ip_command(&Ip { address: "x".into(), ..manual }).is_err());
    }

    #[test]
    fn imports_by_kind() {
        let plugins = vec!["openvpn".to_string()];
        assert_eq!(import_command(Path::new("/h/home.conf"), &[]).unwrap()[4], "wireguard");
        assert_eq!(import_command(Path::new("/h/work.OVPN"), &plugins).unwrap()[4], "openvpn");
        assert!(import_command(Path::new("/h/work.ovpn"), &[]).unwrap_err().contains("networkmanager-openvpn"));
        assert!(import_command(Path::new("/h/x.txt"), &plugins).is_err());
        let p = new_password();
        assert_eq!(p.len(), 10);
        assert!(p.chars().all(|c| c.is_ascii_alphanumeric() && !"0o1lI".contains(c)));
    }
}
