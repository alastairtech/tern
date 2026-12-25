//! Super search: sources (apps, windows, files, actions) and ranking.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::toplevels::Window;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Run,
    Calc,
    Apps,
    Windows,
    Actions,
    Settings,
    RecentFiles,
    Files,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Run => "Run",
            Group::Calc => "Calculator",
            Group::Apps => "Apps",
            Group::Windows => "Open now",
            Group::Actions => "Actions",
            Group::Settings => "Settings",
            Group::RecentFiles => "Recent files",
            Group::Files => "Files",
        }
    }
}

/// An outline icon from its path, for the shell to colour.
macro_rules! outline {
    ($d:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d=""##,
            $d,
            r##""/></svg>"##
        )
        .as_bytes()
    };
}

/// Every category at once.
pub const ALL_ICON: &[u8] = outline!("M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z");

/// The kinds of software the search can list, from the main categories in apps' desktop entries
/// (freedesktop's menu specification). An app can be in several.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Internet,
    Office,
    Media,
    Graphics,
    Games,
    Code,
    System,
    /// Also the apps that name none of the others.
    Utilities,
}

impl Category {
    /// In the order they're shown.
    pub const ALL: [Category; 8] = [
        Category::Internet,
        Category::Office,
        Category::Media,
        Category::Graphics,
        Category::Games,
        Category::Code,
        Category::System,
        Category::Utilities,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Internet => "Internet",
            Category::Office => "Office",
            Category::Media => "Media",
            Category::Graphics => "Graphics",
            Category::Games => "Games",
            Category::Code => "Code",
            Category::System => "System",
            Category::Utilities => "Utilities",
        }
    }

    /// Its icon, in outline, drawn for Tern.
    pub fn icon(self) -> &'static [u8] {
        match self {
            Category::Internet => outline!("M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c4 4 4 14 0 18M12 3c-4 4-4 14 0 18"),
            Category::Office => outline!("M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"),
            Category::Media => outline!("M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM10 8.5v7l6-3.5z"),
            Category::Graphics => outline!("M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4"),
            Category::Games => outline!("M7 7h10a4 4 0 0 1 4 4v3a3 3 0 0 1-5.6 1.5L14.5 14h-5l-.9 1.5A3 3 0 0 1 3 14v-3a4 4 0 0 1 4-4zM8 9.500v3M6.500 11h3M16 11h.01"),
            Category::Code => outline!("M8 7l-5 5 5 5M16 7l5 5-5 5M14 5l-4 14"),
            Category::System => outline!("M6 6h12v12H6zM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"),
            Category::Utilities => outline!("M4 7h8M16 7h4M4 17h4M12 17h8M14 5v4M10 15v4"),
        }
    }

    /// The desktop entry categories it covers.
    fn names(self) -> &'static [&'static str] {
        match self {
            Category::Internet => &["Network"],
            Category::Office => &["Office"],
            Category::Media => &["AudioVideo", "Audio", "Video"],
            Category::Graphics => &["Graphics"],
            Category::Games => &["Game"],
            Category::Code => &["Development"],
            Category::System => &["System", "Settings"],
            Category::Utilities => &["Utility", "Education", "Science"],
        }
    }

    /// Those an app belongs to, from its desktop entry's categories: always at least one.
    fn of(names: &[&str]) -> Vec<Category> {
        let mut v: Vec<Category> = Category::ALL.into_iter().filter(|c| c.names().iter().any(|n| names.contains(n))).collect();
        if v.is_empty() {
            v.push(Category::Utilities);
        }
        v
    }
}

/// The categories with apps in them, in order.
pub fn categories(apps: &[App]) -> Vec<Category> {
    Category::ALL.into_iter().filter(|c| apps.iter().any(|a| a.categories.contains(c))).collect()
}

/// Every app in a category, by name (the order `load_apps` leaves them in).
pub fn in_category(apps: &[App], cat: Category) -> Vec<Item> {
    apps.iter().filter(|a| a.categories.contains(&cat)).map(|a| app_item(a, 0)).collect()
}

fn app_item(a: &App, score: i32) -> Item {
    Item {
        group: Group::Apps,
        name: a.name.clone(),
        sub: a.generic.clone(),
        icon: a.icon.clone(),
        glyph: "◆",
        action: Action::Launch { cmd: a.cmd.clone(), terminal: a.terminal },
        focused: false,
        app_id: Some(a.id.clone()),
        score,
    }
}

#[derive(Debug, Clone)]
pub enum Action {
    /// Shell command line (already stripped of desktop-entry field codes).
    Launch { cmd: String, terminal: bool },
    Focus(u32),
    Open(PathBuf),
    Spawn(Vec<String>),
    /// Put text on the clipboard (the calculator's answer).
    Copy(String),
}

#[derive(Debug, Clone)]
pub struct Item {
    pub group: Group,
    pub name: String,
    pub sub: String,
    pub icon: Option<PathBuf>,
    pub glyph: &'static str,
    pub action: Action,
    /// The window you were in when the search opened (marked when several are open).
    pub focused: bool,
    /// The installed app's desktop id, for an app or a running app's window (it can be pinned).
    pub app_id: Option<String>,
    score: i32,
}

#[derive(Debug, Clone)]
pub struct App {
    pub id: String,
    pub name: String,
    pub generic: String,
    pub keywords: String,
    pub wm_class: String,
    pub cmd: String,
    pub terminal: bool,
    pub icon: Option<PathBuf>,
    pub categories: Vec<Category>,
}

/// Index installed applications. Blocking; run off the UI thread.
pub fn load_apps() -> Arc<Vec<App>> {
    use freedesktop_desktop_entry::{desktop_entries, get_languages_from_env};
    let locales = get_languages_from_env();
    let theme = icon_theme();
    let mut apps: Vec<App> = desktop_entries(&locales)
        .into_iter()
        .filter(|e| !e.no_display() && !e.hidden() && e.exec().is_some())
        .filter_map(|e| {
            let name = e.name(&locales)?.to_string();
            let icon = e.icon().and_then(|i| find_icon(i, theme.as_deref()));
            Some(App {
                id: e.id().to_string(),
                generic: e.generic_name(&locales).map(|s| s.to_string()).unwrap_or_default(),
                keywords: e.keywords(&locales).map(|k| k.join(" ")).unwrap_or_default(),
                wm_class: e.startup_wm_class().unwrap_or_default().to_string(),
                cmd: strip_field_codes(e.exec().unwrap_or_default()),
                terminal: e.terminal(),
                categories: Category::of(&e.categories().unwrap_or_default()),
                icon,
                name,
            })
        })
        .collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.dedup_by(|a, b| a.id == b.id);
    Arc::new(apps)
}

fn icon_theme() -> Option<String> {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
    (!s.is_empty()).then_some(s)
}

pub fn find_icon(name: &str, theme: Option<&str>) -> Option<PathBuf> {
    let p = Path::new(name);
    if p.is_absolute() {
        return p.exists().then(|| p.to_path_buf());
    }
    let mut b = freedesktop_icons::lookup(name).with_size(48).with_cache();
    if let Some(t) = theme {
        b = b.with_theme(t);
    }
    b.find().or_else(|| freedesktop_icons::lookup(name).with_size(48).with_cache().find())
}

/// Remove %f, %U etc. from an Exec line.
fn strip_field_codes(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.next() {
                Some('%') => out.push('%'),
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Recently used files from ~/.local/share/recently-used.xbel, newest first.
pub fn recent_files() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME") else { return vec![] };
    let path = Path::new(&home).join(".local/share/recently-used.xbel");
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for chunk in text.split("<bookmark ").skip(1) {
        let attr = |key: &str| {
            let k = format!("{key}=\"");
            let start = chunk.find(&k)? + k.len();
            let end = chunk[start..].find('"')? + start;
            Some(chunk[start..end].to_string())
        };
        let (Some(href), Some(modified)) = (attr("href"), attr("modified")) else { continue };
        let Some(raw) = href.strip_prefix("file://") else { continue };
        let p = PathBuf::from(percent_decode(raw));
        if !items.iter().any(|(_, q)| q == &p) {
            items.push((modified, p));
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items.into_iter().take(300).map(|(_, p)| p).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Search the home folder by file name with `fd`.
pub async fn find_files(query: String) -> (String, Vec<PathBuf>) {
    let home = std::env::var("HOME").unwrap_or_default();
    let out = tokio::process::Command::new("fd")
        .args(["--ignore-case", "--fixed-strings", "--max-results", "40", "--max-depth", "7"])
        .args(["--exclude", "node_modules", "--exclude", "target", "--exclude", "Games", "--exclude", "go"])
        .args(["--exclude", "snap", "--exclude", "*.import", "--exclude", "*.uid"])
        .arg("--")
        .arg(&query)
        .arg(&home)
        .kill_on_drop(true)
        .output()
        .await;
    let files = match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect(),
        Err(_) => vec![],
    };
    (query, files)
}

struct Act {
    name: &'static str,
    sub: &'static str,
    keys: &'static str,
    cmd: &'static [&'static str],
}

const ACTIONS: &[Act] = &[
    Act { name: "Lock screen", sub: "session", keys: "lock", cmd: &["loginctl", "lock-session"] },
    Act { name: "Suspend", sub: "session", keys: "sleep", cmd: &["systemctl", "suspend"] },
    Act { name: "Log out", sub: "session", keys: "logout exit quit", cmd: &["sh", "-c", "loginctl terminate-session \"$XDG_SESSION_ID\""] },
    Act { name: "Restart", sub: "session", keys: "reboot", cmd: &["systemctl", "reboot"] },
    Act { name: "Power off", sub: "session", keys: "shutdown", cmd: &["systemctl", "poweroff"] },
    Act { name: "Wi-Fi on", sub: "network", keys: "wireless wlan", cmd: &["nmcli", "radio", "wifi", "on"] },
    Act { name: "Wi-Fi off", sub: "network", keys: "wireless wlan", cmd: &["nmcli", "radio", "wifi", "off"] },
];

/// Higher is better; None means no match.
fn score(hay: &str, q: &str) -> Option<i32> {
    if hay.is_empty() {
        return None;
    }
    let h = hay.to_lowercase();
    if h == q {
        return Some(100);
    }
    if h.starts_with(q) {
        return Some(80);
    }
    if let Some(i) = h.find(q) {
        let prev = h[..i].chars().last();
        return Some(if prev.is_some_and(|c| " -_./·".contains(c)) { 60 } else { 40 });
    }
    // subsequence, e.g. "tbd" -> "thunderbird"
    let mut it = q.chars().peekable();
    for c in h.chars() {
        if it.peek() == Some(&c) {
            it.next();
        }
    }
    (it.peek().is_none() && q.chars().count() > 1).then_some(15)
}

fn best(fields: &[&str], q: &str) -> Option<i32> {
    fields.iter().enumerate().filter_map(|(i, f)| score(f, q).map(|s| s - i as i32 * 5)).max()
}

fn short_path(p: &Path, home: &str) -> String {
    let s = p.to_string_lossy();
    match s.strip_prefix(home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => s.into_owned(),
    }
}

fn file_item(p: &Path, group: Group, score: i32, home: &str) -> Item {
    Item {
        group,
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() + if p.is_dir() { "/" } else { "" },
        sub: p.parent().map(|d| short_path(d, home)).unwrap_or_default(),
        icon: None,
        glyph: if p.is_dir() { "▸" } else { "≡" },
        action: Action::Open(p.to_path_buf()),
        focused: false,
        app_id: None,
        score,
    }
}

pub fn icon_for_app_id<'a>(apps: &'a [App], app_id: &str) -> Option<&'a App> {
    if app_id.is_empty() {
        return None;
    }
    let a = app_id.to_lowercase();
    apps.iter().find(|x| {
        let id = x.id.trim_end_matches(".desktop").to_lowercase();
        let last = a.rsplit('.').next().unwrap_or(&a);
        id == a || x.wm_class.to_lowercase() == a || id.rsplit('.').next() == Some(a.as_str()) || id == last || x.wm_class.to_lowercase() == last
    })
}

/// Icon for an open window: its desktop entry's icon, else an icon named like the app id.
pub fn window_icon(apps: &[App], app_id: &str) -> Option<PathBuf> {
    icon_for_app_id(apps, app_id)
        .and_then(|a| a.icon.clone())
        .or_else(|| (!app_id.is_empty()).then(|| find_icon(app_id, None)).flatten())
        .or_else(|| app_id.rsplit('.').next().and_then(|last| find_icon(last, None)))
}

/// Human name for an open window's app.
pub fn app_name(apps: &[App], app_id: &str) -> String {
    icon_for_app_id(apps, app_id).map(|a| a.name.clone()).unwrap_or_else(|| app_id.rsplit('.').next().unwrap_or(app_id).to_string())
}

pub struct Sources<'a> {
    pub apps: &'a [App],
    pub windows: &'a [Window],
    pub skip_window: Option<u32>,
    pub recent: &'a [PathBuf],
    pub fd: &'a [PathBuf],
    /// How many running windows the empty search lists.
    pub running_limit: usize,
    /// First character that turns the query into a shell command.
    pub run_prefix: char,
    /// Look through Tern Settings' pages and settings too.
    pub settings: bool,
    /// List the last few files used in the empty search.
    pub recent_files: bool,
}

pub fn query(raw: &str, src: &Sources) -> Vec<Item> {
    let home = std::env::var("HOME").unwrap_or_default();
    let trimmed = raw.trim();
    let q = trimmed.to_lowercase();
    let mut out = Vec::new();

    if let Some(cmd) = trimmed.strip_prefix(src.run_prefix) {
        let cmd = cmd.trim();
        if !cmd.is_empty() {
            out.push(Item {
                group: Group::Run,
                name: cmd.to_string(),
                sub: "shell command".into(),
                icon: None,
                glyph: "$",
                action: Action::Spawn(vec!["sh".into(), "-c".into(), cmd.into()]),
                focused: false,
                app_id: None,
                score: 0,
            });
        }
        return out;
    }

    let push = |out: &mut Vec<Item>, mut list: Vec<Item>, cap: usize, min: i32| {
        // drop loose subsequence hits when there are real substring matches
        let floor = if list.iter().any(|i| i.score >= 40) { min.max(20) } else { min };
        list.retain(|i| i.score >= floor);
        list.sort_by(|a, b| b.score.cmp(&a.score));
        out.extend(list.into_iter().take(cap));
    };

    let window_item = |w: &Window, score: i32| Item {
        group: Group::Windows,
        name: if w.app_id.is_empty() { w.title.clone() } else { app_name(src.apps, &w.app_id) },
        sub: w.title.clone(),
        icon: window_icon(src.apps, &w.app_id),
        glyph: "▣",
        action: Action::Focus(w.id),
        focused: Some(w.id) == src.skip_window && src.windows.len() > 1,
        // running apps can be pinned: the installed app the window belongs to
        app_id: icon_for_app_id(src.apps, &w.app_id).map(|a| a.id.clone()),
        score,
    };

    if q.is_empty() {
        // Every running window, most recent first; the one you came from goes last
        // so Enter switches to the previous window.
        let wins = src
            .windows
            .iter()
            .enumerate()
            .map(|(i, w)| window_item(w, if Some(w.id) == src.skip_window { -1000 } else { -(i as i32) }))
            .collect();
        push(&mut out, wins, src.running_limit.max(1), i32::MIN);
        let rec = src.recent.iter().take(if src.recent_files { 4 } else { 0 }).enumerate().map(|(i, p)| file_item(p, Group::RecentFiles, -(i as i32), &home)).collect();
        push(&mut out, rec, 4, i32::MIN);
        // then every app, to browse
        out.extend(src.apps.iter().map(|a| app_item(a, 0)));
        return out;
    }

    if let Some(v) = crate::calc::eval(trimmed) {
        out.push(Item {
            group: Group::Calc,
            name: format!("= {}", crate::calc::display(v)),
            sub: "Enter copies it".into(),
            icon: None,
            glyph: "=",
            action: Action::Copy(crate::calc::plain(v)),
            focused: false,
            app_id: None,
            score: 0,
        });
    }

    let apps = src
        .apps
        .iter()
        .filter_map(|a| best(&[&a.name, &a.generic, &a.keywords, &a.id], &q).map(|s| app_item(a, s)))
        .collect();
    push(&mut out, apps, 6, 0);

    let wins = src.windows.iter().filter_map(|w| best(&[&app_name(src.apps, &w.app_id), &w.title, &w.app_id], &q).map(|s| window_item(w, s))).collect();
    push(&mut out, wins, 4, 40);

    let acts = ACTIONS
        .iter()
        .filter_map(|a| {
            let s = best(&[a.name, a.keys], &q)?;
            Some(Item {
                group: Group::Actions,
                name: a.name.into(),
                sub: a.sub.into(),
                icon: None,
                glyph: "⚙",
                action: Action::Spawn(a.cmd.iter().map(|s| s.to_string()).collect()),
                focused: false,
                app_id: None,
                score: s,
            })
        })
        .collect();
    push(&mut out, acts, 3, 0);

    if src.settings {
        let sets = tern_common::settings_index::search(&q)
            .into_iter()
            .map(|h| Item {
                group: Group::Settings,
                name: h.name().to_string(),
                sub: h.place(),
                icon: None,
                glyph: "⚙",
                action: Action::Spawn(vec!["tern-settings".into(), h.page.arg.into()]),
                focused: false,
                app_id: None,
                score: h.score,
            })
            .collect();
        push(&mut out, sets, 4, 40);
    }

    let mut files: Vec<Item> = Vec::new();
    let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for p in src.recent {
        if let Some(s) = score(&name_of(p), &q).filter(|s| *s >= 40) {
            files.push(file_item(p, Group::Files, s + 10, &home));
        }
    }
    for p in src.fd {
        if files.iter().any(|f| matches!(&f.action, Action::Open(x) if x == p)) {
            continue;
        }
        if let Some(s) = score(&name_of(p), &q).filter(|s| *s >= 40) {
            let depth = p.strip_prefix(&home).map(|r| r.components().count()).unwrap_or(10) as i32;
            files.push(file_item(p, Group::Files, s - depth * 3, &home));
        }
    }
    push(&mut out, files, 6, i32::MIN);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, cats: &[&str]) -> App {
        App {
            id: name.into(),
            name: name.into(),
            generic: String::new(),
            keywords: String::new(),
            wm_class: String::new(),
            cmd: name.into(),
            terminal: false,
            icon: None,
            categories: Category::of(cats),
        }
    }

    #[test]
    fn apps_by_category() {
        let apps = [app("Browser", &["GTK", "Network", "WebBrowser"]), app("Player", &["Audio", "Video", "Utility"]), app("Odd", &["GNOME"])];
        // only those with apps in them, and an app in several shows in each
        assert_eq!(categories(&apps), [Category::Internet, Category::Media, Category::Utilities]);
        let names = |c| in_category(&apps, c).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(Category::Media), ["Player"]);
        // one that names no known category is a utility
        assert_eq!(names(Category::Utilities), ["Player", "Odd"]);
        assert!(names(Category::Games).is_empty());
    }
}
