//! The system tray: apps' StatusNotifierItems (chat apps, Steam, Nextcloud, VPN clients…) shown in
//! UniBar, and their menus (com.canonical.dbusmenu). Tern is the StatusNotifierWatcher, which apps
//! register with, unless another one already runs; then Tern asks that one for the items.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt};
use iced::widget::image;
use tokio::sync::mpsc;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";

#[derive(Debug, Clone)]
pub enum Icon {
    File(PathBuf),
    Pixels(image::Handle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Nothing to show now: hidden.
    Passive,
    Active,
    NeedsAttention,
}

/// One app's tray icon.
#[derive(Debug, Clone)]
pub struct Item {
    /// What it registered as ("bus/path"), which names it here.
    pub key: String,
    pub title: String,
    pub status: Status,
    pub icon: Option<Icon>,
    /// A one-colour ("-symbolic") icon, to be drawn in the bar's text colour.
    pub symbolic: bool,
    /// Its menu's object path, if it has one.
    pub menu: Option<String>,
    /// Clicking it should show the menu rather than activate it.
    pub is_menu: bool,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Tray),
    /// An item appeared or changed.
    Update(Item),
    Remove(String),
    Unavailable(String),
}

/// For talking to the items.
#[derive(Clone)]
pub struct Tray(zbus::Connection);

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tray")
    }
}

/// An item's bus name and object path, from what it registered as.
pub fn split_key(key: &str) -> (&str, &str) {
    match key.find('/') {
        Some(i) => (&key[..i], &key[i..]),
        None => (key, "/StatusNotifierItem"),
    }
}

/// An entry in an item's menu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuEntry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    /// A check box or radio button: (radio, on).
    pub toggle: Option<(bool, bool)>,
    pub icon: Option<Icon>,
    pub children: Vec<MenuEntry>,
}

impl PartialEq for Icon {
    fn eq(&self, other: &Icon) -> bool {
        match (self, other) {
            (Icon::File(a), Icon::File(b)) => a == b,
            _ => false,
        }
    }
}

impl Tray {
    /// Left click. `false` if the app doesn't take it (many only have a menu).
    pub async fn activate(self, key: String) -> bool {
        self.call_item(&key, "Activate", &(0i32, 0i32)).await
    }

    /// Middle click.
    pub async fn secondary(self, key: String) {
        self.call_item(&key, "SecondaryActivate", &(0i32, 0i32)).await;
    }

    /// The app's own menu, for items without a dbusmenu.
    pub async fn context_menu(self, key: String) {
        self.call_item(&key, "ContextMenu", &(0i32, 0i32)).await;
    }

    pub async fn scroll(self, key: String, delta: i32, vertical: bool) {
        self.call_item(&key, "Scroll", &(delta, if vertical { "vertical" } else { "horizontal" })).await;
    }

    async fn call_item<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, key: &str, method: &str, body: &B) -> bool {
        let (bus, path) = split_key(key);
        let Ok(p) = zbus::Proxy::new(&self.0, bus.to_string(), path.to_string(), ITEM).await else { return false };
        p.call_method(method, body).await.is_ok()
    }

    /// An item's menu, read fresh (`parent` 0 for the whole menu; a submenu's id to let the app
    /// fill it first).
    pub async fn menu(self, key: String, menu: String, parent: i32) -> Option<Vec<MenuEntry>> {
        let (bus, _) = split_key(&key);
        let p = zbus::Proxy::new(&self.0, bus.to_string(), menu, MENU).await.ok()?;
        // apps fill some menus only when told they're about to show (a failure here is fine)
        let _ = tokio::time::timeout(Duration::from_millis(300), p.call_method("AboutToShow", &(parent,))).await;
        let reply = tokio::time::timeout(Duration::from_secs(2), p.call_method("GetLayout", &(0i32, -1i32, Vec::<&str>::new()))).await.ok()?.ok()?;
        let (_rev, (id, props, children)): (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) = reply.body().deserialize().ok()?;
        let root = entry(id, &props, children.iter().map(|c| &**c));
        Some(root.children)
    }

    /// A menu entry was chosen.
    pub async fn menu_clicked(self, key: String, menu: String, id: i32) {
        let (bus, _) = split_key(&key);
        if let Ok(p) = zbus::Proxy::new(&self.0, bus.to_string(), menu, MENU).await {
            let _ = p.call_method("Event", &(id, "clicked", Value::from(0i32), 0u32)).await;
        }
    }
}

/// A menu entry from its properties and children (each a variant holding a structure).
fn entry<'a>(id: i32, props: &HashMap<String, OwnedValue>, children: impl Iterator<Item = &'a Value<'a>>) -> MenuEntry {
    let s = |k: &str| props.get(k).and_then(|v| <&str>::try_from(&**v).ok()).map(str::to_string);
    let b = |k: &str| props.get(k).and_then(|v| bool::try_from(&**v).ok());
    let toggle = match s("toggle-type").as_deref() {
        Some(t @ ("checkmark" | "radio")) => Some((t == "radio", props.get("toggle-state").and_then(|v| i32::try_from(&**v).ok()) == Some(1))),
        _ => None,
    };
    let icon = s("icon-name").and_then(|n| icon_file(&n, None)).map(Icon::File).or_else(|| {
        let Value::Array(a) = &**props.get("icon-data")? else { return None };
        let png: Vec<u8> = a.iter().filter_map(|b| u8::try_from(b).ok()).collect();
        (!png.is_empty()).then(|| Icon::Pixels(image::Handle::from_bytes(png)))
    });
    MenuEntry {
        id,
        label: s("label").map(|l| mnemonic(&l)).unwrap_or_default(),
        enabled: b("enabled").unwrap_or(true),
        separator: s("type").as_deref() == Some("separator"),
        toggle,
        icon,
        children: tidy(children.filter_map(child).collect()),
    }
}

/// Without separators at the ends or two in a row.
fn tidy(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for e in entries {
        if e.separator && out.last().is_none_or(|l| l.separator) {
            continue;
        }
        out.push(e);
    }
    while out.last().is_some_and(|l| l.separator) {
        out.pop();
    }
    out
}

/// A child in a layout: a variant holding (id, properties, children), left out if hidden.
fn child<'a>(v: &'a Value<'a>) -> Option<MenuEntry> {
    let v = match v {
        Value::Value(inner) => &**inner,
        v => v,
    };
    let Value::Structure(st) = v else { return None };
    let f = st.fields();
    let id = i32::try_from(f.first()?).ok()?;
    let Value::Dict(d) = f.get(1)? else { return None };
    let mut props = HashMap::new();
    for (k, v) in d.iter() {
        // a{sv}: the values come wrapped in a variant
        let v = match v {
            Value::Value(inner) => &**inner,
            v => v,
        };
        let (Ok(k), Ok(v)) = (<&str>::try_from(k), v.try_to_owned()) else { continue };
        props.insert(k.to_string(), v);
    }
    if props.get("visible").and_then(|v| bool::try_from(&**v).ok()) == Some(false) {
        return None;
    }
    let kids: Vec<&Value> = match f.get(2) {
        Some(Value::Array(a)) => a.iter().collect(),
        _ => vec![],
    };
    Some(entry(id, &props, kids.into_iter()))
}

/// A menu label without its keyboard-mnemonic underscores ("_Open" → "Open", "__" → "_").
fn mnemonic(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

// --- the watcher ----------------------------------------------------------------------------

enum Reg {
    Add(String),
    Remove(String),
}

struct Watcher {
    items: Arc<Mutex<Vec<String>>>,
    tx: mpsc::UnboundedSender<Reg>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(&self, service: &str, #[zbus(header)] hdr: zbus::message::Header<'_>, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        // apps give their bus name, or (Ayatana's) just an object path on their connection
        let key = if service.starts_with('/') {
            format!("{sender}{service}")
        } else if service.is_empty() {
            format!("{sender}/StatusNotifierItem")
        } else {
            format!("{service}/StatusNotifierItem")
        };
        {
            let mut items = self.items.lock().unwrap();
            if items.contains(&key) {
                return;
            }
            items.push(key.clone());
        }
        let _ = self.tx.send(Reg::Add(key.clone()));
        let _ = Self::status_notifier_item_registered(&emitter, &key).await;
    }

    async fn register_status_notifier_host(&self, _service: &str, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        let _ = Self::status_notifier_host_registered(&emitter).await;
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.lock().unwrap().clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(emitter: &SignalEmitter<'_>, service: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(emitter: &SignalEmitter<'_>, service: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Be the watcher, if no one else is.
async fn serve_watcher(conn: &zbus::Connection, items: Arc<Mutex<Vec<String>>>, tx: mpsc::UnboundedSender<Reg>) -> bool {
    if conn.object_server().at(WATCHER_PATH, Watcher { items, tx }).await.is_err() {
        return false;
    }
    match conn.request_name_with_flags(WATCHER, zbus::fdo::RequestNameFlags::DoNotQueue.into()).await {
        Ok(zbus::fdo::RequestNameReply::PrimaryOwner | zbus::fdo::RequestNameReply::AlreadyOwner) => true,
        _ => {
            let _ = conn.object_server().remove::<Watcher, _>(WATCHER_PATH).await;
            false
        }
    }
}

/// As the watcher: forget the items of apps that leave the bus.
async fn watch_owners(conn: zbus::Connection, items: Arc<Mutex<Vec<String>>>, tx: mpsc::UnboundedSender<Reg>) {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else { return };
    let Ok(mut changes) = dbus.receive_name_owner_changed().await else { return };
    while let Some(sig) = changes.next().await {
        let Ok(args) = sig.args() else { continue };
        if args.new_owner().is_some() {
            continue;
        }
        let name = args.name().to_string();
        let gone: Vec<String> = {
            let mut v = items.lock().unwrap();
            let gone = v.iter().filter(|k| split_key(k).0 == name).cloned().collect();
            v.retain(|k| split_key(k).0 != name);
            gone
        };
        for k in gone {
            let _ = conn.emit_signal(None::<&str>, WATCHER_PATH, WATCHER, "StatusNotifierItemUnregistered", &(k.as_str(),)).await;
            let _ = tx.send(Reg::Remove(k));
        }
    }
}

/// With someone else's watcher: register as a host and follow its list.
async fn follow_watcher(conn: zbus::Connection, host: String, tx: mpsc::UnboundedSender<Reg>) {
    let Ok(p) = zbus::Proxy::new(&conn, WATCHER, WATCHER_PATH, WATCHER).await else { return };
    let Ok(mut signals) = p.receive_all_signals().await else { return };
    let _ = p.call_method("RegisterStatusNotifierHost", &(host.as_str(),)).await;
    if let Ok(list) = p.get_property::<Vec<String>>("RegisteredStatusNotifierItems").await {
        for k in list {
            let _ = tx.send(Reg::Add(k));
        }
    }
    while let Some(m) = signals.next().await {
        let member = m.header().member().map(|m| m.to_string());
        let Ok(key) = m.body().deserialize::<String>() else { continue };
        match member.as_deref() {
            Some("StatusNotifierItemRegistered") => _ = tx.send(Reg::Add(key)),
            Some("StatusNotifierItemUnregistered") => _ = tx.send(Reg::Remove(key)),
            _ => {}
        }
    }
}

// --- the items ------------------------------------------------------------------------------

/// Read an item, then again whenever it says something changed, until it goes away.
async fn follow_item(conn: zbus::Connection, key: String, tx: mpsc::UnboundedSender<Event>) {
    let (bus, path) = split_key(&key);
    let (bus, path) = (bus.to_string(), path.to_string());
    let signals = match zbus::Proxy::new(&conn, bus.clone(), path.clone(), ITEM).await {
        Ok(p) => p.receive_all_signals().await.ok(),
        Err(_) => None,
    };
    let Ok(props) = zbus::Proxy::new(&conn, bus, path, "org.freedesktop.DBus.Properties").await else {
        let _ = tx.send(Event::Remove(key));
        return;
    };
    let read = async || -> Option<Item> {
        let all: HashMap<String, OwnedValue> = tokio::time::timeout(Duration::from_secs(3), props.call("GetAll", &(ITEM,))).await.ok()?.ok()?;
        Some(item(&key, &all))
    };
    match read().await {
        Some(it) => _ = tx.send(Event::Update(it)),
        None => {
            let _ = tx.send(Event::Remove(key));
            return;
        }
    }
    let Some(mut signals) = signals else { return };
    while signals.next().await.is_some() {
        // apps send several at once (icon, tooltip, status): read once they've settled
        tokio::time::sleep(Duration::from_millis(60)).await;
        while let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(1), signals.next()).await {}
        match read().await {
            Some(it) => _ = tx.send(Event::Update(it)),
            None => {
                let _ = tx.send(Event::Remove(key));
                return;
            }
        }
    }
}

/// An item from its properties.
fn item(key: &str, p: &HashMap<String, OwnedValue>) -> Item {
    let s = |k: &str| p.get(k).and_then(|v| <&str>::try_from(&**v).ok()).filter(|s| !s.is_empty()).map(str::to_string);
    let status = match s("Status").as_deref() {
        Some("Passive") => Status::Passive,
        Some("NeedsAttention") => Status::NeedsAttention,
        _ => Status::Active,
    };
    let theme_path = s("IconThemePath");
    let named = |k: &str| s(k).and_then(|n| icon_file(&n, theme_path.as_deref()).map(|f| (n, f)));
    let pixmap = |k: &str| p.get(k).and_then(|v| pixmap(v));
    let attention = status == Status::NeedsAttention;
    let (icon, symbolic) = match (attention.then(|| named("AttentionIconName")).flatten(), attention.then(|| pixmap("AttentionIconPixmap")).flatten()) {
        (Some((n, f)), _) => (Some(Icon::File(f)), n.ends_with("-symbolic")),
        (None, Some(px)) => (Some(Icon::Pixels(px)), false),
        _ => match named("IconName") {
            Some((n, f)) => (Some(Icon::File(f)), n.ends_with("-symbolic")),
            None => (pixmap("IconPixmap").map(Icon::Pixels), false),
        },
    };
    // the tooltip's title says more than the app's id
    let tooltip = p.get("ToolTip").and_then(|v| match &**v {
        Value::Structure(st) => st.fields().get(2).and_then(|t| <&str>::try_from(t).ok()).filter(|t| !t.is_empty()).map(str::to_string),
        _ => None,
    });
    let menu = p.get("Menu").and_then(|v| match &**v {
        Value::ObjectPath(o) if o.as_str() != "/" => Some(o.to_string()),
        Value::Str(o) if o.starts_with('/') && o.as_str() != "/" => Some(o.to_string()),
        _ => None,
    });
    Item {
        key: key.to_string(),
        title: s("Title").or(tooltip).or_else(|| s("Id")).unwrap_or_else(|| split_key(key).0.to_string()),
        status,
        icon,
        symbolic,
        menu,
        is_menu: p.get("ItemIsMenu").and_then(|v| bool::try_from(&**v).ok()).unwrap_or(false),
    }
}

/// The size of picture to pick from an item's pixmaps, in pixels.
const WANT: i32 = 48;

/// The best of an item's pixmaps, a(iiay): ARGB32 in network byte order.
fn pixmap(v: &Value) -> Option<image::Handle> {
    let Value::Array(a) = v else { return None };
    let mut best: Option<(i32, i32, Vec<u8>)> = None;
    for px in a.iter() {
        let Value::Structure(st) = px else { continue };
        let f = st.fields();
        let (Some(Ok(w)), Some(Ok(h)), Some(Value::Array(bytes))) = (f.first().map(i32::try_from), f.get(1).map(i32::try_from), f.get(2)) else { continue };
        if w <= 0 || h <= 0 {
            continue;
        }
        // the smallest at least WANT across, else the biggest
        let better = match &best {
            None => true,
            Some((bw, ..)) => (*bw < WANT && w > *bw) || (w >= WANT && w < *bw),
        };
        if better {
            best = Some((w, h, bytes.iter().filter_map(|b| u8::try_from(b).ok()).collect()));
        }
    }
    let (w, h, argb) = best?;
    argb_to_rgba(w as u32, h as u32, &argb)
}

fn argb_to_rgba(w: u32, h: u32, argb: &[u8]) -> Option<image::Handle> {
    let n = (w * h * 4) as usize;
    if argb.len() < n {
        return None;
    }
    let rgba: Vec<u8> = argb[..n].chunks_exact(4).flat_map(|p| [p[1], p[2], p[3], p[0]]).collect();
    Some(image::Handle::from_rgba(w, h, rgba))
}

/// An icon by name: a path, a file in the app's own icon folder, or one from the icon theme.
fn icon_file(name: &str, theme_path: Option<&str>) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Path::new(name).exists().then(|| PathBuf::from(name));
    }
    if let Some(dir) = theme_path {
        if let Some(f) = find_in(Path::new(dir), name, 4) {
            return Some(f);
        }
    }
    crate::search::find_icon(name, None)
}

/// `name`.png/.svg in `dir` or (up to `depth` levels) below it, the biggest PNG first.
fn find_in(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    for ext in ["svg", "png"] {
        let f = dir.join(format!("{name}.{ext}"));
        if f.exists() {
            return Some(f);
        }
    }
    if depth == 0 {
        return None;
    }
    let mut subs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    // "scalable" and big sizes ("256x256") before small ones
    subs.sort_by_key(|p| {
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if n == "scalable" { -10_000 } else { -n.split('x').next().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0) }
    });
    subs.iter().find_map(|d| find_in(d, name, depth - 1))
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(64, async |mut out| {
        let conn = match zbus::Connection::session().await {
            Ok(c) => c,
            Err(e) => {
                let _ = out.send(Event::Unavailable(format!("no session bus ({e})"))).await;
                return;
            }
        };
        let (reg_tx, mut reg_rx) = mpsc::unbounded_channel::<Reg>();
        let items = Arc::new(Mutex::new(Vec::<String>::new()));
        let ours = serve_watcher(&conn, items.clone(), reg_tx.clone()).await;
        let host = format!("org.kde.StatusNotifierHost-{}", std::process::id());
        let _ = conn.request_name(host.as_str()).await;
        if ours {
            tokio::spawn(watch_owners(conn.clone(), items.clone(), reg_tx.clone()));
        } else {
            tokio::spawn(follow_watcher(conn.clone(), host, reg_tx.clone()));
        }
        let _ = out.send(Event::Ready(Tray(conn.clone()))).await;

        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<Event>();
        let mut following: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
        loop {
            let ev = tokio::select! {
                Some(r) = reg_rx.recv() => match r {
                    Reg::Add(key) => {
                        if !following.contains_key(&key) {
                            following.insert(key.clone(), tokio::spawn(follow_item(conn.clone(), key, ev_tx.clone())));
                        }
                        continue;
                    }
                    Reg::Remove(key) => {
                        if let Some(t) = following.remove(&key) {
                            t.abort();
                        }
                        Event::Remove(key)
                    }
                },
                Some(e) = ev_rx.recv() => {
                    if let Event::Remove(key) = &e {
                        // it couldn't be read: gone (it can register again)
                        following.remove(key);
                        items.lock().unwrap().retain(|k| k != key);
                    }
                    e
                }
                else => break,
            };
            if out.send(ev).await.is_err() {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_labels() {
        assert_eq!(split_key(":1.45/org/ayatana/NotificationItem/x"), (":1.45", "/org/ayatana/NotificationItem/x"));
        assert_eq!(split_key("org.kde.StatusNotifierItem-12-1"), ("org.kde.StatusNotifierItem-12-1", "/StatusNotifierItem"));
        assert_eq!(mnemonic("_Open"), "Open");
        assert_eq!(mnemonic("Save__As"), "Save_As");
        let sep = MenuEntry { separator: true, ..Default::default() };
        let item = MenuEntry { label: "Open".into(), ..Default::default() };
        let t = tidy(vec![sep.clone(), item.clone(), sep.clone(), sep.clone(), item.clone(), sep]);
        assert_eq!(t.iter().map(|e| e.separator).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    fn pixmaps_become_rgba() {
        // one ARGB pixel: opaque red
        let h = argb_to_rgba(1, 1, &[255, 255, 0, 0]).unwrap();
        match h {
            image::Handle::Rgba { pixels, .. } => assert_eq!(&pixels[..], &[255, 0, 0, 255]),
            _ => panic!(),
        }
        assert!(argb_to_rgba(2, 2, &[0; 8]).is_none());
    }

    /// Talks to the real session bus: run by hand with `--ignored`.
    #[tokio::test]
    #[ignore]
    async fn lists_items() {
        let mut s = Box::pin(stream());
        let Some(Event::Ready(tray)) = s.next().await else { panic!() };
        while let Ok(Some(e)) = tokio::time::timeout(Duration::from_secs(3), s.next()).await {
            println!("{e:?}");
            if let Event::Update(Item { key, menu: Some(menu), .. }) = e {
                fn show(es: &[MenuEntry], depth: usize) {
                    for e in es {
                        println!("{}{} {:?} enabled={} toggle={:?}", "  ".repeat(depth), e.id, if e.separator { "---" } else { &e.label }, e.enabled, e.toggle);
                        show(&e.children, depth + 1);
                    }
                }
                show(&tray.clone().menu(key, menu, 0).await.expect("menu"), 1);
                break;
            }
        }
    }
}
