//! Home's picture of this computer: a laptop in exploded view (the lid, the keyboard deck, and
//! the parts under it), with callouts giving the live figures. Each part leads to its page.

use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, mouse};

use crate::ui;
use crate::{Message, Page, system};

/// The canvas's height.
pub const HEIGHT: f32 = 340.0;

/// What the callouts say, read from the System page's info.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub display: (String, String),
    pub input: (String, String),
    pub battery: (String, String),
    pub cpu: (String, String),
    pub memory: (String, String),
    pub storage: (String, String),
    /// 0–1, for the battery's fill; None when there is no battery.
    pub charge: Option<f32>,
    /// 0–1 of memory and storage in use, for their bars.
    pub memory_used: Option<f32>,
    pub storage_used: Option<f32>,
}

impl Spec {
    pub fn of(info: &Option<system::Info>) -> Spec {
        let Some(i) = info else {
            let reading = || ("Reading…".to_string(), String::new());
            return Spec { display: reading(), input: reading(), battery: reading(), cpu: reading(), memory: reading(), storage: reading(), ..Default::default() };
        };
        let display = match i.displays.len() {
            0 => ("No display found".into(), String::new()),
            1 => (i.displays[0].split(" · ").nth(1).unwrap_or(&i.displays[0]).to_string(), i.displays[0].split(" · ").next().unwrap_or("").to_string()),
            n => (format!("{n} displays"), i.displays.iter().map(|d| d.split(" · ").next().unwrap_or("")).collect::<Vec<_>>().join(", ")),
        };
        let battery = match &i.battery {
            Some((p, st)) => (format!("{p}%"), st.clone()),
            None => ("Plugged in".into(), "No battery".into()),
        };
        let gb = |(u, t): (u64, u64)| (u as f32 / t.max(1) as f32).clamp(0.0, 1.0);
        Spec {
            display,
            input: ("Keyboard & touchpad".into(), "Layout, pointer, tapping".into()),
            battery,
            cpu: (if i.cpu.is_empty() { "Processor".into() } else { i.cpu.clone() }, format!("{} threads{}", i.threads, i.gpus.first().map(|g| format!(" · {g}")).unwrap_or_default())),
            memory: i.memory.map(|(u, t)| (system::size(t), format!("{} in use", system::size(u)))).unwrap_or(("–".into(), String::new())),
            storage: i.disk.map(|(u, t)| (system::size(t), format!("{} free", system::size(t.saturating_sub(u))))).unwrap_or(("–".into(), String::new())),
            charge: i.battery.as_ref().map(|(p, _)| *p as f32 / 100.0),
            memory_used: i.memory.map(gb),
            storage_used: i.disk.map(gb),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Display,
    Input,
    Battery,
    Cpu,
    Memory,
    Storage,
}

impl Part {
    const ALL: [Part; 6] = [Part::Display, Part::Input, Part::Battery, Part::Cpu, Part::Memory, Part::Storage];
    fn title(self) -> &'static str {
        match self {
            Part::Display => "DISPLAY",
            Part::Input => "INPUT",
            Part::Battery => "BATTERY",
            Part::Cpu => "PROCESSOR",
            Part::Memory => "MEMORY",
            Part::Storage => "STORAGE",
        }
    }
    fn page(self) -> Page {
        match self {
            Part::Display => Page::Displays,
            Part::Input => Page::Input,
            Part::Battery => Page::Power,
            _ => Page::System,
        }
    }
    /// Callouts on the left of the laptop, or the right.
    fn left(self) -> bool {
        matches!(self, Part::Display | Part::Input | Part::Battery)
    }
}

pub struct Laptop {
    pub spec: Spec,
}

/// Where everything sits for a canvas of this size.
struct Layout {
    cx: f32,
    /// The lid's rectangle.
    screen: Rectangle,
    /// The deck's back and front widths and depth, and where its back edge is.
    back: f32,
    front: f32,
    depth: f32,
    top: f32,
    /// How far below the deck the parts float.
    drop: f32,
    /// Where the left callouts end and the right ones start.
    left_edge: f32,
    right_edge: f32,
}

impl Layout {
    fn new(size: Size) -> Layout {
        let width = (size.width * 0.4).clamp(240.0, 360.0);
        let back = width * 0.84;
        let sh = (back * 0.52).min(150.0);
        let cx = size.width / 2.0;
        let screen = Rectangle { x: cx - back / 2.0, y: 10.0, width: back, height: sh };
        let top = screen.y + sh;
        Layout { cx, screen, back, front: width, depth: 52.0, top, drop: 100.0, left_edge: cx - width / 2.0 - 18.0, right_edge: cx + width / 2.0 + 18.0 }
    }

    /// A point on the deck (u across, v from back to front), `dy` below it.
    fn at(&self, u: f32, v: f32, dy: f32) -> Point {
        let w = self.back + (self.front - self.back) * v;
        Point::new(self.cx + (u - 0.5) * w, self.top + v * self.depth + dy)
    }

    fn quad(&self, u0: f32, v0: f32, u1: f32, v1: f32, dy: f32) -> Path {
        let (a, b, c, d) = (self.at(u0, v0, dy), self.at(u1, v0, dy), self.at(u1, v1, dy), self.at(u0, v1, dy));
        Path::new(|p| {
            p.move_to(a);
            p.line_to(b);
            p.line_to(c);
            p.line_to(d);
            p.close();
        })
    }

    /// Each part's outline (u0, v0, u1, v1, dy) on the deck or the layer under it.
    fn part(&self, part: Part) -> (f32, f32, f32, f32, f32) {
        match part {
            Part::Display => (0.0, 0.0, 0.0, 0.0, 0.0),
            Part::Input => (0.08, 0.08, 0.92, 0.94, 0.0),
            Part::Battery => (0.08, 0.56, 0.92, 0.94, self.drop),
            Part::Cpu => (0.36, 0.14, 0.5, 0.44, self.drop),
            Part::Memory => (0.56, 0.1, 0.72, 0.46, self.drop),
            Part::Storage => (0.78, 0.14, 0.93, 0.34, self.drop),
        }
    }

    /// Where a part's callout line starts.
    fn anchor(&self, part: Part) -> Point {
        if part == Part::Display {
            return Point::new(self.screen.x + self.screen.width * 0.18, self.screen.y + self.screen.height * 0.35);
        }
        let (u0, v0, u1, v1, dy) = self.part(part);
        let u = if part.left() { u0 + 0.06 } else { (u0 + u1) / 2.0 };
        self.at(u, (v0 + v1) / 2.0, dy)
    }

    /// The callout's label: its top-left corner (top-right on the left side).
    fn label_y(&self, part: Part) -> f32 {
        match part {
            Part::Display => self.screen.y + 30.0,
            Part::Input => self.top + 10.0,
            Part::Battery => self.top + self.drop + 26.0,
            Part::Cpu => self.top + self.drop - 70.0,
            Part::Memory => self.top + self.drop - 18.0,
            Part::Storage => self.top + self.drop + 34.0,
        }
    }

    fn label_box(&self, part: Part, size: Size) -> Rectangle {
        let y = self.label_y(part) - 8.0;
        if part.left() { Rectangle { x: 0.0, y, width: self.left_edge, height: 48.0 } } else { Rectangle { x: self.right_edge, y, width: size.width - self.right_edge, height: 48.0 } }
    }

    /// The part under the cursor: its callout or its drawing.
    fn hit(&self, p: Point, size: Size) -> Option<Part> {
        Part::ALL.into_iter().find(|&part| {
            if self.label_box(part, size).contains(p) {
                return true;
            }
            if part == Part::Display {
                return self.screen.contains(p);
            }
            let (u0, v0, u1, v1, dy) = self.part(part);
            let (a, c) = (self.at(u0, v0, dy), self.at(u1, v1, dy));
            let lo = self.at(u0, v1, dy).x.min(a.x);
            let hi = self.at(u1, v1, dy).x.max(self.at(u1, v0, dy).x);
            p.x >= lo && p.x <= hi && p.y >= a.y && p.y <= c.y
        })
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Cut text to about `width` px of 7.5 px characters.
fn fit(s: &str, width: f32) -> String {
    let max = (width / 7.5).max(4.0) as usize;
    if s.chars().count() <= max { s.to_string() } else { s.chars().take(max - 1).collect::<String>() + "…" }
}

impl canvas::Program<Message> for Laptop {
    type State = Option<Part>;

    fn update(&self, hover: &mut Option<Part>, event: &canvas::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let l = Layout::new(bounds.size());
        let now = cursor.position_in(bounds).and_then(|p| l.hit(p, bounds.size()));
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => now.map(|p| canvas::Action::publish(Message::Page(p.page())).and_capture()),
            canvas::Event::Mouse(_) if now != *hover => {
                *hover = now;
                Some(canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn mouse_interaction(&self, hover: &Option<Part>, _bounds: Rectangle, _cursor: mouse::Cursor) -> mouse::Interaction {
        if hover.is_some() { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }

    fn draw(&self, hover: &Option<Part>, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let size = bounds.size();
        let l = Layout::new(size);
        let accent = ui::accent();
        let mut f = Frame::new(renderer, size);
        let line = |c: Color, w: f32| Stroke::default().with_color(c).with_width(w);
        let lit = |p: Part| *hover == Some(p);
        let edge = |p: Part| if lit(p) { accent } else { ui::line() };

        // the exploded view's guides: the deck's corners dropped to the layer of parts
        let dashed = Stroke { line_dash: LineDash { segments: &[3.0, 4.0], offset: 0 }, ..line(with_alpha(ui::dim(), 0.5), 1.0) };
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            f.stroke(&Path::line(l.at(u, v, 8.0), l.at(u, v, l.drop)), dashed);
        }
        let layer = l.quad(0.0, 0.0, 1.0, 1.0, l.drop);
        f.fill(&layer, with_alpha(ui::surface(), 0.6));
        f.stroke(&layer, dashed);

        // the parts under the deck
        let part_fill = |p: Part| if lit(p) { with_alpha(accent, 0.3) } else { ui::surface2() };
        let (u0, v0, u1, v1, dy) = l.part(Part::Battery);
        let battery = l.quad(u0, v0, u1, v1, dy);
        f.fill(&battery, part_fill(Part::Battery));
        if let Some(c) = self.spec.charge {
            f.fill(&l.quad(u0, v0, u0 + (u1 - u0) * c.clamp(0.02, 1.0), v1, dy), with_alpha(accent, if lit(Part::Battery) { 0.75 } else { 0.45 }));
        }
        for i in 1..4 {
            let u = u0 + (u1 - u0) * i as f32 / 4.0;
            f.stroke(&Path::line(l.at(u, v0, dy), l.at(u, v1, dy)), line(with_alpha(ui::panel(), 0.7), 1.0));
        }
        f.stroke(&battery, line(edge(Part::Battery), 1.0));

        let (u0, v0, u1, v1, dy) = l.part(Part::Cpu);
        let cpu = l.quad(u0, v0, u1, v1, dy);
        f.fill(&cpu, part_fill(Part::Cpu));
        f.fill(&l.quad(u0 + 0.025, v0 + 0.06, u1 - 0.025, v1 - 0.06, dy), with_alpha(accent, if lit(Part::Cpu) { 0.9 } else { 0.55 }));
        f.stroke(&cpu, line(edge(Part::Cpu), 1.0));

        let (u0, v0, u1, v1, dy) = l.part(Part::Memory);
        let used = self.spec.memory_used.unwrap_or(0.0);
        for (a, b) in [(u0, u0 + 0.06), (u1 - 0.06, u1)] {
            let stick = l.quad(a, v0, b, v1, dy);
            f.fill(&stick, part_fill(Part::Memory));
            f.fill(&l.quad(a, v1 - (v1 - v0) * used, b, v1, dy), with_alpha(accent, 0.35));
            f.stroke(&stick, line(edge(Part::Memory), 1.0));
        }

        let (u0, v0, u1, v1, dy) = l.part(Part::Storage);
        let ssd = l.quad(u0, v0, u1, v1, dy);
        f.fill(&ssd, part_fill(Part::Storage));
        f.fill(&l.quad(u0, v0, u0 + (u1 - u0) * self.spec.storage_used.unwrap_or(0.0), v1, dy), with_alpha(accent, 0.35));
        f.stroke(&ssd, line(edge(Part::Storage), 1.0));

        // the deck: its front edge, top, keys and touchpad
        let deck = l.quad(0.0, 0.0, 1.0, 1.0, 0.0);
        let (fl, fr) = (l.at(0.0, 1.0, 0.0), l.at(1.0, 1.0, 0.0));
        f.fill(
            &Path::new(|p| {
                p.move_to(fl);
                p.line_to(fr);
                p.line_to(Point::new(fr.x - 4.0, fr.y + 7.0));
                p.line_to(Point::new(fl.x + 4.0, fl.y + 7.0));
                p.close();
            }),
            ui::sidebar(),
        );
        f.fill(&deck, ui::surface());
        f.stroke(&deck, line(ui::line(), 1.0));
        let keys = if lit(Part::Input) { with_alpha(accent, 0.45) } else { ui::surface2() };
        let (rows, cols) = (5, 14);
        for r in 0..rows {
            for c in 0..cols {
                let (ka, kb) = (0.1 + 0.8 * c as f32 / cols as f32, 0.1 + 0.8 * (c + 1) as f32 / cols as f32 - 0.008);
                let (va, vb) = (0.08 + 0.5 * r as f32 / rows as f32, 0.08 + 0.5 * (r + 1) as f32 / rows as f32 - 0.025);
                // the space bar takes the middle of the last row
                if r == rows - 1 && (5..9).contains(&c) {
                    if c == 5 {
                        f.fill(&l.quad(ka, va, 0.1 + 0.8 * 9.0 / cols as f32 - 0.008, vb, 0.0), keys);
                    }
                    continue;
                }
                f.fill(&l.quad(ka, va, kb, vb, 0.0), keys);
            }
        }
        let pad = l.quad(0.37, 0.66, 0.63, 0.94, 0.0);
        f.fill(&pad, if lit(Part::Input) { with_alpha(accent, 0.3) } else { ui::surface2() });
        f.stroke(&pad, line(edge(Part::Input), 1.0));

        // the lid: a bezel, and on the screen Tern itself (tiled windows over UniBar)
        let s = l.screen;
        let lid = Path::rounded_rectangle(s.position(), s.size(), 8.0.into());
        f.fill(&lid, ui::sidebar());
        f.stroke(&lid, line(edge(Part::Display), if lit(Part::Display) { 2.0 } else { 1.0 }));
        let glass = Rectangle { x: s.x + 8.0, y: s.y + 8.0, width: s.width - 16.0, height: s.height - 14.0 };
        f.fill_rectangle(glass.position(), glass.size(), ui::panel());
        let bar_h = 7.0;
        let gap = 4.0;
        let area = Rectangle { x: glass.x + gap, y: glass.y + gap, width: glass.width - gap * 2.0, height: glass.height - bar_h - gap * 3.0 };
        let wide = area.width * 0.55;
        let tiles = [
            Rectangle { x: area.x, y: area.y, width: wide - gap / 2.0, height: area.height },
            Rectangle { x: area.x + wide + gap / 2.0, y: area.y, width: area.width - wide - gap / 2.0, height: area.height * 0.55 - gap / 2.0 },
            Rectangle { x: area.x + wide + gap / 2.0, y: area.y + area.height * 0.55 + gap / 2.0, width: area.width - wide - gap / 2.0, height: area.height * 0.45 - gap / 2.0 },
        ];
        for (i, t) in tiles.iter().enumerate() {
            let tile = Path::rounded_rectangle(t.position(), t.size(), 3.0.into());
            f.fill(&tile, if i == 0 { with_alpha(accent, if lit(Part::Display) { 0.3 } else { 0.16 }) } else { ui::surface() });
            f.stroke(&tile, line(if i == 0 { with_alpha(accent, 0.8) } else { ui::line() }, 1.0));
        }
        f.fill_rectangle(Point::new(glass.x, glass.y + glass.height - bar_h - gap), Size::new(glass.width, bar_h + gap), ui::surface());
        for i in 0..4 {
            f.fill_rectangle(Point::new(glass.x + 6.0 + i as f32 * 6.0, glass.y + glass.height - bar_h / 2.0 - gap / 2.0 - 1.5), Size::new(3.0, 3.0), if i == 0 { accent } else { ui::dim() });
        }

        // the callouts
        for part in Part::ALL {
            let (title, value, detail) = match part {
                Part::Display => (part.title(), &self.spec.display.0, &self.spec.display.1),
                Part::Input => (part.title(), &self.spec.input.0, &self.spec.input.1),
                Part::Battery => (part.title(), &self.spec.battery.0, &self.spec.battery.1),
                Part::Cpu => (part.title(), &self.spec.cpu.0, &self.spec.cpu.1),
                Part::Memory => (part.title(), &self.spec.memory.0, &self.spec.memory.1),
                Part::Storage => (part.title(), &self.spec.storage.0, &self.spec.storage.1),
            };
            let on = lit(part);
            let colour = if on { accent } else { with_alpha(ui::dim(), 0.8) };
            let a = l.anchor(part);
            let y = l.label_y(part) + 6.0;
            let (elbow, end) = if part.left() { (Point::new(l.left_edge + 8.0, y), Point::new(l.left_edge - 4.0, y)) } else { (Point::new(l.right_edge - 8.0, y), Point::new(l.right_edge + 4.0, y)) };
            f.stroke(
                &Path::new(|p| {
                    p.move_to(a);
                    p.line_to(elbow);
                    p.line_to(end);
                }),
                line(colour, 1.0),
            );
            f.fill(&Path::circle(a, if on { 3.5 } else { 2.5 }), colour);

            let room = if part.left() { l.left_edge - 16.0 } else { size.width - l.right_edge - 16.0 };
            let (x, align) = if part.left() { (l.left_edge - 10.0, iced::Alignment::End) } else { (l.right_edge + 10.0, iced::Alignment::Start) };
            let words = |content: String, dy: f32, px: f32, c: Color, font: iced::Font| Text {
                content,
                position: Point::new(x, l.label_y(part) + dy),
                color: c,
                size: px.into(),
                font,
                align_x: align.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Text::default()
            };
            f.fill_text(words(title.to_string(), 0.0, ui::SIZE - 3.0, if on { accent } else { ui::dim() }, ui::mono()));
            f.fill_text(words(fit(value, room), 16.0, ui::SIZE, ui::text_colour(), ui::font()));
            if !detail.is_empty() {
                f.fill_text(words(fit(detail, room), 32.0, ui::SIZE - 2.0, ui::dim(), ui::font()));
            }
        }
        vec![f.into_geometry()]
    }
}
