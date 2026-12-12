//! Saved themes: the Theme page's choices (mode, accent, icons, fonts, cursor) under a name,
//! kept in ~/.config/tern/themes.toml, so a new look can be tried and the old one brought back.
//! Also tells apps whether Tern is light or dark.

use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Length};
use serde::{Deserialize, Serialize};

use crate::config::{self, Accent, IconSet, Mode};
use crate::ui::{self, El};
use crate::{Message, look};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub mode: Mode,
    pub accent: Accent,
    /// Used when `accent` is custom, as #rrggbb.
    #[serde(default)]
    pub custom_accent: String,
    pub icons: IconSet,
    /// Empty: the system's default.
    #[serde(default)]
    pub font: String,
    #[serde(default)]
    pub mono_font: String,
    /// Empty: niri's default cursor.
    #[serde(default)]
    pub cursor_theme: String,
    pub cursor_size: u32,
}

impl Theme {
    /// The choices in use now.
    pub fn current(name: &str, c: &config::Config, l: &look::Look) -> Theme {
        Theme {
            name: name.to_string(),
            mode: c.mode,
            accent: c.accent,
            custom_accent: c.custom_accent.clone(),
            icons: c.icons,
            font: c.font.clone(),
            mono_font: c.mono_font.clone(),
            cursor_theme: l.cursor_theme.clone(),
            cursor_size: l.cursor_size,
        }
    }

    /// Tern's own look, always offered so there's a way back.
    pub fn tern_default() -> Theme {
        Theme::current(DEFAULT_NAME, &config::Config::default(), &look::Look::default())
    }

    /// The same choices, whatever the names.
    fn same_look(&self, o: &Theme) -> bool {
        Theme { name: String::new(), ..self.clone() } == Theme { name: String::new(), ..o.clone() }
    }

    fn accent_rgb(&self) -> u32 {
        self.accent.preset_rgb().or_else(|| config::parse_hex(&self.custom_accent)).unwrap_or(0xf0a64a)
    }

    /// "Light · Fluent icons · Inter", for the list.
    fn summary(&self) -> String {
        let mut parts = vec![self.mode.name().to_string(), format!("{} icons", self.icons.name())];
        if !self.font.is_empty() {
            parts.push(self.font.clone());
        }
        if !self.cursor_theme.is_empty() {
            parts.push(format!("{} cursor", self.cursor_theme));
        }
        parts.join(" · ")
    }
}

const DEFAULT_NAME: &str = "Tern default";

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default, rename = "theme")]
    themes: Vec<Theme>,
}

fn path() -> std::path::PathBuf {
    tern_common::config_dir().join("themes.toml")
}

fn load() -> Vec<Theme> {
    std::fs::read_to_string(path()).ok().and_then(|t| toml::from_str::<File>(&t).ok()).map(|f| f.themes).unwrap_or_default()
}

fn store(themes: &[Theme]) -> Result<(), String> {
    let body = toml::to_string_pretty(&File { themes: themes.to_vec() }).map_err(|e| e.to_string())?;
    let p = path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, format!("# Themes saved in Tern Settings, Theme page.\n{body}")).map_err(|e| e.to_string())
}

#[derive(Debug, Clone)]
pub enum Msg {
    Name(String),
    Save,
    /// Use the theme with this name (or Tern's default).
    Use(String),
    Delete(String),
}

pub struct Themes {
    list: Vec<Theme>,
    name: String,
    error: Option<String>,
}

fn m(msg: Msg) -> Message {
    Message::Themes(msg)
}

impl Themes {
    pub fn new() -> Themes {
        Themes { list: load(), name: String::new(), error: None }
    }

    /// Handle a message. Returns a theme to put in use, for the app to hand to the pages that
    /// own its settings.
    pub fn update(&mut self, msg: Msg, now: Theme) -> Option<Theme> {
        self.error = None;
        match msg {
            Msg::Name(t) => self.name = t,
            Msg::Save => {
                let name = self.name.trim().to_string();
                if name.is_empty() || name == DEFAULT_NAME {
                    return None;
                }
                let t = Theme { name: name.clone(), ..now };
                match self.list.iter_mut().find(|x| x.name == name) {
                    Some(x) => *x = t,
                    None => self.list.push(t),
                }
                self.save();
                self.name.clear();
            }
            Msg::Use(name) => {
                return if name == DEFAULT_NAME { Some(Theme::tern_default()) } else { self.list.iter().find(|t| t.name == name).cloned() };
            }
            Msg::Delete(name) => {
                self.list.retain(|t| t.name != name);
                self.save();
            }
        }
        None
    }

    fn save(&mut self) {
        if let Err(e) = store(&self.list) {
            self.error = Some(format!("Couldn't save {}: {e}", path().display()));
        }
    }

    pub fn view(&self, now: &Theme) -> El {
        let mut rows = column![];
        let all = std::iter::once(Theme::tern_default()).chain(self.list.iter().cloned());
        for (i, t) in all.enumerate() {
            if i > 0 {
                rows = rows.push(ui::divider());
            }
            rows = rows.push(theme_row(&t, t.same_look(now), t.name != DEFAULT_NAME));
        }
        let name_ok = !self.name.trim().is_empty() && self.name.trim() != DEFAULT_NAME;
        let replaces = self.list.iter().any(|t| t.name == self.name.trim());
        let save = ui::row_with(
            "Save the current theme",
            if replaces { "Replaces the saved theme of that name" } else { "Its mode, accent, icons, fonts and cursor, to come back to later" },
            row![
                text_input("A name, like Evening", &self.name)
                    .on_input(|t| m(Msg::Name(t)))
                    .on_submit_maybe(name_ok.then(|| m(Msg::Save)))
                    .size(ui::SIZE)
                    .width(180)
                    .padding([6, 8])
                    .style(ui::input_style(false)),
                ui::action(if replaces { "Replace" } else { "Save" }, name_ok.then(|| m(Msg::Save))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        let mut c = column![ui::section("SAVED THEMES"), ui::card(column![rows, ui::divider(), save])].spacing(12);
        if let Some(e) = &self.error {
            c = c.push(text(e.clone()).color(ui::error()));
        }
        c.into()
    }
}

/// A saved theme: a small picture of it, its name and what it's made of, and Use and Delete.
fn theme_row(t: &Theme, in_use: bool, deletable: bool) -> El {
    let p = t.mode.palette();
    let rgb = |v: u32| Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let (panel, surface, line, text_c, accent) = (rgb(p.panel), rgb(p.surface), rgb(p.line), rgb(p.text), rgb(t.accent_rgb()));
    let bar = |w: f32, c: Color| container(text("")).width(w).height(4).style(move |_| container::Style { background: Some(c.into()), border: Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() });
    let picture = container(
        container(column![bar(22.0, text_c), bar(14.0, accent)].spacing(4))
            .padding([6, 7])
            .style(move |_| container::Style { background: Some(surface.into()), border: Border { color: line, width: 1.0, radius: 4.0.into() }, ..Default::default() }),
    )
    .padding(5)
    .style(move |_| container::Style { background: Some(panel.into()), border: Border { color: line, width: 1.0, radius: 6.0.into() }, ..Default::default() });

    let words = column![text(t.name.clone()).color(ui::text_colour()), text(t.summary()).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::Fill);
    let mut r = row![picture, words].spacing(14).align_y(Alignment::Center).padding([10, 0]);
    if in_use {
        r = r.push(text("In use").size(ui::SIZE - 1.0).color(ui::accent()));
    } else {
        r = r.push(ui::action("Use", Some(m(Msg::Use(t.name.clone())))));
    }
    if deletable {
        r = r.push(
            button(text("Delete").size(ui::SIZE - 1.0).color(ui::dim()))
                .padding([7, 6])
                .on_press(m(Msg::Delete(t.name.clone())))
                .style(|_, st| button::Style { text_color: if matches!(st, button::Status::Hovered) { ui::error() } else { ui::dim() }, ..Default::default() }),
        );
    }
    r.into()
}

/// Tell apps whether Tern is light or dark: GNOME's colour scheme, which GTK, libadwaita and
/// the desktop portal pass on, and GTK 3's Adwaita theme when that's the one in use (a theme
/// someone chose themselves is left alone). Runs in the background; without gsettings it
/// does nothing.
pub fn tell_apps(mode: Mode) {
    std::thread::spawn(move || {
        let set = |key: &str, value: &str| {
            let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.interface", key, value]).status();
        };
        set("color-scheme", if mode.is_light() { "default" } else { "prefer-dark" });
        let gtk = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "gtk-theme"]).output();
        if let Ok(out) = gtk {
            let now = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
            if now == "Adwaita" || now == "Adwaita-dark" {
                set("gtk-theme", if mode.is_light() { "Adwaita" } else { "Adwaita-dark" });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_round_trip_through_the_file_format() {
        let mut t = Theme::tern_default();
        t.name = "Evening".into();
        t.mode = Mode::Light;
        t.icons = IconSet::Fluent;
        let body = toml::to_string_pretty(&File { themes: vec![t.clone()] }).unwrap();
        let back: File = toml::from_str(&body).unwrap();
        assert_eq!(back.themes, vec![t]);
    }

    #[test]
    fn same_look_ignores_the_name() {
        let a = Theme::tern_default();
        let b = Theme { name: "Mine".into(), ..a.clone() };
        assert!(a.same_look(&b));
        assert!(!a.same_look(&Theme { mode: Mode::Dim, ..b }));
    }
}
