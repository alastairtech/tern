//! Control socket at $XDG_RUNTIME_DIR/tern-shell.sock.
//!
//! One line per connection, e.g. `search toggle` or `search query fire`.
//! The same binary is the client: `tern-shell msg search toggle`.

use std::path::PathBuf;

use iced::futures::SinkExt;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Debug, Clone)]
pub enum Command {
    /// The on-screen keyboard covers this much of the bottom now (0: it's gone).
    Osk(u32),
    SearchToggle,
    SearchOpen(String),
    SearchClose,
    SwitcherNext,
    SwitcherPrev,
    SwitcherClose,
    SettingsOpen,
    /// Open and stay open (no Alt release needed).
    SwitcherShow,
    /// Super tapped by itself, with the overview set to open on a double tap: opens it when
    /// the tap before was a moment ago.
    SwitcherSuperTap,
    /// Super+Escape: closes the overview if it's open, else niri's usual toggle of an app's
    /// keyboard shortcut inhibitor.
    SwitcherEscape,
    /// Close the window selected in the overview, or the focused one when it isn't open.
    WindowClose,
    PowerToggle,
    PowerOpen,
    PowerClose,
    VolumeToggle,
    VolumeOpen,
    VolumeClose,
    NetworkToggle,
    NetworkOpen,
    NetworkClose,
    BluetoothToggle,
    BluetoothOpen,
    BluetoothClose,
    KdeConnectToggle,
    CalendarToggle,
    ClipboardToggle,
    NotificationsToggle,
    ScreenshotToggle,
    /// Start recording (the screen, the window or an area), or stop if a recording is going.
    Record(crate::screenshot::Kind),
    RecordStop,
    CalendarOpen,
    CalendarClose,
    SessionToggle,
    SessionOpen,
    SessionClose,
}

pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    dir.join(format!("tern-shell-{display}.sock"))
}

fn parse(line: &str) -> Option<Command> {
    let mut parts = line.trim().splitn(3, ' ');
    match (parts.next()?, parts.next()?) {
        ("search", "toggle") => Some(Command::SearchToggle),
        ("search", "open") => Some(Command::SearchOpen(String::new())),
        ("search", "close") => Some(Command::SearchClose),
        ("switcher", "next") => Some(Command::SwitcherNext),
        ("switcher", "prev") => Some(Command::SwitcherPrev),
        ("switcher", "close") => Some(Command::SwitcherClose),
        ("settings", "open") => Some(Command::SettingsOpen),
        ("switcher", "show") => Some(Command::SwitcherShow),
        ("switcher", "super-tap") => Some(Command::SwitcherSuperTap),
        ("switcher", "escape") => Some(Command::SwitcherEscape),
        ("window", "close") => Some(Command::WindowClose),
        ("power", "toggle") => Some(Command::PowerToggle),
        ("power", "open") => Some(Command::PowerOpen),
        ("power", "close") => Some(Command::PowerClose),
        ("volume", "toggle") => Some(Command::VolumeToggle),
        ("volume", "open") => Some(Command::VolumeOpen),
        ("volume", "close") => Some(Command::VolumeClose),
        ("network", "toggle") => Some(Command::NetworkToggle),
        ("network", "open") => Some(Command::NetworkOpen),
        ("network", "close") => Some(Command::NetworkClose),
        ("bluetooth", "toggle") => Some(Command::BluetoothToggle),
        ("bluetooth", "open") => Some(Command::BluetoothOpen),
        ("bluetooth", "close") => Some(Command::BluetoothClose),
        ("kdeconnect", "toggle") => Some(Command::KdeConnectToggle),
        ("calendar", "toggle") => Some(Command::CalendarToggle),
        ("clipboard", "toggle") => Some(Command::ClipboardToggle),
        ("notifications", "toggle") => Some(Command::NotificationsToggle),
        ("screenshot", "toggle") => Some(Command::ScreenshotToggle),
        ("record", "screen" | "toggle") => Some(Command::Record(crate::screenshot::Kind::Screen)),
        ("record", "window") => Some(Command::Record(crate::screenshot::Kind::Window)),
        ("record", "area") => Some(Command::Record(crate::screenshot::Kind::Area)),
        ("record", "stop") => Some(Command::RecordStop),
        ("calendar", "open") => Some(Command::CalendarOpen),
        ("calendar", "close") => Some(Command::CalendarClose),
        ("session", "toggle") => Some(Command::SessionToggle),
        ("session", "open") => Some(Command::SessionOpen),
        ("session", "close") => Some(Command::SessionClose),
        ("osk", h) => h.parse().ok().map(Command::Osk),
        ("search", "query") => Some(Command::SearchOpen(parts.next().unwrap_or("").to_string())),
        _ => None,
    }
}

pub fn listen() -> impl iced::futures::Stream<Item = Command> {
    iced::stream::channel(8, async |mut out| {
        let path = socket_path();
        let _ = std::fs::remove_file(&path);
        let listener = match tokio::net::UnixListener::bind(&path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("tern-shell: cannot listen on {}: {e}", path.display());
                return;
            }
        };
        loop {
            let Ok((stream, _)) = listener.accept().await else { continue };
            let (r, mut w) = stream.into_split();
            let mut line = String::new();
            if BufReader::new(r).read_line(&mut line).await.is_err() {
                continue;
            }
            match parse(&line) {
                Some(cmd) => {
                    let _ = w.write_all(b"ok\n").await;
                    if out.send(cmd).await.is_err() {
                        break;
                    }
                }
                None => {
                    let _ = w.write_all(b"unknown command\n").await;
                }
            }
        }
    })
}

/// Client side: send one command and print the reply.
pub fn send(args: &[String]) -> std::process::ExitCode {
    use std::io::{BufRead, Write};
    let path = socket_path();
    let mut stream = match std::os::unix::net::UnixStream::connect(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("tern-shell is not running ({}: {e})", path.display());
            return std::process::ExitCode::FAILURE;
        }
    };
    let _ = writeln!(stream, "{}", args.join(" "));
    let mut reply = String::new();
    let _ = std::io::BufReader::new(stream).read_line(&mut reply);
    if reply.trim() == "ok" {
        std::process::ExitCode::SUCCESS
    } else {
        eprintln!("{}", reply.trim());
        std::process::ExitCode::FAILURE
    }
}
