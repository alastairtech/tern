//! Pictures of windows for the switcher, through the standard capture protocols:
//! ext-foreign-toplevel-list (the windows), ext-foreign-toplevel-image-capture-source (a window
//! as a capture source) and ext-image-copy-capture (copying it into a shared-memory buffer).
//!
//! niri has these from its main branch (after 26.04); without them the switcher shows app icons.
//! While the switcher is open each window gets a capture session. The next frame is asked for as
//! soon as one arrives (at most every [`FRAME`]); the compositor sends it when the window has
//! changed, and frames with nothing changed are skipped, so the pictures are live but still
//! windows cost nothing.
//! An app set to a still preview in Tern Settings' app rules gets one picture instead (some, Warp
//! for one, flicker on screen while niri takes pictures of them). So does a window hidden from
//! screen sharing (niri's `block-out-from "screencast"`): niri counts a window it has been asked
//! for two or more pictures of as being cast and blacks it out, so live pictures of it would be
//! black. One picture isn't a cast.
//! A dedicated thread owns its own Wayland connection.

use std::collections::HashMap;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::mpsc;
use std::sync::{Arc, atomic::AtomicBool, atomic::AtomicU64, atomic::Ordering};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::widget::image;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_callback::WlCallback, wl_registry, wl_shm, wl_shm::WlShm, wl_shm_pool::WlShmPool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self as th, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self as tl, ExtForeignToplevelListV1},
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self as cf, ExtImageCopyCaptureFrameV1},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self as cs, ExtImageCopyCaptureSessionV1},
};

/// Least time between two pictures of one window (about 30 a second).
const FRAME: Duration = Duration::from_millis(33);
/// Pictures are scaled down to fit this at most, and to the cards' size when the UI gives it.
/// (Under deck::QUICK, or they'd blink with each new picture.)
const MAX_W: u32 = 900;
const MAX_H: u32 = 580;
/// The 3D cards are bigger, and drawn in halves.
pub const MAX_CARD: (u32, u32) = (1120, 700);

/// The apps whose windows get one picture, not live ones, from Tern Settings' app rules
/// (window-rules.toml): those set to a still preview, and those hidden from screen sharing.
pub fn still_apps() -> std::collections::HashSet<String> {
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct Rule {
        app_id: String,
        hide_from_sharing: bool,
        still_preview: bool,
    }
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct Saved {
        app: Vec<Rule>,
    }
    let path = tern_common::config_dir().join("window-rules.toml");
    let saved: Saved = std::fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    saved.app.into_iter().filter(|r| r.hide_from_sharing || r.still_preview).map(|r| r.app_id).collect()
}

/// A window to take pictures of: Tern's id for it, and how to find it among the capturable windows.
#[derive(Debug, Clone)]
pub struct Want {
    pub id: u32,
    pub app_id: String,
    pub title: String,
    /// One picture, not live ones (a window hidden from screen sharing).
    pub still: bool,
}

#[derive(Debug, Clone)]
pub struct Thumb {
    pub handle: image::Handle,
    pub width: u32,
    pub height: u32,
    /// As one of the 3D cards, when asked for ([`Capture::slant`]).
    pub card: Option<crate::deck::Halves>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Capture),
    Thumb(u32, Thumb),
    /// The compositor can't capture windows; the switcher keeps to icons.
    Unavailable(String),
}

enum Cmd {
    Watch(Vec<Want>),
    Stop,
}

/// What the UI keeps to start and stop capturing.
#[derive(Clone)]
pub struct Capture {
    tx: mpsc::Sender<Cmd>,
    conn: Connection,
    qh: QueueHandle<State>,
    live: Arc<AtomicBool>,
    /// The size pictures are wanted at (width << 32 | height), 0 for the largest.
    fit: Arc<AtomicU64>,
    /// Make the pictures into 3D cards too.
    slant: Arc<AtomicBool>,
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Capture")
    }
}

impl Capture {
    /// Keep pictures of these windows coming until [`Capture::stop`].
    pub fn watch(&self, wants: Vec<Want>) {
        self.live.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Watch(wants));
        self.wake();
    }

    /// The size the pictures are shown at, in pixels: they are scaled to it, not larger.
    /// Cheap, so the view can call it as it lays the cards out.
    pub fn fit(&self, w: f32, h: f32) {
        let (mw, mh) = if self.slant.load(Ordering::Relaxed) { MAX_CARD } else { (MAX_W, MAX_H) };
        let (w, h) = ((w.ceil() as u64).clamp(1, mw as u64), (h.ceil() as u64).clamp(1, mh as u64));
        self.fit.store(w << 32 | h, Ordering::Relaxed);
    }

    /// Whether the pictures are for the 3D cards (from the next [`Capture::watch`]).
    pub fn slant(&self, on: bool) {
        if self.slant.swap(on, Ordering::Relaxed) != on {
            // the size was the other style's
            self.fit.store(0, Ordering::Relaxed);
        }
    }

    pub fn stop(&self) {
        self.live.store(false, Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Stop);
        self.wake();
    }

    /// A roundtrip to the compositor, so the capture thread wakes and reads its commands.
    fn wake(&self) {
        self.conn.display().sync(&self.qh, ());
        let _ = self.conn.flush();
    }
}

struct Top {
    handle: ExtForeignToplevelHandleV1,
    app_id: String,
    title: String,
}

struct Buf {
    file: std::fs::File,
    pool: WlShmPool,
    buffer: WlBuffer,
    width: u32,
    height: u32,
    stride: u32,
}

impl Drop for Buf {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

struct Sess {
    win: u32,
    top: ExtForeignToplevelHandleV1,
    /// Take one picture only (see the module's notes).
    still: bool,
    source: ExtImageCaptureSourceV1,
    session: ExtImageCopyCaptureSessionV1,
    /// Constraints as they arrive, then as agreed at `done`.
    size: (u32, u32),
    format: Option<wl_shm::Format>,
    ready: bool,
    buf: Option<Buf>,
    frame: Option<ExtImageCopyCaptureFrameV1>,
    /// When the last frame was asked for.
    last: Option<Instant>,
    /// The frame being taken has changes (damage), and a picture has been sent already.
    damaged: bool,
    sent: bool,
    /// The compositor says what changed (damage is only a hint): until it has, every frame is sent.
    tells_damage: bool,
    dead: bool,
}

impl Sess {
    fn close(&mut self) {
        if let Some(f) = self.frame.take() {
            f.destroy();
        }
        self.buf = None;
        self.session.destroy();
        self.source.destroy();
    }
}

struct State {
    tops: Vec<Top>,
    sessions: Vec<Sess>,
    shm: WlShm,
    sources: ExtForeignToplevelImageCaptureSourceManagerV1,
    copier: ExtImageCopyCaptureManagerV1,
    out: tokio::sync::mpsc::UnboundedSender<Event>,
    serial: u64,
    fit: Arc<AtomicU64>,
    slant: Arc<AtomicBool>,
    /// The captured pixels, read here (kept between frames).
    raw: Vec<u8>,
}

/// For each window Tern knows, the index of the capturable window that is the same one: same app
/// and title, else the same app, taking each only once (both lists are in the order windows opened).
fn pair(wants: &[Want], tops: &[(&str, &str)]) -> Vec<(u32, usize)> {
    let mut used = vec![false; tops.len()];
    let mut out: Vec<(u32, usize)> = Vec::new();
    for pass in 0..2 {
        for w in wants {
            if out.iter().any(|(id, _)| *id == w.id) {
                continue;
            }
            let hit = tops.iter().enumerate().position(|(i, (app, title))| !used[i] && *app == w.app_id && (pass == 1 || *title == w.title));
            if let Some(i) = hit {
                used[i] = true;
                out.push((w.id, i));
            }
        }
    }
    out
}

impl State {
    fn watch(&mut self, wants: Vec<Want>, qh: &QueueHandle<State>) {
        let names: Vec<(&str, &str)> = self.tops.iter().map(|t| (t.app_id.as_str(), t.title.as_str())).collect();
        let pairs: Vec<(u32, ExtForeignToplevelHandleV1)> = pair(&wants, &names).into_iter().map(|(id, i)| (id, self.tops[i].handle.clone())).collect();
        let still = |id: u32| wants.iter().any(|w| w.id == id && w.still);
        // drop sessions for windows no longer wanted, or that change between live and still (a
        // live session has made niri count the window as cast; a new one starts afresh)
        for s in &mut self.sessions {
            if !pairs.iter().any(|(id, h)| *id == s.win && *h == s.top) || s.still != still(s.win) {
                s.close();
                s.dead = true;
            }
        }
        self.sessions.retain(|s| !s.dead);
        for (id, top) in pairs {
            if self.sessions.iter().any(|s| s.win == id) {
                continue;
            }
            let source = self.sources.create_source(&top, qh, ());
            let session = self.copier.create_session(&source, Options::empty(), qh, ());
            self.sessions.push(Sess { win: id, top, still: still(id), source, session, size: (0, 0), format: None, ready: false, buf: None, frame: None, last: None, damaged: false, sent: false, tells_damage: false, dead: false });
        }
    }

    fn stop(&mut self) {
        for s in &mut self.sessions {
            s.close();
        }
        self.sessions.clear();
    }

    /// Ask for a new picture of every window that is due one.
    fn capture_due(&mut self, qh: &QueueHandle<State>) {
        let now = Instant::now();
        for i in 0..self.sessions.len() {
            let s = &self.sessions[i];
            // a still window is asked once only, even if that fails: a second ask makes it a cast
            let due = if s.still { s.last.is_none() } else { s.last.is_none_or(|t| now - t >= FRAME) };
            if s.dead || !s.ready || s.frame.is_some() || !due {
                continue;
            }
            let (w, h) = s.size;
            let Some(format) = s.format else { continue };
            if w == 0 || h == 0 {
                continue;
            }
            if s.buf.as_ref().is_none_or(|b| b.width != w || b.height != h) {
                self.serial += 1;
                match alloc(&self.shm, w, h, format, self.serial, qh) {
                    Ok(b) => self.sessions[i].buf = Some(b),
                    Err(e) => {
                        eprintln!("tern-shell: capture buffer: {e}");
                        continue;
                    }
                }
            }
            let s = &mut self.sessions[i];
            let buf = s.buf.as_ref().unwrap();
            let frame = s.session.create_frame(qh, s.win);
            frame.attach_buffer(&buf.buffer);
            frame.damage_buffer(0, 0, w as i32, h as i32);
            frame.capture();
            s.frame = Some(frame);
            s.last = Some(now);
            s.damaged = false;
        }
    }
}

/// A shared-memory buffer in a file that is already unlinked.
fn alloc(shm: &WlShm, w: u32, h: u32, format: wl_shm::Format, serial: u64, qh: &QueueHandle<State>) -> std::io::Result<Buf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!("tern-capture-{}-{serial}", std::process::id()));
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
    let _ = std::fs::remove_file(&path);
    let stride = w * 4;
    let size = stride as u64 * h as u64;
    file.set_len(size)?;
    let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
    let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, qh, ());
    Ok(Buf { file, pool, buffer, width: w, height: h, stride })
}

/// A picture at half its size, or less if that's still too big to draw at once.
fn shrink(px: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let mut by = 2;
    while ((w / by).max(1) * (h / by).max(1) * 4) as usize >= crate::deck::QUICK {
        by += 1;
    }
    let (nw, nh) = ((w / by).max(1), (h / by).max(1));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    let at = |x: u32, y: u32, c: usize| px[((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + c] as u32;
    for y in 0..nh {
        for x in 0..nw {
            let (x, y) = (x * by, y * by);
            // four of the pixels it stands for
            out.extend([0, 1, 2, 3].map(|c| ((at(x, y, c) + at(x + by / 2, y, c) + at(x, y + by / 2, c) + at(x + by / 2, y + by / 2, c)) / 4) as u8));
        }
    }
    (nw, nh, out)
}

/// Read the captured pixels (XRGB/ARGB8888, little-endian: B G R A in memory) into `raw` and
/// scale them down to fit `max_w` × `max_h`, averaging each block of source pixels. With
/// `slant`, that's the size of the 3D card to make of it too, which it's scaled to fill.
fn thumbnail(buf: &Buf, raw: &mut Vec<u8>, (max_w, max_h): (u32, u32), slant: bool) -> Option<Thumb> {
    raw.resize((buf.stride * buf.height) as usize, 0);
    buf.file.read_exact_at(raw, 0).ok()?;
    let (sw, sh) = (buf.width, buf.height);
    let (kw, kh) = (max_w as f32 / sw as f32, max_h as f32 / sh as f32);
    let scale = if slant { kw.max(kh) } else { kw.min(kh) }.min(1.0);
    let (dw, dh) = (((sw as f32 * scale).round() as u32).max(1), ((sh as f32 * scale).round() as u32).max(1));
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let y0 = y * sh / dh;
        let y1 = ((y + 1) * sh / dh).max(y0 + 1).min(sh);
        for x in 0..dw {
            let x0 = x * sw / dw;
            let x1 = ((x + 1) * sw / dw).max(x0 + 1).min(sw);
            // at most 2×2 samples per block keeps big windows cheap at 30 frames a second
            let (ys, xs) = ((y1 - y0).div_ceil(2).max(1), (x1 - x0).div_ceil(2).max(1));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            let mut sy = y0;
            while sy < y1 {
                let row = (sy * buf.stride) as usize;
                let mut sx = x0;
                while sx < x1 {
                    let p = row + sx as usize * 4;
                    b += raw[p] as u32;
                    g += raw[p + 1] as u32;
                    r += raw[p + 2] as u32;
                    n += 1;
                    sx += xs;
                }
                sy += ys;
            }
            let o = ((y * dw + x) * 4) as usize;
            out[o] = (r / n) as u8;
            out[o + 1] = (g / n) as u8;
            out[o + 2] = (b / n) as u8;
            out[o + 3] = 255;
        }
    }
    if slant {
        let card = Some(crate::deck::picture(&out, (dw, dh), (max_w, max_h)));
        // the picture itself is then just for the workspace previews
        let (width, height, out) = shrink(&out, dw, dh);
        return Some(Thumb { handle: image::Handle::from_rgba(width, height, out), width, height, card });
    }
    Some(Thumb { handle: image::Handle::from_rgba(dw, dh, out), width: dw, height: dh, card: None })
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlShm, ()> for State {
    fn event(_: &mut Self, _: &WlShm, _: wl_shm::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlShmPool, ()> for State {
    fn event(_: &mut Self, _: &WlShmPool, _: <WlShmPool as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlBuffer, ()> for State {
    fn event(_: &mut Self, _: &WlBuffer, _: <WlBuffer as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlCallback, ()> for State {
    fn event(_: &mut Self, _: &WlCallback, _: <WlCallback as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ExtForeignToplevelImageCaptureSourceManagerV1, ()> for State {
    fn event(_: &mut Self, _: &ExtForeignToplevelImageCaptureSourceManagerV1, _: <ExtForeignToplevelImageCaptureSourceManagerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ExtImageCaptureSourceV1, ()> for State {
    fn event(_: &mut Self, _: &ExtImageCaptureSourceV1, _: <ExtImageCaptureSourceV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for State {
    fn event(_: &mut Self, _: &ExtImageCopyCaptureManagerV1, _: <ExtImageCopyCaptureManagerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ExtForeignToplevelListV1, ()> for State {
    fn event(state: &mut Self, _: &ExtForeignToplevelListV1, event: tl::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let tl::Event::Toplevel { toplevel } = event {
            state.tops.push(Top { handle: toplevel, app_id: String::new(), title: String::new() });
        }
    }

    event_created_child!(State, ExtForeignToplevelListV1, [
        tl::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for State {
    fn event(state: &mut Self, proxy: &ExtForeignToplevelHandleV1, event: th::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(i) = state.tops.iter().position(|t| &t.handle == proxy) else { return };
        match event {
            th::Event::Title { title } => state.tops[i].title = title,
            th::Event::AppId { app_id } => state.tops[i].app_id = app_id,
            th::Event::Closed => {
                for s in state.sessions.iter_mut().filter(|s| &s.top == proxy) {
                    s.close();
                    s.dead = true;
                }
                state.sessions.retain(|s| !s.dead);
                state.tops.remove(i).handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for State {
    fn event(state: &mut Self, proxy: &ExtImageCopyCaptureSessionV1, event: cs::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let Some(s) = state.sessions.iter_mut().find(|s| &s.session == proxy) else { return };
        match event {
            cs::Event::BufferSize { width, height } => s.size = (width, height),
            cs::Event::ShmFormat { format: WEnum::Value(f) } => {
                // the only formats read here; niri offers Xrgb8888
                if matches!(f, wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888) && s.format.is_none_or(|old| old != wl_shm::Format::Xrgb8888) {
                    s.format = Some(f);
                }
            }
            cs::Event::Done => {
                s.ready = true;
                state.capture_due(qh);
            }
            cs::Event::Stopped => {
                s.close();
                s.dead = true;
                state.sessions.retain(|s| !s.dead);
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, u32> for State {
    fn event(state: &mut Self, proxy: &ExtImageCopyCaptureFrameV1, event: cf::Event, win: &u32, _: &Connection, qh: &QueueHandle<Self>) {
        let slant = state.slant.load(Ordering::Relaxed);
        let fit = match state.fit.load(Ordering::Relaxed) {
            0 if slant => MAX_CARD,
            0 => (MAX_W, MAX_H),
            v => ((v >> 32) as u32, v as u32),
        };
        let Some(s) = state.sessions.iter_mut().find(|s| s.frame.as_ref() == Some(proxy)) else {
            proxy.destroy();
            return;
        };
        match event {
            cf::Event::Damage { .. } => {
                s.damaged = true;
                s.tells_damage = true;
            }
            cf::Event::Ready => {
                s.frame.take().unwrap().destroy();
                // nothing changed since the last picture: no need to send it again
                if s.damaged || !s.sent || !s.tells_damage {
                    if let Some(t) = s.buf.as_ref().and_then(|b| thumbnail(b, &mut state.raw, fit, slant)) {
                        s.sent = true;
                        let _ = state.out.send(Event::Thumb(*win, t));
                    }
                }
                // and straight on to the next (the compositor sends it when the window changes)
                state.capture_due(qh);
            }
            cf::Event::Failed { reason } => {
                s.frame.take().unwrap().destroy();
                match reason {
                    // new constraints follow, ending in `done`
                    WEnum::Value(cf::FailureReason::BufferConstraints) => {
                        s.ready = false;
                        s.format = None;
                    }
                    WEnum::Value(cf::FailureReason::Stopped) => s.dead = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Stream of capture events for an iced subscription.
pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(32, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
        std::thread::Builder::new()
            .name("tern-capture".into())
            .spawn(move || {
                if let Err(e) = run(tx.clone()) {
                    let _ = tx.send(Event::Unavailable(e));
                }
            })
            .expect("spawn capture thread");
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
    })
}

fn run(out: tokio::sync::mpsc::UnboundedSender<Event>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let missing = |what: &str| format!("the compositor has no {what}, so the switcher shows app icons");
    let list: ExtForeignToplevelListV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| missing("ext-foreign-toplevel-list"))?;
    let sources: ExtForeignToplevelImageCaptureSourceManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| missing("window capture (ext-foreign-toplevel-image-capture-source)"))?;
    let copier: ExtImageCopyCaptureManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| missing("ext-image-copy-capture"))?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).map_err(|_| missing("wl_shm"))?;
    let _ = list;

    let (tx, rx) = mpsc::channel::<Cmd>();
    let live = Arc::new(AtomicBool::new(false));
    let fit = Arc::new(AtomicU64::new(0));
    let slant = Arc::new(AtomicBool::new(false));
    let _ = out.send(Event::Ready(Capture { tx, conn: conn.clone(), qh: qh.clone(), live: live.clone(), fit: fit.clone(), slant: slant.clone() }));

    // while capturing, wake the loop now and then so a window whose frame came early (before
    // FRAME had passed) gets its next one when it is due
    {
        let (conn, qh, live) = (conn.clone(), qh.clone(), live.clone());
        std::thread::Builder::new()
            .name("tern-capture-tick".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(FRAME / 2);
                    if live.load(Ordering::Relaxed) {
                        conn.display().sync(&qh, ());
                        if conn.flush().is_err() {
                            return;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
    }

    let mut state = State { tops: Vec::new(), sessions: Vec::new(), shm, sources, copier, out, serial: 0, fit, slant, raw: Vec::new() };
    let mut wants: HashMap<u32, Want> = HashMap::new();
    loop {
        queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
        let mut changed = false;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Watch(w) => {
                    wants = w.into_iter().map(|w| (w.id, w)).collect();
                    changed = true;
                }
                Cmd::Stop => {
                    wants.clear();
                    state.stop();
                }
            }
        }
        if changed {
            let mut list: Vec<Want> = wants.values().cloned().collect();
            list.sort_by_key(|w| w.id);
            state.watch(list, &qh);
        }
        if live.load(Ordering::Relaxed) {
            state.capture_due(&qh);
        }
        if state.out.is_closed() {
            return Ok(());
        }
        let _ = conn.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrunk_pictures_are_small_enough_to_draw_at_once() {
        // a very tall window
        let (w, h, px) = shrink(&vec![9; 1120 * 4000 * 4], 1120, 4000);
        assert!(px.len() < crate::deck::QUICK && px.len() == (w * h * 4) as usize && px.iter().all(|v| *v == 9));
        assert_eq!(shrink(&[7; 4], 1, 1), (1, 1, vec![7; 4]));
        assert!(((MAX_W * MAX_H * 4) as usize) < crate::deck::QUICK);
    }

    #[test]
    fn pairs_by_app_then_title() {
        let w = |id: u32, a: &str, t: &str| Want { id, app_id: a.into(), title: t.into(), still: false };
        let wants = [w(1, "foot", "vim"), w(2, "foot", "htop"), w(3, "firefox", "News"), w(4, "gone", "x")];
        let tops = [("foot", "htop"), ("firefox", "News, renamed"), ("foot", "vim")];
        let mut got = pair(&wants, &tops);
        got.sort();
        assert_eq!(got, [(1, 2), (2, 0), (3, 1)]);
    }
}
