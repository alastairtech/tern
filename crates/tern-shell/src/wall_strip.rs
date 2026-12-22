//! The side panel's Wallpaper card: the pictures in the wallpaper's folder as a strip of six
//! tall segments on an arc (taller toward the middle), with an arrow at each end. The strip
//! glides one segment at a time, round and round; click a segment to make it the wallpaper.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use iced::widget::{Space, Stack, button, column, container, image, mouse_area, pin, responsive, row, svg, text};
use iced::{Alignment, Border, Color, ContentFit, Element, Length};

use crate::theme;

/// How many segments show at once.
pub const SLOTS: usize = 6;
/// The strip's height, the space between segments and the arrows' size.
const HEIGHT: f32 = 132.0;
const GAP: f32 = 8.0;
const ARROW: f32 = 30.0;
/// The segments at the ends against the middle ones.
const EDGE: f32 = 0.64;

const LEFT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="m15 18-6-6 6-6"/></svg>"#;
const RIGHT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"#;
/// Lucide's "image", for the card's heading.
pub const IMAGE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/></svg>"#;

/// The wallpaper's folder and its pictures, and the picture showing now.
#[derive(Debug, Clone, Default)]
pub struct Listing {
    pub folder: Option<PathBuf>,
    pub images: Vec<PathBuf>,
    pub current: Option<PathBuf>,
}

/// Read the wallpaper settings and list the folder to pick from: the current picture's, else
/// the slideshow's, else the first of the usual places. Reads the disk: off the UI thread.
pub fn list() -> Listing {
    use tern_common::wallpaper::{self, Wallpaper};
    let cfg = Wallpaper::load();
    let current = wallpaper::desktop_image(&cfg.desktop);
    let folder = current
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(|| Some(PathBuf::from(&cfg.desktop.folder)).filter(|p| !cfg.desktop.folder.is_empty() && p.is_dir()))
        .or_else(|| cfg.picker_folders().into_iter().next());
    let images = folder.as_deref().map(wallpaper::images_in).unwrap_or_default();
    Listing { folder, images, current }
}

/// One segment as drawn: which picture, where across the strip, its size and how much shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg {
    pub idx: usize,
    pub x: f32,
    pub w: f32,
    pub h: f32,
    pub alpha: f32,
}

/// The segments for `n` pictures across a strip `width` wide and `height` high, scrolled to
/// `pos` (the picture at the left end; fractions are partway between). With more than
/// [`SLOTS`] pictures it goes round, a partial segment at each end while it moves; with fewer
/// they share the width and stay put.
pub fn layout(n: usize, pos: f32, width: f32, height: f32) -> Vec<Seg> {
    let slots = n.min(SLOTS);
    if slots == 0 || width <= 0.0 {
        return Vec::new();
    }
    let pitch = (width + GAP) / slots as f32;
    let w = (pitch - GAP).max(1.0);
    let wraps = n > SLOTS;
    let (first, frac) = if wraps { (pos.floor() as i64, pos - pos.floor()) } else { (0, 0.0) };
    let ks = if wraps { -1..=slots as i64 } else { 0..=slots as i64 - 1 };
    ks.filter_map(|k| {
        let x = (k as f32 - frac) * pitch;
        // the arc: tallest in the middle of the strip
        let mid = ((x + w / 2.0) / width).clamp(0.0, 1.0);
        let h = height * (EDGE + (1.0 - EDGE) * (mid * std::f32::consts::PI).sin());
        // fading as it slides out past an end
        let alpha = if x < 0.0 {
            1.0 + x / w
        } else if x + w > width {
            (width - x) / w
        } else {
            1.0
        };
        (alpha > 0.01).then(|| Seg { idx: (first + k).rem_euclid(n as i64) as usize, x, w, h, alpha: alpha.clamp(0.0, 1.0) })
    })
    .collect()
}

/// The card's state: the pictures, their thumbnails and where the strip is.
#[derive(Debug, Default)]
pub struct WallStrip {
    folder: Option<PathBuf>,
    images: Vec<PathBuf>,
    current: Option<PathBuf>,
    thumbs: HashMap<PathBuf, image::Handle>,
    asked: HashSet<PathBuf>,
    /// Where the strip is, and where it's gliding to (may run past the ends: it goes round).
    pos: f32,
    target: f32,
    at: Option<Instant>,
    hover: Option<usize>,
}

impl WallStrip {
    fn wraps(&self) -> bool {
        self.images.len() > SLOTS
    }

    /// The `pos` that puts picture `i` third from the left, the nearest way round from `near`.
    fn centred(&self, i: usize, near: f32) -> f32 {
        if !self.wraps() {
            return 0.0;
        }
        let n = self.images.len() as f32;
        let t = i as f32 - ((SLOTS - 1) / 2) as f32;
        t + ((near - t) / n).round() * n
    }

    /// A fresh listing: a new folder starts on the current picture; the same folder keeps its
    /// place, gliding to the current picture if that changed elsewhere.
    pub fn set(&mut self, l: Listing) {
        let same = l.folder == self.folder && l.images == self.images;
        let moved = l.current != self.current;
        self.folder = l.folder;
        self.images = l.images;
        self.current = l.current;
        self.thumbs.retain(|p, _| self.images.contains(p));
        self.asked.retain(|p| self.images.contains(p));
        self.hover = None;
        let at = self.current.as_ref().and_then(|c| self.images.iter().position(|p| p == c));
        if !same {
            self.pos = at.map_or(0.0, |i| self.centred(i, 0.0));
            self.target = self.pos;
            self.at = None;
        } else if moved && let Some(i) = at {
            self.target = self.centred(i, self.target);
        }
    }

    /// Glide `d` segments on.
    pub fn step(&mut self, d: i32) {
        if self.wraps() {
            self.target += d as f32;
        }
    }

    pub fn moving(&self) -> bool {
        (self.target - self.pos).abs() > 0.001
    }

    /// One frame of the glide.
    pub fn frame(&mut self) {
        let now = Instant::now();
        let dt = self.at.map_or(0.016, |t| (now - t).as_secs_f32()).min(0.05);
        self.at = Some(now);
        let diff = self.target - self.pos;
        if diff.abs() < 0.002 {
            // settled: back into 0..n so it never runs away
            let n = self.images.len().max(1) as f32;
            let base = (self.target / n).floor() * n;
            self.target -= base;
            self.pos = self.target;
            self.at = None;
        } else {
            self.pos += diff * (dt * 12.0).min(1.0);
        }
    }

    /// The thumbnails to make next: the pictures showing and a few either side, not yet asked
    /// for. Marks them asked.
    pub fn wanted(&mut self) -> Vec<PathBuf> {
        let n = self.images.len();
        if n == 0 {
            return Vec::new();
        }
        let from = self.target.floor() as i64 - 3;
        let near: Vec<PathBuf> = (from..from + SLOTS as i64 + 6).map(|i| self.images[i.rem_euclid(n as i64) as usize].clone()).collect();
        let mut out = Vec::new();
        for p in near {
            if !self.thumbs.contains_key(&p) && self.asked.insert(p.clone()) {
                out.push(p);
            }
        }
        out
    }

    /// A thumbnail made (or not: the picture shows as a plain segment).
    pub fn thumb(&mut self, src: PathBuf, thumb: Option<PathBuf>) {
        if let Some(t) = thumb.filter(|_| self.images.contains(&src)) {
            self.thumbs.insert(src, image::Handle::from_path(t));
        }
    }

    /// Picked as the wallpaper: ringed straight away (the settings catch up).
    pub fn picked(&mut self, p: PathBuf) {
        self.current = Some(p);
    }

    /// The picture after the current one in the folder (the first, if none is current or the
    /// current one is from elsewhere), with the strip gliding to it. `None`: no pictures.
    pub fn cycle(&mut self) -> Option<PathBuf> {
        let n = self.images.len();
        if n == 0 {
            return None;
        }
        let i = self.current.as_ref().and_then(|c| self.images.iter().position(|p| p == c)).map_or(0, |i| (i + 1) % n);
        self.target = self.centred(i, self.target);
        Some(self.images[i].clone())
    }

    /// The current picture's file name, for the side panel's Wallpaper tile.
    pub fn current_name(&self) -> Option<String> {
        self.current.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned())
    }

    pub fn hover(&mut self, i: Option<usize>) {
        self.hover = i;
    }

    /// Off segment `i`: no longer hovered, unless another took over already.
    pub fn unhover(&mut self, i: usize) {
        if self.hover == Some(i) {
            self.hover = None;
        }
    }

    /// The strip with its arrows, and the name of the picture under the pointer (or showing).
    pub fn view<'a, M: Clone + 'a>(&'a self, pick: fn(PathBuf) -> M, step: fn(i32) -> M, hover: fn(Option<usize>) -> M, unhover: fn(usize) -> M) -> Element<'a, M> {
        if self.images.is_empty() {
            return text("No pictures found. Choose a folder on the Wallpaper page in Settings").size(theme::SIZE - 1.0).color(theme::dim()).into();
        }
        let n = self.images.len();
        let can = self.wraps();
        let arrow = |icon: &'static [u8], d: i32| -> Element<'a, M> {
            let fg = if can { theme::text() } else { theme::line() };
            button(svg(svg::Handle::from_memory(icon)).width(16).height(16).style(move |_, _| svg::Style { color: Some(fg) }))
                .width(ARROW)
                .height(ARROW)
                .padding(7)
                .on_press_maybe(can.then(|| step(d)))
                .style(move |_, st| button::Style {
                    background: Some(
                        match st {
                            button::Status::Hovered => theme::surface2(),
                            button::Status::Pressed => Color { a: 0.25, ..theme::accent() },
                            _ => theme::panel(),
                        }
                        .into(),
                    ),
                    border: Border { color: theme::card_line(), width: 1.0, radius: (ARROW / 2.0).into() },
                    ..Default::default()
                })
                .into()
        };

        let strip = responsive(move |size| {
            let segs = layout(n, self.pos, size.width, HEIGHT);
            let pins: Vec<Element<'a, M>> = segs
                .into_iter()
                .map(|s| {
                    let path = &self.images[s.idx];
                    let on = self.current.as_ref() == Some(path);
                    let hovered = self.hover == Some(s.idx);
                    // the hovered one stands a little taller, the rest step back
                    let h = if hovered { (s.h + 10.0).min(HEIGHT) } else { s.h };
                    let shade = if self.hover.is_some() && !hovered { 0.7 } else { 1.0 };
                    let radius = (s.w / 2.0).min(14.0);
                    let face: Element<'a, M> = match self.thumbs.get(path) {
                        Some(t) => image(t.clone()).content_fit(ContentFit::Cover).width(s.w).height(h).border_radius(radius).opacity(s.alpha * shade).into(),
                        None => container(Space::new())
                            .width(s.w)
                            .height(h)
                            .style(move |_| container::Style {
                                background: Some(Color { a: s.alpha * shade, ..theme::surface2() }.into()),
                                border: Border { radius: radius.into(), ..Default::default() },
                                ..Default::default()
                            })
                            .into(),
                    };
                    // the wallpaper now: an accent ring over its edge
                    let ring = container(Space::new()).width(s.w).height(h).style(move |_| container::Style {
                        border: Border {
                            color: if on {
                                Color { a: s.alpha, ..theme::accent() }
                            } else if hovered {
                                Color { a: 0.5 * s.alpha, ..theme::text() }
                            } else {
                                Color::TRANSPARENT
                            },
                            width: if on { 2.5 } else { 1.0 },
                            radius: radius.into(),
                        },
                        ..Default::default()
                    });
                    let seg = button(Stack::with_children([face, ring.into()])).padding(0).on_press(pick(path.clone())).style(|_, _| button::Style::default());
                    let seg = mouse_area(seg).on_enter(hover(Some(s.idx))).on_exit(unhover(s.idx)).interaction(iced::mouse::Interaction::Pointer);
                    pin(seg).x(s.x).y((HEIGHT - h) / 2.0).into()
                })
                .collect();
            container(Stack::with_children(pins).width(Length::Fill).height(HEIGHT)).width(Length::Fill).height(HEIGHT).clip(true).into()
        });
        let strip = mouse_area(container(strip).width(Length::Fill).height(HEIGHT)).on_scroll(move |d| {
            let v = match d {
                iced::mouse::ScrollDelta::Lines { x, y } | iced::mouse::ScrollDelta::Pixels { x, y } => {
                    if x.abs() > y.abs() {
                        x
                    } else {
                        -y
                    }
                }
            };
            step(if v > 0.0 { 1 } else { -1 })
        });

        // the picture under the pointer, else the one showing, by name; and where it is in the folder
        let named = self.hover.or_else(|| self.current.as_ref().and_then(|c| self.images.iter().position(|p| p == c)));
        let name = named.and_then(|i| self.images[i].file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let place = named.map_or(format!("{n} pictures"), |i| format!("{} / {n}", i + 1));
        let caption = row![
            text(name).size(theme::SIZE - 1.0).color(theme::soft()).wrapping(iced::widget::text::Wrapping::None).width(Length::Fill),
            text(place).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        column![row![arrow(LEFT_SVG, -1), strip, arrow(RIGHT_SVG, 1)].spacing(10).align_y(Alignment::Center), caption].spacing(10).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_across_taller_in_the_middle() {
        let segs = layout(20, 0.0, 600.0, 100.0);
        assert_eq!(segs.len(), SLOTS);
        assert_eq!(segs.iter().map(|s| s.idx).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        assert!(segs[2].h > segs[0].h && segs[3].h > segs[5].h);
        assert!((segs[0].h - segs[5].h).abs() < 0.01);
        assert!(segs.iter().all(|s| s.alpha == 1.0));
    }

    #[test]
    fn partway_shows_both_ends_and_goes_round() {
        let segs = layout(8, 7.5, 600.0, 100.0);
        // half of picture 7 going out on the left, half of picture 5 coming in on the right
        assert_eq!(segs.first().map(|s| s.idx), Some(7));
        assert_eq!(segs.last().map(|s| s.idx), Some(5));
        assert_eq!(segs.len(), SLOTS + 1);
        assert!(segs[0].alpha < 1.0 && segs[0].x < 0.0);
    }

    #[test]
    fn a_few_share_the_width_and_stay() {
        let segs = layout(3, 2.5, 600.0, 100.0);
        assert_eq!(segs.iter().map(|s| s.idx).collect::<Vec<_>>(), [0, 1, 2]);
        assert!((segs[2].x + segs[2].w - 600.0).abs() < 0.01);
    }

    #[test]
    fn centres_the_nearest_way_round() {
        let mut s = WallStrip { images: (0..10).map(|i| PathBuf::from(format!("{i}.jpg"))).collect(), ..Default::default() };
        assert_eq!(s.centred(5, 0.0), 3.0);
        // from near the end, picture 1 is reached going on rather than all the way back
        assert_eq!(s.centred(1, 8.0), 9.0);
        s.step(-1);
        assert_eq!(s.target, -1.0);
    }
}
