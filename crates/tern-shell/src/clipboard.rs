//! Clipboard history: what you copy (text and images) through wlr-data-control, which lets the
//! shell see the clipboard without a window and put an earlier entry back on it. The history is
//! kept in memory only, never written to disk, and leaves out what password managers mark as
//! secret.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::futures::SinkExt;
use iced::widget::image;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self as device, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self as offer, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self as source, ZwlrDataControlSourceV1},
};

/// How many entries are kept.
pub const KEEP: usize = 50;
/// The most read of one copy: bigger text or images are left out.
const MAX_TEXT: usize = 1 << 20;
const MAX_IMAGE: usize = 32 << 20;

const TEXT_TYPES: [&str; 5] = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT"];
const PNG: &str = "image/png";
/// Set by password managers (KeePassXC, Bitwarden…) on what they copy.
const SECRET: &str = "x-kde-passwordManagerHint";

#[derive(Debug, Clone)]
pub enum Content {
    Text(String),
    Image { png: Arc<Vec<u8>>, picture: image::Handle },
}

impl Content {
    /// The same thing copied again.
    pub fn same(&self, other: &Content) -> bool {
        match (self, other) {
            (Content::Text(a), Content::Text(b)) => a == b,
            (Content::Image { png: a, .. }, Content::Image { png: b, .. }) => a == b,
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub id: u64,
    pub content: Content,
    pub time: chrono::DateTime<chrono::Local>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Clipboard),
    Copied(Clip),
    Unavailable(String),
}

/// For putting an entry back on the clipboard.
#[derive(Clone)]
pub struct Clipboard {
    conn: Connection,
    qh: QueueHandle<State>,
    manager: ZwlrDataControlManagerV1,
    device: ZwlrDataControlDeviceV1,
}

impl std::fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clipboard")
    }
}

impl Clipboard {
    /// Make `content` what's on the clipboard (apps ask for it later; the Wayland thread answers).
    pub fn set(&self, content: &Content) {
        let (mimes, bytes): (&[&str], Arc<Vec<u8>>) = match content {
            Content::Text(t) => (&TEXT_TYPES, Arc::new(t.as_bytes().to_vec())),
            Content::Image { png, .. } => (&[PNG], png.clone()),
        };
        let src = self.manager.create_data_source(&self.qh, bytes);
        for m in mimes {
            src.offer(m.to_string());
        }
        self.device.set_selection(Some(&src));
        let _ = self.conn.flush();
    }

    /// Empty the clipboard.
    pub fn clear(&self) {
        self.device.set_selection(None);
        let _ = self.conn.flush();
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

struct State {
    tx: tokio::sync::mpsc::UnboundedSender<Event>,
    conn: Connection,
    /// Each offer's types, as the compositor lists them.
    offers: HashMap<wayland_client::backend::ObjectId, Vec<String>>,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlSeat, ()> for State {
    fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for State {
    fn event(_: &mut Self, _: &ZwlrDataControlManagerV1, _: <ZwlrDataControlManagerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrDataControlOfferV1, ()> for State {
    fn event(state: &mut Self, offer: &ZwlrDataControlOfferV1, event: offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let offer::Event::Offer { mime_type } = event {
            state.offers.entry(offer.id()).or_default().push(mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for State {
    fn event(state: &mut Self, _: &ZwlrDataControlDeviceV1, event: device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            device::Event::DataOffer { id } => {
                state.offers.insert(id.id(), Vec::new());
            }
            device::Event::Selection { id: Some(offer) } => {
                let types = state.offers.remove(&offer.id()).unwrap_or_default();
                state.read(&offer, &types);
                offer.destroy();
            }
            device::Event::PrimarySelection { id: Some(offer) } => {
                state.offers.remove(&offer.id());
                offer.destroy();
            }
            _ => {}
        }
    }

    event_created_child!(State, ZwlrDataControlDeviceV1, [
        device::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlSourceV1, Arc<Vec<u8>>> for State {
    fn event(_: &mut Self, src: &ZwlrDataControlSourceV1, event: source::Event, bytes: &Arc<Vec<u8>>, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            // an app pastes: write it out (on another thread, so a slow reader can't hold this up)
            source::Event::Send { fd, .. } => {
                let bytes = bytes.clone();
                std::thread::spawn(move || {
                    let _ = std::fs::File::from(fd).write_all(&bytes);
                });
            }
            source::Event::Cancelled => src.destroy(),
            _ => {}
        }
    }
}

impl State {
    /// Read what was copied, if it's text or a PNG and not a secret.
    fn read(&self, offer: &ZwlrDataControlOfferV1, types: &[String]) {
        if types.iter().any(|t| t == SECRET) {
            return;
        }
        let text = TEXT_TYPES.iter().find(|m| types.iter().any(|t| t == *m));
        let (mime, is_text) = match (text, types.iter().any(|t| t == PNG)) {
            (Some(m), _) => (*m, true),
            (None, true) => (PNG, false),
            _ => return,
        };
        let Ok((mut reader, writer)) = std::io::pipe() else { return };
        offer.receive(mime.to_string(), writer.as_fd());
        // the request carries the pipe: send it before our end closes
        let _ = self.conn.flush();
        drop(writer);
        let tx = self.tx.clone();
        // read on another thread: the app writing may be this one (an entry put back)
        std::thread::spawn(move || {
            let limit = if is_text { MAX_TEXT } else { MAX_IMAGE };
            let mut bytes = Vec::new();
            if (&mut reader).take(limit as u64 + 1).read_to_end(&mut bytes).is_err() || bytes.is_empty() || bytes.len() > limit {
                return;
            }
            let content = if is_text {
                let t = String::from_utf8_lossy(&bytes).into_owned();
                if t.trim().is_empty() {
                    return;
                }
                Content::Text(t)
            } else {
                let png = Arc::new(bytes);
                Content::Image { picture: image::Handle::from_bytes(png.as_ref().clone()), png }
            };
            let _ = tx.send(Event::Copied(Clip { id: NEXT.fetch_add(1, Ordering::Relaxed), content, time: chrono::Local::now() }));
        });
    }
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(32, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
        std::thread::Builder::new()
            .name("tern-clipboard".into())
            .spawn(move || {
                if let Err(e) = run(tx.clone()) {
                    let _ = tx.send(Event::Unavailable(e));
                }
            })
            .expect("spawn clipboard thread");
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
    })
}

fn run(tx: tokio::sync::mpsc::UnboundedSender<Event>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let manager: ZwlrDataControlManagerV1 = globals.bind(&qh, 1..=2, ()).map_err(|_| "the compositor has no wlr-data-control".to_string())?;
    let seat: WlSeat = globals.bind(&qh, 1..=7, ()).map_err(|_| "no seat".to_string())?;
    let device = manager.get_data_device(&seat, &qh, ());
    let _ = tx.send(Event::Ready(Clipboard { conn: conn.clone(), qh: qh.clone(), manager, device }));
    let mut state = State { tx, conn, offers: HashMap::new() };
    loop {
        queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
        if state.tx.is_closed() {
            return Ok(());
        }
    }
}

/// An entry's text on one line, for lists.
pub fn one_line(t: &str, max: usize) -> String {
    let flat: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > max { format!("{}…", flat.chars().take(max - 1).collect::<String>()) } else { flat }
}

/// Add a copy to the history, newest first: copying the same thing again moves it up.
pub fn remember(history: &mut Vec<Clip>, clip: Clip) {
    history.retain(|c| !c.content.same(&clip.content));
    history.insert(0, clip);
    history.truncate(KEEP);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(id: u64, t: &str) -> Clip {
        Clip { id, content: Content::Text(t.into()), time: chrono::Local::now() }
    }

    #[test]
    fn history_keeps_one_of_each_newest_first() {
        let mut h = Vec::new();
        remember(&mut h, text(1, "a"));
        remember(&mut h, text(2, "b"));
        remember(&mut h, text(3, "a"));
        assert_eq!(h.iter().map(|c| c.id).collect::<Vec<_>>(), [3, 2]);
        for i in 0..100 {
            remember(&mut h, text(10 + i, &i.to_string()));
        }
        assert_eq!(h.len(), KEEP);
    }

    #[test]
    fn one_line_flattens_and_cuts() {
        assert_eq!(one_line("  a\n  b\tc ", 20), "a b c");
        assert_eq!(one_line("abcdefgh", 5), "abcd…");
    }
}
