//! KDE Connect, through its daemon (kdeconnectd) on the session bus: your phones and other
//! computers, pairing them, and what they can do (ring, clipboard, files, messages). Shared with
//! tern-settings, whose KDE Connect page sets it up.
//!
//! Its D-Bus name starts the daemon when called, so nothing here calls it before checking that
//! it's running: reading never turns KDE Connect on by itself.

use std::collections::HashMap;
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt};
use zbus::zvariant::{DynamicType, OwnedValue, Value};

const DEST: &str = "org.kde.kdeconnect";
const ROOT: &str = "/modules/kdeconnect";
const DAEMON: &str = "org.kde.kdeconnect.daemon";
const DEVICE: &str = "org.kde.kdeconnect.device";

/// Where pairing with a device has got to (the daemon's `pairState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pair {
    #[default]
    No,
    /// Asked from here; waiting for it to be accepted there.
    Asked,
    /// It asks to pair with this computer.
    Asks,
    Yes,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// `phone`, `tablet`, `desktop`, `laptop` or `tv`.
    pub kind: String,
    /// On the network and answering now.
    pub reachable: bool,
    pub pair: Pair,
    /// The code both ends show while pairing, to check it's the right device.
    pub key: Option<String>,
    /// Charge in percent, and whether it's charging.
    pub battery: Option<(u8, bool)>,
    /// The mobile network ("LTE") and its strength, 0 to 4.
    pub signal: Option<(String, u8)>,
    /// The features (plugins) working with it now, and every one both ends know.
    pub loaded: Vec<String>,
    pub supported: Vec<String>,
}

impl Device {
    pub fn has(&self, plugin: &str) -> bool {
        self.reachable && self.loaded.iter().any(|p| p.strip_prefix("kdeconnect_") == Some(plugin))
    }

    /// What it is, in a word.
    pub fn kind_name(&self) -> &'static str {
        match self.kind.as_str() {
            "phone" | "smartphone" => "Phone",
            "tablet" => "Tablet",
            "desktop" => "Computer",
            "laptop" => "Laptop",
            "tv" => "TV",
            _ => "Device",
        }
    }

    /// "Connected · 80%, charging · LTE".
    pub fn status(&self) -> String {
        if !self.reachable {
            return "Not connected".into();
        }
        let mut s = "Connected".to_string();
        if let Some((p, charging)) = self.battery {
            s.push_str(&format!(" · {p}%{}", if charging { ", charging" } else { "" }));
        }
        if let Some((net, _)) = &self.signal {
            s.push_str(&format!(" · {net}"));
        }
        s
    }
}

/// A way devices are found and reached: the network, or Bluetooth.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub id: String,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// Its files are here, so it can be turned on.
    pub installed: bool,
    pub running: bool,
    /// This computer's name, as devices see it.
    pub name: String,
    /// Paired ones first, connected before not, then by name.
    pub devices: Vec<Device>,
    /// Addresses to look at for devices the network doesn't announce.
    pub addresses: Vec<String>,
    pub links: Vec<Link>,
}

impl State {
    pub fn paired(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| d.pair == Pair::Yes)
    }

    /// Set up and running, so worth showing on the bar and in the side panel.
    pub fn working(&self) -> bool {
        self.running && self.paired().next().is_some()
    }

    /// The device to sum it up by: the first connected one.
    pub fn connected(&self) -> Option<&Device> {
        self.paired().find(|d| d.reachable)
    }
}

/// Its D-Bus service file, which every distribution's package installs whatever the folder its
/// daemon goes in.
pub fn installed() -> bool {
    let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    dirs.split(':').filter(|d| !d.is_empty()).chain(["/usr/share", "/usr/local/share"]).any(|d| std::path::Path::new(d).join("dbus-1/services/org.kde.kdeconnect.service").is_file())
}

fn device_path(id: &str) -> String {
    format!("{ROOT}/devices/{id}")
}

/// A method's reply, or its error said plainly. Never waits longer than `secs`.
async fn call<B: serde::Serialize + DynamicType>(conn: &zbus::Connection, path: &str, iface: &str, method: &str, body: &B, secs: u64) -> Result<zbus::Message, String> {
    match tokio::time::timeout(Duration::from_secs(secs), conn.call_method(Some(DEST), path, Some(iface), method, body)).await {
        Err(_) => Err("KDE Connect took too long to answer".into()),
        Ok(Err(e)) => Err(nice_error(&e)),
        Ok(Ok(m)) => Ok(m),
    }
}

fn nice_error(e: &zbus::Error) -> String {
    let s = e.to_string();
    if ["UnknownObject", "No such object", "does not exist"].iter().any(|t| s.contains(t)) {
        "The device isn't connected, or that feature is off for it".into()
    } else if s.contains("ServiceUnknown") {
        "KDE Connect isn't installed".into()
    } else {
        s.rsplit(": ").next().unwrap_or(&s).trim().to_string()
    }
}

/// Every property of an object's interface; empty when it isn't there.
async fn props(conn: &zbus::Connection, path: &str, iface: &str) -> HashMap<String, OwnedValue> {
    let got = tokio::time::timeout(Duration::from_secs(3), conn.call_method(Some(DEST), path, Some("org.freedesktop.DBus.Properties"), "GetAll", &(iface,))).await;
    got.ok().and_then(Result::ok).and_then(|m| m.body().deserialize().ok()).unwrap_or_default()
}

fn text(p: &HashMap<String, OwnedValue>, k: &str) -> String {
    p.get(k).and_then(|v| <&str>::try_from(v).ok()).unwrap_or_default().to_string()
}

fn number(p: &HashMap<String, OwnedValue>, k: &str) -> Option<i32> {
    p.get(k).and_then(|v| i32::try_from(v).ok())
}

fn yes(p: &HashMap<String, OwnedValue>, k: &str) -> bool {
    p.get(k).and_then(|v| bool::try_from(v).ok()).unwrap_or(false)
}

fn list(p: &HashMap<String, OwnedValue>, k: &str) -> Vec<String> {
    p.get(k).and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default()
}

/// "LAN|lan|enabled" → the LAN link, on.
fn parse_link(s: &str) -> Option<Link> {
    let mut parts = s.rsplitn(3, '|');
    let (state, id) = (parts.next()?, parts.next()?);
    Some(Link { id: id.to_string(), on: state == "enabled" })
}

async fn read_device(conn: &zbus::Connection, id: &str) -> Device {
    let path = device_path(id);
    let p = props(conn, &path, DEVICE).await;
    let pair = match number(&p, "pairState") {
        Some(1) => Pair::Asked,
        Some(2) => Pair::Asks,
        Some(3) => Pair::Yes,
        None if yes(&p, "isPaired") => Pair::Yes,
        _ => Pair::No,
    };
    let mut d = Device {
        id: id.to_string(),
        name: text(&p, "name"),
        kind: text(&p, "type"),
        reachable: yes(&p, "isReachable"),
        pair,
        // a sentence instead of a code when there isn't one yet
        key: Some(text(&p, "verificationKey")).filter(|k| !k.is_empty() && !k.contains(' ')),
        supported: list(&p, "supportedPlugins"),
        ..Default::default()
    };
    if d.reachable && d.pair == Pair::Yes {
        d.loaded = call(conn, &path, DEVICE, "loadedPlugins", &(), 3).await.ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
        if d.has("battery") {
            let b = props(conn, &format!("{path}/battery"), &format!("{DEVICE}.battery")).await;
            // -1 until it has said
            d.battery = number(&b, "charge").and_then(|c| u8::try_from(c).ok()).filter(|c| *c <= 100).map(|c| (c, yes(&b, "isCharging")));
        }
        if d.has("connectivity_report") {
            let c = props(conn, &format!("{path}/connectivity_report"), &format!("{DEVICE}.connectivity_report")).await;
            let net = text(&c, "cellularNetworkType");
            d.signal = number(&c, "cellularNetworkStrength").and_then(|s| u8::try_from(s).ok()).filter(|_| !net.is_empty() && net != "Unknown").map(|s| (net, s.min(4)));
        }
    }
    d
}

fn sort(devices: &mut [Device]) {
    devices.sort_by(|a, b| (b.pair == Pair::Yes, b.reachable).cmp(&(a.pair == Pair::Yes, a.reachable)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then_with(|| a.id.cmp(&b.id)));
}

async fn running(conn: &zbus::Connection) -> bool {
    let Ok(bus) = zbus::fdo::DBusProxy::new(conn).await else { return false };
    let Ok(name) = zbus::names::BusName::try_from(DEST) else { return false };
    bus.name_has_owner(name).await.unwrap_or(false)
}

async fn read_on(conn: &zbus::Connection) -> State {
    let mut s = State { installed: installed(), running: running(conn).await, ..Default::default() };
    if !s.running {
        return s;
    }
    s.installed = true;
    let get = async |method: &str| call(conn, ROOT, DAEMON, method, &(), 3).await.ok();
    s.name = get("announcedName").await.and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
    s.links = get("linkProviders").await.and_then(|m| m.body().deserialize::<Vec<String>>().ok()).unwrap_or_default().iter().filter_map(|l| parse_link(l)).collect();
    s.addresses = list(&props(conn, ROOT, DAEMON).await, "customDevices");
    let ids: Vec<String> = get("devices").await.and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
    for id in ids {
        s.devices.push(read_device(conn, &id).await);
    }
    sort(&mut s.devices);
    s
}

/// Everything now, without starting it.
pub async fn read() -> State {
    match zbus::Connection::session().await {
        Ok(conn) => read_on(&conn).await,
        Err(_) => State { installed: installed(), ..Default::default() },
    }
}

/// A device's features, each on or off.
pub async fn features(id: String, supported: Vec<String>) -> Vec<(String, bool)> {
    let Ok(conn) = zbus::Connection::session().await else { return vec![] };
    if !running(&conn).await {
        return vec![];
    }
    let mut out = Vec::new();
    for p in supported {
        if let Some(on) = call(&conn, &device_path(&id), DEVICE, "isPluginEnabled", &(p.as_str(),), 3).await.ok().and_then(|m| m.body().deserialize().ok()) {
            out.push((p, on));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Start the daemon (after its files are installed), or stop it.
    Start,
    Stop,
    /// Look for devices again.
    Refresh,
    Name(String),
    Addresses(Vec<String>),
    /// A link ("bluetooth") on or off.
    Link(String, bool),
    Pair(String),
    Accept(String),
    /// Turn down its request, or take back ours.
    Cancel(String),
    Unpair(String),
    Feature(String, String, bool),
    Ring(String),
    Ping(String),
    Clipboard(String),
    /// Connect its storage and open it in the files app.
    Browse(String),
    Messages(String),
    /// Send files, by their file:// addresses.
    Send(String, Vec<String>),
}

/// Carry it out; what to say when it worked (empty for nothing).
pub async fn run(cmd: Cmd) -> Result<String, String> {
    let conn = zbus::Connection::session().await.map_err(|e| e.to_string())?;
    if cmd == Cmd::Start {
        let bus = zbus::fdo::DBusProxy::new(&conn).await.map_err(|e| e.to_string())?;
        // just installed: the bus may not have seen its service file yet
        let _ = bus.reload_config().await;
        let name = zbus::names::WellKnownName::try_from(DEST).map_err(|e| e.to_string())?;
        bus.start_service_by_name(name, 0).await.map_err(|e| format!("KDE Connect didn't start: {e}"))?;
        return Ok("KDE Connect is on".into());
    }
    if !running(&conn).await {
        return if cmd == Cmd::Stop { Ok(String::new()) } else { Err("KDE Connect isn't running".into()) };
    }
    let daemon = async |method: &str| call(&conn, ROOT, DAEMON, method, &(), 5).await.map(|_| ());
    let device = async |id: &str, method: &str| call(&conn, &device_path(id), DEVICE, method, &(), 5).await.map(|_| ());
    let plugin = async |id: &str, plugin: &str, method: &str| call(&conn, &format!("{}/{plugin}", device_path(id)), &format!("{DEVICE}.{plugin}"), method, &(), 5).await.map(|_| ());
    let said = |s: &str| Ok(s.to_string());
    match cmd {
        Cmd::Start => unreachable!(),
        Cmd::Stop => {
            call(&conn, "/MainApplication", "org.qtproject.Qt.QCoreApplication", "quit", &(), 5).await?;
            said("KDE Connect is off")
        }
        Cmd::Refresh => daemon("forceOnNetworkChange").await.map(|_| String::new()),
        Cmd::Name(n) => {
            call(&conn, ROOT, DAEMON, "setAnnouncedName", &(n.as_str(),), 5).await?;
            Ok(format!("Devices now see this computer as {n}"))
        }
        Cmd::Addresses(a) => {
            call(&conn, ROOT, "org.freedesktop.DBus.Properties", "Set", &(DAEMON, "customDevices", Value::from(a)), 5).await?;
            daemon("forceOnNetworkChange").await?;
            Ok(String::new())
        }
        Cmd::Link(id, on) => {
            call(&conn, ROOT, DAEMON, "setLinkProviderState", &(id.as_str(), on), 5).await?;
            Ok(String::new())
        }
        Cmd::Pair(id) => device(&id, "requestPairing").await.map(|_| String::new()),
        Cmd::Accept(id) => device(&id, "acceptPairing").await.map(|_| "Paired".into()),
        Cmd::Cancel(id) => device(&id, "cancelPairing").await.map(|_| String::new()),
        Cmd::Unpair(id) => device(&id, "unpair").await.map(|_| "Unpaired".into()),
        Cmd::Feature(id, p, on) => {
            call(&conn, &device_path(&id), DEVICE, "setPluginEnabled", &(p.as_str(), on), 5).await?;
            Ok(String::new())
        }
        Cmd::Ring(id) => plugin(&id, "findmyphone", "ring").await.map(|_| "Ringing it: stop it on the device".into()),
        Cmd::Ping(id) => plugin(&id, "ping", "sendPing").await.map(|_| "Ping sent".into()),
        Cmd::Clipboard(id) => plugin(&id, "clipboard", "sendClipboard").await.map(|_| "Clipboard sent".into()),
        Cmd::Messages(id) => plugin(&id, "sms", "launchApp").await.map(|_| String::new()),
        Cmd::Send(id, urls) => {
            let n = urls.len();
            call(&conn, &format!("{}/share", device_path(&id)), &format!("{DEVICE}.share"), "shareUrls", &(urls,), 10).await?;
            Ok(if n == 1 { "Sending 1 file".into() } else { format!("Sending {n} files") })
        }
        Cmd::Browse(id) => {
            let (path, iface) = (format!("{}/sftp", device_path(&id)), format!("{DEVICE}.sftp"));
            let mount = async || Ok::<bool, String>(call(&conn, &path, &iface, "mountAndWait", &(), 30).await?.body().deserialize().unwrap_or(false));
            let mut ok = mount().await?;
            if !ok {
                // a connection that dropped can leave its mount in the way of a new one
                let at: Option<String> = call(&conn, &path, &iface, "mountPoint", &(), 5).await.ok().and_then(|m| m.body().deserialize().ok());
                if let Some(at) = at && clear_dead_mount(&at).await {
                    ok = mount().await?;
                }
            }
            if !ok {
                let why: String = call(&conn, &path, &iface, "getMountError", &(), 5).await.ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
                return Err(if why.is_empty() { "Couldn't open its files".into() } else { why });
            }
            // the folders it shares, or the top when it doesn't say
            let dirs: HashMap<String, OwnedValue> = call(&conn, &path, &iface, "getDirectories", &(), 5).await.ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
            let at = match dirs.into_keys().min() {
                Some(d) => d,
                None => call(&conn, &path, &iface, "mountPoint", &(), 5).await?.body().deserialize().map_err(|e| e.to_string())?,
            };
            let mut child = tokio::process::Command::new("xdg-open").arg(at).spawn().map_err(|e| format!("Couldn't open the files app: {e}"))?;
            tokio::spawn(async move { child.wait().await });
            Ok(String::new())
        }
    }
}

/// Detach the mount at `at` if the sshfs behind it is gone; true when it did. KDE Connect can't
/// clear it while an app still has one of its files open, so this detaches it lazily (`-z`). A
/// mount that works, or is only slow to answer, is left alone.
async fn clear_dead_mount(at: &str) -> bool {
    let stat = tokio::time::timeout(Duration::from_secs(3), tokio::fs::metadata(at)).await;
    if !matches!(stat, Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotConnected) {
        return false;
    }
    tokio::process::Command::new("fusermount3").args(["-uz", "--", at]).status().await.is_ok_and(|s| s.success())
}

/// Browsing a device's files goes through sshfs, which is a package of its own.
pub fn can_browse() -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("sshfs").is_file()))
}

/// Signals that don't change anything in [`State`] (and come often).
fn matters(m: &zbus::Message) -> bool {
    let h = m.header();
    let i = h.interface().map(|i| i.as_str()).unwrap_or_default();
    !["notifications", "mprisremote", "telephony", "sms", "contacts", "sftp", "share"].iter().any(|p| i.strip_prefix(DEVICE).and_then(|r| r.strip_prefix('.')).is_some_and(|r| r.starts_with(p)))
}

/// Everything now, and again each time something changes.
pub fn stream() -> impl iced::futures::Stream<Item = State> {
    iced::stream::channel(8, async |mut out| {
        let Ok(conn) = zbus::Connection::session().await else { return std::future::pending().await };
        let rules = (|| {
            let its = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender(DEST)?.build();
            // the daemon starting and stopping
            let owner = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender("org.freedesktop.DBus")?.interface("org.freedesktop.DBus")?.member("NameOwnerChanged")?.arg(0, DEST)?.build();
            Ok::<_, zbus::Error>((its, owner))
        })();
        let Ok((its, owner)) = rules else { return std::future::pending().await };
        let (Ok(its), Ok(owner)) = (zbus::MessageStream::for_match_rule(its, &conn, Some(64)).await, zbus::MessageStream::for_match_rule(owner, &conn, Some(8)).await) else {
            eprintln!("tern-shell: can't watch KDE Connect, so your devices won't show");
            return std::future::pending().await;
        };
        let mut signals = iced::futures::stream::select(its, owner).filter(|m| std::future::ready(m.as_ref().is_ok_and(matters)));
        let mut last = None;
        loop {
            let now = read_on(&conn).await;
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                if out.send(now).await.is_err() {
                    return;
                }
            }
            if signals.next().await.is_none() {
                return;
            }
            // a burst of signals (a device connecting) counts once, but never waits for long
            let settle = async { while tokio::time::timeout(Duration::from_millis(250), signals.next()).await.is_ok_and(|s| s.is_some()) {} };
            let _ = tokio::time::timeout(Duration::from_secs(2), settle).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, pair: Pair, reachable: bool) -> Device {
        Device { id: name.into(), name: name.into(), pair, reachable, ..Default::default() }
    }

    #[test]
    fn working_needs_a_paired_device() {
        let mut s = State { installed: true, running: true, devices: vec![dev("new", Pair::No, true)], ..Default::default() };
        assert!(!s.working());
        s.devices.push(dev("phone", Pair::Yes, false));
        assert!(s.working() && s.connected().is_none());
        s.running = false;
        assert!(!s.working());
    }

    #[test]
    fn only_dead_mounts_are_cleared() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(!rt.block_on(clear_dead_mount(std::env::temp_dir().to_str().unwrap())));
        assert!(!rt.block_on(clear_dead_mount("/nonexistent/tern")));
    }

    #[test]
    fn devices_in_order_and_in_words() {
        let mut v = vec![dev("c", Pair::No, true), dev("b", Pair::Yes, false), dev("z", Pair::Yes, true), dev("A", Pair::Yes, true)];
        sort(&mut v);
        assert_eq!(v.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["A", "z", "b", "c"]);
        let d = Device { battery: Some((80, true)), signal: Some(("LTE".into(), 3)), loaded: vec!["kdeconnect_sms".into()], ..dev("p", Pair::Yes, true) };
        assert_eq!(d.status(), "Connected · 80%, charging · LTE");
        assert!(d.has("sms") && !d.has("share"));
        assert!(!Device { reachable: false, ..d }.has("sms"));
    }

    #[test]
    fn links() {
        assert_eq!(parse_link("LAN|lan|enabled"), Some(Link { id: "lan".into(), on: true }));
        assert_eq!(parse_link("Bluetooth (beta)|bluetooth|disabled"), Some(Link { id: "bluetooth".into(), on: false }));
        assert_eq!(parse_link("?"), None);
    }

    /// Reads the real daemon, changing nothing: run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn reads_kde_connect() {
        let s = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(read());
        println!("running {} links {:?} working {}", s.running, s.links, s.working());
        for d in &s.devices {
            println!("{} {:?} {} · {} of {} features", d.kind_name(), d.pair, d.status(), d.loaded.len(), d.supported.len());
        }
    }
}
