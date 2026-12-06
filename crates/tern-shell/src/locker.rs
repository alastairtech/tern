//! Locking the Tern session with tern-lock: when logind asks this session to lock
//! (`loginctl lock-session`) and before the computer sleeps. In other sessions (DMS) their own
//! shell does this, so nothing happens unless tern.service is running.

use iced::futures::SinkExt;
use tokio::io::AsyncBufReadExt;

/// Start tern-lock unless it is already running. Only in the Tern session.
pub const LOCK: &str = r#"systemctl --user -q is-active tern.service && { pgrep -u "$(id -u)" -x tern-lock >/dev/null || exec "$HOME/.local/bin/tern-lock"; }"#;

/// The power menu's commands in the Tern session (others fall back to logind / DMS).
pub const MENU_LOCK: &str = r#"if systemctl --user -q is-active tern.service; then pgrep -u "$(id -u)" -x tern-lock >/dev/null || exec "$HOME/.local/bin/tern-lock"; else loginctl lock-session; fi"#;

/// Lock first in the Tern session, give the lock screen a moment to cover the outputs, then run `then`.
pub fn lock_then(then: &str) -> String {
    format!(
        r#"if systemctl --user -q is-active tern.service && ! pgrep -u "$(id -u)" -x tern-lock >/dev/null; then "$HOME/.local/bin/tern-lock" & sleep 1; fi; {then}"#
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

/// Emits `()` whenever the session should lock: logind's Lock signal for our graphical session,
/// or PrepareForSleep(true). Watches with dbus-monitor; quietly does nothing without it.
/// Why logind wants the screen locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// `loginctl lock-session` (or another program asking).
    Requested,
    /// The computer is about to sleep.
    Sleep,
}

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
                let _ = out.send(Reason::Sleep).await;
            }
        }
        std::future::pending::<()>().await
    })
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
