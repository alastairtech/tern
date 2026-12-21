//! The Windows page: how niri draws windows in the Tern session (focus ring, border, shadow,
//! gaps, corners, animations, cursor). Saved in `~/.config/tern/niri.toml` and written to
//! `~/.config/tern/appearance.kdl`, which the Tern session's niri config includes after yours.
//! Until something is changed here, the page shows what your niri config already sets.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Length, Shadow as IcedShadow, Vector};
use serde::{Deserialize, Serialize};

use crate::Message;
use crate::niri::{self, Node};
use crate::ui::{self, El};

pub const EMPTY_KDL: &str = "// Written by Tern Settings (Windows page). Nothing is set here yet: your niri config decides.\n";

pub fn toml_path() -> std::path::PathBuf {
    niri::dir().join("niri.toml")
}
pub fn kdl_path() -> std::path::PathBuf {
    niri::dir().join("appearance.kdl")
}

/// appearance.kdl: the saved look (or nothing, leaving your niri config to decide), then the app rules.
pub fn appearance_kdl(look: Option<&Look>, rules: &[crate::rules::AppRule]) -> String {
    let mut out = look.map_or_else(|| EMPTY_KDL.to_string(), Look::to_kdl);
    out += &crate::rules::to_kdl(rules);
    out
}

/// A focus ring or border.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ring {
    pub on: bool,
    pub width: u32,
    pub active: String,
    pub inactive: String,
    pub urgent: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shadow {
    pub on: bool,
    pub softness: u32,
    pub spread: u32,
    pub offset_y: i32,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub focus_ring: Ring,
    pub border: Ring,
    pub shadow: Shadow,
    pub gaps: u32,
    pub corner_radius: u32,
    /// niri's center-focused-column: never, always or on-overflow.
    pub center_column: String,
    pub animations: bool,
    /// niri's animation slowdown, in percent (100 = normal).
    pub animation_length: u32,
    /// Empty: niri's default cursor theme.
    pub cursor_theme: String,
    pub cursor_size: u32,
}

// niri's own defaults
impl Default for Ring {
    fn default() -> Ring {
        Ring { on: true, width: 4, active: "#7fc8ff".into(), inactive: "#505050".into(), urgent: "#9b0000".into() }
    }
}
impl Default for Shadow {
    fn default() -> Shadow {
        Shadow { on: false, softness: 30, spread: 5, offset_y: 5, color: "#00000077".into() }
    }
}
impl Default for Look {
    fn default() -> Look {
        Look {
            focus_ring: Ring::default(),
            border: Ring { on: false, active: "#ffc87f".into(), ..Ring::default() },
            shadow: Shadow::default(),
            gaps: 16,
            corner_radius: 0,
            center_column: "never".into(),
            animations: true,
            animation_length: 100,
            cursor_theme: String::new(),
            cursor_size: 24,
        }
    }
}

fn num(n: &Node) -> Option<f64> {
    n.arg()?.parse::<f64>().ok()
}

fn colour_of(n: &Node) -> Option<String> {
    niri::parse_rgba(n.arg()?).map(niri::hex_rgba)
}

fn read_ring(r: &mut Ring, n: &Node) {
    for c in &n.children {
        match c.name.as_str() {
            "off" => r.on = false,
            "on" => r.on = true,
            "width" => r.width = num(c).map_or(r.width, |v| v.round().max(0.0) as u32),
            "active-color" => r.active = colour_of(c).unwrap_or(r.active.clone()),
            "inactive-color" => r.inactive = colour_of(c).unwrap_or(r.inactive.clone()),
            "urgent-color" => r.urgent = colour_of(c).unwrap_or(r.urgent.clone()),
            _ => {}
        }
    }
}

impl Look {
    /// Tern's own look, which a new install starts with (session/look.toml).
    pub fn tern() -> Look {
        toml::from_str(include_str!("../../../session/look.toml")).unwrap_or_default()
    }

    /// What the page saved, if anything has been changed on it.
    pub fn saved() -> Option<Look> {
        toml::from_str(&std::fs::read_to_string(toml_path()).ok()?).ok()
    }

    /// The saved choices, or else what the niri config sets now.
    pub fn load() -> (Look, bool) {
        match Look::saved() {
            Some(l) => (l, true),
            None => (Look::from_config(&niri::load_tree(&niri::root())), false),
        }
    }

    /// Read the values niri ends up with from a config's nodes, later ones winning.
    pub fn from_config(tree: &[Node]) -> Look {
        let mut l = Look::default();
        for n in tree {
            match n.name.as_str() {
                "layout" => {
                    for c in &n.children {
                        match c.name.as_str() {
                            "gaps" => l.gaps = num(c).map_or(l.gaps, |v| v.round().max(0.0) as u32),
                            "center-focused-column" => l.center_column = c.arg().unwrap_or("never").to_string(),
                            "focus-ring" => read_ring(&mut l.focus_ring, c),
                            "border" => read_ring(&mut l.border, c),
                            "shadow" => {
                                for s in &c.children {
                                    match s.name.as_str() {
                                        "on" => l.shadow.on = true,
                                        "off" => l.shadow.on = false,
                                        "softness" => l.shadow.softness = num(s).map_or(l.shadow.softness, |v| v.round().max(0.0) as u32),
                                        "spread" => l.shadow.spread = num(s).map_or(l.shadow.spread, |v| v.round().max(0.0) as u32),
                                        "offset" => l.shadow.offset_y = s.prop("y").and_then(|y| y.parse::<f64>().ok()).map_or(l.shadow.offset_y, |v| v.round() as i32),
                                        "color" => l.shadow.color = colour_of(s).unwrap_or(l.shadow.color.clone()),
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                // only rules for every window
                "window-rule" if !n.children.iter().any(|c| c.name == "match" || c.name == "exclude") => {
                    for c in &n.children {
                        if c.name == "geometry-corner-radius" {
                            l.corner_radius = num(c).map_or(l.corner_radius, |v| v.round().max(0.0) as u32);
                        }
                    }
                }
                "animations" => {
                    for c in &n.children {
                        match c.name.as_str() {
                            "off" => l.animations = false,
                            "on" => l.animations = true,
                            "slowdown" => l.animation_length = num(c).map_or(l.animation_length, |v| (v * 100.0).round().clamp(10.0, 1000.0) as u32),
                            _ => {}
                        }
                    }
                }
                "cursor" => {
                    for c in &n.children {
                        match c.name.as_str() {
                            "xcursor-theme" => l.cursor_theme = c.arg().unwrap_or_default().to_string(),
                            "xcursor-size" => l.cursor_size = num(c).map_or(l.cursor_size, |v| v.round().max(8.0) as u32),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        l
    }

    pub fn to_kdl(&self) -> String {
        let q = niri::quote;
        let ring = |name: &str, r: &Ring| {
            format!(
                "    {name} {{\n        {}\n        width {}\n        active-color {}\n        inactive-color {}\n        urgent-color {}\n    }}\n",
                if r.on { "on" } else { "off" },
                r.width,
                q(&r.active),
                q(&r.inactive),
                q(&r.urgent)
            )
        };
        let s = &self.shadow;
        let mut out = String::from(
            "// Written by Tern Settings (Windows page); changes made here are overwritten.\n// Loaded after your niri config, so these win. Reset on the Windows page to go back to it.\n\nlayout {\n",
        );
        out += &format!("    gaps {}\n    center-focused-column {}\n", self.gaps, q(&self.center_column));
        out += &ring("focus-ring", &self.focus_ring);
        out += &ring("border", &self.border);
        out += &format!(
            "    shadow {{\n        {}\n        softness {}\n        spread {}\n        offset x=0 y={}\n        color {}\n    }}\n}}\n\n",
            if s.on { "on" } else { "off" },
            s.softness,
            s.spread,
            s.offset_y,
            q(&s.color)
        );
        out += &format!("window-rule {{\n    geometry-corner-radius {}\n", self.corner_radius);
        if self.corner_radius > 0 {
            out += "    clip-to-geometry true\n";
        }
        out += "}\n\nanimations {\n";
        if self.animations {
            out += &format!("    slowdown {:.2}\n", self.animation_length as f64 / 100.0);
        } else {
            out += "    off\n";
        }
        out += "}\n\ncursor {\n";
        if !self.cursor_theme.is_empty() {
            out += &format!("    xcursor-theme {}\n", q(&self.cursor_theme));
        }
        out += &format!("    xcursor-size {}\n}}\n", self.cursor_size);
        out
    }
}

/// Run `tern cursors`, which downloads cursor themes into ~/.local/share/icons.
pub fn get_cursors() -> iced::Task<Message> {
    iced::Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                let installed = tern_common::home().join(".local/bin/tern");
                let tern = if installed.exists() { installed } else { "tern".into() };
                let out = std::process::Command::new(tern).arg("cursors").output().map_err(|e| e.to_string())?;
                let said = String::from_utf8_lossy(if out.status.success() { &out.stdout } else { &out.stderr }).trim().to_string();
                if out.status.success() { Ok(said) } else { Err(said) }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        |r| m(Msg::GotCursors(r)),
    )
}

/// Installed cursor themes (icon themes with a cursors folder).
fn cursor_themes() -> Vec<String> {
    let home = tern_common::home();
    let mut dirs = vec![home.join(".icons"), home.join(".local/share/icons")];
    dirs.extend(std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into()).split(':').map(|d| std::path::Path::new(d).join("icons")));
    let mut out: Vec<String> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter(|e| e.path().join("cursors").is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n != "default")
        .collect();
    out.sort_by_key(|n| n.to_lowercase());
    out.dedup();
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    RingActive,
    RingInactive,
    RingUrgent,
    BorderActive,
    BorderInactive,
    BorderUrgent,
    Shadow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Num {
    RingWidth,
    BorderWidth,
    Softness,
    Spread,
    OffsetY,
    Gaps,
    Radius,
    AnimLength,
    CursorSize,
}

#[derive(Debug, Clone)]
pub enum Msg {
    RingOn(bool),
    BorderOn(bool),
    ShadowOn(bool),
    Animations(bool),
    Center(&'static str),
    CursorTheme(String),
    /// A slider moved; saved on release.
    Num(Num, f32),
    Save,
    Hex(Field, String),
    /// Set a colour to UniBar's accent.
    Accent(Field),
    Reset,
    Rules(crate::rules::Msg),
    /// Download more cursor themes with `tern cursors` (started by the app, which runs it).
    GetCursors,
    GotCursors(Result<String, String>),
}

pub struct Windows {
    pub look: Look,
    /// Saved in niri.toml (false: shown from the niri config).
    managed: bool,
    hex: std::collections::BTreeMap<Field, String>,
    themes: Vec<String>,
    status: Option<Result<String, String>>,
    tern_session: bool,
    /// The Tern session's niri config reads appearance.kdl (it does after `tern update`).
    included: bool,
    pub rules: crate::rules::Rules,
    /// `tern cursors` is running (None), or what it said last.
    cursor_download: Option<Option<Result<String, String>>>,
}

fn m(msg: Msg) -> Message {
    Message::Look(msg)
}

const SYSTEM_CURSOR: &str = "Default";

impl Windows {
    pub fn new() -> Windows {
        let (look, managed) = Look::load();
        let mut w = Windows { look, managed, hex: Default::default(), themes: cursor_themes(), status: None, tern_session: niri::in_tern_session(), included: niri::includes_appearance(), rules: crate::rules::Rules::new(), cursor_download: None };
        w.sync_hex();
        w
    }

    fn sync_hex(&mut self) {
        for f in [Field::RingActive, Field::RingInactive, Field::RingUrgent, Field::BorderActive, Field::BorderInactive, Field::BorderUrgent, Field::Shadow] {
            let v = self.colour(f).clone();
            self.hex.insert(f, v);
        }
    }

    fn colour(&self, f: Field) -> &String {
        let l = &self.look;
        match f {
            Field::RingActive => &l.focus_ring.active,
            Field::RingInactive => &l.focus_ring.inactive,
            Field::RingUrgent => &l.focus_ring.urgent,
            Field::BorderActive => &l.border.active,
            Field::BorderInactive => &l.border.inactive,
            Field::BorderUrgent => &l.border.urgent,
            Field::Shadow => &l.shadow.color,
        }
    }

    fn colour_mut(&mut self, f: Field) -> &mut String {
        let l = &mut self.look;
        match f {
            Field::RingActive => &mut l.focus_ring.active,
            Field::RingInactive => &mut l.focus_ring.inactive,
            Field::RingUrgent => &mut l.focus_ring.urgent,
            Field::BorderActive => &mut l.border.active,
            Field::BorderInactive => &mut l.border.inactive,
            Field::BorderUrgent => &mut l.border.urgent,
            Field::Shadow => &mut l.shadow.color,
        }
    }

    fn save(&mut self) {
        let toml = match toml::to_string_pretty(&self.look) {
            Ok(t) => format!("# Tern Settings' Windows page. Written to appearance.kdl for niri.\n{t}"),
            Err(e) => {
                self.status = Some(Err(e.to_string()));
                return;
            }
        };
        let r = niri::commit(&[(kdl_path(), appearance_kdl(Some(&self.look), &self.rules.list)), (toml_path(), toml)]);
        match r {
            Ok(()) => {
                self.managed = true;
                self.status = Some(Ok(if self.tern_session { "Applied".into() } else { "Saved: it applies in the Tern session".into() }));
            }
            Err(e) => {
                // back to what is on disk
                let (look, managed) = Look::load();
                self.look = look;
                self.managed = managed;
                self.sync_hex();
                self.status = Some(Err(e));
            }
        }
    }

    /// Save the app rules, keeping the look as it is on disk.
    fn save_rules(&mut self) {
        let toml = match crate::rules::to_toml(&self.rules.list) {
            Ok(t) => t,
            Err(e) => {
                self.status = Some(Err(e));
                return;
            }
        };
        let look = if self.managed { Look::saved() } else { None };
        match niri::commit(&[(kdl_path(), appearance_kdl(look.as_ref(), &self.rules.list)), (crate::rules::toml_path(), toml)]) {
            Ok(()) => self.status = Some(Ok(if self.tern_session { "App rules applied: they take effect for windows opened from now on".into() } else { "App rules saved: they apply in the Tern session".into() })),
            Err(e) => {
                self.rules.reload();
                self.status = Some(Err(e));
            }
        }
    }

    pub fn update(&mut self, msg: Msg) {
        if let Msg::Rules(r) = msg {
            if self.rules.update(r) {
                self.save_rules();
            }
            return;
        }
        let l = &mut self.look;
        match msg {
            Msg::RingOn(b) => l.focus_ring.on = b,
            Msg::BorderOn(b) => l.border.on = b,
            Msg::ShadowOn(b) => l.shadow.on = b,
            Msg::Animations(b) => l.animations = b,
            Msg::Center(c) => l.center_column = c.into(),
            Msg::CursorTheme(t) => l.cursor_theme = if t == SYSTEM_CURSOR { String::new() } else { t },
            Msg::Num(n, v) => {
                let u = v.round().max(0.0) as u32;
                match n {
                    Num::RingWidth => l.focus_ring.width = u,
                    Num::BorderWidth => l.border.width = u,
                    Num::Softness => l.shadow.softness = u,
                    Num::Spread => l.shadow.spread = u,
                    Num::OffsetY => l.shadow.offset_y = v.round() as i32,
                    Num::Gaps => l.gaps = u,
                    Num::Radius => l.corner_radius = u,
                    Num::AnimLength => l.animation_length = (u / 5) * 5,
                    Num::CursorSize => l.cursor_size = u,
                }
                return;
            }
            Msg::Save => {}
            Msg::Rules(_) => return,
            Msg::GetCursors => {
                self.cursor_download = Some(None);
                return;
            }
            Msg::GotCursors(r) => {
                self.themes = cursor_themes();
                self.cursor_download = Some(Some(r));
                return;
            }
            Msg::Hex(f, t) => {
                self.hex.insert(f, t.clone());
                match niri::parse_rgba(&t) {
                    Some(v) => *self.colour_mut(f) = niri::hex_rgba(v),
                    None => return,
                }
            }
            Msg::Accent(f) => {
                let rgb = crate::config::Config::load().accent_rgb();
                let v = niri::hex_rgba([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]);
                *self.colour_mut(f) = v.clone();
                self.hex.insert(f, v);
            }
            Msg::Reset => {
                let _ = std::fs::remove_file(toml_path());
                let r = niri::commit(&[(kdl_path(), appearance_kdl(None, &self.rules.list))]);
                let (look, managed) = Look::load();
                self.look = look;
                self.managed = managed;
                self.sync_hex();
                self.status = Some(r.map(|_| "Back to your niri config".into()));
                return;
            }
        }
        self.save();
    }

    fn colour_row(&self, title: &str, hint: &str, f: Field) -> El {
        let typed = self.hex.get(&f).cloned().unwrap_or_default();
        let ok = niri::parse_rgba(&typed).is_some();
        let [r, g, b, a] = niri::parse_rgba(self.colour(f)).unwrap_or([0, 0, 0, 255]);
        let col = Color::from_rgba8(r, g, b, a as f32 / 255.0);
        let swatch = container(Space::new()).width(26).height(26).style(move |_| container::Style {
            background: Some(col.into()),
            border: Border { color: ui::line(), width: 1.0, radius: 6.0.into() },
            ..Default::default()
        });
        let accent = button(text("Accent").size(ui::SIZE - 2.0).color(ui::dim())).padding([4, 8]).on_press(m(Msg::Accent(f))).style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) { ui::surface2() } else { ui::panel() }.into()),
            border: Border { color: ui::line(), width: 1.0, radius: 6.0.into() },
            ..Default::default()
        });
        ui::row_with(
            title,
            if ok { hint } else { "Not a colour yet: use #rrggbb, or #rrggbbaa with transparency" },
            row![
                accent,
                swatch,
                text_input("#7fc8ff", &typed).on_input(move |t| m(Msg::Hex(f, t))).font(ui::mono()).size(ui::SIZE + 1.0).width(112).padding([6, 8]).style(ui::input_style(!ok)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
    }

    /// Two windows side by side, drawn with the current settings.
    fn preview(&self) -> El {
        let l = &self.look;
        let c = |s: &str| {
            let [r, g, b, a] = niri::parse_rgba(s).unwrap_or([0, 0, 0, 255]);
            Color::from_rgba8(r, g, b, a as f32 / 255.0)
        };
        let radius = l.corner_radius as f32;
        let shadow = if l.shadow.on {
            IcedShadow { color: c(&l.shadow.color), offset: Vector::new(0.0, l.shadow.offset_y as f32), blur_radius: l.shadow.softness as f32 }
        } else {
            IcedShadow::default()
        };
        let window = |focused: bool| -> El {
            let bar = container(row![
                container(Space::new()).width(Length::Fill).height(6).style(|_| container::Style {
                    background: Some(ui::line().into()),
                    border: Border { radius: 3.0.into(), ..Default::default() },
                    ..Default::default()
                }),
                Space::new().width(Length::FillPortion(1)),
            ])
            .padding(10);
            let border_w = if l.border.on { l.border.width as f32 } else { 0.0 };
            let border_c = c(if focused { &l.border.active } else { &l.border.inactive });
            let inner = container(column![bar].width(Length::Fill).height(Length::Fill)).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
                background: Some(ui::surface2().into()),
                border: Border { color: border_c, width: border_w, radius: radius.into() },
                ..Default::default()
            });
            let ring = focused && l.focus_ring.on;
            let ring_w = if ring { l.focus_ring.width as f32 } else { 0.0 };
            let ring_c = c(&l.focus_ring.active);
            container(inner)
                .padding(ring_w)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: ring.then(|| ring_c.into()),
                    border: Border { radius: (radius + ring_w).into(), ..Default::default() },
                    shadow,
                    ..Default::default()
                })
                .into()
        };
        let gap = l.gaps as f32;
        container(row![window(true), window(false)].spacing(gap).height(150))
            .padding(gap.max(12.0))
            .width(Length::Fill)
            .style(|_| container::Style { background: Some(ui::panel().into()), border: Border { color: ui::line(), width: 1.0, radius: 10.0.into() }, ..Default::default() })
            .into()
    }

    /// Put a saved theme's cursor in use.
    pub fn use_cursor(&mut self, theme: &str, size: u32) {
        self.look.cursor_theme = theme.to_string();
        self.look.cursor_size = size;
        self.save();
    }

    /// The cursor's theme and size, for the Theme page.
    pub fn view_cursor(&self) -> El {
        let l = &self.look;
        let slider = |title: &str, v: u32, r: std::ops::RangeInclusive<f32>, unit: &str, n: Num| ui::slider_row(title, v, r, unit, move |x| m(Msg::Num(n, x)), m(Msg::Save));
        let themes: Vec<String> = std::iter::once(SYSTEM_CURSOR.to_string()).chain(self.themes.iter().cloned()).collect();
        let cursor = ui::card(column![
            ui::row_with(
                "Cursor theme",
                "Also passed on to apps started from niri",
                ui::pick(themes, Some(if l.cursor_theme.is_empty() { SYSTEM_CURSOR.to_string() } else { l.cursor_theme.clone() }), |t| m(Msg::CursorTheme(t)), 220.0, ui::font()),
            ),
            ui::divider(),
            slider("Cursor size", l.cursor_size, 16.0..=64.0, " px", Num::CursorSize),
            ui::divider(),
            ui::row_with(
                "More cursor themes",
                match &self.cursor_download {
                    Some(None) => "Downloading…",
                    Some(Some(Ok(_))) => "Downloaded: they're in the list above",
                    Some(Some(Err(_))) => "Some didn't download: try again later",
                    None => "Bibata, phinger, Catppuccin, Nordzy and more, from their makers on GitHub",
                },
                ui::action("Download", (!matches!(self.cursor_download, Some(None))).then(|| m(Msg::GetCursors))),
            ),
        ]);

        let mut c = column![ui::section("CURSOR"), cursor].spacing(12);
        if let Some(Err(e)) = &self.status {
            c = c.push(text(e.clone()).color(ui::error()));
        }
        c.into()
    }

    pub fn view(&self) -> El {
        let l = &self.look;
        let slider = |title: &str, v: u32, r: std::ops::RangeInclusive<f32>, unit: &str, n: Num| ui::slider_row(title, v, r, unit, move |x| m(Msg::Num(n, x)), m(Msg::Save));

        let mut ring = column![ui::toggle_row("Focus ring", "A coloured outline around the focused window", l.focus_ring.on, |b| m(Msg::RingOn(b)))];
        if l.focus_ring.on {
            ring = ring
                .push(ui::divider())
                .push(slider("Width", l.focus_ring.width, 1.0..=16.0, " px", Num::RingWidth))
                .push(ui::divider())
                .push(self.colour_row("Focused window", "The ring's colour", Field::RingActive))
                .push(ui::divider())
                .push(self.colour_row("Other monitors", "The focused window of a monitor you're not on", Field::RingInactive))
                .push(ui::divider())
                .push(self.colour_row("Needs attention", "A window asking for you", Field::RingUrgent));
        }

        let mut border = column![ui::toggle_row("Border", "An outline around every window, focused or not", l.border.on, |b| m(Msg::BorderOn(b)))];
        if l.border.on {
            border = border
                .push(ui::divider())
                .push(slider("Width", l.border.width, 1.0..=16.0, " px", Num::BorderWidth))
                .push(ui::divider())
                .push(self.colour_row("Focused window", "Border of the window you're using", Field::BorderActive))
                .push(ui::divider())
                .push(self.colour_row("Other windows", "Border of every other window", Field::BorderInactive))
                .push(ui::divider())
                .push(self.colour_row("Needs attention", "A window asking for you", Field::BorderUrgent));
        }

        let mut shadow = column![ui::toggle_row("Shadow", "A soft shadow behind windows", l.shadow.on, |b| m(Msg::ShadowOn(b)))];
        if l.shadow.on {
            shadow = shadow
                .push(ui::divider())
                .push(slider("Softness", l.shadow.softness, 0.0..=80.0, " px", Num::Softness))
                .push(ui::divider())
                .push(slider("Spread", l.shadow.spread, 0.0..=40.0, " px", Num::Spread))
                .push(ui::divider())
                .push(ui::slider_row(
                    "Drop",
                    l.shadow.offset_y.max(0) as u32,
                    0.0..=30.0,
                    " px",
                    |x| m(Msg::Num(Num::OffsetY, x)),
                    m(Msg::Save),
                ))
                .push(ui::divider())
                .push(self.colour_row("Colour", "Usually black with some transparency, like #00000070", Field::Shadow));
        }

        let layout = ui::card(column![
            slider("Gaps", l.gaps, 0.0..=48.0, " px", Num::Gaps),
            ui::divider(),
            slider("Rounded corners", l.corner_radius, 0.0..=24.0, " px", Num::Radius),
            ui::divider(),
            ui::choice(
                "Centre focused column",
                "Scroll the focused column to the middle of the screen",
                vec![
                    ("Never", l.center_column == "never", m(Msg::Center("never"))),
                    ("If it doesn't fit", l.center_column == "on-overflow", m(Msg::Center("on-overflow"))),
                    ("Always", l.center_column == "always", m(Msg::Center("always"))),
                ]
            ),
        ]);

        let mut motion = column![ui::toggle_row("Animations", "Windows and workspaces slide and fade", l.animations, |b| m(Msg::Animations(b)))];
        if l.animations {
            motion = motion.push(ui::divider()).push(slider("Animation length", l.animation_length, 25.0..=300.0, " %", Num::AnimLength));
        }

        let mut body = column![].spacing(12);
        if !self.included {
            body = body.push(text("Run tern update once so the Tern session reads these settings; until then they're saved but not used.").color(ui::error()));
        } else if !self.tern_session {
            body = body.push(
                text("You're not in the Tern session: these settings are saved for it, and this session's niri isn't changed.").size(ui::SIZE - 1.0).color(ui::dim()),
            );
        }
        body = body
            .push(self.preview())
            .push(ui::section("FOCUS RING"))
            .push(ui::card(ring))
            .push(ui::section("BORDER"))
            .push(ui::card(border))
            .push(ui::section("SHADOW"))
            .push(ui::card(shadow))
            .push(ui::section("LAYOUT"))
            .push(layout)
            .push(ui::section("ANIMATIONS"))
            .push(ui::card(motion))
            .push(ui::section("APP RULES"))
            .push(self.rules.view());
        match &self.status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        let where_ = if self.managed {
            format!("Saved in {}, applied through {}", toml_path().display(), kdl_path().display())
        } else {
            "Showing what your niri config sets. Changing anything saves all of these for the Tern session.".to_string()
        };
        body.push(
            row![
                text(where_).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                ui::action("Use my niri config", self.managed.then(|| m(Msg::Reset))),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([8, 0]),
        )
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terns_own_look_reads() {
        // unwrap_or_default would hide a mistake in session/look.toml
        let l: Look = toml::from_str(include_str!("../../../session/look.toml")).unwrap();
        assert_eq!(l, Look::tern());
        assert_ne!(l, Look::default());
    }

    #[test]
    fn later_files_win() {
        let tree = niri::parse(
            "layout {\n gaps 8\n border { off; width 4; active-color \"#707070\"; }\n}\nlayout {\n gaps 4\n border { width 2; }\n focus-ring { active-color \"#8bd0ef\"; }\n}\nwindow-rule { geometry-corner-radius 12; }\nwindow-rule { match app-id=\"x\"; geometry-corner-radius 0; }\nanimations { slowdown 1.5; }\n",
        );
        let l = Look::from_config(&tree);
        assert_eq!(l.gaps, 4);
        assert!(!l.border.on);
        assert_eq!(l.border.width, 2);
        assert_eq!(l.border.active, "#707070");
        assert_eq!(l.focus_ring.active, "#8bd0ef");
        assert_eq!(l.corner_radius, 12);
        assert_eq!(l.animation_length, 150);
    }

    #[test]
    fn writes_what_it_reads() {
        let l = Look { gaps: 6, corner_radius: 10, cursor_theme: "Adwaita".into(), ..Look::default() };
        let back = Look::from_config(&niri::parse(&l.to_kdl()));
        assert_eq!(back, l);
    }
}
