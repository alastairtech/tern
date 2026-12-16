//! The Sound page's drawing: the spectrum of what's playing (tern_common::spectrum), big,
//! with a reflection under the bars, what's playing and where, and the equalizer's curve.

use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text, gradient};
use iced::{Alignment, Color, Point, Rectangle, Renderer, Size, Theme, mouse};
use tern_common::spectrum::{BARS, Bars, HIGH, LOW, x_of};

use crate::Message;
use crate::ui;

/// The stream's name, so the page doesn't list it as an app recording.
pub const NAME: &str = "Tern Settings spectrum";

/// The drawing: the bars, with what's playing and where.
pub struct Spectrum {
    pub bars: Bars,
    /// "Spotify, Firefox", or empty when nothing is.
    pub playing: String,
    /// The output's name, and its volume (or "Muted").
    pub output: String,
    pub volume: String,
    /// The equalizer's bands, when it's on and not flat.
    pub eq: Option<[f32; 10]>,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

impl canvas::Program<Message> for Spectrum {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let accent = ui::accent();
        let light = mix(accent, Color::WHITE, 0.55);
        let (pad, base) = (20.0, h * 0.72);
        let room = base - 34.0;
        let slot = (w - 2.0 * pad) / BARS as f32;
        let bw = (slot * 0.64).max(1.5);
        let text = |f: &mut Frame, s: String, x: f32, y: f32, size: f32, c: Color, align: Alignment, mono: bool| {
            f.fill_text(Text {
                content: s,
                position: Point::new(x, y),
                color: c,
                size: size.into(),
                font: if mono { ui::mono() } else { ui::font() },
                align_x: align.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Text::default()
            });
        };
        // the floor the bars stand on
        f.stroke(&Path::line(Point::new(pad, base + 0.5), Point::new(w - pad, base + 0.5)), Stroke::default().with_color(Color { a: 0.6, ..ui::line() }).with_width(1.0));
        for i in 0..BARS {
            let l = self.bars.level.get(i).copied().unwrap_or(0.0);
            let cap = self.bars.cap.get(i).copied().unwrap_or(0.0);
            let x = pad + i as f32 * slot + (slot - bw) / 2.0;
            let bh = (l * room).max(2.0);
            // a soft glow behind the louder ones
            if l > 0.05 {
                f.fill_rectangle(Point::new(x - 2.0, base - bh - 2.0), Size::new(bw + 4.0, bh + 2.0), Color { a: 0.10 * l, ..accent });
            }
            // brighter toward the top, more so the louder it is
            let top = mix(accent, light, l * 0.8);
            let fill = gradient::Linear::new(Point::new(0.0, base - bh), Point::new(0.0, base)).add_stop(0.0, top).add_stop(1.0, Color { a: 0.45, ..accent });
            f.fill(&Path::rounded_rectangle(Point::new(x, base - bh), Size::new(bw, bh), (bw / 2.0).min(2.0).into()), fill);
            // the reflection, fading into the floor
            let rh = bh * 0.32;
            let refl = gradient::Linear::new(Point::new(0.0, base + 2.0), Point::new(0.0, base + 2.0 + rh)).add_stop(0.0, Color { a: 0.28, ..accent }).add_stop(1.0, Color { a: 0.0, ..accent });
            f.fill(&Path::rectangle(Point::new(x, base + 2.0), Size::new(bw, rh)), refl);
            // the cap at the peak
            if cap > 0.01 {
                f.fill_rectangle(Point::new(x, base - cap * room - 5.0), Size::new(bw, 2.0), Color { a: 0.85, ..ui::text_colour() });
            }
        }
        // the equalizer's curve, ±12 dB about the middle of the bars' room
        if let Some(g) = &self.eq {
            let mid = base - room * 0.5;
            let path = Path::new(|p| {
                for k in 0..=120 {
                    let t = k as f32 / 120.0;
                    let fr = LOW * (HIGH / LOW).powf(t);
                    let db = tern_common::equalizer::response(g, fr, 48000.0);
                    let pt = Point::new(pad + t * (w - 2.0 * pad), mid - db / tern_common::equalizer::RANGE * room * 0.45);
                    if k == 0 { p.move_to(pt) } else { p.line_to(pt) }
                }
            });
            f.stroke(&path, Stroke::default().with_color(Color { a: 0.9, ..ui::text_colour() }).with_width(1.5).with_line_join(canvas::LineJoin::Round));
            text(&mut f, "EQ".into(), w - pad, mid - room * 0.45 - 4.0, ui::SIZE - 4.0, ui::dim(), Alignment::End, true);
        }
        // a few frequencies along the bottom
        for (hz, s) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
            text(&mut f, s.into(), pad + x_of(hz) * (w - 2.0 * pad), h - 9.0, ui::SIZE - 4.0, Color { a: 0.8, ..ui::dim() }, Alignment::Center, true);
        }
        // what's playing, and where
        let quiet = !self.bars.moving();
        text(&mut f, "NOW PLAYING".into(), pad, 12.0, ui::SIZE - 4.0, ui::dim(), Alignment::Start, true);
        let playing = if self.playing.is_empty() { "Nothing".to_string() } else { self.playing.clone() };
        text(&mut f, playing, pad, 28.0, ui::SIZE - 1.0, ui::text_colour(), Alignment::Start, false);
        text(&mut f, "OUTPUT".into(), w - pad, 12.0, ui::SIZE - 4.0, ui::dim(), Alignment::End, true);
        text(&mut f, format!("{} · {}", self.output, self.volume), w - pad, 28.0, ui::SIZE - 1.0, ui::text_colour(), Alignment::End, false);
        if quiet && self.playing.is_empty() {
            text(&mut f, "Play something to see it here".into(), w / 2.0, base - room * 0.45, ui::SIZE - 1.0, ui::dim(), Alignment::Center, false);
        }
        vec![f.into_geometry()]
    }
}
