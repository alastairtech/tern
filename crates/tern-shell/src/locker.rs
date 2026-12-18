//! Locking the Tern session with tern-lock: when logind asks this session to lock
//! (`loginctl lock-session`) and before the computer sleeps. In other sessions (DMS) their own
//! shell does this, so nothing happens unless tern.service is running.

use iced::futures::SinkExt;
use tokio::io::AsyncBufReadExt;

/// Start tern-lock unless it is already running. Only in the Tern session.
pub const LOCK: &str = r#"systemctl --user -q is-active tern.service && { pgrep -u "$(id -u)" -r D,R,S,T -x tern-lock >/dev/null || exec "$HOME/.local/bin/tern-lock"; }"#;

/// The power menu's commands in the Tern session (others fall back to logind / DMS).
pub const MENU_LOCK: &str = r#"if systemctl --user -q is-active tern.service; then pgrep -u "$(id -u)" -r D,R,S,T -x tern-lock >/dev/null || exec "$HOME/.local/bin/tern-lock"; else loginctl lock-session; fi"#;

/// Lock first in the Tern session, give the lock screen a moment to cover the outputs, then run `then`.
pub fn lock_then(then: &str) -> String {
    format!(
        r#"if systemctl --user -q is-active tern.service && ! pgrep -u "$(id -u)" -r D,R,S,T -x tern-lock >/dev/null; then "$HOME/.local/bin/tern-lock" & sleep 1; fi; {then}"#
    )
}

/// logind's D-Bus path for a session id ("15" → ".../session/_315").
pub fn session_path(id: &str) -> String {
    let mut out = String::from("/org/freedesktop/login1/session/");
    for (i, c) in id.chars().enumerate() {
        if c.is_ascii_alphanumeric() && !(i == 0 && c.is_ascii_digit()) {
            out.push(c);
        } else {
            out.push_str(&format!("_{:02x}", c as u32));
        }
    }
    out
}

/// Why logind wants the screen locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// `loginctl lock-session` (or another program asking).
    Requested,
    /// The computer is about to sleep.
    Sleep,
}

/// Emits a [`Reason`] whenever the session should lock: logind's Lock signal for our graphical
/// session, or PrepareForSleep(true). Before sleep it holds logind off until tern-lock has drawn
/// (in the Tern session, with "lock before suspend" on). Watches with dbus-monitor; quietly does
/// nothing without it.
pub fn watch() -> impl iced::futures::Stream<Item = Reason> {
    iced::stream::channel(4, async |mut out| {
        let session = tokio::process::Command::new("loginctl")
            .args(["show-user", &uid(), "-p", "Display", "--value"])
            .output()
            .await
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        let ours = session.as_deref().map(session_path);
        let child = tokio::process::Command::new("dbus-monitor")
            .args([
                "--system",
                "type='signal',sender='org.freedesktop.login1',interface='org.freedesktop.login1.Session',member='Lock'",
                "type='signal',sender='org.freedesktop.login1',interface='org.freedesktop.login1.Manager',member='PrepareForSleep'",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn();
        let Ok(mut child) = child else {
            eprintln!("tern-shell: no dbus-monitor, so the session won't lock on request or before sleep");
            return std::future::pending().await;
        };
        let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
        // logind waits for this (up to InhibitDelayMaxSec) before sleeping, so the lock screen
        // can be drawn first: otherwise waking shows the desktop until tern-lock catches up
        let bus = zbus::Connection::system().await.ok();
        let mut inhibitor = inhibit(bus.as_ref()).await;
        let mut sleeping = false;
        while let Ok(Some(line)) = lines.next_line().await {
            if line.starts_with("signal ") {
                sleeping = line.contains("member=PrepareForSleep");
                let lock = line.contains("member=Lock") && ours.as_deref().is_none_or(|p| line.contains(&format!("path={p};")));
                if lock {
                    let _ = out.send(Reason::Requested).await;
                }
            } else if sleeping && line.trim() == "boolean true" {
                sleeping = false;
                if tern_session().await && tern_common::power::Power::load().lock_before_suspend {
                    lock_and_wait().await;
                }
                // let the computer sleep
                inhibitor = None;
                let _ = out.send(Reason::Sleep).await;
            } else if sleeping && line.trim() == "boolean false" {
                // awake again: hold off the next sleep too
                sleeping = false;
                if inhibitor.is_none() {
                    inhibitor = inhibit(bus.as_ref()).await;
                }
            }
        }
        drop(inhibitor);
        std::future::pending::<()>().await
    })
}

/// Ask logind to delay sleep until the returned fd is closed. Only in the Tern session.
async fn inhibit(bus: Option<&zbus::Connection>) -> Option<zbus::zvariant::OwnedFd> {
    if !tern_session().await {
        return None;
    }
    let reply = bus?
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &("sleep", "Tern", "Showing the lock screen before sleeping", "delay"),
        )
        .await;
    match reply.and_then(|r| r.body().deserialize::<zbus::zvariant::OwnedFd>()) {
        Ok(fd) => Some(fd),
        Err(e) => {
            eprintln!("tern-shell: can't delay sleep to lock first: {e}");
            None
        }
    }
}

async fn tern_session() -> bool {
    tokio::process::Command::new("systemctl").args(["--user", "-q", "is-active", "tern.service"]).status().await.is_ok_and(|s| s.success())
}

/// Start tern-lock unless it is up, and wait until it covers every output (or give up after a
/// few seconds, inside logind's default 5 s delay).
async fn lock_and_wait() {
    let ready = tern_common::lock_ready_file();
    let running = tokio::process::Command::new("pgrep").args(["-u", &uid(), "-r", "D,R,S,T", "-x", "tern-lock"]).output().await.is_ok_and(|o| o.status.success());
    if !running {
        // left by a tern-lock that died
        let _ = std::fs::remove_file(&ready);
        crate::spawn(&["sh", "-c", LOCK]);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while !ready.exists() && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    if !ready.exists() {
        eprintln!("tern-shell: the lock screen wasn't drawn in time; sleeping anyway");
    }
}

fn uid() -> String {
    std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m).to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_session_ids() {
        assert_eq!(super::session_path("15"), "/org/freedesktop/login1/session/_315");
        assert_eq!(super::session_path("c2"), "/org/freedesktop/login1/session/c2");
    }
}
