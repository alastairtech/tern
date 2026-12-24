//! The drawing at the top of each page: a small diagram of what the page sets, in the laptop's
//! style (outlines, the accent for what's on, small labels), from the live settings.

use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text, path::Arc, path::arc::Elliptical};
use iced::{Alignment, Color, Point, Radians, Rectangle, Renderer, Size, Theme, Vector, mouse};

use crate::ui;
use crate::{Message, Page};

/// The drawing's height.
pub const HEIGHT: f32 = 160.0;
/// Scenes are drawn on a stage this wide, centred.
const STAGE: f32 = 700.0;

/// What the drawings show, read from the pages' state.
#[derive(Debug, Clone, Default)]
pub struct Data {
    /// "eDP-1 · 1920×1080 at 60 Hz, scale 1.25", one per display.
    pub displays: Vec<String>,
    pub battery: Option<(u8, String)>,
    /// Seconds until lock, displays off and suspend (0: never).
    pub idle: (u32, u32, u32),
    pub on_battery: bool,
    pub layout: String,
    pub touchpad: bool,
    /// (gesture key, what it does) for the edges and three-finger swipes.
    pub gestures: Vec<(&'static str, String)>,
    pub accent_hex: String,
    pub icons: String,
    pub font: String,
    pub mono_font: String,
    pub cursor: (String, u32),
    /// The bar's shown items in order, and whether it's at the top.
    pub items: Vec<String>,
    pub hidden: usize,
    pub bar_top: bool,
    pub gaps: u32,
    pub radius: u32,
    pub ring: Option<u32>,
    pub border: Option<u32>,
    pub shadow: bool,
    pub dnd: bool,
    pub osd: bool,
    pub name: String,
    pub fingers: usize,
    pub others: usize,
    pub firewall: Option<bool>,
    /// (kind, app) for a few kinds of file.
    pub apps: Vec<(String, String)>,
    pub zone: String,
    pub clock_24h: bool,
    /// The connection in use (name, kind, address), and the VPN that's up.
    pub net: Option<(String, String, String)>,
    pub vpn: Option<String>,
    /// The default printer (or the first) and its state, and jobs waiting.
    pub printer: Option<(String, String)>,
    pub print_jobs: usize,
    /// A paired KDE Connect device: its name, how it is, and whether it's connected.
    pub phone: Option<(String, String, bool)>,
    /// Your language's name, and today's date in your formats.
    pub language: String,
    pub region_date: String,
}

pub struct Hero {
    pub page: Page,
    pub data: Data,
}

/// A frame with Tern's drawing helpers.
struct Pen<'a> {
    f: &'a mut Frame,
    accent: Color,
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn pt(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

// drawing calls read best with every coordinate in place
#[allow(clippy::too_many_arguments)]
impl Pen<'_> {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<Color>, edge: Option<(Color, f32)>) {
        let p = Path::rounded_rectangle(pt(x, y), Size::new(w.max(0.0), h.max(0.0)), r.into());
        if let Some(c) = fill {
            self.f.fill(&p, c);
        }
        if let Some((c, w)) = edge {
            self.f.stroke(&p, Stroke::default().with_color(c).with_width(w));
        }
    }
    fn line(&mut self, a: Point, b: Point, c: Color, w: f32) {
        self.f.stroke(&Path::line(a, b), Stroke::default().with_color(c).with_width(w).with_line_cap(canvas::LineCap::Round));
    }
    fn dash(&mut self, a: Point, b: Point, c: Color) {
        self.f.stroke(&Path::line(a, b), Stroke { line_dash: LineDash { segments: &[3.0, 4.0], offset: 0 }, ..Stroke::default().with_color(c).with_width(1.0) });
    }
    fn stroke(&mut self, p: &Path, c: Color, w: f32) {
        self.f.stroke(p, Stroke::default().with_color(c).with_width(w).with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round));
    }
    fn circle(&mut self, x: f32, y: f32, r: f32, fill: Option<Color>, edge: Option<(Color, f32)>) {
        let p = Path::circle(pt(x, y), r);
        if let Some(c) = fill {
            self.f.fill(&p, c);
        }
        if let Some((c, w)) = edge {
            self.f.stroke(&p, Stroke::default().with_color(c).with_width(w));
        }
    }
    fn text(&mut self, s: impl Into<String>, x: f32, y: f32, size: f32, c: Color, align: Alignment, mono: bool) {
        self.f.fill_text(Text {
            content: s.into(),
            position: pt(x, y),
            color: c,
            size: size.into(),
            font: if mono { ui::mono() } else { ui::font() },
            align_x: align.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Text::default()
        });
    }
    /// A small grey title over a value.
    fn label(&mut self, title: &str, value: impl Into<String>, x: f32, y: f32, align: Alignment) {
        self.text(title, x, y, ui::SIZE - 3.0, ui::dim(), align, true);
        self.text(value, x, y + 15.0, ui::SIZE - 1.0, ui::text_colour(), align, false);
    }
    /// A callout line from a part to its label, with a dot on the part.
    fn leader(&mut self, from: Point, to: Point) {
        let c = alpha(ui::dim(), 0.8);
        self.line(from, to, c, 1.0);
        self.circle(from.x, from.y, 2.5, Some(c), None);
    }
    /// A dimension line between two x positions, with end ticks and its size above.
    fn dim_h(&mut self, x1: f32, x2: f32, y: f32, s: &str) {
        let c = alpha(ui::dim(), 0.9);
        self.line(pt(x1, y), pt(x2, y), c, 1.0);
        self.line(pt(x1, y - 4.0), pt(x1, y + 4.0), c, 1.0);
        self.line(pt(x2, y - 4.0), pt(x2, y + 4.0), c, 1.0);
        self.text(s, (x1 + x2) / 2.0, y - 9.0, ui::SIZE - 3.0, ui::dim(), Alignment::Center, true);
    }
    /// A screen: bezel and glass. Returns the glass.
    fn screen(&mut self, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        self.rect(x, y, w, h, 6.0, Some(ui::sidebar()), Some((ui::line(), 1.0)));
        let g = Rectangle { x: x + 5.0, y: y + 5.0, width: w - 10.0, height: h - 10.0 };
        self.rect(g.x, g.y, g.width, g.height, 2.0, Some(ui::panel()), None);
        g
    }
    /// A keycap with a label.
    fn key(&mut self, x: f32, y: f32, w: f32, label: &str, on: bool) {
        self.rect(x, y + 3.0, w, 26.0, 5.0, Some(ui::sidebar()), None);
        self.rect(x, y, w, 26.0, 5.0, Some(if on { alpha(self.accent, 0.25) } else { ui::surface2() }), Some((if on { self.accent } else { ui::line() }, 1.0)));
        self.text(label, x + w / 2.0, y + 13.0, ui::SIZE - 2.0, ui::text_colour(), Alignment::Center, true);
    }
    /// Fingerprint ridges around a point.
    fn whorl(&mut self, c: Point, rings: usize, step: f32, colour: Color) {
        for i in 0..rings {
            let r = 4.0 + i as f32 * step;
            let start = 0.55 + i as f32 * 0.22;
            let sweep = if i == 0 { 4.4 } else { 5.3 - (i % 3) as f32 * 0.35 };
            let p = Path::new(|b| b.ellipse(Elliptical { center: c, radii: Vector::new(r * 0.78, r), rotation: Radians(0.0), start_angle: Radians(start), end_angle: Radians(start + sweep) }));
            self.stroke(&p, colour, 2.0);
        }
    }
}

/// At most `n` characters, with an ellipsis when cut.
fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n - 1).collect::<String>() + "…" }
}

fn minutes(s: u32) -> String {
    match s {
        0 => "never".into(),
        s if s < 60 => format!("{s} s"),
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s => format!("{} min", s / 60),
    }
}

impl canvas::Program<Message> for Hero {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let scale = (bounds.width / STAGE).min(1.0);
        f.translate(Vector::new(((bounds.width - STAGE * scale) / 2.0).max(0.0), (HEIGHT - HEIGHT * scale) / 2.0));
        f.scale(scale);
        let mut p = Pen { f: &mut f, accent: ui::accent() };
        let d = &self.data;
        match self.page {
            Page::Displays => displays(&mut p, d),
            Page::Input => input(&mut p, d),
            Page::Gestures => gestures(&mut p, d),
            Page::Power => power(&mut p, d),
            Page::Printers => printers(&mut p, d),
            Page::KdeConnect => phones(&mut p, d),
            Page::Network => network(&mut p, d),
            Page::Theme => theme(&mut p, d),
            Page::Wallpaper => wallpaper(&mut p),
            Page::UniBar => unibar(&mut p, d),
            Page::Windows => windows(&mut p, d),
            Page::Overview => overview(&mut p),
            Page::Notifications => notifications(&mut p, d),
            Page::Users => users(&mut p, d),
            Page::Privacy => privacy(&mut p, d),
            Page::Shortcuts => shortcuts(&mut p),
            Page::Apps => apps(&mut p, d),
            Page::TimeWeather => time(&mut p, d),
            Page::Region => region(&mut p, d),
            Page::About => about(&mut p),
            // their own drawings: the laptop, and the spectrum
            Page::Home | Page::System | Page::Sound => {}
        }
        vec![f.into_geometry()]
    }
}

/// Every display side by side at its size, with its resolution, rate and scale.
fn displays(p: &mut Pen, d: &Data) {
    struct Mon {
        name: String,
        w: f32,
        h: f32,
        res: String,
        rest: String,
        builtin: bool,
    }
    let mut mons: Vec<Mon> = d
        .displays
        .iter()
        .map(|s| {
            let (name, spec) = s.split_once(" · ").unwrap_or((s, ""));
            let res = spec.split(" at ").next().unwrap_or("");
            let (w, h) = res.split_once('×').and_then(|(a, b)| Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?))).unwrap_or((1920.0, 1080.0));
            let scale = spec.split("scale ").nth(1).and_then(|x| x.trim().parse::<f32>().ok()).unwrap_or(1.0).max(0.25);
            let hz = spec.split(" at ").nth(1).and_then(|x| x.split(',').next()).unwrap_or("").trim().to_string();
            Mon { name: name.to_string(), w: w / scale, h: h / scale, res: res.replace('×', " × "), rest: format!("{hz} · ×{scale}"), builtin: name.starts_with("eDP") || name.starts_with("LVDS") }
        })
        .collect();
    if mons.is_empty() {
        mons.push(Mon { name: "Display".into(), w: 1920.0, h: 1080.0, res: "–".into(), rest: String::new(), builtin: false });
    }
    let gap = 40.0;
    let total: f32 = mons.iter().map(|m| m.w).sum();
    let k = ((STAGE - 80.0 - gap * (mons.len() - 1) as f32) / total).min(82.0 / mons.iter().map(|m| m.h).fold(0.0, f32::max));
    let width = total * k + gap * (mons.len() - 1) as f32;
    let mut x = (STAGE - width) / 2.0;
    let base = 116.0;
    for (i, m) in mons.iter().enumerate() {
        let (w, h) = (m.w * k, m.h * k);
        let y = base - h - if m.builtin { 4.0 } else { 14.0 };
        let g = p.screen(x, y, w, h);
        // a little Tern on each: tiles and a bar
        p.rect(g.x + 3.0, g.y + 3.0, g.width * 0.55 - 4.0, g.height - 12.0, 2.0, Some(alpha(p.accent, if i == 0 { 0.22 } else { 0.1 })), Some((alpha(p.accent, 0.6), 1.0)));
        p.rect(g.x + g.width * 0.55 + 1.0, g.y + 3.0, g.width * 0.45 - 4.0, g.height - 12.0, 2.0, Some(ui::surface()), Some((ui::line(), 1.0)));
        p.rect(g.x, g.y + g.height - 6.0, g.width, 6.0, 0.0, Some(ui::surface()), None);
        if m.builtin {
            let b = Path::new(|b| {
                b.move_to(pt(x - 10.0, base));
                b.line_to(pt(x + w + 10.0, base));
                b.line_to(pt(x + w, y + h));
                b.line_to(pt(x, y + h));
                b.close();
            });
            p.f.fill(&b, ui::surface());
            p.stroke(&b, ui::line(), 1.0);
        } else {
            p.rect(x + w / 2.0 - 4.0, y + h, 8.0, 10.0, 0.0, Some(ui::surface2()), None);
            p.rect(x + w / 2.0 - 22.0, base - 4.0, 44.0, 4.0, 2.0, Some(ui::surface2()), Some((ui::line(), 1.0)));
        }
        p.dim_h(x, x + w, y - 12.0, &m.res);
        p.text(m.name.clone(), x + w / 2.0, base + 14.0, ui::SIZE - 1.0, ui::text_colour(), Alignment::Center, false);
        p.text(m.rest.clone(), x + w / 2.0, base + 30.0, ui::SIZE - 3.0, ui::dim(), Alignment::Center, true);
        x += w + gap;
    }
}

/// A keyboard with its layout on a key, a mouse and a touchpad.
fn input(p: &mut Pen, d: &Data) {
    let (kx, ky, kw, kh) = (40.0, 40.0, 340.0, 96.0);
    p.rect(kx, ky, kw, kh, 10.0, Some(ui::surface()), Some((ui::line(), 1.0)));
    let (cols, rows) = (13, 4);
    let kwid = (kw - 24.0) / cols as f32;
    for r in 0..rows {
        for c in 0..cols {
            let x = kx + 12.0 + c as f32 * kwid;
            let y = ky + 12.0 + r as f32 * 19.0;
            if r == 3 && (3..10).contains(&c) {
                if c == 3 {
                    p.rect(x, y, kwid * 7.0 - 3.0, 15.0, 3.0, Some(ui::surface2()), None);
                }
                continue;
            }
            let on = r == 1 && c == 0;
            p.rect(x, y, kwid - 3.0, 15.0, 3.0, Some(if on { alpha(p.accent, 0.5) } else { ui::surface2() }), None);
        }
    }
    let layout = if d.layout.is_empty() { "system".to_string() } else { d.layout.clone() };
    p.leader(pt(kx + 12.0 + kwid / 2.0, ky + 38.0), pt(kx + 12.0 + kwid / 2.0, 22.0));
    p.text(format!("LAYOUT · {layout}"), kx + 12.0, 14.0, ui::SIZE - 3.0, ui::text_colour(), Alignment::Start, true);

    // mouse
    let (mx, my) = (440.0, 46.0);
    p.rect(mx, my, 52.0, 84.0, 26.0, Some(ui::surface()), Some((ui::line(), 1.0)));
    p.line(pt(mx + 26.0, my), pt(mx + 26.0, my + 32.0), ui::line(), 1.0);
    p.line(pt(mx + 2.0, my + 32.0), pt(mx + 50.0, my + 32.0), ui::line(), 1.0);
    p.rect(mx + 23.0, my + 10.0, 6.0, 14.0, 3.0, Some(p.accent), None);
    p.label("MOUSE", "Speed, scroll", mx + 26.0, 22.0, Alignment::Center);

    // touchpad with two fingers scrolling
    let (tx, ty) = (540.0, 52.0);
    p.rect(tx, ty, 130.0, 80.0, 8.0, Some(ui::surface()), Some((if d.touchpad { ui::line() } else { alpha(ui::line(), 0.4) }, 1.0)));
    for dx in [52.0, 74.0] {
        p.circle(tx + dx, ty + 44.0, 8.0, Some(alpha(p.accent, 0.35)), Some((p.accent, 1.0)));
        p.line(pt(tx + dx, ty + 30.0), pt(tx + dx, ty + 14.0), alpha(p.accent, 0.7), 1.5);
        p.line(pt(tx + dx - 4.0, ty + 18.0), pt(tx + dx, ty + 14.0), alpha(p.accent, 0.7), 1.5);
        p.line(pt(tx + dx + 4.0, ty + 18.0), pt(tx + dx, ty + 14.0), alpha(p.accent, 0.7), 1.5);
    }
    p.label("TOUCHPAD", if d.touchpad { "Tap, scroll" } else { "None found" }, tx + 65.0, 22.0, Alignment::Center);
}

/// The battery and what happens as you stay away: lock, displays off, suspend.
fn power(p: &mut Pen, d: &Data) {
    let (bx, by, bw, bh) = (30.0, 48.0, 120.0, 56.0);
    p.rect(bx, by, bw, bh, 8.0, Some(ui::surface()), Some((ui::line(), 1.5)));
    p.rect(bx + bw, by + 18.0, 7.0, 20.0, 2.0, Some(ui::line()), None);
    match &d.battery {
        Some((pc, st)) => {
            p.rect(bx + 5.0, by + 5.0, (bw - 10.0) * *pc as f32 / 100.0, bh - 10.0, 5.0, Some(alpha(p.accent, 0.55)), None);
            p.text(format!("{pc}%"), bx + bw / 2.0, by + bh / 2.0, ui::SIZE + 3.0, ui::text_colour(), Alignment::Center, true);
            p.label("BATTERY", st.clone(), bx, 128.0, Alignment::Start);
        }
        None => {
            p.text("AC", bx + bw / 2.0, by + bh / 2.0, ui::SIZE + 3.0, ui::dim(), Alignment::Center, true);
            p.label("POWER", "Plugged in", bx, 128.0, Alignment::Start);
        }
    }

    // the idle timeline
    let (x0, x1, y) = (210.0, 670.0, 86.0);
    let (lock, off, sleep) = d.idle;
    let longest = [lock, off, sleep].into_iter().max().unwrap_or(0).max(60) as f32;
    let at = |s: u32| if s == 0 { x1 } else { x0 + 30.0 + (x1 - x0 - 30.0) * s as f32 / longest };
    p.text(if d.on_battery { "WHEN IDLE · ON BATTERY" } else { "WHEN IDLE · PLUGGED IN" }, x0, 22.0, ui::SIZE - 3.0, ui::dim(), Alignment::Start, true);
    let awake_end = [lock, off, sleep].into_iter().filter(|s| *s > 0).min().map(at).unwrap_or(x1);
    p.rect(x0, y - 3.0, awake_end - x0, 6.0, 3.0, Some(alpha(p.accent, 0.5)), None);
    p.rect(awake_end, y - 3.0, x1 - awake_end, 6.0, 3.0, Some(ui::surface2()), None);
    p.circle(x0, y, 6.0, Some(p.accent), None);
    p.text("now", x0, y + 22.0, ui::SIZE - 2.0, ui::dim(), Alignment::Center, false);
    let mut events = [("Lock", lock), ("Displays off", off), ("Suspend", sleep)];
    events.sort_by_key(|(_, s)| if *s == 0 { u32::MAX } else { *s });
    for (i, (name, s)) in events.iter().enumerate() {
        let x = at(*s);
        let never = *s == 0;
        p.circle(x, y, 7.0, Some(ui::panel()), Some((if never { ui::line() } else { p.accent }, 2.0)));
        // alternate above and below so close events don't collide
        let ly = if i % 2 == 0 { y - 34.0 } else { y + 20.0 };
        p.text(*name, x, ly, ui::SIZE - 1.0, if never { ui::dim() } else { ui::text_colour() }, Alignment::Center, false);
        p.text(minutes(*s), x, ly + 15.0, ui::SIZE - 3.0, ui::dim(), Alignment::Center, true);
    }
}

/// This computer joined to the internet by Wi-Fi waves or a cable (through a VPN's tunnel when
/// one is up), with the connection's name and address, and the VPN.
fn network(p: &mut Pen, d: &Data) {
    let on = d.net.is_some();
    let link = if on { p.accent } else { ui::line() };
    // the computer
    let (lx, ly) = (230.0, 50.0);
    p.rect(lx, ly, 84.0, 54.0, 5.0, Some(ui::surface()), Some((ui::line(), 1.5)));
    p.rect(lx + 6.0, ly + 6.0, 72.0, 40.0, 2.0, Some(ui::panel()), None);
    p.rect(lx - 10.0, ly + 56.0, 104.0, 7.0, 3.5, Some(ui::surface2()), Some((ui::line(), 1.0)));
    // the internet: a globe
    let (gx, gy, r) = (480.0, 76.0, 34.0);
    p.circle(gx, gy, r, Some(ui::surface()), Some((link, 1.5)));
    for rx in [r * 0.45, r * 0.85] {
        let e = Path::new(|b| b.ellipse(Elliptical { center: pt(gx, gy), radii: Vector::new(rx, r), rotation: Radians(0.0), start_angle: Radians(0.0), end_angle: Radians(std::f32::consts::TAU) }));
        p.stroke(&e, alpha(link, 0.6), 1.0);
    }
    p.line(pt(gx - r, gy), pt(gx + r, gy), alpha(link, 0.6), 1.0);
    p.line(pt(gx, gy - r), pt(gx, gy + r), alpha(link, 0.6), 1.0);
    // between them: a tunnel when a VPN is up
    let (a, b) = (pt(lx + 100.0, ly + 28.0), pt(gx - r - 12.0, gy));
    if d.vpn.is_some() {
        p.rect(a.x - 4.0, a.y - 13.0, b.x - a.x + 8.0, 26.0, 13.0, Some(alpha(p.accent, 0.12)), Some((alpha(p.accent, 0.6), 1.0)));
    }
    let wired = d.net.as_ref().is_some_and(|n| n.1 == "Wired");
    if !on {
        p.dash(a, b, ui::dim());
    } else if wired {
        p.line(a, b, link, 3.0);
    } else {
        // Wi-Fi: waves from the computer
        let mid = pt((a.x + b.x) / 2.0, a.y);
        for i in 0..3 {
            let rr = 10.0 + i as f32 * 9.0;
            let arc = Path::new(|bb| bb.arc(canvas::path::Arc { center: pt(mid.x - 26.0, mid.y), radius: rr, start_angle: Radians(-0.7), end_angle: Radians(0.7) }));
            p.stroke(&arc, alpha(link, 1.0 - i as f32 * 0.25), 2.0);
        }
        p.dash(pt(mid.x + 14.0, mid.y), b, alpha(link, 0.7));
    }
    match &d.net {
        Some((name, kind, ip)) => {
            p.label(&kind.to_uppercase(), short(name, 24), 40.0, 40.0, Alignment::Start);
            p.label("ADDRESS", if ip.is_empty() { "None yet".into() } else { ip.clone() }, 40.0, 100.0, Alignment::Start);
        }
        None => p.label("CONNECTION", "Not connected", 40.0, 40.0, Alignment::Start),
    }
    p.label("VPN", d.vpn.as_ref().map_or("Off".into(), |v| short(v, 20)), 660.0, 40.0, Alignment::End);
}

/// A printer with a page coming out, and the default printer's name, state and queue.
fn printers(p: &mut Pen, d: &Data) {
    let (x, y, w, h) = (240.0, 52.0, 220.0, 70.0);
    // the paper going in at the back
    p.rect(x + 40.0, y - 30.0, w - 80.0, 40.0, 3.0, Some(ui::surface2()), Some((ui::line(), 1.5)));
    // the body
    p.rect(x, y, w, h, 12.0, Some(ui::surface()), Some((ui::line(), 1.5)));
    p.rect(x + 22.0, y + h - 22.0, w - 44.0, 8.0, 4.0, Some(ui::panel()), Some((ui::line(), 1.0)));
    let ready = d.printer.is_some();
    p.circle(x + w - 22.0, y + 18.0, 5.0, Some(if ready { p.accent } else { ui::line() }), None);
    // the page coming out, with lines of text
    let (px, py, pw) = (x + 34.0, y + h - 18.0, w - 68.0);
    p.rect(px, py, pw, 46.0, 3.0, Some(ui::text_colour()), None);
    for (i, frac) in [0.7, 0.85, 0.55].iter().enumerate() {
        p.rect(px + 14.0, py + 12.0 + i as f32 * 9.0, (pw - 28.0) * frac, 3.0, 1.5, Some(alpha(ui::panel(), 0.5)), None);
    }
    match &d.printer {
        Some((name, state)) => {
            p.label("PRINTER", short(name, 26), 40.0, 40.0, Alignment::Start);
            p.label("STATE", state.clone(), 40.0, 100.0, Alignment::Start);
        }
        None => p.label("PRINTER", "None yet", 40.0, 40.0, Alignment::Start),
    }
    let q = match d.print_jobs {
        0 => "Empty".to_string(),
        1 => "1 job".to_string(),
        n => format!("{n} jobs"),
    };
    p.label("QUEUE", q, 660.0, 40.0, Alignment::End);
}

/// This computer and a phone, joined when it's connected.
fn phones(p: &mut Pen, d: &Data) {
    let on = d.phone.as_ref().is_some_and(|x| x.2);
    // the computer
    p.rect(230.0, 34.0, 130.0, 80.0, 6.0, Some(ui::surface()), Some((ui::line(), 1.5)));
    p.rect(238.0, 42.0, 114.0, 6.0, 3.0, Some(ui::surface2()), None);
    p.line(pt(295.0, 114.0), pt(295.0, 126.0), ui::line(), 3.0);
    p.line(pt(268.0, 127.0), pt(322.0, 127.0), ui::line(), 3.0);
    // the phone
    p.rect(438.0, 40.0, 48.0, 88.0, 8.0, Some(ui::surface()), Some((if on { p.accent } else { ui::line() }, 1.5)));
    p.line(pt(455.0, 120.0), pt(469.0, 120.0), ui::dim(), 2.0);
    if on {
        p.line(pt(368.0, 80.0), pt(430.0, 80.0), p.accent, 2.0);
        for x in [368.0, 399.0, 430.0] {
            p.circle(x, 80.0, 3.5, Some(p.accent), None);
        }
    } else {
        p.dash(pt(368.0, 80.0), pt(430.0, 80.0), ui::line());
    }
    p.label("THIS COMPUTER", if on { "Linked" } else { "Not linked" }, 40.0, 66.0, Alignment::Start);
    match &d.phone {
        Some((name, status, _)) => {
            p.label("DEVICE", short(name, 24), 660.0, 46.0, Alignment::End);
            p.label("STATE", short(status, 30), 660.0, 96.0, Alignment::End);
        }
        None => p.label("DEVICE", "None yet", 660.0, 66.0, Alignment::End),
    }
}

/// The accent, the two fonts, the icon set and the cursor.
fn theme(p: &mut Pen, d: &Data) {
    p.circle(90.0, 72.0, 38.0, Some(p.accent), None);
    p.circle(90.0, 72.0, 46.0, None, Some((alpha(p.accent, 0.5), 1.5)));
    p.circle(90.0, 72.0, 54.0, None, Some((alpha(p.accent, 0.2), 1.0)));
    p.label("ACCENT", d.accent_hex.clone(), 90.0, 136.0, Alignment::Center);

    p.text("Aa", 250.0, 66.0, 60.0, ui::text_colour(), Alignment::Center, false);
    p.label("TEXT", d.font.clone(), 250.0, 124.0, Alignment::Center);
    p.text("0123", 400.0, 70.0, 36.0, p.accent, Alignment::Center, true);
    p.label("NUMBERS", d.mono_font.clone(), 400.0, 124.0, Alignment::Center);

    // the cursor
    let (cx, cy, s) = (540.0, 30.0, 3.4);
    let arrow = Path::new(|b| {
        let pts = [(0.0, 0.0), (0.0, 17.0), (4.5, 13.0), (7.5, 20.0), (10.0, 19.0), (7.0, 12.0), (13.0, 12.0)];
        b.move_to(pt(cx + pts[0].0 * s, cy + pts[0].1 * s));
        for (x, y) in &pts[1..] {
            b.line_to(pt(cx + x * s, cy + y * s));
        }
        b.close();
    });
    p.f.fill(&arrow, ui::text_colour());
    p.stroke(&arrow, ui::panel(), 2.0);
    p.label("CURSOR", format!("{} · {} px", d.cursor.0, d.cursor.1), 640.0, 60.0, Alignment::Center);
    p.label("ICONS", d.icons.clone(), 640.0, 100.0, Alignment::Center);
}

/// A landscape on the desktop, and behind it the lock screen with its clock.
fn wallpaper(p: &mut Pen) {
    let scene = |p: &mut Pen, g: Rectangle, dim: f32| {
        // the lock screen's clock sits where the sun would
        if dim >= 1.0 {
            p.circle(g.x + g.width * 0.72, g.y + g.height * 0.32, g.height * 0.13, Some(alpha(p.accent, 0.8 * dim)), None);
        }
        let hills = Path::new(|b| {
            b.move_to(pt(g.x, g.y + g.height));
            b.line_to(pt(g.x, g.y + g.height * 0.7));
            b.line_to(pt(g.x + g.width * 0.25, g.y + g.height * 0.42));
            b.line_to(pt(g.x + g.width * 0.45, g.y + g.height * 0.66));
            b.line_to(pt(g.x + g.width * 0.62, g.y + g.height * 0.5));
            b.line_to(pt(g.x + g.width, g.y + g.height * 0.78));
            b.line_to(pt(g.x + g.width, g.y + g.height));
            b.close();
        });
        p.f.fill(&hills, alpha(ui::surface2(), dim));
        p.stroke(&hills, alpha(ui::line(), dim), 1.0);
    };
    let back = p.screen(330.0, 14.0, 220.0, 124.0);
    scene(p, back, 0.45);
    p.text("12:30", back.x + back.width / 2.0, back.y + 36.0, 20.0, alpha(ui::text_colour(), 0.8), Alignment::Center, true);
    p.rect(back.x + back.width / 2.0 - 40.0, back.y + 62.0, 80.0, 14.0, 7.0, Some(alpha(ui::surface(), 0.9)), Some((ui::line(), 1.0)));
    let front = p.screen(150.0, 34.0, 220.0, 124.0);
    scene(p, front, 1.0);
    p.rect(front.x, front.y + front.height - 7.0, front.width, 7.0, 0.0, Some(ui::surface()), None);
    p.leader(pt(front.x + 20.0, front.y + 30.0), pt(100.0, 64.0));
    p.label("DESKTOP", "Picture or slideshow", 92.0, 64.0, Alignment::End);
    p.leader(pt(back.x + back.width - 20.0, back.y + 20.0), pt(600.0, 34.0));
    p.label("LOCK SCREEN", "Blur and dim", 608.0, 34.0, Alignment::Start);
}

/// The screen with UniBar at its edge, its shown items in order.
fn unibar(p: &mut Pen, d: &Data) {
    let g = p.screen(20.0, 10.0, 660.0, 140.0);
    let bar_h = 22.0;
    let by = if d.bar_top { g.y } else { g.y + g.height - bar_h };
    p.rect(g.x, by, g.width, bar_h, 0.0, Some(ui::surface()), None);
    p.line(pt(g.x, if d.bar_top { by + bar_h } else { by }), pt(g.x + g.width, if d.bar_top { by + bar_h } else { by }), p.accent, 1.0);
    let n = d.items.len().max(1);
    let slot = (g.width - 20.0) / n as f32;
    for (i, name) in d.items.iter().enumerate() {
        let search = name == "Search";
        let w = if search { slot * 0.9 } else { (slot * 0.55).min(46.0) };
        let x = g.x + 10.0 + slot * i as f32 + (slot - w) / 2.0;
        p.rect(x, by + 5.0, w, bar_h - 10.0, 4.0, Some(if search { alpha(p.accent, 0.25) } else { ui::surface2() }), Some((if search { p.accent } else { ui::line() }, 1.0)));
        let ly = if d.bar_top { by + bar_h + 22.0 + (i % 2) as f32 * 22.0 } else { by - 22.0 - (i % 2) as f32 * 22.0 };
        p.line(pt(x + w / 2.0, if d.bar_top { by + bar_h } else { by }), pt(x + w / 2.0, ly + if d.bar_top { -7.0 } else { 7.0 }), alpha(ui::dim(), 0.6), 1.0);
        p.text(name.clone(), x + w / 2.0, ly, ui::SIZE - 2.0, ui::text_colour(), Alignment::Center, false);
    }
    let note = if d.hidden == 0 { "every item shown".to_string() } else { format!("{} hidden", d.hidden) };
    let ny = if d.bar_top { g.y + g.height - 12.0 } else { g.y + 12.0 };
    p.text(format!("UNIBAR · {} · {note}", if d.bar_top { "top" } else { "bottom" }), g.x + 10.0, ny, ui::SIZE - 3.0, ui::dim(), Alignment::Start, true);
}

/// Two tiled windows, measured: the gap, the focus ring, the corners and the shadow.
fn windows(p: &mut Pen, d: &Data) {
    let gap = (d.gaps as f32 * 0.8).clamp(4.0, 24.0);
    let r = (d.radius as f32 * 0.8).min(16.0);
    let (x0, y0, w, h) = (190.0, 16.0, 320.0, 100.0);
    let lw = w * 0.56 - gap / 2.0;
    let rx = x0 + lw + gap;
    let rw = w - lw - gap;
    if d.shadow {
        p.rect(x0 + 3.0, y0 + 6.0, lw, h, r, Some(alpha(Color::BLACK, 0.45)), None);
        p.rect(rx + 3.0, y0 + 6.0, rw, h, r, Some(alpha(Color::BLACK, 0.45)), None);
    }
    p.rect(x0, y0, lw, h, r, Some(ui::surface()), Some((ui::line(), d.border.unwrap_or(0).clamp(1, 4) as f32)));
    p.rect(rx, y0, rw, h, r, Some(ui::surface()), Some((ui::line(), d.border.unwrap_or(0).clamp(1, 4) as f32)));
    for (x, ww) in [(x0, lw), (rx, rw)] {
        p.rect(x + 1.0, y0 + 1.0, ww - 2.0, 14.0, r.min(6.0), Some(ui::surface2()), None);
    }
    if let Some(ring) = d.ring {
        let t = (ring as f32 * 0.8).clamp(1.5, 6.0);
        p.rect(x0 - t, y0 - t, lw + t * 2.0, h + t * 2.0, r + t, None, Some((p.accent, t)));
    }
    p.dim_h(x0 + lw, rx, y0 + h + 14.0, "");
    p.text(format!("GAPS · {} px", d.gaps), x0 + lw + gap / 2.0, y0 + h + 30.0, ui::SIZE - 3.0, ui::dim(), Alignment::Center, true);

    p.leader(pt(x0 - 4.0, y0 + 40.0), pt(150.0, 40.0));
    p.label("FOCUS RING", d.ring.map(|v| format!("{v} px")).unwrap_or("off".into()), 142.0, 34.0, Alignment::End);
    p.leader(pt(x0, y0 + 90.0), pt(150.0, 100.0));
    p.label("BORDER", d.border.map(|v| format!("{v} px")).unwrap_or("off".into()), 142.0, 94.0, Alignment::End);
    p.leader(pt(rx + rw - r * 0.3, y0 + r * 0.3), pt(550.0, 34.0));
    p.label("CORNERS", format!("{} px", d.radius), 558.0, 28.0, Alignment::Start);
    p.leader(pt(rx + rw + 2.0, y0 + h - 10.0), pt(550.0, 100.0));
    p.label("SHADOW", if d.shadow { "on" } else { "off" }, 558.0, 94.0, Alignment::Start);
}

/// Windows as cards, one picked, and the side panel's graphs.
fn overview(p: &mut Pen) {
    let g = p.screen(140.0, 8.0, 420.0, 144.0);
    let (cw, ch, gap) = (88.0, 54.0, 10.0);
    for i in 0..6 {
        let (c, r) = ((i % 3) as f32, (i / 3) as f32);
        let x = g.x + 12.0 + c * (cw + gap);
        let y = g.y + 12.0 + r * (ch + gap);
        let on = i == 1;
        p.rect(x, y, cw, ch, 5.0, Some(ui::surface()), Some((if on { p.accent } else { ui::line() }, if on { 2.0 } else { 1.0 })));
        p.rect(x + 1.0, y + 1.0, cw - 2.0, 9.0, 4.0, Some(ui::surface2()), None);
    }
    let sx = g.x + g.width - 98.0;
    p.rect(sx, g.y + 6.0, 92.0, g.height - 12.0, 6.0, Some(ui::sidebar()), Some((ui::line(), 1.0)));
    for (row, seed) in [(0.0, 1.3), (1.0, 2.1), (2.0, 0.7)] {
        let y = g.y + 36.0 + row * 38.0;
        let graph = Path::new(|b| {
            for i in 0..12 {
                let x = sx + 8.0 + i as f32 * 6.8;
                let v = ((i as f32 * seed).sin() * 0.5 + 0.5) * 18.0;
                if i == 0 { b.move_to(pt(x, y - v)) } else { b.line_to(pt(x, y - v)) }
            }
        });
        p.stroke(&graph, if row == 0.0 { p.accent } else { ui::dim() }, 1.5);
    }
    p.leader(pt(g.x + 12.0 + cw + gap + cw / 2.0, g.y + 12.0), pt(108.0, 40.0));
    p.label("WINDOWS", "Super+Tab to pick", 100.0, 34.0, Alignment::End);
    p.leader(pt(sx + 92.0, g.y + 30.0), pt(592.0, 40.0));
    p.label("SIDE PANEL", "Graphs, clock", 600.0, 34.0, Alignment::Start);
}

/// Toasts stacked in a corner and the volume level, or a moon for do not disturb.
fn notifications(p: &mut Pen, d: &Data) {
    let g = p.screen(140.0, 8.0, 420.0, 144.0);
    let fade = if d.dnd { 0.35 } else { 1.0 };
    for i in (0..3).rev() {
        let (x, y) = (g.x + g.width - 150.0 + i as f32 * 4.0, g.y + 10.0 + i as f32 * 8.0);
        p.rect(x, y, 140.0, 34.0, 6.0, Some(alpha(ui::surface2(), fade)), Some((alpha(if i == 0 { p.accent } else { ui::line() }, fade), 1.0)));
        if i == 0 {
            p.circle(x + 16.0, y + 17.0, 8.0, Some(alpha(p.accent, 0.5 * fade)), None);
            p.rect(x + 30.0, y + 10.0, 80.0, 5.0, 2.0, Some(alpha(ui::text_colour(), 0.6 * fade)), None);
            p.rect(x + 30.0, y + 20.0, 56.0, 4.0, 2.0, Some(alpha(ui::dim(), fade)), None);
        }
    }
    if d.dnd {
        let (mx, my) = (g.x + g.width - 80.0, g.y + 90.0);
        p.circle(mx, my, 16.0, Some(p.accent), None);
        p.circle(mx + 8.0, my - 6.0, 14.0, Some(ui::panel()), None);
    }
    if d.osd {
        let (ox, oy) = (g.x + g.width / 2.0 - 80.0, g.y + g.height - 34.0);
        p.rect(ox, oy, 160.0, 22.0, 11.0, Some(ui::surface()), Some((ui::line(), 1.0)));
        let spk = Path::new(|b| {
            b.move_to(pt(ox + 12.0, oy + 8.0));
            b.line_to(pt(ox + 16.0, oy + 8.0));
            b.line_to(pt(ox + 21.0, oy + 4.0));
            b.line_to(pt(ox + 21.0, oy + 18.0));
            b.line_to(pt(ox + 16.0, oy + 14.0));
            b.line_to(pt(ox + 12.0, oy + 14.0));
            b.close();
        });
        p.f.fill(&spk, ui::text_colour());
        p.rect(ox + 32.0, oy + 9.0, 114.0, 4.0, 2.0, Some(ui::surface2()), None);
        p.rect(ox + 32.0, oy + 9.0, 74.0, 4.0, 2.0, Some(p.accent), None);
    }
    p.leader(pt(g.x + g.width - 150.0, g.y + 27.0), pt(108.0, 40.0));
    p.label("NOTIFICATIONS", if d.dnd { "Do not disturb is on" } else { "Toasts in the corner" }, 100.0, 34.0, Alignment::End);
    if d.osd {
        p.leader(pt(g.x + g.width / 2.0 + 80.0, g.y + g.height - 23.0), pt(592.0, 110.0));
        p.label("LEVELS", "Volume and brightness", 600.0, 104.0, Alignment::Start);
    }
}

/// You, your fingerprints and everyone else.
fn users(p: &mut Pen, d: &Data) {
    let (cx, cy) = (300.0, 70.0);
    p.circle(cx, cy, 44.0, Some(ui::surface2()), Some((p.accent, 2.0)));
    let initial = d.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    p.text(initial, cx, cy, 36.0, ui::text_colour(), Alignment::Center, false);
    p.text(d.name.clone(), cx, cy + 62.0, ui::SIZE, ui::text_colour(), Alignment::Center, false);
    p.text("YOU", cx, cy + 78.0, ui::SIZE - 3.0, ui::dim(), Alignment::Center, true);

    p.whorl(pt(470.0, 66.0), 6, 6.0, if d.fingers > 0 { p.accent } else { ui::line() });
    p.line(pt(cx + 48.0, cy), pt(430.0, 66.0), alpha(ui::dim(), 0.6), 1.0);
    p.label(
        "FINGERPRINTS",
        match d.fingers {
            0 => "None yet".to_string(),
            1 => "1 finger".to_string(),
            n => format!("{n} fingers"),
        },
        470.0,
        118.0,
        Alignment::Center,
    );

    let shown = d.others.min(3);
    for i in 0..shown.max(1) {
        let (x, y) = (130.0 - i as f32 * 26.0, 70.0);
        if shown == 0 {
            p.circle(x, y, 22.0, None, Some((ui::line(), 1.0)));
            p.text("+", x, y, 22.0, ui::dim(), Alignment::Center, false);
        } else {
            p.circle(x, y, 22.0, Some(ui::surface()), Some((ui::line(), 1.0)));
        }
    }
    p.line(pt(152.0, 70.0), pt(cx - 48.0, cy), alpha(ui::dim(), 0.6), 1.0);
    p.label("OTHER USERS", if d.others == 0 { "Only you".to_string() } else { format!("{}", d.others) }, 110.0, 118.0, Alignment::Center);
}

/// A shield guarding the camera, microphone, location and screen, and a wall for the firewall.
fn privacy(p: &mut Pen, d: &Data) {
    let (cx, cy) = (300.0, 76.0);
    let shield = Path::new(|b| {
        b.move_to(pt(cx, cy - 50.0));
        b.line_to(pt(cx + 40.0, cy - 36.0));
        b.bezier_curve_to(pt(cx + 40.0, cy + 10.0), pt(cx + 24.0, cy + 38.0), pt(cx, cy + 52.0));
        b.bezier_curve_to(pt(cx - 24.0, cy + 38.0), pt(cx - 40.0, cy + 10.0), pt(cx - 40.0, cy - 36.0));
        b.close();
    });
    p.f.fill(&shield, alpha(p.accent, 0.18));
    p.stroke(&shield, p.accent, 2.0);
    p.circle(cx, cy - 6.0, 7.0, Some(p.accent), None);
    p.rect(cx - 3.0, cy - 2.0, 6.0, 16.0, 2.0, Some(p.accent), None);

    let badges = [("Camera", 140.0, 36.0), ("Microphone", 120.0, 96.0), ("Location", 460.0, 30.0), ("Screen", 470.0, 110.0)];
    for (i, (name, x, y)) in badges.iter().enumerate() {
        p.line(pt(*x, *y), pt(cx + if *x > cx { 34.0 } else { -34.0 }, cy + (*y - cy) * 0.3), alpha(ui::dim(), 0.5), 1.0);
        p.circle(*x, *y, 16.0, Some(ui::surface2()), Some((ui::line(), 1.0)));
        let c = ui::text_colour();
        match i {
            0 => {
                p.rect(x - 9.0, y - 6.0, 13.0, 12.0, 2.0, None, Some((c, 1.5)));
                p.line(pt(x + 5.0, *y), pt(x + 10.0, y - 4.0), c, 1.5);
                p.line(pt(x + 10.0, y - 4.0), pt(x + 10.0, y + 4.0), c, 1.5);
            }
            1 => {
                p.rect(x - 3.5, y - 9.0, 7.0, 12.0, 3.5, None, Some((c, 1.5)));
                p.line(pt(*x, y + 6.0), pt(*x, y + 9.0), c, 1.5);
            }
            2 => {
                p.circle(*x, y - 3.0, 6.0, None, Some((c, 1.5)));
                p.line(pt(x - 5.0, *y), pt(*x, y + 9.0), c, 1.5);
                p.line(pt(x + 5.0, *y), pt(*x, y + 9.0), c, 1.5);
            }
            _ => p.rect(x - 9.0, y - 6.0, 18.0, 12.0, 2.0, None, Some((c, 1.5))),
        }
        let right = *x > cx;
        p.text(*name, x + if right { 24.0 } else { -24.0 }, *y, ui::SIZE - 2.0, ui::dim(), if right { Alignment::Start } else { Alignment::End }, false);
    }

    // the firewall
    let (wx, wy) = (590.0, 30.0);
    let on = d.firewall.unwrap_or(false);
    for r in 0..6 {
        let off = if r % 2 == 0 { 0.0 } else { 10.0 };
        for c in 0..2 {
            p.rect(wx + off + c as f32 * 20.0 - 10.0, wy + r as f32 * 14.0, 18.0, 12.0, 1.5, Some(if on { alpha(p.accent, 0.35) } else { ui::surface2() }), Some((ui::line(), 1.0)));
        }
    }
    for y in [44.0, 86.0] {
        p.line(pt(wx + 72.0, y), pt(wx + 36.0, y), ui::dim(), 1.5);
        p.line(pt(wx + 42.0, y - 4.0), pt(wx + 36.0, y), ui::dim(), 1.5);
        p.line(pt(wx + 42.0, y + 4.0), pt(wx + 36.0, y), ui::dim(), 1.5);
        if on {
            p.line(pt(wx + 52.0, y - 5.0), pt(wx + 60.0, y + 5.0), p.accent, 2.0);
            p.line(pt(wx + 60.0, y - 5.0), pt(wx + 52.0, y + 5.0), p.accent, 2.0);
        }
    }
    p.label(
        "FIREWALL",
        match d.firewall {
            Some(true) => "On",
            Some(false) => "Off",
            None => "Not installed",
        },
        wx + 20.0,
        128.0,
        Alignment::Center,
    );
}

/// Key combinations and what they do.
/// An arrow from `a` to `b`.
fn arrow(p: &mut Pen, a: Point, b: Point, c: Color) {
    p.line(a, b, c, 1.5);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (ux, uy) = (dx / len * 6.0, dy / len * 6.0);
    p.line(b, pt(b.x - ux - uy * 0.7, b.y - uy + ux * 0.7), c, 1.5);
    p.line(b, pt(b.x - ux + uy * 0.7, b.y - uy - ux * 0.7), c, 1.5);
}

/// A screen with a swipe in from each edge and what it does; three fingers and theirs.
fn gestures(p: &mut Pen, d: &Data) {
    let does = |key: &str| d.gestures.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str()).unwrap_or("Nothing");
    let set = |s: &str| s != "Nothing";
    let g = p.screen(150.0, 8.0, 300.0, 144.0);
    let (cx, cy) = (g.x + g.width / 2.0, g.y + g.height / 2.0);
    // (key, arrow from, arrow to, label at, alignment)
    let edges = [
        ("edge-bottom", pt(cx, g.y + g.height - 2.0), pt(cx, g.y + g.height - 30.0), pt(cx, g.y + g.height - 40.0), Alignment::Center),
        ("edge-top", pt(cx, g.y + 2.0), pt(cx, g.y + 30.0), pt(cx, g.y + 40.0), Alignment::Center),
        ("edge-left", pt(g.x + 2.0, cy), pt(g.x + 30.0, cy), pt(g.x + 36.0, cy), Alignment::Start),
        ("edge-right", pt(g.x + g.width - 2.0, cy), pt(g.x + g.width - 30.0, cy), pt(g.x + g.width - 36.0, cy), Alignment::End),
    ];
    for (key, a, b, at, align) in edges {
        let what = does(key);
        let c = if set(what) { p.accent } else { alpha(ui::dim(), 0.5) };
        arrow(p, a, b, c);
        if set(what) {
            p.text(short(what, 16), at.x, at.y, ui::SIZE - 3.0, ui::text_colour(), align, false);
        }
    }
    // three fingers
    let (fx, fy) = (560.0, 70.0);
    for dx in [-18.0, 0.0, 18.0] {
        p.circle(fx + dx, fy + if dx == 0.0 { -6.0 } else { 0.0 }, 7.0, Some(alpha(p.accent, 0.35)), Some((p.accent, 1.0)));
    }
    p.text("THREE FINGERS", fx, 18.0, ui::SIZE - 3.0, ui::dim(), Alignment::Center, true);
    let ways = [("three-up", "↑"), ("three-down", "↓"), ("three-left", "←"), ("three-right", "→")];
    for (i, (key, glyph)) in ways.iter().enumerate() {
        let what = does(key);
        let y = 98.0 + i as f32 * 15.0;
        p.text(*glyph, fx - 60.0, y, ui::SIZE - 2.0, if set(what) { p.accent } else { ui::dim() }, Alignment::Center, false);
        p.text(short(what, 20), fx - 48.0, y, ui::SIZE - 3.0, if set(what) { ui::text_colour() } else { ui::dim() }, Alignment::Start, false);
    }
}

fn shortcuts(p: &mut Pen) {
    let rows = [(&["Super", "T"][..], "Terminal"), (&["Super", "Tab"][..], "Overview"), (&["Super", "Shift", "S"][..], "Screenshot")];
    for (i, (keys, what)) in rows.iter().enumerate() {
        let y = 16.0 + i as f32 * 46.0;
        let mut x = 160.0;
        for (j, k) in keys.iter().enumerate() {
            if j > 0 {
                p.text("+", x + 8.0, y + 13.0, ui::SIZE + 2.0, ui::dim(), Alignment::Center, false);
                x += 16.0;
            }
            let w = 22.0 + k.len() as f32 * 8.0;
            p.key(x, y, w, k, j == keys.len() - 1);
            x += w;
        }
        p.dash(pt(x + 12.0, y + 13.0), pt(440.0, y + 13.0), ui::line());
        p.text(*what, 452.0, y + 13.0, ui::SIZE, ui::text_colour(), Alignment::Start, false);
    }
}

/// Kinds of file on the left, the app that opens each on the right.
fn apps(p: &mut Pen, d: &Data) {
    for (i, (kind, app)) in d.apps.iter().take(5).enumerate() {
        let y = 14.0 + i as f32 * 28.0;
        p.rect(140.0, y, 150.0, 22.0, 6.0, Some(ui::surface()), Some((ui::line(), 1.0)));
        p.text(kind.clone(), 152.0, y + 11.0, ui::SIZE - 2.0, ui::dim(), Alignment::Start, false);
        p.line(pt(296.0, y + 11.0), pt(398.0, y + 11.0), alpha(p.accent, 0.6), 1.5);
        p.line(pt(392.0, y + 7.0), pt(398.0, y + 11.0), alpha(p.accent, 0.6), 1.5);
        p.line(pt(392.0, y + 15.0), pt(398.0, y + 11.0), alpha(p.accent, 0.6), 1.5);
        p.rect(404.0, y, 170.0, 22.0, 6.0, Some(if app.is_empty() { ui::panel() } else { alpha(p.accent, 0.15) }), Some((if app.is_empty() { ui::line() } else { p.accent }, 1.0)));
        p.text(if app.is_empty() { "None set".to_string() } else { short(app, 22) }, 416.0, y + 11.0, ui::SIZE - 1.0, if app.is_empty() { ui::dim() } else { ui::text_colour() }, Alignment::Start, false);
    }
}

/// A clock at the time here, a globe with your place, and the weather.
/// Two speech bubbles in different scripts, your language and today's date in your formats.
fn region(p: &mut Pen, d: &Data) {
    let bubble = |p: &mut Pen, x: f32, y: f32, w: f32, fill, label: &str, colour| {
        p.rect(x, y, w, 56.0, 14.0, Some(fill), Some((ui::line(), 1.5)));
        // the tail
        p.line(pt(x + 22.0, y + 56.0), pt(x + 16.0, y + 70.0), ui::line(), 1.5);
        p.line(pt(x + 16.0, y + 70.0), pt(x + 36.0, y + 56.0), ui::line(), 1.5);
        p.text(label.to_string(), x + w / 2.0, y + 28.0, ui::SIZE + 10.0, colour, Alignment::Center, false);
    };
    bubble(p, 270.0, 30.0, 96.0, ui::surface(), "Aa", ui::text_colour());
    bubble(p, 340.0, 62.0, 96.0, alpha(p.accent, 0.18), "Ωλ", p.accent);
    p.label("LANGUAGE", if d.language.is_empty() { "–".to_string() } else { short(&d.language, 30) }, 40.0, 40.0, Alignment::Start);
    p.label("FORMATS", if d.region_date.is_empty() { "–".to_string() } else { d.region_date.clone() }, 660.0, 40.0, Alignment::End);
}

fn time(p: &mut Pen, d: &Data) {
    let (cx, cy, r) = (150.0, 72.0, 52.0);
    p.circle(cx, cy, r, Some(ui::surface()), Some((ui::line(), 1.5)));
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        let inner = if i % 3 == 0 { r - 10.0 } else { r - 6.0 };
        p.line(pt(cx + s * inner, cy - c * inner), pt(cx + s * (r - 3.0), cy - c * (r - 3.0)), ui::dim(), 1.5);
    }
    use chrono::Timelike;
    let now = chrono::Local::now();
    let (h, m) = (now.hour() % 12, now.minute());
    let ha = (h as f32 + m as f32 / 60.0) / 12.0 * std::f32::consts::TAU;
    let ma = m as f32 / 60.0 * std::f32::consts::TAU;
    p.line(pt(cx, cy), pt(cx + ha.sin() * 26.0, cy - ha.cos() * 26.0), ui::text_colour(), 3.0);
    p.line(pt(cx, cy), pt(cx + ma.sin() * 40.0, cy - ma.cos() * 40.0), p.accent, 2.0);
    p.circle(cx, cy, 3.5, Some(p.accent), None);
    let digital = if d.clock_24h { now.format("%H:%M").to_string() } else { now.format("%-I:%M %p").to_string() };
    p.text(digital, cx + r + 14.0, cy, ui::SIZE - 2.0, ui::dim(), Alignment::Start, true);
    p.label("TIMEZONE", if d.zone.is_empty() { "–".to_string() } else { d.zone.clone() }, cx, 140.0, Alignment::Center);

    // globe
    let (gx, gy, gr) = (350.0, 72.0, 48.0);
    p.circle(gx, gy, gr, Some(ui::surface()), Some((ui::line(), 1.5)));
    for k in [0.35, 0.75] {
        let e = Path::new(|b| b.ellipse(Elliptical { center: pt(gx, gy), radii: Vector::new(gr * k, gr), rotation: Radians(0.0), start_angle: Radians(0.0), end_angle: Radians(std::f32::consts::TAU) }));
        p.stroke(&e, ui::line(), 1.0);
    }
    for dy in [-24.0, 0.0, 24.0] {
        let half = (gr * gr - dy * dy).sqrt();
        p.line(pt(gx - half, gy + dy), pt(gx + half, gy + dy), ui::line(), 1.0);
    }
    let (px, py) = (gx + 12.0, gy - 14.0);
    p.circle(px, py - 8.0, 7.0, Some(p.accent), None);
    let pin = Path::new(|b| {
        b.move_to(pt(px - 6.0, py - 5.0));
        b.line_to(pt(px, py + 6.0));
        b.line_to(pt(px + 6.0, py - 5.0));
        b.close();
    });
    p.f.fill(&pin, p.accent);
    p.circle(px, py - 8.0, 2.5, Some(ui::panel()), None);
    p.label("LOCATION", "For the weather", gx, 140.0, Alignment::Center);

    // weather: a sun behind a cloud
    let (sx, sy) = (548.0, 58.0);
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU;
        p.line(pt(sx + a.cos() * 24.0, sy + a.sin() * 24.0), pt(sx + a.cos() * 32.0, sy + a.sin() * 32.0), p.accent, 2.0);
    }
    p.circle(sx, sy, 18.0, Some(p.accent), None);
    let cloud = Path::new(|b| {
        b.move_to(pt(sx - 10.0, sy + 36.0));
        b.arc(Arc { center: pt(sx - 6.0, sy + 24.0), radius: 13.0, start_angle: Radians(2.2), end_angle: Radians(4.9) });
        b.arc(Arc { center: pt(sx + 14.0, sy + 16.0), radius: 18.0, start_angle: Radians(3.6), end_angle: Radians(6.1) });
        b.arc(Arc { center: pt(sx + 36.0, sy + 26.0), radius: 11.0, start_angle: Radians(4.4), end_angle: Radians(7.6) });
        b.close();
    });
    p.f.fill(&cloud, ui::surface2());
    p.stroke(&cloud, ui::line(), 1.0);
    p.label("WEATHER", "In the bar", sx + 10.0, 140.0, Alignment::Center);
}

/// A tern over the water.
fn about(p: &mut Pen) {
    let (cx, cy) = (350.0, 62.0);
    let bird = Path::new(|b| {
        b.move_to(pt(cx - 70.0, cy + 6.0));
        b.quadratic_curve_to(pt(cx - 30.0, cy - 2.0), pt(cx, cy + 6.0));
        b.quadratic_curve_to(pt(cx - 30.0, cy - 54.0), pt(cx - 110.0, cy - 40.0));
        b.quadratic_curve_to(pt(cx - 40.0, cy - 26.0), pt(cx + 8.0, cy + 2.0));
        b.quadratic_curve_to(pt(cx + 60.0, cy - 50.0), pt(cx + 140.0, cy - 58.0));
        b.quadratic_curve_to(pt(cx + 60.0, cy - 20.0), pt(cx + 22.0, cy + 8.0));
        b.quadratic_curve_to(pt(cx + 44.0, cy + 6.0), pt(cx + 64.0, cy + 12.0));
        b.quadratic_curve_to(pt(cx + 30.0, cy + 18.0), pt(cx, cy + 16.0));
        b.line_to(pt(cx - 60.0, cy + 30.0));
        b.line_to(pt(cx - 40.0, cy + 14.0));
        b.close();
    });
    p.f.fill(&bird, alpha(ui::text_colour(), 0.9));
    p.stroke(&bird, ui::panel(), 1.0);
    p.circle(cx + 46.0, cy + 9.0, 1.8, Some(ui::panel()), None);
    let beak = Path::new(|b| {
        b.move_to(pt(cx + 62.0, cy + 9.0));
        b.line_to(pt(cx + 82.0, cy + 13.0));
        b.line_to(pt(cx + 62.0, cy + 14.0));
        b.close();
    });
    p.f.fill(&beak, p.accent);
    for (i, y) in [118.0, 130.0, 142.0].iter().enumerate() {
        let wave = Path::new(|b| {
            let x0 = 150.0 + i as f32 * 20.0;
            b.move_to(pt(x0, *y));
            let mut x = x0;
            while x < 550.0 - i as f32 * 20.0 {
                b.quadratic_curve_to(pt(x + 10.0, y - 5.0), pt(x + 20.0, *y));
                b.quadratic_curve_to(pt(x + 30.0, y + 5.0), pt(x + 40.0, *y));
                x += 40.0;
            }
        });
        p.stroke(&wave, alpha(p.accent, 0.7 - i as f32 * 0.2), 1.5);
    }
}
