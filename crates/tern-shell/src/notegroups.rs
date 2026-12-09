//! Side-panel notifications grouped by app: the newest one in full, then one row per app.

use crate::notify::Note;
use crate::toplevels::Window;

/// One app's notifications in the side panel.
pub struct NoteGroup<'a> {
    /// Lower-cased, trimmed app name: what groups compare on.
    pub key: String,
    /// The name as the newest notification spells it.
    pub name: &'a str,
    /// Newest first.
    pub notes: Vec<&'a Note>,
}

/// What groups compare on: the app name trimmed and lower-cased, "notification" if empty.
pub fn app_key(app: &str) -> String {
    let app = app.trim();
    if app.is_empty() { "notification".into() } else { app.to_lowercase() }
}

/// `notes` (oldest first, as `Shell::notes` keeps them) grouped by app, newest app first.
pub fn group_notes(notes: &[Note]) -> Vec<NoteGroup<'_>> {
    let mut groups: Vec<NoteGroup> = Vec::new();
    // walking newest first, the first note seen in a group is its newest, so it names the group
    // and the groups come out in order of their newest notification
    for n in notes.iter().rev() {
        let key = app_key(&n.app);
        match groups.iter_mut().find(|g| g.key == key) {
            Some(g) => g.notes.push(n),
            None => {
                let name = match n.app.trim() {
                    "" => "Notification",
                    s => s,
                };
                groups.push(NoteGroup { key, name, notes: vec![n] });
            }
        }
    }
    groups
}

/// The window a notification most likely came from: its app's desktop entry, then the app name
/// as an app id ("Google Chrome" → google-chrome), then an app id containing the app name.
pub fn window_for(n: &Note, windows: &[Window]) -> Option<u32> {
    let app = n.app.trim().to_lowercase();
    // Tern's own (Wi-Fi, power…) aren't about a window
    if app == "tern" {
        return None;
    }
    let find = |f: &dyn Fn(&str) -> bool| windows.iter().find(|w| !w.app_id.is_empty() && f(&w.app_id.to_lowercase())).map(|w| w.id);
    let entry = n.desktop_entry.as_deref().map(|d| d.trim().trim_end_matches(".desktop").to_lowercase()).filter(|d| !d.is_empty());
    if let Some(id) = entry.and_then(|d| find(&|a| a == d)) {
        return Some(id);
    }
    if app.is_empty() {
        return None;
    }
    let dashed = app.replace(' ', "-");
    find(&|a| a == dashed).or_else(|| find(&|a| a.contains(&app) || a.contains(&dashed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes from these app names, oldest first, a minute apart.
    fn notes(apps: &[&str]) -> Vec<Note> {
        let start = chrono::Local::now();
        apps.iter()
            .enumerate()
            .map(|(i, app)| Note {
                id: i as u32 + 1,
                app: app.to_string(),
                summary: format!("note {}", i + 1),
                body: String::new(),
                actions: vec![],
                icon: None,
                urgency: 1,
                timeout: -1,
                transient: false,
                resident: false,
                desktop_entry: None,
                time: start + chrono::Duration::minutes(i as i64),
            })
            .collect()
    }

    fn ids(g: &NoteGroup) -> Vec<u32> {
        g.notes.iter().map(|n| n.id).collect()
    }

    #[test]
    fn groups_by_app() {
        let ns = notes(&["Firefox", "Chrome", "Firefox", "Mail", "Firefox"]);
        let gs = group_notes(&ns);
        let counts: Vec<(&str, usize)> = gs.iter().map(|g| (g.name, g.notes.len())).collect();
        assert_eq!(counts, [("Firefox", 3), ("Mail", 1), ("Chrome", 1)]);
    }

    #[test]
    fn newest_first() {
        let ns = notes(&["Chrome", "Firefox", "Chrome", "Mail", "Firefox"]);
        let gs = group_notes(&ns);
        let keys: Vec<&str> = gs.iter().map(|g| g.key.as_str()).collect();
        assert_eq!(keys, ["firefox", "mail", "chrome"]);
        assert_eq!(ids(&gs[0]), [5, 2]);
        assert_eq!(ids(&gs[2]), [3, 1]);
        for g in &gs {
            assert!(g.notes.windows(2).all(|w| w[0].time >= w[1].time));
        }
    }

    #[test]
    fn app_names_match_loosely() {
        let ns = notes(&["Google Chrome", "google chrome ", "  GOOGLE Chrome"]);
        let gs = group_notes(&ns);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].key, "google chrome");
        assert_eq!(gs[0].name, "GOOGLE Chrome");
        assert_eq!(ids(&gs[0]), [3, 2, 1]);
    }

    #[test]
    fn empty_app_name() {
        let ns = notes(&["", "Firefox", "  "]);
        let gs = group_notes(&ns);
        assert_eq!(gs.len(), 2);
        assert_eq!(gs[0].key, "notification");
        assert_eq!(gs[0].name, "Notification");
        assert_eq!(ids(&gs[0]), [3, 1]);
        assert_eq!(app_key(""), "notification");
    }

    #[test]
    fn no_notes() {
        assert!(group_notes(&[]).is_empty());
    }

    fn windows(ids: &[&str]) -> Vec<Window> {
        ids.iter().enumerate().map(|(i, a)| Window { id: i as u32 + 1, title: String::new(), app_id: a.to_string(), activated: false }).collect()
    }

    #[test]
    fn finds_the_app_window() {
        let ws = windows(&["Alacritty", "google-chrome", "org.mozilla.firefox", "proton-mail"]);
        let mut n = notes(&["Google Chrome"]).remove(0);
        assert_eq!(window_for(&n, &ws), Some(2));
        n.app = "Firefox".into();
        assert_eq!(window_for(&n, &ws), Some(3));
        // the desktop entry wins over the name
        n.desktop_entry = Some("proton-mail.desktop".into());
        assert_eq!(window_for(&n, &ws), Some(4));
        n.desktop_entry = None;
        n.app = "Slack".into();
        assert_eq!(window_for(&n, &ws), None);
        n.app = "".into();
        assert_eq!(window_for(&n, &ws), None);
        n.app = "Tern".into();
        assert_eq!(window_for(&n, &windows(&["tern-settings"])), None);
    }
}
