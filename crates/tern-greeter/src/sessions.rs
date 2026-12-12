//! What can be started after logging in: the Wayland sessions in /usr/share/wayland-sessions
//! (Tern's, niri's, GNOME…), and what the greeter remembers between logins.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    /// The file's name without .desktop ("tern").
    pub id: String,
    pub name: String,
    pub exec: String,
    /// For XDG_CURRENT_DESKTOP.
    pub desktops: String,
}

impl std::fmt::Display for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub fn list() -> Vec<Session> {
    let mut out = vec![];
    for dir in ["/usr/share/wayland-sessions", "/usr/local/share/wayland-sessions"] {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "desktop") {
                continue;
            }
            let id = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
            if out.iter().any(|s: &Session| s.id == id) {
                continue;
            }
            if let Some(s) = parse(&id, &std::fs::read_to_string(&p).unwrap_or_default()) {
                out.push(s);
            }
        }
    }
    // Tern first, then by name
    out.sort_by(|a, b| (a.id != "tern").cmp(&(b.id != "tern")).then(a.name.cmp(&b.name)));
    out
}

pub fn parse(id: &str, text: &str) -> Option<Session> {
    let mut in_entry = false;
    let (mut name, mut exec, mut desktops, mut hidden) = (None, None, String::new(), false);
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "Exec" => exec = Some(v.trim().to_string()),
            "DesktopNames" => desktops = v.trim().trim_end_matches(';').replace(';', ":"),
            "Hidden" | "NoDisplay" if v.trim() == "true" => hidden = true,
            _ => {}
        }
    }
    if hidden {
        return None;
    }
    Some(Session { id: id.to_string(), name: name?, exec: exec?, desktops })
}

/// The command greetd runs: through the person's login shell, so PATH and the rest are theirs
/// (Tern's session lives in ~/.local/bin).
///
/// greetd doesn't keep the words apart: it joins them with spaces and runs the result with
/// `/bin/sh -c`. So each word is quoted for sh here, or `-c 'exec tern-session'` would reach the
/// shell as `-c exec tern-session` (a bare `exec`, and straight back to the login screen).
pub fn command(shell: &str, exec: &str) -> Vec<String> {
    let shell = if shell.is_empty() || shell.ends_with("nologin") { "/bin/sh" } else { shell };
    [shell, "-l", "-c", &format!("exec {exec}")].iter().map(|w| sh_quote(w)).collect()
}

/// A word quoted for sh: in single quotes, with any single quote in it closed, escaped and
/// reopened.
fn sh_quote(w: &str) -> String {
    format!("'{}'", w.replace('\'', r"'\''"))
}

/// The last person and session, kept for next time (/var/cache/tern-greeter, the greeter
/// account's own).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Remembered {
    pub user: String,
    pub session: String,
}

const STATE: &str = "/var/cache/tern-greeter/state.json";

impl Remembered {
    pub fn load() -> Remembered {
        std::fs::read_to_string(STATE).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string(self) {
            let _ = std::fs::write(STATE, t);
        }
    }
}

/// The login shell from /etc/passwd.
pub fn shell_of(user: &str) -> String {
    std::fs::read_to_string("/etc/passwd")
        .unwrap_or_default()
        .lines()
        .find_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            (f.len() >= 7 && f[0] == user).then(|| f[6].to_string())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_desktop_files() {
        let s = parse("tern", "[Desktop Entry]\nName=Tern\nExec=tern-session\nDesktopNames=Tern;niri\nType=Application\n").unwrap();
        assert_eq!((s.name.as_str(), s.exec.as_str(), s.desktops.as_str()), ("Tern", "tern-session", "Tern:niri"));
        assert!(parse("x", "[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n").is_none());
        assert!(parse("y", "[Desktop Action]\nName=Y\nExec=y\n").is_none());
    }

    #[test]
    fn commands() {
        assert_eq!(command("/usr/bin/fish", "tern-session"), ["'/usr/bin/fish'", "'-l'", "'-c'", "'exec tern-session'"]);
        assert_eq!(command("/usr/bin/nologin", "x")[0], "'/bin/sh'");
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
    }
}
