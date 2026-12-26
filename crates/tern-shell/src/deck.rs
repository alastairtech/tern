//! The overview's 3D cards: a deck of slanted window pictures stepping up and back to the right.
//! The front one goes straight to the back of the deck while the rest step forward.
//!
//! Every card has the same slant, whatever its place, so it's drawn into the pictures once (with
//! the round corners and smooth edges) and moving the deck only places and scales them.
//!
//! iced uploads pictures under 2 MB ([`QUICK`]) in the frame that first draws them; a bigger one
//! goes up on a thread, with nothing drawn until it's there, so a live window would blink with
//! every new picture. A card is more than that, so its picture is in two halves.

use std::cell::RefCell;
use std::collections::HashMap;

use iced::advanced::graphics::text as gtext;
use iced::mouse;
use iced::widget::{canvas, image};
use iced::{Color, Point, Rectangle, Size};

use crate::{Message, theme};

/// How far a card's right side hangs below its left, for its width (6 degrees).
pub const SLOPE: f32 = 0.105_104;
/// A card's width for its height, and its corners for its width.
pub const ASPECT: f32 = 1.6;
const CORNER: f32 = 0.026;
/// Cards seen behind the front one, at most.
const BEHIND: usize = 4;

/// The deck laid out in an area: the front card's size, where its middle is, and how far right
/// and up the furthest card seen reaches past it.
#[derive(Debug, Clone, Copy)]
pub struct Deck {
    pub w: f32,
    pub h: f32,
    pub centre: Point,
    reach: (f32, f32),
    behind: f32,
}

/// Where a card is drawn: its middle from the front card's, and its size against it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub alpha: f32,
    /// Drawn furthest first.
    pub depth: f32,
    /// Leaving the front: how much of it still shows over the rest.
    pub over: f32,
}

impl Deck {
    /// As big as fits `area` with `n` windows.
    pub fn new(area: Size, n: usize) -> Deck {
        let behind = n.saturating_sub(1).min(BEHIND) as f32;
        let (aw, ah) = (area.width * 0.96, area.height * 0.95);
        let w = (aw * (1.0 - 0.05 * behind)).min(ah / ((1.0 + 0.07 * behind) / ASPECT + SLOPE)).max(60.0);
        let h = w / ASPECT;
        // what's left over spreads the deck out
        let reach = ((aw - w).clamp(0.0, 0.16 * w * behind), (ah - h - w * SLOPE).clamp(0.0, 0.18 * h * behind));
        Deck { w, h, centre: Point::new((area.width - reach.0) / 2.0, (area.height + reach.1) / 2.0), reach, behind }
    }

    /// A place in the deck, `d` back from the front.
    fn slot(&self, d: f32) -> Place {
        let scale = 1.0 / (1.0 + 0.07 * d);
        // steps get shorter further back, as they'd look
        let f = if self.behind > 0.0 { d * scale / (self.behind / (1.0 + 0.07 * self.behind)) } else { 0.0 };
        Place {
            // measured to its right and top edges, which are what shows
            x: self.reach.0 * f + self.w * (1.0 - scale) / 2.0,
            y: -self.reach.1 * f - self.h * (1.0 - scale) / 2.0,
            scale,
            alpha: (BEHIND as f32 + 1.0 - d).clamp(0.0, 1.0),
            depth: d,
            over: 0.0,
        }
    }

    /// Card `d` places from the front of `n`, round and round: past the last place it's on its
    /// way there from the front, behind the others.
    pub fn place(&self, d: f32, n: usize) -> Place {
        let last = n.saturating_sub(1) as f32;
        if n < 2 {
            return self.slot(0.0);
        }
        let d = d.rem_euclid(n as f32);
        if d <= last {
            return self.slot(d.min(BEHIND as f32 + 1.0));
        }
        let t = n as f32 - d;
        Place { depth: f32::MAX, over: (1.0 - t * 2.5).max(0.0), ..self.slot(t * last.min(BEHIND as f32 + 1.0)) }
    }
}

/// Pictures with fewer bytes than this are drawn from their first frame.
pub const QUICK: usize = 2 * 1024 * 1024;

/// A card's picture: its left and right halves.
#[derive(Debug, Clone)]
pub struct Halves {
    pub left: image::Handle,
    pub right: image::Handle,
    /// Where they meet, for the card's width.
    pub join: f32,
}

impl Halves {
    fn cut(px: &[u8], w: u32, h: u32) -> Halves {
        let mid = w / 2;
        let part = |from: u32, to: u32| {
            let mut out = Vec::with_capacity(((to - from) * h * 4) as usize);
            for row in px.chunks_exact(w as usize * 4) {
                out.extend_from_slice(&row[from as usize * 4..to as usize * 4]);
            }
            image::Handle::from_rgba(to - from, h, out)
        };
        Halves { left: part(0, mid), right: part(mid, w), join: mid as f32 / w as f32 }
    }
}

/// How much of a pixel at (`x`, `y`) from the middle a round-cornered box covers; `soft`: how
/// wide its edge is.
fn cover(x: f32, y: f32, w: f32, h: f32, r: f32, soft: f32) -> f32 {
    let (qx, qy) = (x.abs() - w / 2.0 + r, y.abs() - h / 2.0 + r);
    let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    (0.5 - dist / soft).clamp(0.0, 1.0)
}

/// The size of the picture a slanted `w` x `h` card is drawn in.
fn slanted_size(w: u32, h: u32) -> (u32, u32) {
    (w, h + (w as f32 * SLOPE).ceil() as u32)
}

/// Between two RGBA pixels, `f` of 256 of the way; two channels at a time, as every pixel of live
/// pictures goes through it.
fn between(a: u32, b: u32, f: u32) -> u32 {
    const M: u32 = 0x00ff_00ff;
    let even = ((a & M) * (256 - f) + (b & M) * f) >> 8 & M;
    let odd = ((a >> 8 & M) * (256 - f) + (b >> 8 & M) * f) & !M;
    even | odd
}

/// A window's picture (RGBA, `sw` x `sh`) as a slanted card `w` x `h`: filling it from the top
/// left, whatever its own shape. Quickest when it's already as wide or as high as the card.
pub fn picture(src: &[u8], (sw, sh): (u32, u32), (w, h): (u32, u32)) -> Halves {
    let (ow, oh) = slanted_size(w, h);
    let mut k = (sw as f32 / w as f32).min(sh as f32 / h as f32);
    // (a rounded pixel out isn't worth scaling for)
    if (k - 1.0).abs() < 0.002 && sw >= w && sh >= h {
        k = 1.0;
    }
    let r = CORNER * w as f32;
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    // for each column: the source pixels it's between, and how far down the slant has it
    let columns: Vec<(usize, usize, u32, f32)> = (0..w)
        .map(|x| {
            let u = ((x as f32 + 0.5) * k - 0.5).clamp(0.0, sw as f32 - 1.0);
            (u as usize * 4, (u as usize + 1).min(sw as usize - 1) * 4, (u.fract() * 256.0) as u32, (x as f32 + 0.5) * SLOPE)
        })
        .collect();
    // not scaled, a column is the same way between two rows all the way down: which, for the
    // pixels away from the edges (nearly all of them)
    let shifts: Vec<(usize, u32)> = columns.iter().map(|c| (c.3.ceil() as usize, ((c.3.ceil() - c.3) * 256.0) as u32)).collect();
    let inside = if k == 1.0 { r.ceil() as usize + 2..(h as usize).saturating_sub(r.ceil() as usize + 2) } else { 0..0 };
    let stride = sw as usize * 4;
    let pixel = |at: usize| u32::from_le_bytes(src[at..at + 4].try_into().unwrap());
    let (fw, fh) = (w as f32, h as f32);
    for (line_no, line) in out.chunks_exact_mut(ow as usize * 4).enumerate() {
        let y = line_no as f32 + 0.5;
        for (x, (o, &(c0, c1, fu, down))) in line.chunks_exact_mut(4).zip(&columns).enumerate() {
            let (shift, part) = shifts[x];
            let row = line_no.wrapping_sub(shift);
            if inside.contains(&row) && x >= 2 && x + 2 < w as usize {
                let at = row * stride + x * 4;
                o.copy_from_slice(&(between(pixel(at), pixel(at + stride), part) | 0xff00_0000).to_le_bytes());
                continue;
            }
            // where this is on the card before it was slanted
            let cy = y - down;
            if cy < -1.0 || cy > fh + 1.0 {
                continue;
            }
            // (only the edges need working out)
            let edge = cy < r + 1.0 || cy > fh - r - 1.0 || x < 2 || x + 2 >= w as usize;
            let a = if edge { cover(x as f32 + 0.5 - fw / 2.0, cy - fh / 2.0, fw, fh, r, 1.0) } else { 1.0 };
            if a <= 0.0 {
                continue;
            }
            let v = (cy * k - 0.5).max(0.0).min(sh as f32 - 1.0);
            let row = v as usize;
            let fv = ((v - row as f32) * 256.0) as u32;
            let (r0, r1) = (row * stride, (row + 1).min(sh as usize - 1) * stride);
            let c = if fu == 0 {
                between(pixel(r0 + c0), pixel(r1 + c0), fv)
            } else {
                between(between(pixel(r0 + c0), pixel(r0 + c1), fu), between(pixel(r1 + c0), pixel(r1 + c1), fu), fv)
            };
            o.copy_from_slice(&c.to_le_bytes());
            o[3] = (a * 255.0) as u8;
        }
    }
    Halves::cut(&out, ow, oh)
}

thread_local! {
    static SOLID: RefCell<HashMap<([u8; 4], bool), image::Handle>> = RefCell::default();
    static LABELS: RefCell<HashMap<(String, [u8; 4], [u8; 4]), Label>> = RefCell::default();
}

/// A plain slanted card in one colour, for a card's frame and shading; `soft`: its shadow, which
/// fades out within the picture. Any size: it's made once and scaled.
pub fn solid(colour: Color, soft: bool) -> image::Handle {
    let key = (colour.into_rgba8(), soft);
    SOLID.with_borrow_mut(|cache| {
        if cache.len() > 32 {
            cache.clear();
        }
        cache
            .entry(key)
            .or_insert_with(|| {
                let (w, h) = (800u32, 500u32);
                let (ow, oh) = slanted_size(w, h);
                let [r, g, b, a] = key.0;
                let mut out = Vec::with_capacity((ow * oh * 4) as usize);
                for y in 0..oh {
                    for x in 0..ow {
                        let px = x as f32 + 0.5;
                        let (cx, cy) = (px - w as f32 / 2.0, y as f32 + 0.5 - px * SLOPE - h as f32 / 2.0);
                        let c = if soft {
                            cover(cx, cy, w as f32 - 48.0, h as f32 - 48.0, 40.0, 48.0).powi(2)
                        } else {
                            cover(cx, cy, w as f32, h as f32, CORNER * 1.15 * w as f32, 1.0)
                        };
                        out.extend([r, g, b, (a as f32 * c) as u8]);
                    }
                }
                image::Handle::from_rgba(ow, oh, out)
            })
            .clone()
    })
}

/// A card's name on a slanted pill.
#[derive(Clone)]
pub struct Label {
    pub handle: image::Handle,
    /// At full size, slant and all.
    pub width: f32,
    pub height: f32,
}

/// Room at the pill's left for the app's icon, and its height before it's slanted.
pub const LABEL_ICON: f32 = 42.0;
pub const LABEL_H: f32 = 40.0;

/// `text` on a pill, with room for an icon before it.
pub fn label(text: &str, ink: Color, paper: Color) -> Label {
    let key = (text.to_string(), ink.into_rgba8(), paper.into_rgba8());
    LABELS.with_borrow_mut(|cache| {
        if cache.len() > 64 {
            cache.clear();
        }
        cache.entry(key).or_insert_with(|| draw_label(text, ink, paper)).clone()
    })
}

fn draw_label(text: &str, ink: Color, paper: Color) -> Label {
    use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Shaping, Text, Wrapping};
    // drawn at twice its size, for sharp letters on any screen
    const K: f32 = 2.0;
    let para = gtext::Paragraph::with_text(Text {
        content: text,
        bounds: Size::INFINITE,
        size: ((theme::SIZE + 3.0) * K).into(),
        line_height: LineHeight::default(),
        font: theme::font(),
        align_x: Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    });
    let (tw, th) = (para.min_width().ceil(), para.min_height().ceil());
    let (w, h) = ((tw + (LABEL_ICON + 16.0) * K) as u32, (LABEL_H * K) as u32);
    // the letters' cover, before the slant
    let mut ink_at = vec![0u8; (w * h) as usize];
    let (left, top) = ((LABEL_ICON * K) as i32, ((h as f32 - th) / 2.0) as i32);
    let mut swash = gtext::cosmic_text::SwashCache::new();
    let mut fonts = gtext::font_system().write().expect("font system");
    para.buffer().draw(fonts.raw(), &mut swash, gtext::cosmic_text::Color::rgb(255, 255, 255), |x, y, gw, gh, c| {
        for py in y..y + gh as i32 {
            for px in x..x + gw as i32 {
                let (px, py) = (px + left, py + top);
                if px >= 0 && py >= 0 && px < w as i32 && py < h as i32 {
                    let at = &mut ink_at[(py as u32 * w + px as u32) as usize];
                    *at = (*at).max(c.a());
                }
            }
        }
    });
    drop(fonts);
    let (ow, oh) = slanted_size(w, h);
    let mut out = Vec::with_capacity((ow * oh * 4) as usize);
    for y in 0..oh {
        for x in 0..ow {
            let px = x as f32 + 0.5;
            let cy = y as f32 + 0.5 - px * SLOPE;
            let a = cover(px - w as f32 / 2.0, cy - h as f32 / 2.0, w as f32, h as f32, h as f32 / 2.0, 1.2);
            let v = cy - 0.5;
            let at = |row: f32| if row < 0.0 || row >= h as f32 { 0.0 } else { ink_at[(row as u32 * w + x) as usize] as f32 / 255.0 };
            let f = v - v.floor();
            let t = at(v.floor()) * (1.0 - f) + at(v.floor() + 1.0) * f;
            let mix = |p: f32, i: f32| ((p + (i - p) * t) * 255.0) as u8;
            out.extend([mix(paper.r, ink.r), mix(paper.g, ink.g), mix(paper.b, ink.b), (a * paper.a * 255.0) as u8]);
        }
    }
    Label { handle: image::Handle::from_rgba(ow, oh, out), width: ow as f32 / K, height: oh as f32 / K }
}

/// Clicks on the deck, by the cards' slanted shapes (their pictures' boxes overlap): each card's
/// place in the list, middle and size, the nearest first.
pub struct Clicks(pub Vec<(usize, Point, Size)>);

impl Clicks {
    fn hit(&self, p: Point) -> Option<usize> {
        self.0
            .iter()
            .find(|(_, c, s)| {
                let (x, y) = (p.x - c.x, p.y - c.y);
                x.abs() <= s.width / 2.0 && (y - x * SLOPE).abs() <= s.height / 2.0
            })
            .map(|(i, ..)| *i)
    }
}

impl canvas::Program<Message> for Clicks {
    type State = ();

    fn update(&self, _: &mut (), event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else { return None };
        let i = self.hit(cursor.position_in(bounds)?)?;
        Some(canvas::Action::publish(Message::SwitcherPick(i)).and_capture())
    }

    fn draw(&self, _: &(), _: &iced::Renderer, _: &iced::Theme, _: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        Vec::new()
    }

    fn mouse_interaction(&self, _: &(), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match cursor.position_in(bounds).and_then(|p| self.hit(p)) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deck_fills_the_area_and_stays_in_it() {
        for area in [Size::new(1400.0, 1300.0), Size::new(1000.0, 560.0), Size::new(700.0, 1300.0)] {
            for n in 1..9 {
                let deck = Deck::new(area, n);
                let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
                for d in 0..n.min(BEHIND + 1) {
                    let p = deck.place(d as f32, n);
                    let (w, h) = (deck.w * p.scale / 2.0, (deck.h + deck.w * SLOPE) * p.scale / 2.0);
                    let (x, y) = (deck.centre.x + p.x, deck.centre.y + p.y);
                    (x0, x1, y0, y1) = (x0.min(x - w), x1.max(x + w), y0.min(y - h), y1.max(y + h));
                }
                assert!(x0 >= 0.0 && x1 <= area.width && y0 >= 0.0 && y1 <= area.height, "{area:?} {n}: {x0} {x1} {y0} {y1}");
                assert!(x1 - x0 > area.width * 0.9 || y1 - y0 > area.height * 0.9, "{area:?} {n} leaves room");
            }
        }
    }

    #[test]
    fn the_front_card_goes_to_the_back_without_a_jump() {
        for n in 2..9 {
            let deck = Deck::new(Size::new(1400.0, 1300.0), n);
            let mut last = deck.place(0.0, n);
            assert_eq!((last.x, last.y, last.scale, last.alpha), (0.0, 0.0, 1.0, 1.0));
            // round the whole deck, a little at a time
            for i in 1..=n * 200 {
                let p = deck.place(-(i as f32) / 200.0, n);
                assert!((p.x - last.x).abs() < 8.0 && (p.y - last.y).abs() < 8.0 && (p.alpha - last.alpha).abs() < 0.05, "{n}: jump at {i}");
                last = p;
            }
            // on its way there it's under the others, fading out over them
            let going = deck.place(-0.1, n);
            assert!(going.depth > deck.place(n as f32 - 1.0, n).depth && going.over > 0.0 && going.over < 1.0);
        }
    }

    #[test]
    fn pictures_fill_the_card_and_round_its_corners() {
        // a tall window: the left half red, the right half blue
        let src: Vec<u8> = (0..160 * 400).flat_map(|i| if i % 160 < 80 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
        let card = picture(&src, (160, 400), (160, 100));
        assert_eq!(card.join, 0.5);
        let at = |x: u32, y: u32| {
            let (half, x) = if x < 80 { (&card.left, x) } else { (&card.right, x - 80) };
            let image::Handle::Rgba { width, height, pixels, .. } = half else { panic!("not pixels") };
            assert_eq!(*height, 117);
            <[u8; 4]>::try_from(&pixels[((y * width + x) * 4) as usize..][..4]).unwrap()
        };
        assert_eq!((at(20, 50), at(140, 60)), ([255, 0, 0, 255], [0, 0, 255, 255]));
        // clear outside the slant: under the left end and over the right
        assert_eq!((at(2, 112)[3], at(157, 4)[3]), (0, 0));
        assert_eq!(between(0xff00_80ff, 0xff00_80ff, 77), 0xff00_80ff);
    }

    #[test]
    fn every_picture_is_small_enough_to_draw_at_once() {
        let bytes = |h: &image::Handle| match h {
            image::Handle::Rgba { pixels, .. } => pixels.len(),
            _ => panic!("not pixels"),
        };
        let (w, h) = crate::capture::MAX_CARD;
        let card = picture(&vec![0; (w * h * 4) as usize], (w, h), (w, h));
        let long = "W".repeat(40);
        for p in [&card.left, &card.right, &solid(Color::BLACK, true), &solid(Color::BLACK, false), &label(&long, Color::WHITE, Color::BLACK).handle] {
            assert!(bytes(p) < QUICK, "{} bytes", bytes(p));
        }
    }

    #[test]
    fn clicks_go_by_the_slant() {
        let (front, behind) = (Size::new(400.0, 250.0), Size::new(370.0, 230.0));
        let clicks = Clicks(vec![(3, Point::new(200.0, 200.0), front), (5, Point::new(260.0, 160.0), behind)]);
        assert_eq!(clicks.hit(Point::new(200.0, 200.0)), Some(3));
        // in the box of the front card's picture, but above its slanted top
        assert_eq!(clicks.hit(Point::new(390.0, 80.0)), Some(5));
        assert_eq!(clicks.hit(Point::new(10.0, 390.0)), None);
    }

    /// Draws the deck at rest and part way through a swap, to look at: run by hand with
    /// `--ignored`, and TERN_SHOTS=a folder with windows in it as w0.raw (RGBA) and w0.size
    /// ("width height"), and so on. On the GPU, as the desktop
    /// is (the software renderer softens where the halves meet). Each is raw RGBA, 1500x1300.
    #[test]
    #[ignore]
    fn pictures() {
        use iced::advanced::renderer::Headless;
        use iced_runtime::user_interface::{Cache, UserInterface};
        let dir = std::env::var("TERN_SHOTS").expect("TERN_SHOTS");
        let (w, h) = (1500u32, 1300u32);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut renderer = rt.block_on(<iced::Renderer as Headless>::new(theme::font(), iced::Pixels(theme::SIZE), Some("wgpu"))).expect("renderer");
        let apps = crate::search::load_apps();
        let names = [("org.gnome.Nautilus", "Home"), ("app.zen_browser.zen", "Tern Desktop - Zen"), ("dev.warp.Warp", "~/Projects/tern"), ("com.spotify.Client", "Spotify"), ("foot", "htop"), ("firefox", "A window whose title goes on for a good deal longer than there is room for")];
        for (name, n, pos, sel, area) in [
            ("rest", 6, 0.0, 0, (1500.0, 1300.0)),
            ("swap1", 6, 0.15, 1, (1500.0, 1300.0)),
            ("swap2", 6, 0.5, 1, (1500.0, 1300.0)),
            ("two", 2, 0.0, 0, (1500.0, 1300.0)),
            ("wide", 5, 0.0, 0, (1500.0, 800.0)),
            ("bare", 3, 0.0, 0, (900.0, 1300.0)),
        ] {
            let mut sh = crate::Shell::default();
            sh.config.switcher_style = crate::config::SwitcherStyle::Cards;
            sh.sw_style = crate::config::SwitcherStyle::Cards;
            theme::apply(&sh.config);
            sh.apps = apps.clone();
            (sh.sw_car_pos, sh.sw_sel) = (pos, sel);
            for (i, (app, title)) in names.iter().enumerate().take(n) {
                sh.sw_list.push(crate::Window { id: i as u32, title: title.to_string(), app_id: app.to_string(), activated: i == 0 });
                if name == "bare" {
                    continue;
                }
                let raw = std::fs::read(format!("{dir}/w{i}.raw")).unwrap();
                let size: Vec<u32> = std::fs::read_to_string(format!("{dir}/w{i}.size")).unwrap().split_whitespace().map(|v| v.parse().unwrap()).collect();
                let t = std::time::Instant::now();
                let card = picture(&raw, (size[0], size[1]), (1120, 700));
                eprintln!("card {i}: {:?}", t.elapsed());
                sh.thumbs.insert(i as u32, crate::capture::Thumb { handle: image::Handle::from_rgba(size[0], size[1], raw), width: size[0], height: size[1], card: Some(card) });
            }
            let view = iced::widget::container(sh.flow_view(Size::new(area.0, area.1), 1.0, "")).width(area.0).height(area.1);
            let mut ui = UserInterface::build(view, Size::new(w as f32, h as f32), Cache::new(), &mut renderer);
            ui.draw(&mut renderer, &iced::Theme::Dark, &iced::advanced::renderer::Style { text_color: theme::text() }, mouse::Cursor::Unavailable);
            let px = renderer.screenshot(Size::new(w, h), 1.0, Color::from_rgb8(0x1b, 0x36, 0x6b));
            std::fs::write(format!("{dir}/{name}.rgba"), px).unwrap();
        }
    }
}
