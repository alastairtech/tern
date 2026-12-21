//! The side panel's weather, drawn and moving: the sun's rays turning, the moon with stars
//! twinkling, clouds drifting, rain and snow falling from them, lightning flickering and fog
//! sliding by. Drawn afresh each frame from the time; the shell asks for frames only while the
//! overview shows it.

use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, path::Arc};
use iced::{Color, Point, Radians, Rectangle, Renderer, Theme, Vector, mouse};

use crate::theme;

/// What the weather looks like, from Open-Meteo's code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scene {
    Sun,
    Moon,
    /// The sun or the moon behind a cloud.
    Partly { day: bool },
    Cloud,
    Fog,
    /// How many drops at once, and how fast they fall (in heights a second).
    Rain { drops: u8, speed: f32 },
    Snow { flakes: u8 },
    Storm,
    Unknown,
}

impl Scene {
    pub fn of(code: u8, is_day: bool) -> Scene {
        match code {
            0 | 1 if is_day => Scene::Sun,
            0 | 1 => Scene::Moon,
            2 => Scene::Partly { day: is_day },
            3 => Scene::Cloud,
            45 | 48 => Scene::Fog,
            51..=57 => Scene::Rain { drops: 4, speed: 0.9 },
            61 | 80 => Scene::Rain { drops: 5, speed: 1.3 },
            63 | 66 | 81 => Scene::Rain { drops: 7, speed: 1.6 },
            65 | 67 | 82 => Scene::Rain { drops: 10, speed: 2.0 },
            71 | 77 | 85 => Scene::Snow { flakes: 5 },
            73 | 75 | 86 => Scene::Snow { flakes: 8 },
            95..=99 => Scene::Storm,
            _ => Scene::Unknown,
        }
    }

    /// Whether it moves at all (so frames are worth asking for).
    pub fn moves(self) -> bool {
        self != Scene::Unknown
    }
}

/// The icon at `t` seconds.
pub struct Icon {
    pub scene: Scene,
    pub t: f32,
}

impl<Message> canvas::Program<Message> for Icon {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        draw(&mut f, self.scene, self.t);
        vec![f.into_geometry()]
    }
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a.clamp(0.0, 1.0), ..c }
}

/// A smooth 0..1 wave with period `p` seconds, offset by `phase` (0..1).
fn wave(t: f32, p: f32, phase: f32) -> f32 {
    0.5 + 0.5 * ((t / p + phase) * std::f32::consts::TAU).sin()
}

fn draw(f: &mut Frame, scene: Scene, t: f32) {
    let (w, h) = (f.width(), f.height());
    let s = w.min(h);
    let accent = theme::accent();
    match scene {
        Scene::Sun => sun(f, Point::new(w / 2.0, h / 2.0), s * 0.21, t, 1.0),
        Scene::Moon => {
            moon(f, Point::new(w * 0.46, h * 0.52), s * 0.3, accent);
            stars(f, &[(0.8, 0.22, 0.0), (0.9, 0.62, 0.35), (0.16, 0.2, 0.7)], t);
        }
        Scene::Partly { day } => {
            let at = Point::new(w * 0.36, h * 0.36);
            if day {
                sun(f, at, s * 0.17, t, 0.8);
            } else {
                moon(f, at, s * 0.22, accent);
                stars(f, &[(0.84, 0.18, 0.2)], t);
            }
            cloud(f, Point::new(w * 0.58 + drift(t, 1.5), h * 0.66), s * 0.3, front());
        }
        Scene::Cloud => {
            cloud(f, Point::new(w * 0.36 - drift(t, 1.2), h * 0.42), s * 0.24, back());
            cloud(f, Point::new(w * 0.56 + drift(t, 1.6), h * 0.6), s * 0.3, front());
        }
        Scene::Fog => {
            cloud(f, Point::new(w * 0.5, h * 0.36), s * 0.26, back());
            for (i, y) in [0.62, 0.76, 0.9].into_iter().enumerate() {
                let dx = (wave(t, 4.0 + i as f32, i as f32 * 0.3) - 0.5) * w * 0.18;
                let (x0, x1) = (w * (0.14 + 0.06 * i as f32) + dx, w * (0.86 - 0.08 * (2 - i) as f32) + dx);
                let line = Path::line(Point::new(x0, h * y), Point::new(x1, h * y));
                f.stroke(&line, round(Stroke::default().with_color(alpha(theme::text(), 0.55 + 0.25 * wave(t, 3.0, i as f32 * 0.4))).with_width(s * 0.07)));
            }
        }
        Scene::Rain { drops, speed } => {
            rain(f, drops, speed, t, accent);
            cloud(f, Point::new(w * 0.5 + drift(t, 1.0), h * 0.4), s * 0.3, front());
        }
        Scene::Snow { flakes } => {
            snow(f, flakes, t);
            cloud(f, Point::new(w * 0.5 + drift(t, 1.0), h * 0.38), s * 0.3, front());
        }
        Scene::Storm => {
            rain(f, 6, 1.8, t, alpha(theme::text(), 0.7));
            cloud(f, Point::new(w * 0.5 + drift(t, 0.8), h * 0.38), s * 0.3, alpha(theme::dim(), 1.0));
            bolt(f, t, accent);
        }
        Scene::Unknown => f.fill(&Path::circle(Point::new(w / 2.0, h / 2.0), s * 0.06), theme::dim()),
    }
}

/// Clouds sway a little side to side, `amp` pixels at most.
fn drift(t: f32, amp: f32) -> f32 {
    (wave(t, 6.0, 0.0) - 0.5) * 2.0 * amp
}

fn front() -> Color {
    alpha(theme::text(), 0.92)
}

fn back() -> Color {
    alpha(theme::dim(), 0.85)
}

fn round(s: Stroke<'static>) -> Stroke<'static> {
    Stroke { line_cap: canvas::LineCap::Round, line_join: canvas::LineJoin::Round, ..s }
}

/// The sun: a glow that breathes, eight rays turning slowly and growing in turn, and its disc.
fn sun(f: &mut Frame, c: Point, r: f32, t: f32, strength: f32) {
    let accent = theme::accent();
    f.fill(&Path::circle(c, r * (1.55 + 0.15 * wave(t, 3.0, 0.0))), alpha(accent, 0.16 * strength));
    let turn = t * 0.35;
    for i in 0..8 {
        let a = turn + i as f32 * std::f32::consts::TAU / 8.0;
        let len = r * (0.45 + 0.25 * wave(t, 1.8, i as f32 / 8.0));
        let (dx, dy) = (a.cos(), a.sin());
        let from = Point::new(c.x + dx * r * 1.35, c.y + dy * r * 1.35);
        let to = Point::new(from.x + dx * len, from.y + dy * len);
        f.stroke(&Path::line(from, to), round(Stroke::default().with_color(alpha(accent, strength)).with_width(r * 0.28)));
    }
    f.fill(&Path::circle(c, r), alpha(accent, strength));
}

/// A crescent: the disc less a second disc of the same size, set up and to the right.
fn moon(f: &mut Frame, c: Point, r: f32, colour: Color) {
    let d = r * 0.9;
    // the two circles meet where x = d/2 (in the circle's own frame, the bite to the right)
    let h = (r * r - d * d / 4.0).max(0.0).sqrt();
    let a = h.atan2(d / 2.0);
    let path = Path::new(|b| {
        // round the outside, from the top meeting point the long way to the bottom one
        b.arc(Arc { center: Point::ORIGIN, radius: r, start_angle: Radians(a), end_angle: Radians(std::f32::consts::TAU - a) });
        // and back round the inside of the bite
        b.arc(Arc { center: Point::new(d, 0.0), radius: r, start_angle: Radians(std::f32::consts::PI + a), end_angle: Radians(std::f32::consts::PI - a) });
        b.close();
    });
    f.with_save(|f| {
        f.translate(Vector::new(c.x, c.y));
        f.rotate(-0.5);
        f.fill(&path, colour);
    });
}

/// Small four-pointed stars at (x, y) as parts of the frame, each twinkling on its own beat.
fn stars(f: &mut Frame, at: &[(f32, f32, f32)], t: f32) {
    let s = f.width().min(f.height());
    for &(x, y, phase) in at {
        let k = wave(t, 2.2, phase);
        let (c, r) = (Point::new(f.width() * x, f.height() * y), s * (0.04 + 0.05 * k));
        let star = Path::new(|b| {
            b.move_to(Point::new(c.x, c.y - r));
            b.line_to(Point::new(c.x + r * 0.28, c.y - r * 0.28));
            b.line_to(Point::new(c.x + r, c.y));
            b.line_to(Point::new(c.x + r * 0.28, c.y + r * 0.28));
            b.line_to(Point::new(c.x, c.y + r));
            b.line_to(Point::new(c.x - r * 0.28, c.y + r * 0.28));
            b.line_to(Point::new(c.x - r, c.y));
            b.line_to(Point::new(c.x - r * 0.28, c.y - r * 0.28));
            b.close();
        });
        f.fill(&star, alpha(theme::text(), 0.35 + 0.6 * k));
    }
}

/// A cloud `r` across (half its width), its flat base through `c`: three puffs on a rounded bar.
fn cloud(f: &mut Frame, c: Point, r: f32, colour: Color) {
    let base = r * 0.42;
    let shape = Path::new(|b| {
        b.rounded_rectangle(Point::new(c.x - r, c.y - base), iced::Size::new(r * 2.0, base * 1.1), (base * 0.55).into());
        b.circle(Point::new(c.x - r * 0.42, c.y - base * 0.9), r * 0.42);
        b.circle(Point::new(c.x + r * 0.12, c.y - base * 1.35), r * 0.56);
        b.circle(Point::new(c.x + r * 0.62, c.y - base * 0.8), r * 0.36);
    });
    f.fill(&shape, colour);
}

/// Drops falling from under the cloud, each on its own place and phase, fading as they go.
fn rain(f: &mut Frame, drops: u8, speed: f32, t: f32, colour: Color) {
    let (w, h) = (f.width(), f.height());
    let (top, bottom) = (h * 0.42, h);
    for i in 0..drops {
        let k = i as f32 / drops as f32;
        let x = w * (0.24 + 0.52 * ((k * 7.31).fract()));
        let p = (t * speed + (k * 3.7).fract()).fract();
        let y = top + (bottom - top) * p;
        let len = h * 0.13;
        // slanting a little, as if blown
        let line = Path::line(Point::new(x + len * 0.25, y), Point::new(x, y + len));
        f.stroke(&line, round(Stroke::default().with_color(alpha(colour, 1.0 - p * 0.8)).with_width(w.min(h) * 0.05)));
    }
}

/// Flakes floating down, swaying side to side.
fn snow(f: &mut Frame, flakes: u8, t: f32) {
    let (w, h) = (f.width(), f.height());
    let (top, bottom) = (h * 0.4, h);
    for i in 0..flakes {
        let k = i as f32 / flakes as f32;
        let p = (t * 0.32 + (k * 5.3).fract()).fract();
        let x = w * (0.22 + 0.56 * ((k * 3.17).fract())) + (wave(t, 2.4, k) - 0.5) * w * 0.1;
        let y = top + (bottom - top) * p;
        f.fill(&Path::circle(Point::new(x, y), w.min(h) * (0.04 + 0.02 * (k * 9.1).fract())), alpha(theme::text(), 1.0 - p * 0.7));
    }
}

/// A bolt under the cloud that flashes twice, then waits.
fn bolt(f: &mut Frame, t: f32, colour: Color) {
    let p = t % 3.4;
    let on = if p < 0.1 {
        1.0
    } else if (0.18..0.3).contains(&p) {
        0.7
    } else {
        0.0
    };
    if on == 0.0 {
        return;
    }
    let (w, h) = (f.width(), f.height());
    let bolt = Path::new(|b| {
        b.move_to(Point::new(w * 0.54, h * 0.44));
        b.line_to(Point::new(w * 0.4, h * 0.72));
        b.line_to(Point::new(w * 0.5, h * 0.72));
        b.line_to(Point::new(w * 0.42, h * 0.98));
        b.line_to(Point::new(w * 0.64, h * 0.62));
        b.line_to(Point::new(w * 0.53, h * 0.62));
        b.line_to(Point::new(w * 0.62, h * 0.44));
        b.close();
    });
    f.fill(&Path::circle(Point::new(w * 0.52, h * 0.66), w.min(h) * 0.45), alpha(colour, 0.12 * on));
    f.fill(&bolt, alpha(colour, on));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_from_codes() {
        assert_eq!(Scene::of(0, true), Scene::Sun);
        assert_eq!(Scene::of(1, false), Scene::Moon);
        assert_eq!(Scene::of(2, false), Scene::Partly { day: false });
        assert_eq!(Scene::of(48, true), Scene::Fog);
        assert!(matches!(Scene::of(65, true), Scene::Rain { drops: 10, .. }));
        assert!(matches!(Scene::of(73, true), Scene::Snow { .. }));
        assert_eq!(Scene::of(96, true), Scene::Storm);
        assert!(!Scene::of(42, true).moves());
    }

    #[test]
    fn waves_stay_in_range() {
        for i in 0..200 {
            let v = wave(i as f32 * 0.137, 1.7, 0.3);
            assert!((0.0..=1.0).contains(&v));
        }
    }
}
