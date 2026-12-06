//! Default apps: which installed app opens each kind of file or link (the freedesktop
//! mimeapps.list, through xdg-mime), the terminal (xdg-terminals.list, used by tern-terminal),
//! and which portal draws file dialogs.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// One kind of thing to open, and the MIME types it covers. The first type finds candidates
/// and the current choice; setting one sets all of them.
pub struct Kind {
    pub key: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub mimes: &'static [&'static str],
}

pub const TERMINAL: &str = "terminal";

pub static KINDS: &[Kind] = &[
    Kind { key: "web", title: "Web browser", hint: "Links and web pages", mimes: &["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml"] },
    Kind { key: "mail", title: "Email", hint: "mailto: links", mimes: &["x-scheme-handler/mailto"] },
    Kind { key: "files", title: "Files", hint: "Opening folders", mimes: &["inode/directory", "x-scheme-handler/file"] },
    Kind { key: TERMINAL, title: "Terminal", hint: "Super+T and apps that run in a terminal", mimes: &[] },
    Kind { key: "text", title: "Text editor", hint: "Plain text files", mimes: &["text/plain"] },
    Kind {
        key: "images",
        title: "Images",
        hint: "PNG, JPEG, WebP, GIF, SVG…",
        mimes: &["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp", "image/svg+xml", "image/avif", "image/tiff"],
    },
    Kind {
        key: "video",
        title: "Video",
        hint: "MP4, MKV, WebM…",
        mimes: &["video/mp4", "video/x-matroska", "video/webm", "video/quicktime", "video/x-msvideo", "video/mpeg"],
    },
    Kind {
        key: "music",
        title: "Music",
        hint: "MP3, FLAC, Ogg…",
        mimes: &["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-vorbis+ogg", "audio/opus", "audio/x-wav", "audio/mp4", "audio/aac"],
    },
    Kind { key: "pdf", title: "PDF documents", hint: "", mimes: &["application/pdf"] },
];

/// An installed app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Desktop file id, e.g. `org.gnome.Nautilus.desktop`.
    pub id: String,
    pub name: String,
}

impl std::fmt::Display for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Apps {
    /// Candidates and the current choice, by kind key.
    pub options: HashMap<&'static str, Vec<App>>,
    pub current: HashMap<&'static str, Option<App>>,
    /// File dialog portals that are installed (`cosmic`, `gnome`, `gtk`…), and the one in use.
    pub portals: Vec<String>,
    pub portal: String,
    /// Whether `portal` was set by the user (true) or is the system's default.
    pub portal_set: bool,
}

struct Entry {
    name: String,
    mimes: Vec<String>,
    terminal_emulator: bool,
    /// StartupWMClass: the app id its windows really have, when not the file's name.
    wm_class: Option<String>,
    icon: Option<String>,
}

/// Where desktop files live, most important first.
fn app_dirs() -> Vec<PathBuf> {
    let home = tern_common::home();
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let mut dirs = vec![data_home.join("applications")];
    dirs.extend(data_dirs.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("applications")));
    for extra in [home.join(".local/share/flatpak/exports/share/applications"), PathBuf::from("/var/lib/flatpak/exports/share/applications")] {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    dirs
}

/// Every app that shows in menus, by desktop id.
fn entries() -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    for dir in app_dirs() {
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "desktop") {
                    continue;
                }
                let id = p.strip_prefix(&dir).unwrap_or(&p).to_string_lossy().replace('/', "-");
                if out.contains_key(&id) {
                    continue; // an earlier directory overrides
                }
                if let Some(entry) = parse(&p) {
                    out.insert(id, entry);
                } else {
                    // hidden here hides it everywhere
                    out.insert(id, Entry { name: String::new(), mimes: vec![], terminal_emulator: false, wm_class: None, icon: None });
                }
            }
        }
    }
    out.retain(|_, e| !e.name.is_empty());
    out
}

/// Installed apps as (Wayland app id, name). The app id is the desktop file's name without
/// `.desktop`, which is what most apps use.
/// The other app id an app's windows may have: its desktop file's StartupWMClass, when that
/// differs from the file's name (Spotify's Flatpak is com.spotify.Client, its windows "spotify").
pub fn window_classes() -> std::collections::HashMap<String, String> {
    entries()
        .into_iter()
        .filter_map(|(id, e)| {
            let id = id.trim_end_matches(".desktop").to_string();
            e.wm_class.filter(|c| !c.eq_ignore_ascii_case(&id)).map(|c| (id, c))
        })
        .collect()
}

/// Installed apps by app id: (name, icon name or path).
pub fn names_and_icons() -> HashMap<String, (String, Option<String>)> {
    entries().into_iter().map(|(id, e)| (id.trim_end_matches(".desktop").to_string(), (e.name, e.icon))).collect()
}

pub fn installed() -> Vec<(String, String)> {
    entries().into_iter().map(|(id, e)| (id.trim_end_matches(".desktop").to_string(), e.name)).collect()
}

fn parse(p: &Path) -> Option<Entry> {
    let text = std::fs::read_to_string(p).ok()?;
    let mut in_main = false;
    let (mut name, mut mimes, mut cats, mut hidden, mut is_app) = (String::new(), vec![], String::new(), false, false);
    let mut wm_class = None;
    let mut icon = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = v.trim().to_string(),
            "MimeType" => mimes = v.split(';').filter(|m| !m.is_empty()).map(str::to_string).collect(),
            "Categories" => cats = v.to_string(),
            "NoDisplay" | "Hidden" => hidden |= v.trim() == "true",
            "Type" => is_app = v.trim() == "Application",
            "StartupWMClass" => wm_class = Some(v.trim().to_string()).filter(|s| !s.is_empty()),
            "Icon" => icon = Some(v.trim().to_string()).filter(|s| !s.is_empty()),
            _ => {}
        }
    }
    (is_app && !hidden && !name.is_empty()).then(|| Entry { name, mimes, terminal_emulator: cats.split(';').any(|c| c == "TerminalEmulator"), wm_class, icon })
}

fn query_default(mime: &str) -> Option<String> {
    let out = std::process::Command::new("xdg-mime").args(["query", "default", mime]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn terminals_list() -> PathBuf {
    tern_common::config_dir().parent().map(Path::to_path_buf).unwrap_or_default().join("xdg-terminals.list")
}

/// The terminal chosen in xdg-terminals.list, if any.
fn current_terminal() -> Option<String> {
    let text = std::fs::read_to_string(terminals_list()).ok()?;
    text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.trim_start_matches(['+', '-']).to_string())
}

/// Read everything (runs xdg-mime, so call off the UI thread).
pub fn load() -> Apps {
    let all = entries();
    let mut apps = Apps::default();
    for kind in KINDS {
        let mut opts: Vec<App> = all
            .iter()
            .filter(|(_, e)| if kind.key == TERMINAL { e.terminal_emulator } else { e.mimes.iter().any(|m| m == kind.mimes[0]) })
            .map(|(id, e)| App { id: id.clone(), name: e.name.clone() })
            .collect();
        let current_id = if kind.key == TERMINAL {
            current_terminal().or_else(|| opts.iter().find(|a| a.id.to_lowercase().contains("alacritty")).map(|a| a.id.clone()))
        } else {
            query_default(kind.mimes[0])
        };
        let current = current_id.map(|id| match all.get(&id) {
            Some(e) => App { id: id.clone(), name: e.name.clone() },
            None => App { name: id.trim_end_matches(".desktop").to_string(), id },
        });
        if let Some(c) = &current {
            if !opts.contains(c) {
                opts.push(c.clone());
            }
        }
        opts.sort_by_key(|a| a.name.to_lowercase());
        // the same name twice (a native and a Flatpak copy): show the id to tell them apart
        let names: Vec<String> = opts.iter().map(|a| a.name.clone()).collect();
        for a in opts.iter_mut() {
            if names.iter().filter(|n| **n == a.name).count() > 1 {
                a.name = format!("{} ({})", a.name, a.id.trim_end_matches(".desktop"));
            }
        }
        let current = current.and_then(|c| opts.iter().find(|a| a.id == c.id).cloned());
        apps.options.insert(kind.key, opts);
        apps.current.insert(kind.key, current);
    }
    apps.portals = file_portals();
    let (portal, set) = current_portal();
    apps.portal = portal;
    apps.portal_set = set;
    apps
}

/// Make `app` the default for `kind`.
pub fn set(kind: &str, app: &App) -> Result<(), String> {
    if kind == TERMINAL {
        let p = terminals_list();
        let text = format!("# The terminal to use (xdg-terminal-exec). Set by Tern Settings.\n{}\n", app.id);
        return std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()));
    }
    let k = KINDS.iter().find(|k| k.key == kind).ok_or("unknown kind")?;
    let out = std::process::Command::new("xdg-mime").arg("default").arg(&app.id).args(k.mimes).output().map_err(|e| format!("xdg-mime: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

// ---- file dialogs ----

const FILE_CHOOSER: &str = "org.freedesktop.impl.portal.FileChooser";

/// The desktop name portals are chosen by (niri in the Tern session).
fn desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").ok().and_then(|d| d.split(':').next().map(str::to_lowercase)).filter(|d| !d.is_empty()).unwrap_or_else(|| "niri".into())
}

fn user_portals_conf() -> PathBuf {
    tern_common::config_dir().parent().map(Path::to_path_buf).unwrap_or_default().join(format!("xdg-desktop-portal/{}-portals.conf", desktop()))
}

/// Installed portal backends that can show file dialogs.
fn file_portals() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir("/usr/share/xdg-desktop-portal/portals")
        .map(|d| {
            d.flatten()
                .filter(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains(FILE_CHOOSER)))
                .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// What a portals.conf picks for file dialogs: its FileChooser line, else its default.
fn conf_choice(text: &str) -> Option<String> {
    let get = |key: &str| {
        text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.split(';').next().unwrap_or("").trim().to_string())
    };
    get(FILE_CHOOSER).or_else(|| get("default")).filter(|s| !s.is_empty())
}

fn current_portal() -> (String, bool) {
    if let Some(c) = std::fs::read_to_string(user_portals_conf()).ok().as_deref().and_then(conf_choice) {
        return (c, true);
    }
    let system = std::fs::read_to_string(format!("/usr/share/xdg-desktop-portal/{}-portals.conf", desktop())).ok();
    (system.as_deref().and_then(conf_choice).unwrap_or_else(|| "gtk".into()), false)
}

/// The portals.conf text with file dialogs from `portal`, keeping everything else.
#[cfg(test)]
fn with_file_chooser(base: &str, portal: &str) -> String {
    with_key(base, FILE_CHOOSER, portal)
}

/// The portals.conf text with `key` (an interface) set to `portal`, keeping everything else.
pub fn with_key(base: &str, key: &str, portal: &str) -> String {
    let line = format!("{key}={portal}");
    let mut lines: Vec<String> = base.lines().filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key)).map(str::to_string).collect();
    match lines.iter().position(|l| l.trim() == "[preferred]") {
        Some(i) => lines.insert(i + 1, line),
        None => {
            lines.insert(0, "[preferred]".into());
            lines.insert(1, line);
        }
    }
    lines.join("\n") + "\n"
}

/// Use `portal` for file dialogs, then restart the portal service so apps get it.
pub fn set_portal(portal: &str) -> Result<(), String> {
    set_portal_for(FILE_CHOOSER, portal)
}

/// What the portals config picks for `key` (an interface): its own line, else the default.
pub fn portal_for(key: &str) -> Option<String> {
    let get = |text: &str| {
        let line = |k: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(x, _)| x.trim() == k).map(|(_, v)| v.split(';').next().unwrap_or("").trim().to_string());
        line(key).or_else(|| line("default")).filter(|s| !s.is_empty())
    };
    std::fs::read_to_string(user_portals_conf())
        .ok()
        .as_deref()
        .and_then(get)
        .or_else(|| get(&std::fs::read_to_string(format!("/usr/share/xdg-desktop-portal/{}-portals.conf", desktop())).ok()?))
}

/// Use `portal` for `key` (an interface), then restart the portal service so apps get it.
pub fn set_portal_for(key: &str, portal: &str) -> Result<(), String> {
    let p = user_portals_conf();
    let base = std::fs::read_to_string(&p)
        .or_else(|_| std::fs::read_to_string(format!("/usr/share/xdg-desktop-portal/{}-portals.conf", desktop())))
        .unwrap_or_else(|_| "[preferred]\ndefault=gtk\n".into());
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&p, with_key(&base, key, portal)).map_err(|e| format!("{}: {e}", p.display()))?;
    let _ = std::process::Command::new("systemctl").args(["--user", "try-restart", "xdg-desktop-portal.service"]).status();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portals_conf() {
        let base = "[preferred]\ndefault=gnome;gtk;\norg.freedesktop.impl.portal.Secret=gnome-keyring;\n";
        assert_eq!(conf_choice(base).as_deref(), Some("gnome"));
        let set = with_file_chooser(base, "cosmic");
        assert_eq!(conf_choice(&set).as_deref(), Some("cosmic"));
        assert!(set.contains("Secret=gnome-keyring"));
        let again = with_file_chooser(&set, "gtk");
        assert_eq!(again.matches("FileChooser").count(), 1);
        assert_eq!(conf_choice(&with_file_chooser("", "cosmic")).as_deref(), Some("cosmic"));
    }
}
