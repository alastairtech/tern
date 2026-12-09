//! Tern's notification service: org.freedesktop.Notifications on the session bus, so apps'
//! notifications (notify-send, browsers, chat apps…) come to tern-shell, which shows them as
//! toasts and keeps them in the side panel.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use iced::futures::SinkExt;
use iced::widget::image;
use zbus::zvariant::{OwnedValue, Value};

const PATH: &str = "/org/freedesktop/Notifications";
const IFACE: &str = "org.freedesktop.Notifications";

/// A notification's picture.
#[derive(Debug, Clone)]
pub enum Icon {
    /// An SVG file (raster files are read into `Pixels` when the notification comes).
    File(PathBuf),
    /// Pixels the app sent, or a raster file read when the notification came (apps like Chrome
    /// send temporary files with no extension, which they delete later).
    Pixels(image::Handle),
    /// One of Tern's own glyphs (for Tern's notifications).
    Glyph(&'static [u8]),
}

#[derive(Debug, Clone)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    /// (key, label); "default" is clicking the notification.
    pub actions: Vec<(String, String)>,
    pub icon: Option<Icon>,
    /// 0 low, 1 normal, 2 critical.
    pub urgency: u8,
    /// Milliseconds; -1 the server decides, 0 never.
    pub timeout: i32,
    /// Don't keep it in the panel.
    pub transient: bool,
    /// Stays after an action is used.
    pub resident: bool,
    /// The app's desktop entry name, if it said (the `desktop-entry` hint).
    pub desktop_entry: Option<String>,
    pub time: chrono::DateTime<chrono::Local>,
}

impl Note {
    /// A notification from Tern itself.
    pub fn tern(summary: impl Into<String>, body: impl Into<String>, glyph: &'static [u8]) -> Note {
        Note {
            id: next_id(),
            app: "Tern".into(),
            summary: summary.into(),
            body: body.into(),
            actions: vec![],
            icon: Some(Icon::Glyph(glyph)),
            urgency: 1,
            timeout: -1,
            transient: true,
            resident: false,
            desktop_entry: None,
            time: chrono::Local::now(),
        }
    }
}

static NEXT: AtomicU32 = AtomicU32::new(1);

pub fn next_id() -> u32 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Why a notification closed (the spec's numbers).
#[derive(Debug, Clone, Copy)]
pub enum Reason {
    Expired = 1,
    Dismissed = 2,
    Closed = 3,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Bus),
    Notify(Note),
    /// The app took it back.
    Close(u32),
    /// Another notification service has the name.
    Unavailable(String),
}

/// For telling apps what happened to their notifications.
#[derive(Clone)]
pub struct Bus(zbus::Connection);

impl std::fmt::Debug for Bus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bus")
    }
}

impl Bus {
    pub async fn closed(self, id: u32, reason: Reason) {
        let _ = self.0.emit_signal(None::<&str>, PATH, IFACE, "NotificationClosed", &(id, reason as u32)).await;
    }

    pub async fn action(self, id: u32, key: String) {
        let _ = self.0.emit_signal(None::<&str>, PATH, IFACE, "ActionInvoked", &(id, key.as_str())).await;
    }
}

struct Server {
    tx: tokio::sync::mpsc::UnboundedSender<Event>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "actions", "icon-static", "persistence"]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id != 0 { replaces_id } else { next_id() };
        let byte = |k: &str| hints.get(k).and_then(|v| u8::try_from(&**v).ok());
        let flag = |k: &str| hints.get(k).and_then(|v| bool::try_from(&**v).ok()).unwrap_or(false);
        let string = |k: &str| hints.get(k).and_then(|v| <&str>::try_from(&**v).ok()).map(str::to_string);
        let icon = ["image-data", "image_data"]
            .iter()
            .find_map(|k| hints.get(*k).and_then(|v| pixels(v)))
            .map(Icon::Pixels)
            .or_else(|| string("image-path").or_else(|| string("image_path")).and_then(|p| icon_file(&p)).and_then(file_icon))
            .or_else(|| icon_file(&app_icon).and_then(file_icon))
            .or_else(|| hints.get("icon_data").and_then(|v| pixels(v)).map(Icon::Pixels))
            .or_else(|| string("desktop-entry").and_then(|d| icon_file(&d)).and_then(file_icon))
            // "Google Chrome" → google-chrome
            .or_else(|| icon_file(&app_name.trim().to_lowercase().replace(' ', "-")).and_then(file_icon));
        let note = Note {
            id,
            app: app_name,
            summary,
            body,
            actions: actions.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].clone(), c[1].clone())).collect(),
            icon,
            urgency: byte("urgency").unwrap_or(1),
            timeout: expire_timeout,
            transient: flag("transient"),
            resident: flag("resident"),
            desktop_entry: string("desktop-entry"),
            time: chrono::Local::now(),
        };
        let _ = self.tx.send(Event::Notify(note));
        id
    }

    fn close_notification(&self, id: u32) {
        let _ = self.tx.send(Event::Close(id));
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("Tern", "Tern", env!("CARGO_PKG_VERSION"), "1.2")
    }
}

/// An icon name or path, as a file.
fn icon_file(name: &str) -> Option<PathBuf> {
    let name = name.strip_prefix("file://").unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    crate::search::find_icon(name, None)
}

/// An icon file as a picture: SVGs stay files, raster pictures are read now, so ones without an
/// extension still load and ones the app deletes later still show.
fn file_icon(p: PathBuf) -> Option<Icon> {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return Some(Icon::File(p));
    }
    std::fs::read(&p).ok().map(|bytes| Icon::Pixels(image::Handle::from_bytes(bytes)))
}

/// The spec's image-data, (iiibiiay): width, height, rowstride, alpha, bits, channels, bytes.
fn pixels(v: &Value) -> Option<image::Handle> {
    let Value::Structure(s) = v else { return None };
    let f = s.fields();
    if f.len() < 7 {
        return None;
    }
    let int = |i: usize| i32::try_from(&f[i]).ok();
    let (w, h, stride, channels) = (int(0)? as usize, int(1)? as usize, int(2)? as usize, int(5)? as usize);
    let Value::Array(a) = &f[6] else { return None };
    let bytes: Vec<u8> = a.iter().filter_map(|b| u8::try_from(b).ok()).collect();
    if w == 0 || h == 0 || !(channels == 3 || channels == 4) || bytes.len() < stride * (h - 1) + w * channels {
        return None;
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = &bytes[y * stride..];
        for x in 0..w {
            let p = &row[x * channels..];
            rgba.extend_from_slice(&[p[0], p[1], p[2], if channels == 4 { p[3] } else { 255 }]);
        }
    }
    Some(image::Handle::from_rgba(w as u32, h as u32, rgba))
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(32, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let conn = async {
            let conn = zbus::connection::Builder::session()?.serve_at(PATH, Server { tx })?.build().await?;
            conn.request_name_with_flags(IFACE, zbus::fdo::RequestNameFlags::DoNotQueue.into()).await?;
            Ok::<_, zbus::Error>(conn)
        }
        .await;
        let conn = match conn {
            Ok(c) => c,
            Err(e) => {
                let _ = out.send(Event::Unavailable(format!("another notification service is running ({e})"))).await;
                return;
            }
        };
        let _ = out.send(Event::Ready(Bus(conn.clone()))).await;
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
        drop(conn);
    })
}

#[cfg(test)]
mod tests {
    use iced::futures::StreamExt;

    /// Talks to the real session bus: run by hand with `--ignored` while no other service has
    /// the name.
    #[tokio::test]
    #[ignore]
    async fn receives_notify_send() {
        let mut s = Box::pin(super::stream());
        assert!(matches!(s.next().await, Some(super::Event::Ready(_))));
        tokio::spawn(async {
            let _ = tokio::process::Command::new("notify-send").args(["-a", "Test", "-u", "critical", "-A", "open=Open", "Hello", "World"]).status().await;
        });
        match tokio::time::timeout(std::time::Duration::from_secs(5), s.next()).await {
            Ok(Some(super::Event::Notify(n))) => {
                assert_eq!((n.app.as_str(), n.summary.as_str(), n.body.as_str(), n.urgency), ("Test", "Hello", "World", 2));
                assert_eq!(n.actions, [("open".to_string(), "Open".to_string())]);
            }
            other => panic!("{other:?}"),
        }
    }
}
