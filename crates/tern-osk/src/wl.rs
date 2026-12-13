//! The keyboard's own Wayland connection, on a thread of its own:
//!
//! - wl_keyboard, only for the seat's keymap (the compositor sends it to every client), so the
//!   keys are labelled and typed in the layout the physical keyboard uses;
//! - zwp_virtual_keyboard_v1 with that same keymap, to type: niri then uses the seat's own key
//!   state, so nothing changes for the physical keyboard;
//! - zwp_input_method_v2, only to learn when a text field takes focus and what kind it is (to
//!   open by itself, with digits for a number). Text goes in as key presses, which every app
//!   takes (X11 ones too), not through the input method. Only one input method can run: with
//!   fcitx5 or IBus running it's unavailable, and the keyboard opens from UniBar only.
//!
//! Key presses are sent from the UI thread on the shared proxy (wayland-client allows that).

use std::io::Write;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iced::futures::SinkExt;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{ContentHint, ContentPurpose};
use wayland_protocols_misc::zwp_input_method_v2::client::{zwp_input_method_manager_v2::ZwpInputMethodManagerV2, zwp_input_method_v2};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1};

/// What kind of text the focused field wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Purpose {
    #[default]
    Text,
    /// Digits, numbers, phone numbers, PINs: the number pad.
    Number,
    Email,
    Url,
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Focus {
    /// A text field has focus.
    pub active: bool,
    pub purpose: Purpose,
    pub password: bool,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Handle),
    /// The seat's keymap, as text (again whenever it changes).
    Keymap(String),
    Focus(Focus),
    /// No input method: another (fcitx5, IBus) is running, or the compositor has none.
    NoInputMethod,
    Failed(String),
}

/// What the UI types with.
#[derive(Clone)]
pub struct Handle {
    conn: Connection,
    vk: Arc<Mutex<Option<ZwpVirtualKeyboardV1>>>,
    /// A second keyboard for text the layout can't type (emoji): see `type_text`.
    text_vk: Arc<Mutex<Option<ZwpVirtualKeyboardV1>>>,
    vk_mgr: ZwpVirtualKeyboardManagerV1,
    seat: wl_seat::WlSeat,
    qh: QueueHandle<State>,
    start: Instant,
}

/// Marks the keymap `type_text` makes, so it isn't taken for the seat's when niri swaps it in.
const TEXT_KEYMAP: &str = "tern_osk_text";

/// A keymap with each character on a key of its own (evdev codes 1, 2…), as wtype does it.
pub fn text_keymap(chars: &[char]) -> String {
    let mut codes = String::new();
    let mut syms = String::new();
    for (i, c) in chars.iter().enumerate() {
        codes.push_str(&format!("    <K{i}> = {};\n", i + 9));
        syms.push_str(&format!("    key <K{i}> {{ [ U{:04X} ] }};\n", *c as u32));
    }
    format!(
        "xkb_keymap {{\nxkb_keycodes \"{TEXT_KEYMAP}\" {{\n    minimum = 8;\n    maximum = 255;\n{codes}}};\n\
         xkb_types \"{TEXT_KEYMAP}\" {{ include \"complete\" }};\n\
         xkb_compatibility \"{TEXT_KEYMAP}\" {{ include \"complete\" }};\n\
         xkb_symbols \"{TEXT_KEYMAP}\" {{\n{syms}}};\n}};\n"
    )
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Handle")
    }
}

impl Handle {
    fn time(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }

    /// Press and let go of a key, holding `mods` (key codes: Shift, Ctrl…) around it.
    pub fn tap(&self, code: u32, mods: &[u32]) {
        let g = self.vk.lock().unwrap();
        let Some(vk) = g.as_ref() else { return };
        let t = self.time();
        for m in mods {
            vk.key(t, *m, 1);
        }
        vk.key(t, code, 1);
        vk.key(t, code, 0);
        for m in mods.iter().rev() {
            vk.key(t, *m, 0);
        }
        let _ = self.conn.flush();
    }

    /// Type text no key gives (emoji, flags, ZWJ sequences): through a second virtual keyboard
    /// whose keymap has each character on a key. niri swaps that keymap in for its keys and puts
    /// the seat's back at the next key from anything else (this keyboard's own keys too).
    pub fn type_text(&self, text: &str) {
        let mut chars: Vec<char> = Vec::new();
        for c in text.chars() {
            if !chars.contains(&c) {
                chars.push(c);
            }
        }
        // X keycodes stop at 255
        if chars.is_empty() || chars.len() > 240 {
            return;
        }
        let mut bytes = text_keymap(&chars).into_bytes();
        bytes.push(0);
        let Some(file) = memfd(&bytes) else { return };
        let mut g = self.text_vk.lock().unwrap();
        let vk = g.get_or_insert_with(|| self.vk_mgr.create_virtual_keyboard(&self.seat, &self.qh, ()));
        vk.keymap(wl_keyboard::KeymapFormat::XkbV1.into(), file.as_fd(), bytes.len() as u32);
        let t = self.time();
        for c in text.chars() {
            let code = chars.iter().position(|x| *x == c).unwrap() as u32 + 1;
            vk.key(t, code, 1);
            vk.key(t, code, 0);
        }
        // the file has to stay open until the request carrying it is sent
        let _ = self.conn.flush();
        drop(file);
    }
}

pub struct State {
    seat: wl_seat::WlSeat,
    /// The last keymap sent on, to send the same one only once.
    last_keymap: String,
    /// None when only the keymap is wanted (the lock and login screens).
    vk_mgr: Option<ZwpVirtualKeyboardManagerV1>,
    vk: Arc<Mutex<Option<ZwpVirtualKeyboardV1>>>,
    /// The keymap's memfd, kept until the request carrying it is sent.
    keymap_file: Option<std::fs::File>,
    pending: Focus,
    tx: tokio::sync::mpsc::UnboundedSender<Event>,
}

/// A sealed-off copy of the keymap for the virtual keyboard (the protocol wants a file).
fn memfd(bytes: &[u8]) -> Option<std::fs::File> {
    let fd = unsafe { libc::memfd_create(c"tern-osk-keymap".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let mut f = unsafe { std::fs::File::from_raw_fd(fd) };
    f.write_all(bytes).ok()?;
    Some(f)
}

/// Read at offset 0 without moving the file's position: the compositor may hand every client the
/// same file, and a plain read would move it for them all.
fn read_keymap(fd: OwnedFd, size: u32) -> Option<String> {
    use std::os::unix::fs::FileExt;
    let f = std::fs::File::from(fd);
    let mut buf = vec![0u8; size as usize];
    f.read_exact_at(&mut buf, 0).ok()?;
    while buf.last() == Some(&0) {
        buf.pop();
    }
    String::from_utf8(buf).ok()
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(state: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_keyboard::Event::Keymap { format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1), fd, size } = event else { return };
        let Some(text) = read_keymap(fd, size) else { return };
        // type_text's keymap, swapped in for a moment: not the seat's
        if text.contains(TEXT_KEYMAP) || text == state.last_keymap {
            return;
        }
        state.last_keymap = text.clone();
        // the same keymap for typing, with its terminating NUL, as the protocol has it
        let mut bytes = text.clone().into_bytes();
        bytes.push(0);
        if let (Some(mgr), Some(file)) = (&state.vk_mgr, memfd(&bytes)) {
            let mut g = state.vk.lock().unwrap();
            let vk = g.get_or_insert_with(|| mgr.create_virtual_keyboard(&state.seat, qh, ()));
            vk.keymap(wl_keyboard::KeymapFormat::XkbV1.into(), file.as_fd(), bytes.len() as u32);
            state.keymap_file = Some(file);
        }
        let _ = state.tx.send(Event::Keymap(text));
    }
}

fn purpose(p: WEnum<ContentPurpose>) -> Purpose {
    match p {
        WEnum::Value(ContentPurpose::Digits | ContentPurpose::Number | ContentPurpose::Phone | ContentPurpose::Pin) => Purpose::Number,
        WEnum::Value(ContentPurpose::Email) => Purpose::Email,
        WEnum::Value(ContentPurpose::Url) => Purpose::Url,
        WEnum::Value(ContentPurpose::Terminal) => Purpose::Terminal,
        _ => Purpose::Text,
    }
}

impl Dispatch<zwp_input_method_v2::ZwpInputMethodV2, ()> for State {
    fn event(state: &mut Self, _: &zwp_input_method_v2::ZwpInputMethodV2, event: zwp_input_method_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwp_input_method_v2::Event as E;
        match event {
            // a new text field: what it is comes before done
            E::Activate => state.pending = Focus { active: true, ..Default::default() },
            E::Deactivate => state.pending = Focus::default(),
            E::ContentType { hint, purpose: p } => {
                state.pending.purpose = purpose(p);
                state.pending.password = matches!(hint, WEnum::Value(h) if h.contains(ContentHint::SensitiveData) || h.contains(ContentHint::HiddenText));
            }
            E::Done => {
                let _ = state.tx.send(Event::Focus(state.pending));
            }
            E::Unavailable => {
                let _ = state.tx.send(Event::NoInputMethod);
            }
            _ => {}
        }
    }
}

macro_rules! no_events {
    ($($t:ty),*) => {$(
        impl Dispatch<$t, ()> for State {
            fn event(_: &mut Self, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
no_events!(wl_seat::WlSeat, ZwpVirtualKeyboardManagerV1, ZwpVirtualKeyboardV1, ZwpInputMethodManagerV2);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

/// The events, for an iced subscription. With `typing`, the virtual keyboard and text fields'
/// focus too; without, only the keymap (for labels: the lock and login screens).
pub fn stream(typing: bool) -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(32, async move |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
        std::thread::Builder::new()
            .name("tern-osk-wayland".into())
            .spawn(move || {
                if let Err(e) = run(tx.clone(), typing) {
                    let _ = tx.send(Event::Failed(e));
                }
            })
            .expect("spawn the Wayland thread");
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
    })
}

fn run(tx: tokio::sync::mpsc::UnboundedSender<Event>, typing: bool) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=7, ()).map_err(|_| "no seat".to_string())?;
    if !typing {
        let _keyboard = seat.get_keyboard(&qh, ());
        let mut state = State { seat, last_keymap: String::new(), vk_mgr: None, vk: Arc::new(Mutex::new(None)), keymap_file: None, pending: Focus::default(), tx };
        loop {
            queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
        }
    }
    let vk_mgr: ZwpVirtualKeyboardManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| "the compositor has no virtual keyboard protocol".to_string())?;
    let im_mgr: Option<ZwpInputMethodManagerV2> = globals.bind(&qh, 1..=1, ()).ok();
    let vk = Arc::new(Mutex::new(None));
    let handle = Handle {
        conn: conn.clone(),
        vk: vk.clone(),
        text_vk: Arc::new(Mutex::new(None)),
        vk_mgr: vk_mgr.clone(),
        seat: seat.clone(),
        qh: qh.clone(),
        start: Instant::now(),
    };
    let _ = tx.send(Event::Ready(handle));
    let _keyboard = seat.get_keyboard(&qh, ());
    let _im = match &im_mgr {
        Some(m) => Some(m.get_input_method(&seat, &qh, ())),
        None => {
            let _ = tx.send(Event::NoInputMethod);
            None
        }
    };
    let mut state = State { seat, last_keymap: String::new(), vk_mgr: Some(vk_mgr), vk, keymap_file: None, pending: Focus::default(), tx };
    loop {
        queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
        if state.keymap_file.is_some() {
            conn.flush().map_err(|e| e.to_string())?;
            state.keymap_file = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use xkbcommon::xkb;

    // needs the system's xkb data, as niri does
    #[test]
    fn text_keymap_compiles() {
        let chars: Vec<char> = "😀🏳\u{fe0f}\u{200d}🌈#".chars().collect();
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let Some(km) = xkb::Keymap::new_from_string(&ctx, super::text_keymap(&chars), xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS) else {
            panic!("didn't compile:\n{}", super::text_keymap(&chars));
        };
        for (i, c) in chars.iter().enumerate() {
            let sym = km.key_get_syms_by_level(xkb::Keycode::new(i as u32 + 9), 0, 0)[0];
            assert_eq!(xkb::keysym_to_utf8(sym), c.to_string());
        }
    }
}
