//! Control socket at $XDG_RUNTIME_DIR/tern-comp-<wayland socket>.sock, one command per line:
//!   switcher next|prev|commit|cancel
//!   focus left|right
//! The binary is also the client: `tern-comp msg switcher next`.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    time::Duration,
};

use smithay::reexports::calloop::{EventLoop, Interest, Mode, PostAction, generic::Generic};

use crate::state::Tern;

pub fn socket_path(wayland_display: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join(format!("tern-comp-{wayland_display}.sock"))
}

pub fn listen(event_loop: &mut EventLoop<Tern>, wayland_display: &str) {
    let path = socket_path(wayland_display);
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("control socket {}: {e}", path.display());
            return;
        }
    };
    listener.set_nonblocking(true).ok();
    unsafe { std::env::set_var("TERN_COMP_SOCKET", &path) };
    let _ = event_loop.handle().insert_source(Generic::new(listener, Interest::READ, Mode::Level), |_, listener, state| {
        while let Ok((stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_ok() {
                let reply = if state.command(line.trim()) { "ok\n" } else { "unknown command\n" };
                let _ = (&stream).write_all(reply.as_bytes());
            }
        }
        Ok(PostAction::Continue)
    });
}

pub fn send(args: &[String]) -> std::process::ExitCode {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let path = std::env::var_os("TERN_COMP_SOCKET").map(PathBuf::from).unwrap_or_else(|| socket_path(&display));
    let Ok(mut stream) = UnixStream::connect(&path) else {
        eprintln!("tern-comp is not running ({})", path.display());
        return std::process::ExitCode::FAILURE;
    };
    let _ = writeln!(stream, "{}", args.join(" "));
    let mut reply = String::new();
    let _ = BufReader::new(stream).read_line(&mut reply);
    if reply.trim() == "ok" { std::process::ExitCode::SUCCESS } else {
        eprintln!("{}", reply.trim());
        std::process::ExitCode::FAILURE
    }
}
