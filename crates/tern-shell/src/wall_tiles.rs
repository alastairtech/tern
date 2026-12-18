//! A wallpaper laid out for each screen in tiles (tern_common::wallpaper::screen_tiles), drawn
//! whole or in part. Shared by tern-shell (the overview's wallpaper) and tern-wallpaper (the
//! desktop, and its slideshow's transitions).
//!
//! Why tiles: each tile is under 2 MB, which iced uploads in the frame that first draws it,
//! where a whole picture would go up on a thread with nothing drawn until it's there (the
//! overview opened black for a moment; a transition would fade from nothing). Drawn at one
//! image pixel to one screen pixel, they meet without seams.

use iced::widget::{column, container, image, row};
use iced::{Element, Length, Padding, Size};
use tern_common::wallpaper::Tiles;

/// The wallpaper on one screen, ready to draw.
#[derive(Debug, Clone)]
pub struct ScreenPicture {
    /// The screen's size in logical pixels, and its scale.
    pub logical: (f32, f32),
    pub scale: f32,
    /// Its size in pixels.
    pub width: u32,
    pub height: u32,
    rows: Vec<Vec<(image::Handle, u32, u32)>>,
}

impl From<Tiles> for ScreenPicture {
    fn from(t: Tiles) -> ScreenPicture {
        let rows = t.rows.into_iter().map(|line| line.into_iter().map(|(w, h, px)| (image::Handle::from_rgba(w, h, px), w, h)).collect()).collect();
        ScreenPicture { logical: t.logical, scale: t.scale, width: t.width, height: t.height, rows }
    }
}

impl ScreenPicture {
    /// Is this the picture for a screen this size (logical) and scale?
    #[allow(dead_code)]
    pub fn is_for(&self, size: (f32, f32), scale: f32) -> bool {
        (self.logical.0 - size.0).abs() < 1.0 && (self.logical.1 - size.1).abs() < 1.0 && (self.scale - scale).abs() < 0.01
    }

    /// The part from (`x0`, `y0`) to (`x1`, `y1`), in its pixels, at one to one.
    pub fn part<'a, M: 'a>(&self, (x0, y0): (u32, u32), (x1, y1): (u32, u32), opacity: f32) -> Element<'a, M> {
        let s = self.scale;
        let mut grid = column![];
        let mut y = 0;
        for line in &self.rows {
            let h = line.first().map_or(0, |t| t.2);
            let (a, b) = (y.max(y0), (y + h).min(y1));
            let top = y;
            y += h;
            if b <= a {
                continue;
            }
            let mut r = row![];
            let mut x = 0;
            for (handle, w, _) in line {
                let (l, rr) = (x.max(x0), (x + w).min(x1));
                let left = x;
                x += w;
                if rr <= l {
                    continue;
                }
                let crop = iced::Rectangle { x: l - left, y: a - top, width: rr - l, height: b - a };
                r = r.push(
                    image(handle.clone())
                        .crop(crop)
                        .content_fit(iced::ContentFit::Fill)
                        .filter_method(image::FilterMethod::Nearest)
                        .width((rr - l) as f32 / s)
                        .height((b - a) as f32 / s)
                        .opacity(opacity),
                );
            }
            grid = grid.push(r);
        }
        grid.into()
    }

    /// All of it.
    pub fn whole<'a, M: 'a>(&self, opacity: f32) -> Element<'a, M> {
        self.part((0, 0), (self.width, self.height), opacity)
    }
}

/// `content` with its top left at (`x`, `y`) in logical pixels, cut off at the screen's edges.
pub fn placed<'a, M: 'a>(content: Element<'a, M>, x: f32, y: f32) -> Element<'a, M> {
    container(content).padding(Padding { left: x, top: y, ..Default::default() }).clip(true).width(Length::Fill).height(Length::Fill).into()
}

/// The picture for an area this size: the one for the screen, and whether the area is the
/// screen less a bar `bar` high (the overview's, when the bar is on that screen).
pub fn find(pictures: &[ScreenPicture], area: Size, bar: f32) -> Option<(&ScreenPicture, bool)> {
    let fits = |p: &ScreenPicture, h: f32| (p.logical.0 - area.width).abs() < 1.0 && (p.logical.1 - h).abs() < 1.0;
    pictures
        .iter()
        .find(|p| bar > 0.0 && fits(p, area.height + bar))
        .map(|p| (p, true))
        .or_else(|| pictures.iter().find(|p| fits(p, area.height)).map(|p| (p, false)))
}

/// The overview's picture for its `area`: the screen's, less the bar (`bar` high, at the top or
/// bottom) when the bar is on this screen. None without one for this screen.
#[allow(dead_code)]
pub fn under_bar<'a, M: 'a>(pictures: &[ScreenPicture], area: Size, bar: f32, top: bool, opacity: f32) -> Option<Element<'a, M>> {
    let (pic, cut) = find(pictures, area, bar)?;
    let hidden = if cut { (bar * pic.scale).round() as u32 } else { 0 };
    let (from, to) = if top { (hidden, pic.height) } else { (0, pic.height.saturating_sub(hidden)) };
    Some(placed(pic.part((0, from), (pic.width, to), opacity), 0.0, 0.0))
}
