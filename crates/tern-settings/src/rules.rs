//! App rules on the Windows page: how niri opens the windows of apps you pick (floating, full
//! width, a default size, opacity…). Saved in `~/.config/tern/window-rules.toml` and written as
//! `window-rule`s at the end of `appearance.kdl`, so they win over your niri config's rules.
//!
//! Rules your niri config already has for one app (DMS's, say) are shown too. Editing one makes
//! a Tern rule that overrides it; removing that Tern rule goes back to the config's.

use iced::widget::{button, column, row, text};
use iced::{Alignment, Border, Color, Length};
use serde::{Deserialize, Serialize};

use crate::Message;
use crate::niri;
use crate::ui::{self, El};

pub fn toml_path() -> std::path::PathBuf {
    niri::dir().join("window-rules.toml")
}

/// The window settings for one app. Empty or zero values leave niri's default.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppRule {
    /// The Wayland app id the rule matches, exactly.
    pub app_id: String,
    pub name: String,
    /// "", "tiled", "floating", "maximized" (full width) or "fullscreen".
    pub open: String,
    /// Default width and height in percent of the screen (0: niri decides).
    pub width: u32,
    pub height: u32,
    /// "", "yes" or "no": whether a new window takes focus.
    pub focus: String,
    /// Percent; 0 or 100 leaves windows opaque.
    pub opacity: u32,
    pub hide_from_sharing: bool,
    /// A still picture in the overview instead of a live one (Tern's own: not written for niri).
    /// For apps that flicker while niri takes pictures of them.
    pub still_preview: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default, rename = "app")]
    apps: Vec<AppRule>,
}

pub fn load() -> Vec<AppRule> {
    std::fs::read_to_string(toml_path()).ok().and_then(|t| toml::from_str::<Saved>(&t).ok()).map(|s| s.apps).unwrap_or_default()
}

pub fn to_toml(rules: &[AppRule]) -> Result<String, String> {
    toml::to_string_pretty(&Saved { apps: rules.to_vec() })
        .map(|t| format!("# Tern Settings' app rules (Windows page). Written to appearance.kdl for niri.\n{t}"))
        .map_err(|e| e.to_string())
}

/// A regex that matches exactly `s`.
fn exact(s: &str) -> String {
    let mut out = String::from("^");
    for c in s.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('$');
    out
}

fn proportion(pct: u32) -> String {
    match pct {
        33 => "0.33333".into(),
        67 => "0.66667".into(),
        p => format!("{:.2}", p as f64 / 100.0),
    }
}

impl AppRule {
    /// The rule as KDL. `base` is what the niri config sets for the app: where this rule is left
    /// at "Default", the config's setting is undone so niri's default applies again.
    /// `also`: other app ids the app's windows may have (its StartupWMClass); any one matches.
    pub fn to_kdl(&self, base: Option<&AppRule>, also: &[String]) -> String {
        let mut out = format!("// {}\nwindow-rule {{\n    match app-id={}\n", self.name, niri::quote(&exact(&self.app_id)));
        for a in also.iter().filter(|a| !a.eq_ignore_ascii_case(&self.app_id)) {
            out += &format!("    match app-id={}\n", niri::quote(&exact(a)));
        }
        match self.open.as_str() {
            "tiled" => out += "    open-floating false\n",
            "floating" => out += "    open-floating true\n",
            "maximized" => out += "    open-floating false\n    open-maximized true\n",
            "fullscreen" => out += "    open-fullscreen true\n",
            _ => match base.map(|b| b.open.as_str()) {
                Some("floating") => out += "    open-floating false\n",
                Some("maximized") => out += "    open-maximized false\n",
                Some("fullscreen") => out += "    open-fullscreen false\n",
                _ => {}
            },
        }
        if self.open == "maximized" || self.open == "floating" || self.open == "tiled" {
            if base.is_some_and(|b| b.open == "fullscreen") {
                out += "    open-fullscreen false\n";
            }
        }
        if self.open == "floating" || self.open == "fullscreen" || self.open == "tiled" {
            if base.is_some_and(|b| b.open == "maximized") {
                out += "    open-maximized false\n";
            }
        }
        if self.width > 0 {
            out += &format!("    default-column-width {{ proportion {}; }}\n", proportion(self.width));
        } else if base.is_some_and(|b| b.width > 0) {
            out += "    default-column-width {}\n";
        }
        if self.height > 0 {
            out += &format!("    default-window-height {{ proportion {}; }}\n", proportion(self.height));
        } else if base.is_some_and(|b| b.height > 0) {
            out += "    default-window-height {}\n";
        }
        match self.focus.as_str() {
            "yes" => out += "    open-focused true\n",
            "no" => out += "    open-focused false\n",
            _ if base.is_some_and(|b| b.focus == "no") => out += "    open-focused true\n",
            _ => {}
        }
        if self.opacity > 0 && self.opacity < 100 {
            out += &format!("    opacity {:.2}\n", self.opacity as f64 / 100.0);
        } else if base.is_some_and(|b| b.opacity > 0 && b.opacity < 100) {
            out += "    opacity 1.0\n";
        }
        if self.hide_from_sharing {
            out += "    block-out-from \"screencast\"\n";
        }
        out += "}\n";
        out
    }

    /// A one-line description of what is set.
    fn summary(&self) -> String {
        let frac = |p: u32| match p {
            33 => "⅓".to_string(),
            50 => "½".to_string(),
            67 => "⅔".to_string(),
            100 => "full".to_string(),
            p => format!("{p}%"),
        };
        let mut parts: Vec<String> = vec![];
        match self.open.as_str() {
            "tiled" => parts.push("Tiled".into()),
            "floating" => parts.push("Floating".into()),
            "maximized" => parts.push("Full width".into()),
            "fullscreen" => parts.push("Fullscreen".into()),
            _ => {}
        }
        if self.width > 0 {
            parts.push(format!("{} wide", frac(self.width)));
        }
        if self.height > 0 {
            parts.push(format!("{} high", frac(self.height)));
        }
        match self.focus.as_str() {
            "yes" => parts.push("takes focus".into()),
            "no" => parts.push("opens in the background".into()),
            _ => {}
        }
        if self.opacity > 0 && self.opacity < 100 {
            parts.push(format!("{}% opaque", self.opacity));
        }
        if self.hide_from_sharing {
            parts.push("hidden from screen sharing".into());
        }
        if self.still_preview {
            parts.push("still preview".into());
        }
        if parts.is_empty() { "Nothing set yet: niri's defaults".into() } else { parts.join(" · ") }
    }
}

/// All the rules, as KDL for the end of appearance.kdl.
pub fn to_kdl(rules: &[AppRule]) -> String {
    if rules.is_empty() {
        return String::new();
    }
    let bases = from_config();
    let classes = crate::apps::window_classes();
    let mut out = String::from("\n// App rules (Windows page)\n");
    for r in rules {
        out += "\n";
        let also: Vec<String> = classes.get(&r.app_id).cloned().into_iter().collect();
        out += &r.to_kdl(bases.iter().find(|(b, _)| b.app_id == r.app_id).map(|(b, _)| b), &also);
    }
    out
}

/// The app id an `app-id` regex matches, if it matches just one (`^dev\.warp\.Warp$`, or
/// `^dev.warp.Warp$` as DMS writes it).
fn literal(re: &str) -> Option<String> {
    let body = re.strip_prefix('^')?.strip_suffix('$')?;
    let mut out = String::new();
    let mut it = body.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => out.push(it.next()?),
            '.' => out.push('.'),
            c if "+*?()|[]{}^$".contains(c) => return None,
            c => out.push(c),
        }
    }
    (!out.is_empty()).then_some(out)
}

fn flag(n: &niri::Node) -> bool {
    n.arg().is_none_or(|a| a == "true")
}

fn pct(n: &niri::Node) -> u32 {
    n.children.iter().find(|c| c.name == "proportion").and_then(|c| c.arg()?.parse::<f64>().ok()).map_or(0, |p| (p * 100.0).round().clamp(0.0, 100.0) as u32)
}

/// Rules in the niri config (all but appearance.kdl) for a single app, merged per app with later
/// ones winning, and the file each came from (the last one to set something).
pub fn from_config() -> Vec<(AppRule, std::path::PathBuf)> {
    let own = crate::look::kdl_path();
    let installed = crate::apps::installed();
    let mut out: Vec<(AppRule, std::path::PathBuf)> = vec![];
    for (n, file) in niri::load_tree_sourced(&niri::root()) {
        if n.name != "window-rule" || file == own || n.children.iter().any(|c| c.name == "exclude") {
            continue;
        }
        let matches: Vec<&niri::Node> = n.children.iter().filter(|c| c.name == "match").collect();
        let [m] = matches[..] else { continue };
        if m.props.len() != 1 || !m.args.is_empty() {
            continue;
        }
        let Some(app_id) = m.prop("app-id").and_then(literal) else { continue };
        let (mut r, prev_file) = match out.iter().position(|(r, _)| r.app_id == app_id) {
            Some(i) => {
                let (r, f) = out.remove(i);
                (r, Some(f))
            }
            None => (
                AppRule {
                    name: installed.iter().find(|(i, _)| i.eq_ignore_ascii_case(&app_id)).map_or_else(|| app_id.clone(), |(_, n)| n.clone()),
                    app_id,
                    ..AppRule::default()
                },
                None,
            ),
        };
        let before = r.clone();
        for c in &n.children {
            match c.name.as_str() {
                "open-maximized" if flag(c) => r.open = "maximized".into(),
                "open-maximized" if r.open == "maximized" => r.open.clear(),
                "open-fullscreen" if flag(c) => r.open = "fullscreen".into(),
                "open-fullscreen" if r.open == "fullscreen" => r.open.clear(),
                "open-floating" if flag(c) => r.open = "floating".into(),
                "open-floating" if r.open != "maximized" => r.open = "tiled".into(),
                "default-column-width" => r.width = pct(c),
                "default-window-height" => r.height = pct(c),
                "open-focused" => r.focus = if flag(c) { "yes" } else { "no" }.into(),
                "opacity" => r.opacity = c.arg().and_then(|a| a.parse::<f64>().ok()).map_or(0, |o| (o * 100.0).round().clamp(0.0, 100.0) as u32),
                "block-out-from" => r.hide_from_sharing = c.arg().is_some_and(|a| a == "screencast" || a == "screen-capture"),
                _ => {}
            }
        }
        if r.opacity == 100 {
            r.opacity = 0;
        }
        let file = if r != before { file } else { prev_file.unwrap_or(file) };
        out.push((r, file));
    }
    // rules that set nothing shown here (borders, say) aren't app rules for this page
    out.retain(|(r, _)| *r != AppRule { app_id: r.app_id.clone(), name: r.name.clone(), ..AppRule::default() });
    out
}

/// A config file, short: relative to the niri or Tern config folder where it can be.
fn short(p: &std::path::Path) -> String {
    let niri_dir = niri::root().parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let home = tern_common::home();
    for base in [niri_dir, niri::dir(), home.join(".config/niri")] {
        if let Ok(rel) = p.strip_prefix(&base) {
            return rel.display().to_string();
        }
    }
    p.strip_prefix(&home).map_or_else(|_| p.display().to_string(), |r| format!("~/{}", r.display()))
}

/// An app that can be given a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub app_id: String,
    pub name: String,
    pub open: bool,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.open { write!(f, "{} (open now)", self.name) } else { f.write_str(&self.name) }
    }
}

/// Open windows first (their app ids are certain), then installed apps (app id from the desktop file name).
pub fn choices() -> Vec<Choice> {
    let installed = crate::apps::installed();
    let name_of = |id: &str| installed.iter().find(|(i, _)| i.eq_ignore_ascii_case(id)).map(|(_, n)| n.clone());
    let mut open: Vec<Choice> = vec![];
    if let Ok(out) = std::process::Command::new("niri").args(["msg", "-j", "windows"]).output() {
        if let Ok(serde_json::Value::Array(ws)) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
            for w in ws {
                let Some(id) = w["app_id"].as_str().filter(|s| !s.is_empty()) else { continue };
                if id == "tern-settings" || open.iter().any(|c| c.app_id == id) {
                    continue;
                }
                open.push(Choice { app_id: id.to_string(), name: name_of(id).unwrap_or_else(|| id.to_string()), open: true });
            }
        }
    }
    open.sort_by_key(|c| c.name.to_lowercase());
    let mut rest: Vec<Choice> = installed
        .into_iter()
        .filter(|(id, _)| !open.iter().any(|c| c.app_id.eq_ignore_ascii_case(id)))
        .map(|(app_id, name)| Choice { app_id, name, open: false })
        .collect();
    rest.sort_by_key(|c| c.name.to_lowercase());
    // the same name twice: show the app id to tell them apart
    let names: Vec<String> = rest.iter().map(|c| c.name.clone()).collect();
    for c in rest.iter_mut() {
        if names.iter().filter(|n| **n == c.name).count() > 1 {
            c.name = format!("{} ({})", c.name, c.app_id);
        }
    }
    open.extend(rest);
    open
}

#[derive(Debug, Clone)]
pub enum Msg {
    Add(Choice),
    /// Start overriding a rule from the niri config, by app id.
    Adopt(String),
    Remove(usize),
    Expand(Option<usize>),
    Open(usize, &'static str),
    Width(usize, u32),
    Height(usize, u32),
    Focus(usize, &'static str),
    HideFromSharing(usize, bool),
    LivePreview(usize, bool),
    /// The opacity slider moved; saved on release.
    Opacity(usize, f32),
    Save,
}

fn m(msg: Msg) -> Message {
    Message::Look(crate::look::Msg::Rules(msg))
}

pub struct Rules {
    pub list: Vec<AppRule>,
    pub choices: Vec<Choice>,
    /// What the niri config sets per app, and where.
    config: Vec<(AppRule, String)>,
    expanded: Option<usize>,
}

fn config_rules() -> Vec<(AppRule, String)> {
    from_config().into_iter().map(|(r, f)| (r, short(&f))).collect()
}

impl Rules {
    pub fn new() -> Rules {
        Rules { list: load(), choices: choices(), config: config_rules(), expanded: None }
    }

    /// Look again at open windows and the niri config (they may have changed elsewhere).
    pub fn refresh_choices(&mut self) {
        self.choices = choices();
        self.config = config_rules();
    }

    /// Show one app's rule, open: its Tern rule, else one from what the niri config sets for
    /// it, else a new one (saved once something is set).
    pub fn open_for(&mut self, app_id: &str) {
        if let Some(i) = self.list.iter().position(|r| r.app_id == app_id) {
            self.expanded = Some(i);
        } else if self.config_for(app_id).is_some() {
            self.update(Msg::Adopt(app_id.to_string()));
        } else {
            let c = self.choices.iter().find(|c| c.app_id == app_id).cloned().unwrap_or(Choice { app_id: app_id.to_string(), name: app_id.to_string(), open: true });
            self.update(Msg::Add(c));
        }
    }

    fn config_for(&self, app_id: &str) -> Option<&(AppRule, String)> {
        self.config.iter().find(|(r, _)| r.app_id == app_id)
    }

    pub fn reload(&mut self) {
        self.list = load();
        if self.expanded.is_some_and(|i| i >= self.list.len()) {
            self.expanded = None;
        }
    }

    /// Apply a change. Returns whether the rules should be saved now.
    pub fn update(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Add(c) => {
                if let Some(i) = self.list.iter().position(|r| r.app_id == c.app_id) {
                    self.expanded = Some(i);
                    return false;
                }
                let name = c.name.trim_end_matches(&format!(" ({})", c.app_id)).to_string();
                // start from what the niri config sets for it, if anything
                let rule = self.config_for(&c.app_id).map(|(r, _)| r.clone()).unwrap_or(AppRule { app_id: c.app_id, name, ..AppRule::default() });
                self.list.push(rule);
                self.expanded = Some(self.list.len() - 1);
                // nothing is set yet: save when something is
                return false;
            }
            Msg::Remove(i) => {
                if i < self.list.len() {
                    self.list.remove(i);
                }
                self.expanded = None;
            }
            Msg::Adopt(id) => {
                if let Some((r, _)) = self.config_for(&id).cloned() {
                    self.list.push(r);
                    self.expanded = Some(self.list.len() - 1);
                }
                // the same as the config until something changes
                return false;
            }
            Msg::Expand(i) => {
                self.expanded = i;
                return false;
            }
            Msg::Save => {}
            other => {
                let Some(r) = self.list.get_mut(idx(&other)) else { return false };
                match other {
                    Msg::Open(_, v) => r.open = v.into(),
                    Msg::Width(_, v) => r.width = v,
                    Msg::Height(_, v) => r.height = v,
                    Msg::Focus(_, v) => r.focus = v.into(),
                    Msg::HideFromSharing(_, b) => r.hide_from_sharing = b,
                    Msg::LivePreview(_, b) => r.still_preview = !b,
                    Msg::Opacity(_, v) => {
                        r.opacity = v.round().clamp(10.0, 100.0) as u32;
                        return false;
                    }
                    _ => {}
                }
            }
        }
        true
    }

    fn header(r: &AppRule, note: String, buttons: Vec<El>) -> El {
        let mut info = column![
            row![text(r.name.clone()).color(ui::text_colour()), text(r.app_id.clone()).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())]
                .spacing(8)
                .align_y(Alignment::Center),
            text(r.summary()).size(ui::SIZE - 2.0).color(ui::dim()),
        ]
        .spacing(2)
        .width(Length::Fill);
        if !note.is_empty() {
            info = info.push(text(note).font(ui::mono()).size(ui::SIZE - 3.0).color(Color { a: 0.8, ..ui::accent() }));
        }
        let mut h = row![info].spacing(8).align_y(Alignment::Center).padding([10, 0]);
        for b in buttons {
            h = h.push(b);
        }
        h.into()
    }

    fn rule_view(&self, i: usize, r: &AppRule) -> El {
        let open = self.expanded == Some(i);
        let base = self.config_for(&r.app_id);
        let note = base.map_or(String::new(), |(_, f)| format!("Overrides {f}"));
        let header = Self::header(
            r,
            note,
            vec![
                ui::action(if open { "Done" } else { "Edit" }, Some(m(Msg::Expand(if open { None } else { Some(i) })))),
                remove_button(if base.is_some() { "Undo" } else { "Remove" }, m(Msg::Remove(i))),
            ],
        );
        if !open {
            return header;
        }
        let sharing_hint = if base.is_some_and(|(b, _)| b.hide_from_sharing) && !r.hide_from_sharing {
            "Your niri config turns this on, and niri can't turn it off again here"
        } else {
            "Shown as a black box in screencasts"
        };
        let sizes = |v: u32, f: fn(usize, u32) -> Msg| -> Vec<(&'static str, bool, Message)> {
            [("Default", 0), ("⅓", 33), ("½", 50), ("⅔", 67), ("Full", 100)].into_iter().map(|(n, p)| (n, v == p, m(f(i, p)))).collect()
        };
        let opacity = if r.opacity == 0 { 100 } else { r.opacity };
        column![
            header,
            ui::divider(),
            ui::choice(
                "Opens",
                "How a new window of this app starts out",
                [("Default", ""), ("Tiled", "tiled"), ("Floating", "floating"), ("Full width", "maximized"), ("Fullscreen", "fullscreen")]
                    .into_iter()
                    .map(|(n, v)| (n, r.open == v, m(Msg::Open(i, v))))
                    .collect(),
            ),
            ui::divider(),
            ui::choice("Width", "Of the screen", sizes(r.width, Msg::Width)),
            ui::divider(),
            ui::choice("Height", "Of the screen; mostly for floating windows", sizes(r.height, Msg::Height)),
            ui::divider(),
            ui::choice(
                "Focus",
                "Whether a new window takes the focus",
                [("Default", ""), ("Take focus", "yes"), ("Open behind", "no")].into_iter().map(|(n, v)| (n, r.focus == v, m(Msg::Focus(i, v)))).collect(),
            ),
            ui::divider(),
            ui::slider_row("Opacity", opacity, 10.0..=100.0, " %", move |x| m(Msg::Opacity(i, x)), m(Msg::Save)),
            ui::divider(),
            ui::toggle_row("Hide from screen sharing", sharing_hint, r.hide_from_sharing, move |b| m(Msg::HideFromSharing(i, b))),
            ui::divider(),
            ui::toggle_row(
                "Live preview in the overview",
                "Off: a still picture, taken as the overview opens. For apps that flicker while it's open",
                !r.still_preview,
                move |b| m(Msg::LivePreview(i, b)),
            ),
        ]
        .into()
    }

    pub fn view(&self) -> El {
        let mut rows = column![];
        for (i, r) in self.list.iter().enumerate() {
            rows = rows.push(self.rule_view(i, r)).push(ui::divider());
        }
        // the niri config's own rules, for apps without a Tern rule
        for (r, file) in &self.config {
            if self.list.iter().any(|t| t.app_id == r.app_id) {
                continue;
            }
            rows = rows.push(Self::header(r, format!("From {file}"), vec![ui::action("Edit", Some(m(Msg::Adopt(r.app_id.clone()))))])).push(ui::divider());
        }
        let available: Vec<Choice> =
            self.choices.iter().filter(|c| !self.list.iter().any(|r| r.app_id == c.app_id) && self.config_for(&c.app_id).is_none()).cloned().collect();
        rows = rows.push(ui::row_with(
            "Add an app",
            if self.list.is_empty() && self.config.is_empty() { "Choose how an app's windows open: floating, full width, a default size…" } else { "Open windows come first" },
            ui::pick(available, None, |c| m(Msg::Add(c)), 300.0, ui::font()),
        ));
        ui::card(rows)
    }
}

fn idx(msg: &Msg) -> usize {
    match msg {
        Msg::Open(i, _) | Msg::Width(i, _) | Msg::Height(i, _) | Msg::Focus(i, _) | Msg::HideFromSharing(i, _) | Msg::LivePreview(i, _) | Msg::Opacity(i, _) | Msg::Remove(i) => *i,
        _ => usize::MAX,
    }
}

fn remove_button(label: &str, msg: Message) -> El {
    button(text(label.to_string()).color(ui::error()))
        .padding([7, 14])
        .on_press(msg)
        .style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) { Color { a: 0.12, ..ui::error() } } else { ui::panel() }.into()),
            text_color: ui::error(),
            border: Border { color: ui::line(), width: 1.0, radius: 8.0.into() },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_kdl() {
        let r = AppRule { app_id: "app.zen_browser.zen".into(), name: "Zen".into(), open: "floating".into(), width: 33, opacity: 90, hide_from_sharing: true, ..Default::default() };
        let k = r.to_kdl(None, &[]);
        assert!(k.contains(r#"match app-id="^app\\.zen_browser\\.zen$""#), "{k}");
        assert!(k.contains("open-floating true"));
        assert!(k.contains("default-column-width { proportion 0.33333; }"));
        assert!(k.contains("opacity 0.90"));
        assert!(k.contains("block-out-from \"screencast\""));
        assert!(!k.contains("default-window-height"));
        let tree = niri::parse(&k);
        assert_eq!(tree[0].children[0].prop("app-id"), Some(r"^app\.zen_browser\.zen$"));
    }

    #[test]
    fn literal_app_ids() {
        assert_eq!(literal(r"^dev\.warp\.Warp$").as_deref(), Some("dev.warp.Warp"));
        assert_eq!(literal("^app.zen_browser.zen$").as_deref(), Some("app.zen_browser.zen"));
        assert_eq!(literal("firefox$"), None);
        assert_eq!(literal("^(a|b)$"), None);
    }

    #[test]
    fn undoes_config_settings() {
        let base = AppRule { app_id: "zen".into(), open: "maximized".into(), opacity: 95, width: 50, ..Default::default() };
        let r = AppRule { app_id: "zen".into(), open: "floating".into(), ..Default::default() };
        let k = r.to_kdl(Some(&base), &[]);
        let both = r.to_kdl(None, &["spotify".into()]);
        assert!(both.contains(r#"match app-id="^spotify$""#), "{both}");
        assert!(k.contains("open-floating true") && k.contains("open-maximized false"), "{k}");
        assert!(k.contains("opacity 1.0") && k.contains("default-column-width {}"), "{k}");
    }

    #[test]
    fn toml_round_trip() {
        let rules = vec![AppRule { app_id: "foot".into(), name: "Foot".into(), open: "maximized".into(), ..Default::default() }];
        let back: Saved = toml::from_str(&to_toml(&rules).unwrap()).unwrap();
        assert_eq!(back.apps, rules);
    }
}
