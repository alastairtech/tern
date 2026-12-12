//! The Displays page: arrange displays by dragging them, and set each one's resolution, refresh
//! rate, scale, rotation and variable refresh rate, or turn it off.
//!
//! Settings are written to `~/.config/tern/displays.kdl`, included first in the Tern session's
//! niri config (niri uses the first output section matching a display, so these win over
//! DankMaterialShell's outputs.kdl further down). Applying asks you to keep the change, and
//! puts the old settings back by itself after 15 seconds, in case the screen can't be read.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::{Space, column, container, mouse_area, row, stack, text};
use iced::{Alignment, Border, Color, Length, Padding, Point, Task};

use crate::Message;
use crate::niri;
use crate::ui::{self, El};

const AREA_W: f32 = 560.0;
const AREA_H: f32 = 230.0;
const AREA_PAD: f32 = 20.0;
const KEEP_FOR: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    /// Millihertz.
    pub mhz: u32,
    pub preferred: bool,
}

impl Mode {
    /// niri's spelling: `1920x1080@60.020`.
    fn kdl(&self) -> String {
        format!("{}x{}@{:.3}", self.w, self.h, self.mhz as f64 / 1000.0)
    }

    fn parse(s: &str) -> Option<Mode> {
        let (size, hz) = s.split_once('@').map_or((s, None), |(a, b)| (a, Some(b)));
        let (w, h) = size.split_once('x')?;
        Some(Mode { w: w.trim().parse().ok()?, h: h.trim().parse().ok()?, mhz: hz.and_then(|z| z.parse::<f64>().ok()).map_or(0, |z| (z * 1000.0).round() as u32), preferred: false })
    }
}

/// A resolution in the pick list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Res(u32, u32, bool);

impl std::fmt::Display for Res {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let g = gcd(self.0, self.1).max(1);
        let (a, b) = (self.0 / g, self.1 / g);
        let ratio = match (a, b) {
            (8, 5) => "16:10".to_string(),
            (64, 27) | (43, 18) | (12, 5) => "21:9".to_string(),
            _ if a <= 32 => format!("{a}:{b}"),
            _ => String::new(),
        };
        write!(f, "{} × {}", self.0, self.1)?;
        if !ratio.is_empty() {
            write!(f, "  ({ratio})")?;
        }
        if self.2 {
            f.write_str("  · recommended")?;
        }
        Ok(())
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// A refresh rate in the pick list (millihertz).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hz(u32);

impl std::fmt::Display for Hz {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hz = self.0 as f64 / 1000.0;
        if (hz - hz.round()).abs() < 0.01 { write!(f, "{:.0} Hz", hz) } else { write!(f, "{:.2} Hz", hz) }
    }
}

/// Rotation, as niri writes it in its config.
pub const ROTATIONS: [(&str, &str); 4] = [("normal", "None"), ("90", "90°"), ("180", "180°"), ("270", "270°")];

#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// The connector: `eDP-1`, `DP-2`.
    pub name: String,
    /// "LG Display 0x0665".
    pub label: String,
    pub connected: bool,
    pub enabled: bool,
    pub modes: Vec<Mode>,
    pub mode: Option<Mode>,
    pub scale: f64,
    /// niri's config spelling: normal, 90, flipped-90…
    pub transform: String,
    pub x: i32,
    pub y: i32,
    pub vrr: bool,
    pub vrr_supported: bool,
}

impl Display {
    fn builtin(&self) -> bool {
        let n = self.name.to_lowercase();
        n.starts_with("edp") || n.starts_with("lvds") || n.starts_with("dsi")
    }

    fn rotated(&self) -> bool {
        self.transform.ends_with("90") || self.transform.ends_with("270")
    }

    /// Its size on the desktop, in logical pixels.
    fn logical(&self) -> (f64, f64) {
        let m = self.mode.or_else(|| self.modes.iter().find(|m| m.preferred).copied()).or_else(|| self.modes.first().copied());
        let (w, h) = m.map_or((1920.0, 1080.0), |m| (m.w as f64, m.h as f64));
        let s = self.scale.max(0.25);
        if self.rotated() { (h / s, w / s) } else { (w / s, h / s) }
    }

    fn flipped(&self) -> bool {
        self.transform.starts_with("flipped")
    }

    fn rotation(&self) -> &str {
        match self.transform.trim_start_matches("flipped").trim_start_matches('-') {
            "" => "normal",
            r => ROTATIONS.iter().find(|(k, _)| *k == r).map_or("normal", |(k, _)| k),
        }
    }

    fn set_transform(&mut self, rotation: &str, flipped: bool) {
        self.transform = match (rotation, flipped) {
            ("normal", false) => "normal".into(),
            ("normal", true) => "flipped".into(),
            (r, false) => r.into(),
            (r, true) => format!("flipped-{r}"),
        };
    }

    fn kdl(&self) -> String {
        let mut out = format!("output {} {{\n", niri::quote(&self.name));
        if !self.label.is_empty() {
            out += &format!("    // {}\n", self.label.replace('\n', " "));
        }
        if !self.enabled {
            out += "    off\n";
        }
        if let Some(m) = self.mode {
            out += &format!("    mode {}\n", niri::quote(&m.kdl()));
        }
        out += &format!("    scale {}\n", trim_float(self.scale));
        out += &format!("    transform {}\n", niri::quote(&self.transform));
        out += &format!("    position x={} y={}\n", self.x, self.y);
        if self.vrr {
            out += "    variable-refresh-rate\n";
        }
        out + "}\n"
    }
}

fn trim_float(f: f64) -> String {
    let s = format!("{f:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// niri's JSON transform names ("Normal", "90", "Flipped90") in its config spelling.
fn transform_from_ipc(s: &str) -> String {
    match s {
        "Normal" => "normal".into(),
        "Flipped" => "flipped".into(),
        s if s.starts_with("Flipped") => format!("flipped-{}", &s[7..]),
        s => s.to_lowercase(),
    }
}

pub fn path() -> PathBuf {
    niri::dir().join("displays.kdl")
}

/// The displays connected now, as niri runs them.
/// The monitors that are on: connector, a short name ("Built-in", "LG Ultra HD") and area.
pub fn monitors() -> Vec<(String, String, f32)> {
    let Ok(out) = std::process::Command::new("niri").args(["msg", "-j", "outputs"]).output() else { return vec![] };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else { return vec![] };
    let mut list: Vec<(String, String, f32, i64, i64)> = v
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter_map(|d| {
            let name = d["name"].as_str()?.to_string();
            let l = d["logical"].as_object()?;
            let (w, h) = (l.get("width")?.as_f64()?, l.get("height")?.as_f64()?);
            let model = d["model"].as_str().unwrap_or("").trim();
            let make = d["make"].as_str().unwrap_or("").trim();
            let n = name.to_lowercase();
            // the model alone, unless it's only a code ("0x0665")
            let label = if n.starts_with("edp") || n.starts_with("lvds") || n.starts_with("dsi") {
                "Built-in".to_string()
            } else if !model.is_empty() && !model.starts_with("0x") && model != "Unknown" {
                model.to_string()
            } else if !make.is_empty() && make != "Unknown" {
                make.to_string()
            } else {
                name.clone()
            };
            let (x, y) = (l.get("x").and_then(|x| x.as_i64()).unwrap_or(0), l.get("y").and_then(|y| y.as_i64()).unwrap_or(0));
            Some((name, label, (w * h) as f32, x, y))
        })
        .collect();
    list.sort_by_key(|m| (m.3, m.4));
    list.into_iter().map(|(n, l, a, _, _)| (n, l, a)).collect()
}

fn connected() -> Result<Vec<Display>, String> {
    let out = std::process::Command::new("niri").args(["msg", "-j", "outputs"]).output().map_err(|e| format!("niri: {e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "niri didn't list the displays (is this the Tern session?)".to_string())?;
    let mut list: Vec<Display> = v
        .as_object()
        .map(|o| {
            o.values()
                .filter_map(|d| {
                    let modes: Vec<Mode> = d["modes"]
                        .as_array()?
                        .iter()
                        .filter_map(|m| Some(Mode { w: m["width"].as_u64()? as u32, h: m["height"].as_u64()? as u32, mhz: m["refresh_rate"].as_u64()? as u32, preferred: m["is_preferred"].as_bool().unwrap_or(false) }))
                        .collect();
                    let mode = d["current_mode"].as_u64().and_then(|i| modes.get(i as usize).copied());
                    let l = &d["logical"];
                    let make = d["make"].as_str().unwrap_or("");
                    let model = d["model"].as_str().unwrap_or("");
                    Some(Display {
                        name: d["name"].as_str()?.to_string(),
                        label: format!("{make} {model}").trim().to_string(),
                        connected: true,
                        enabled: !l.is_null(),
                        modes,
                        mode,
                        scale: l["scale"].as_f64().unwrap_or(1.0),
                        transform: l["transform"].as_str().map_or("normal".into(), transform_from_ipc),
                        x: l["x"].as_i64().unwrap_or(0) as i32,
                        y: l["y"].as_i64().unwrap_or(0) as i32,
                        vrr: d["vrr_enabled"].as_bool().unwrap_or(false),
                        vrr_supported: d["vrr_supported"].as_bool().unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by_key(|d| (!d.builtin(), d.name.clone()));
    Ok(list)
}

/// Displays the Displays page saved that aren't connected now (kept for when they are).
fn remembered(connected: &[Display]) -> Vec<Display> {
    niri::load_tree(&path())
        .into_iter()
        .filter(|n| n.name == "output")
        .filter_map(|n| {
            let name = n.arg()?.to_string();
            if connected.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
                return None;
            }
            let child = |k: &str| n.children.iter().find(|c| c.name == k);
            Some(Display {
                label: String::new(),
                connected: false,
                enabled: child("off").is_none(),
                modes: vec![],
                mode: child("mode").and_then(|c| c.arg()).and_then(Mode::parse),
                scale: child("scale").and_then(|c| c.arg()?.parse().ok()).unwrap_or(1.0),
                transform: child("transform").and_then(|c| c.arg()).unwrap_or("normal").to_string(),
                x: child("position").and_then(|c| c.prop("x")?.parse().ok()).unwrap_or(0),
                y: child("position").and_then(|c| c.prop("y")?.parse().ok()).unwrap_or(0),
                vrr: child("variable-refresh-rate").is_some(),
                vrr_supported: false,
                name,
            })
        })
        .collect()
}

/// Make sure the Tern session's niri config includes displays.kdl, first.
fn ensure_included() -> Result<(), String> {
    let main = niri::dir().join("niri.kdl");
    let Ok(text) = std::fs::read_to_string(&main) else { return Ok(()) };
    if text.contains("\"displays.kdl\"") {
        return Ok(());
    }
    // after the leading comments
    let at = text.lines().take_while(|l| l.trim().is_empty() || l.trim_start().starts_with("//")).map(|l| l.len() + 1).sum::<usize>().min(text.len());
    let new = format!("{}include optional=true \"displays.kdl\"\n\n{}", &text[..at], &text[at..]);
    std::fs::write(&main, new).map_err(|e| format!("Couldn't add displays.kdl to {}: {e}", main.display()))
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Result<Vec<Display>, String>),
    Select(usize),
    Grab(usize),
    Pointer(Point),
    Drop,
    Enabled(bool),
    Resolution(Res),
    Refresh(Hz),
    /// The scale slider (percent); saved to the pending settings on release.
    Scale(f32),
    ScaleChip(u32),
    Rotation(&'static str),
    Flip(bool),
    Vrr(bool),
    Forget(String),
    Apply,
    Keep,
    Revert,
    Discard,
    Tick,
}

fn m(msg: Msg) -> Message {
    Message::Displays(msg)
}

struct Drag {
    i: usize,
    from: Point,
    start: (i32, i32),
    geo: Geo,
    moved: bool,
}

/// Where the layout drawing puts logical pixels: screen = (logical - min) * k + offset.
#[derive(Debug, Clone, Copy)]
struct Geo {
    k: f32,
    min: (f64, f64),
    off: (f32, f32),
}

fn geometry(ds: &[Display]) -> Geo {
    let on: Vec<&Display> = ds.iter().filter(|d| d.enabled && d.connected).collect();
    if on.is_empty() {
        return Geo { k: 0.1, min: (0.0, 0.0), off: (AREA_PAD, AREA_PAD) };
    }
    let min_x = on.iter().map(|d| d.x as f64).fold(f64::MAX, f64::min);
    let min_y = on.iter().map(|d| d.y as f64).fold(f64::MAX, f64::min);
    let max_x = on.iter().map(|d| d.x as f64 + d.logical().0).fold(f64::MIN, f64::max);
    let max_y = on.iter().map(|d| d.y as f64 + d.logical().1).fold(f64::MIN, f64::max);
    let (bw, bh) = ((max_x - min_x).max(1.0), (max_y - min_y).max(1.0));
    let k = (((AREA_W - 2.0 * AREA_PAD) as f64 / bw).min((AREA_H - 2.0 * AREA_PAD) as f64 / bh)) as f32;
    let off = ((AREA_W - bw as f32 * k) / 2.0, (AREA_H - bh as f32 * k) / 2.0);
    Geo { k, min: (min_x, min_y), off }
}

/// Put display `i` against the nearest edge of another (touching, not overlapping), lining its
/// top or left up with the other's when close; then start the layout at 0,0.
fn snap(ds: &mut [Display], i: usize) {
    let (w, h) = ds[i].logical();
    let (px, py) = (ds[i].x as f64, ds[i].y as f64);
    let mut best: Option<(f64, f64, f64)> = None;
    for (j, o) in ds.iter().enumerate() {
        if j == i || !o.enabled || !o.connected {
            continue;
        }
        let (ow, oh) = o.logical();
        let (ox, oy) = (o.x as f64, o.y as f64);
        let near = |v: f64, target: f64| if (v - target).abs() < 0.08 * ow.max(oh) { target } else { v };
        // keep some overlap along the shared edge
        let clamp_y = |y: f64| near(near(y.clamp(oy - h + 1.0, oy + oh - 1.0), oy), oy + oh - h);
        let clamp_x = |x: f64| near(near(x.clamp(ox - w + 1.0, ox + ow - 1.0), ox), ox + ow - w);
        for (cx, cy) in [(ox + ow, clamp_y(py)), (ox - w, clamp_y(py)), (clamp_x(px), oy + oh), (clamp_x(px), oy - h)] {
            let d = (cx - px).hypot(cy - py);
            if best.is_none_or(|b| d < b.2) {
                best = Some((cx, cy, d));
            }
        }
    }
    if let Some((x, y, _)) = best {
        ds[i].x = x.round() as i32;
        ds[i].y = y.round() as i32;
    }
    normalise(ds);
}

fn normalise(ds: &mut [Display]) {
    let on = ds.iter().filter(|d| d.enabled && d.connected);
    let (mx, my) = on.fold((i32::MAX, i32::MAX), |(a, b), d| (a.min(d.x), b.min(d.y)));
    if mx == i32::MAX {
        return;
    }
    for d in ds.iter_mut().filter(|d| d.connected) {
        d.x -= mx;
        d.y -= my;
    }
}

pub struct Displays {
    /// As niri runs them (to tell what changed).
    live: Vec<Display>,
    /// What the page shows and you change: connected first, then remembered.
    edit: Vec<Display>,
    selected: usize,
    drag: Option<Drag>,
    pointer: Point,
    /// After applying: when it reverts by itself, and displays.kdl as it was (None: there wasn't one).
    confirm: Option<(Instant, Option<String>)>,
    status: Option<Result<String, String>>,
    loaded: bool,
}

fn load() -> Task<Message> {
    Task::perform(async { tokio::task::spawn_blocking(connected).await.unwrap_or_else(|e| Err(e.to_string())) }, |r| m(Msg::Loaded(r)))
}

fn load_later() -> Task<Message> {
    Task::perform(
        async {
            tokio::time::sleep(Duration::from_millis(700)).await;
            tokio::task::spawn_blocking(connected).await.unwrap_or_else(|e| Err(e.to_string()))
        },
        |r| m(Msg::Loaded(r)),
    )
}

impl Displays {
    pub fn new() -> (Displays, Task<Message>) {
        (Displays { live: vec![], edit: vec![], selected: 0, drag: None, pointer: Point::ORIGIN, confirm: None, status: None, loaded: false }, load())
    }

    /// Read the displays again (when the page is opened).
    pub fn refresh(&mut self) -> Task<Message> {
        if self.confirm.is_some() || self.changed() {
            return Task::none();
        }
        load()
    }

    /// Asking whether to keep new settings (tick every second for the countdown).
    pub fn confirming(&self) -> bool {
        self.confirm.is_some()
    }

    fn changed(&self) -> bool {
        self.loaded && self.edit.iter().filter(|d| d.connected).cloned().collect::<Vec<_>>() != self.live
    }

    fn write(&self) -> String {
        let mut out = String::from("// Tern Settings' Displays page. Included first in the Tern session's niri config, so these\n// win over output sections further down. Edits here are overwritten.\n\n");
        for d in &self.edit {
            out += &d.kdl();
            out += "\n";
        }
        out
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Loaded(Ok(list)) => {
                self.live = list.clone();
                let mut edit = list;
                edit.extend(remembered(&edit));
                self.edit = edit;
                self.loaded = true;
                if self.selected >= self.edit.len() {
                    self.selected = 0;
                }
            }
            Msg::Loaded(Err(e)) => self.status = Some(Err(e)),
            Msg::Select(i) => self.selected = i,
            Msg::Grab(i) => {
                if let Some(d) = self.edit.get(i) {
                    self.drag = Some(Drag { i, from: self.pointer, start: (d.x, d.y), geo: geometry(&self.edit), moved: false });
                    self.selected = i;
                }
            }
            Msg::Pointer(p) => {
                self.pointer = p;
                if let Some(d) = &mut self.drag {
                    let (dx, dy) = (p.x - d.from.x, p.y - d.from.y);
                    d.moved |= dx.abs() + dy.abs() > 4.0;
                    if d.moved {
                        let (k, (sx, sy), i) = (d.geo.k, d.start, d.i);
                        self.edit[i].x = sx + (dx / k).round() as i32;
                        self.edit[i].y = sy + (dy / k).round() as i32;
                    }
                }
            }
            Msg::Drop => {
                if let Some(d) = self.drag.take() {
                    if d.moved {
                        snap(&mut self.edit, d.i);
                    }
                }
            }
            Msg::Enabled(b) => {
                let others_on = self.edit.iter().enumerate().any(|(i, d)| i != self.selected && d.enabled && d.connected);
                if b || others_on {
                    if let Some(d) = self.edit.get_mut(self.selected) {
                        d.enabled = b;
                    }
                    if b {
                        snap(&mut self.edit, self.selected);
                    }
                } else {
                    self.status = Some(Err("One display has to stay on".into()));
                }
            }
            Msg::Resolution(Res(w, h, _)) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    // the fastest refresh at that size
                    d.mode = d.modes.iter().filter(|m| m.w == w && m.h == h).max_by_key(|m| m.mhz).copied();
                    snap(&mut self.edit, self.selected);
                }
            }
            Msg::Refresh(Hz(mhz)) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    if let Some(cur) = d.mode {
                        d.mode = d.modes.iter().find(|m| m.w == cur.w && m.h == cur.h && m.mhz == mhz).copied();
                    }
                }
            }
            Msg::Scale(v) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    d.scale = ((v / 5.0).round() * 5.0).clamp(50.0, 300.0) as f64 / 100.0;
                }
            }
            Msg::ScaleChip(p) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    d.scale = p as f64 / 100.0;
                }
                snap(&mut self.edit, self.selected);
            }
            Msg::Rotation(r) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    let f = d.flipped();
                    d.set_transform(r, f);
                }
                snap(&mut self.edit, self.selected);
            }
            Msg::Flip(f) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    let r = d.rotation().to_string();
                    d.set_transform(&r, f);
                }
            }
            Msg::Vrr(b) => {
                if let Some(d) = self.edit.get_mut(self.selected) {
                    d.vrr = b;
                }
            }
            Msg::Forget(name) => {
                self.edit.retain(|d| d.connected || d.name != name);
                self.selected = self.selected.min(self.edit.len().saturating_sub(1));
                // nothing on screen changes: save straight away
                let r = niri::commit(&[(path(), self.write())]);
                self.status = Some(r.map(|()| format!("Forgot {name}")));
            }
            Msg::Apply => {
                if let Err(e) = ensure_included() {
                    self.status = Some(Err(e));
                    return Task::none();
                }
                let old = std::fs::read_to_string(path()).ok();
                match niri::commit(&[(path(), self.write())]) {
                    Ok(()) => {
                        self.confirm = Some((Instant::now() + KEEP_FOR, old));
                        self.status = None;
                        return load_later();
                    }
                    Err(e) => self.status = Some(Err(e)),
                }
            }
            Msg::Keep => {
                self.confirm = None;
                self.status = Some(Ok("Display settings saved".into()));
            }
            Msg::Revert => return self.revert("Put the previous display settings back"),
            Msg::Tick => {
                if self.confirm.as_ref().is_some_and(|(at, _)| Instant::now() >= *at) {
                    return self.revert("Nobody pressed Keep, so the previous display settings are back");
                }
            }
            Msg::Discard => {
                self.edit = self.live.clone();
                self.edit.extend(remembered(&self.live));
                self.status = None;
            }
        }
        Task::none()
    }

    fn revert(&mut self, why: &str) -> Task<Message> {
        let Some((_, old)) = self.confirm.take() else { return Task::none() };
        let r = match old {
            Some(text) => niri::commit(&[(path(), text)]),
            None => {
                // there was no file: an empty one has the same effect, and niri reloads it
                niri::commit(&[(path(), String::new())])
            }
        };
        self.status = Some(r.map(|()| why.to_string()));
        load_later()
    }

    fn layout(&self) -> El {
        let geo = self.drag.as_ref().map_or_else(|| geometry(&self.edit), |d| d.geo);
        let mut layers = stack![container(Space::new()).width(AREA_W).height(AREA_H)];
        for (i, d) in self.edit.iter().enumerate() {
            if !d.connected || !d.enabled {
                continue;
            }
            let (w, h) = d.logical();
            let x = geo.off.0 + ((d.x as f64 - geo.min.0) as f32) * geo.k;
            let y = geo.off.1 + ((d.y as f64 - geo.min.1) as f32) * geo.k;
            let (pw, ph) = ((w as f32 * geo.k).max(24.0), (h as f32 * geo.k).max(18.0));
            let chosen = i == self.selected;
            let lifted = self.drag.as_ref().is_some_and(|g| g.i == i && g.moved);
            let size = d.mode.map(|m| format!("{}×{}", m.w, m.h)).unwrap_or_default();
            let face = container(column![text(d.name.clone()).color(if chosen { ui::text_colour() } else { ui::dim() }), text(size).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).align_x(Alignment::Center))
                .center_x(pw)
                .center_y(ph)
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(if chosen { Color { a: if lifted { 0.32 } else { 0.2 }, ..ui::accent() } } else { ui::surface2() }.into()),
                    border: Border { color: if chosen { ui::accent() } else { ui::line() }, width: if chosen { 2.0 } else { 1.0 }, radius: 6.0.into() },
                    ..Default::default()
                });
            let face = mouse_area(face).on_press(m(Msg::Grab(i))).interaction(if lifted { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Grab });
            layers = layers.push(container(face).padding(Padding { left: x.max(0.0), top: y.max(0.0), ..Default::default() }));
        }
        let area = container(layers).style(|_| container::Style {
            background: Some(ui::panel().into()),
            border: Border { color: ui::line(), width: 1.0, radius: 10.0.into() },
            ..Default::default()
        });
        let area = mouse_area(area).on_move(|p| m(Msg::Pointer(p))).on_release(m(Msg::Drop)).on_exit(m(Msg::Drop));
        column![container(area).center_x(Length::Fill), text("Drag a display to move it; it lines up against the others when you let go.").size(ui::SIZE - 2.0).color(ui::dim())]
            .spacing(6)
            .align_x(Alignment::Center)
            .into()
    }

    fn settings(&self, d: &Display) -> El {
        let mut c = column![row![
            column![
                text(d.name.clone()).size(ui::SIZE + 3.0).color(ui::text_colour()),
                text(format!("{}{}", if d.label.is_empty() { String::new() } else { d.label.clone() }, if d.builtin() { "  · built in" } else { "" })).size(ui::SIZE - 1.0).color(ui::dim()),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .padding([12, 0])];
        c = c.push(ui::divider()).push(ui::toggle_row("Use this display", "Off: nothing shows on it", d.enabled, |b| m(Msg::Enabled(b))));
        if !d.enabled {
            return ui::card(c);
        }
        // resolutions, biggest first
        let mut sizes: Vec<Res> = vec![];
        for md in &d.modes {
            if !sizes.iter().any(|r| r.0 == md.w && r.1 == md.h) {
                sizes.push(Res(md.w, md.h, d.modes.iter().any(|x| x.w == md.w && x.h == md.h && x.preferred)));
            }
        }
        sizes.sort_by_key(|r| std::cmp::Reverse(r.0 as u64 * r.1 as u64));
        let cur = d.mode.map(|md| Res(md.w, md.h, sizes.iter().any(|r| r.0 == md.w && r.1 == md.h && r.2)));
        let mut rates: Vec<Hz> = d.mode.map(|cm| d.modes.iter().filter(|x| x.w == cm.w && x.h == cm.h).map(|x| Hz(x.mhz)).collect()).unwrap_or_default();
        rates.sort_by_key(|h| std::cmp::Reverse(h.0));
        rates.dedup();
        c = c
            .push(ui::divider())
            .push(ui::row_with("Resolution", "", ui::pick(sizes, cur, |r| m(Msg::Resolution(r)), 260.0, ui::font())))
            .push(ui::divider())
            .push(ui::row_with(
                "Refresh rate",
                if rates.len() > 1 { "Faster is smoother; slower saves a little power" } else { "This is the only rate at this resolution" },
                ui::pick(rates, d.mode.map(|x| Hz(x.mhz)), |h| m(Msg::Refresh(h)), 160.0, ui::font()),
            ));
        let pct = (d.scale * 100.0).round() as u32;
        let (lw, lh) = d.logical();
        c = c
            .push(ui::divider())
            .push(ui::choice(
                "Scale",
                &format!("Bigger text and controls. Works like {:.0} × {:.0}", lw, lh),
                [100u32, 125, 150, 175, 200].iter().map(|p| (["100%", "125%", "150%", "175%", "200%"][(*p as usize - 100) / 25], pct == *p, m(Msg::ScaleChip(*p)))).collect(),
            ))
            .push(ui::slider_row("Exact scale", pct, 50.0..=300.0, " %", |v| m(Msg::Scale(v)), m(Msg::ScaleChip(pct))))
            .push(ui::divider())
            .push(ui::choice("Rotation", "", ROTATIONS.iter().map(|(k, n)| (*n, d.rotation() == *k, m(Msg::Rotation(k)))).collect()))
            .push(ui::toggle_row("Mirror", "Flip the picture left to right", d.flipped(), |b| m(Msg::Flip(b))));
        if d.vrr_supported {
            c = c.push(ui::divider()).push(ui::toggle_row("Variable refresh rate", "Adaptive sync (FreeSync, G-Sync compatible): smoother games and video", d.vrr, |b| m(Msg::Vrr(b))));
        }
        ui::card(c)
    }

    /// The page, with `night` (the night light, which applies straight away) after the
    /// display settings and their Apply.
    pub fn view(&self, night: El) -> El {
        if !self.loaded {
            let wait: El = match &self.status {
                Some(Err(e)) => text(e.clone()).color(ui::error()).into(),
                _ => text("Asking niri about the displays…").color(ui::dim()).into(),
            };
            return column![wait, night].spacing(24).into();
        }
        let mut body = column![ui::section("ARRANGEMENT"), ui::card(self.layout())].spacing(12);

        // which display the settings below are for
        let connected: Vec<(usize, &Display)> = self.edit.iter().enumerate().filter(|(_, d)| d.connected).collect();
        if connected.len() > 1 {
            body = body.push(ui::choice("Settings for", "Or click one above", connected.iter().map(|(i, d)| (d.name.as_str(), *i == self.selected, m(Msg::Select(*i)))).collect()));
        }
        if let Some(d) = self.edit.get(self.selected).filter(|d| d.connected) {
            body = body.push(ui::section("DISPLAY")).push(self.settings(d));
        }

        let away: Vec<&Display> = self.edit.iter().filter(|d| !d.connected).collect();
        if !away.is_empty() {
            let mut c = column![];
            for (i, d) in away.iter().enumerate() {
                if i > 0 {
                    c = c.push(ui::divider());
                }
                let what = d.mode.map(|x| format!("{}×{} · {}%", x.w, x.h, (d.scale * 100.0).round())).unwrap_or_default();
                c = c.push(ui::row_with(&d.name, &format!("Not connected. Its settings apply when it is. {what}"), ui::action("Forget", Some(m(Msg::Forget(d.name.clone()))))));
            }
            body = body.push(ui::section("REMEMBERED")).push(ui::card(c));
        }

        // apply / keep
        let bar: El = match &self.confirm {
            Some((at, _)) => {
                let left = at.saturating_duration_since(Instant::now()).as_secs();
                ui::card(
                    row![
                        column![text("Keep these display settings?").color(ui::text_colour()), text(format!("Going back to the previous ones in {left} s")).size(ui::SIZE - 1.0).color(ui::dim())].spacing(2).width(Length::Fill),
                        ui::action("Revert", Some(m(Msg::Revert))),
                        ui::chip("Keep", true, m(Msg::Keep)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .padding([12, 0]),
                )
            }
            None => {
                let changed = self.changed();
                row![
                    text(if changed { "Not applied yet" } else { "" }).color(ui::dim()).width(Length::Fill),
                    ui::action("Undo changes", changed.then(|| m(Msg::Discard))),
                    ui::chip("Apply", changed, m(Msg::Apply)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
        };
        body = body.push(bar);
        match &self.status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        body.push(container(night).padding(iced::Padding { top: 12.0, ..Default::default() }))
            .push(text(format!("Saved in {}", path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disp(name: &str, w: u32, h: u32, x: i32, y: i32) -> Display {
        let m = Mode { w, h, mhz: 60000, preferred: true };
        Display { name: name.into(), label: String::new(), connected: true, enabled: true, modes: vec![m], mode: Some(m), scale: 1.0, transform: "normal".into(), x, y, vrr: false, vrr_supported: false }
    }

    #[test]
    fn writes_and_snaps() {
        let mut d = disp("eDP-1", 1920, 1080, 0, 0);
        d.scale = 1.25;
        d.set_transform("90", true);
        let k = d.kdl();
        assert!(k.contains("mode \"1920x1080@60.000\"") && k.contains("scale 1.25") && k.contains("transform \"flipped-90\""), "{k}");
        assert_eq!(d.logical(), (864.0, 1536.0));
        assert_eq!(Mode::parse("2560x1440@165.000").unwrap().mhz, 165000);
        assert_eq!(transform_from_ipc("Flipped270"), "flipped-270");
        // dropped a little right of and below the laptop's right edge: lines up beside it, tops level
        let mut ds = vec![disp("eDP-1", 1920, 1080, 0, 0), disp("DP-1", 2560, 1440, 1990, 60)];
        snap(&mut ds, 1);
        assert_eq!((ds[1].x, ds[1].y), (1920, 0));
        // dropped mostly above: sits on top, starting the layout at 0,0
        ds[1].x = 100;
        ds[1].y = -1300;
        snap(&mut ds, 1);
        assert_eq!((ds[0].y, ds[1].y + 1440), (1440, 1440));
        assert_eq!(Res(2560, 1440, true).to_string(), "2560 × 1440  (16:9)  · recommended");
        assert_eq!(Hz(59951).to_string(), "59.95 Hz");
    }
}
