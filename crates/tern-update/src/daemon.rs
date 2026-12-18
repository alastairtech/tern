//! `tern-update daemon`: checks for updates every few hours (as updates.toml says) and, when
//! there are new ones, sends a notification whose Update button opens the app. Run by
//! tern-update.service in the Tern session.

use std::time::Duration;

use crate::updates::{self, Found, Settings};

/// After logging in, the network may still be coming up.
const FIRST_WAIT: Duration = Duration::from_secs(120);
/// How often it looks at whether a check is due (the app's checks count too).
const POLL: Duration = Duration::from_secs(300);

pub fn run() {
    std::thread::sleep(FIRST_WAIT);
    loop {
        let s = Settings::load();
        let last = Found::load();
        // 0: checking only in the app
        let due = s.every_hours > 0 && chrono::Utc::now().timestamp() - last.checked >= s.every_hours as i64 * 3600;
        if due {
            let mut found = updates::check();
            if s.notify {
                notify_new(&mut found);
            }
            found.save();
        }
        std::thread::sleep(POLL);
    }
}

/// Notify when there are updates that weren't in the last notification.
fn notify_new(found: &mut Found) {
    let keys = found.keys();
    if keys.is_empty() || keys.iter().all(|k| found.notified.contains(k)) {
        return;
    }
    found.notified = keys;
    let (title, body) = message(found);
    // notify-send waits for a button (or the notification closing), so in its own thread
    std::thread::spawn(move || {
        let out = std::process::Command::new("notify-send")
            .args(["--app-name=Software Update", "--icon=system-software-update", "--action=open=Update", &title, &body])
            .output();
        if out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "open") {
            open_app();
        }
    });
}

/// "12 updates", "8 system packages and 4 apps. Some need a restart".
pub fn message(found: &Found) -> (String, String) {
    let n = found.count();
    let title = if n == 1 { "1 update".to_string() } else { format!("{n} updates") };
    let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let mut parts = vec![];
    if !found.packages.is_empty() {
        parts.push(plural(found.packages.len(), "system package", "system packages"));
    }
    if !found.flatpaks.is_empty() {
        parts.push(plural(found.flatpaks.len(), "app", "apps"));
    }
    if let Some(t) = found.tern_update() {
        parts.push(format!("Tern ({})", plural(t.commits.len(), "change", "changes")));
    }
    let mut body = match parts.len() {
        0 => String::new(),
        1 => parts[0].clone(),
        n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
    };
    if !found.needs_restart().is_empty() {
        body += ". Some need a restart afterwards";
    }
    (title, body)
}

/// Open the app in its own systemd scope, so restarting this service doesn't close it.
fn open_app() {
    let me = std::env::current_exe().unwrap_or_else(|_| "tern-update".into());
    let scoped = std::process::Command::new("systemd-run").args(["--user", "--scope", "--quiet", "--collect", "--"]).arg(&me).spawn();
    if scoped.is_err() {
        let _ = std::process::Command::new(me).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::{Flatpak, Package};

    #[test]
    fn messages() {
        let p = |n: &str| Package { name: n.into(), from: "1".into(), to: "2".into() };
        let f = Found { packages: vec![p("vim"), p("linux")], flatpaks: vec![Flatpak { name: "Zen".into(), id: "z".into(), version: "1".into(), size: String::new() }], ..Default::default() };
        assert_eq!(message(&f), ("3 updates".into(), "2 system packages and 1 app. Some need a restart afterwards".into()));
        let one = Found { packages: vec![p("vim")], ..Default::default() };
        assert_eq!(message(&one), ("1 update".into(), "1 system package".into()));
        let tern = crate::updates::Tern { commits: vec![Default::default(); 3], ..Default::default() };
        let both = Found { packages: vec![p("vim")], tern: Some(tern), ..Default::default() };
        assert_eq!(message(&both), ("2 updates".into(), "1 system package and Tern (3 changes)".into()));
    }
}
