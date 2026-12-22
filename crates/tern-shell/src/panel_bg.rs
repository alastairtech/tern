//! What the overview's side panel is drawn on: the theme's colour, a colour of your own, or a
//! picture, as opaque as set and fading in from its left edge if set (the Overview page).
//!
//! A picture is cropped to the panel on each screen and faded ahead of time, off the UI thread,
//! and drawn in tiles (see wall_tiles), so the overview's first frame has it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use iced::widget::{Space, container, responsive, stack};
use iced::{Border, Color, Element, Length};
use tern_common::wallpaper::{self, Fit, Tiles};

use crate::config::{Config, PanelBackground};
use crate::wall_tiles::{self, ScreenPicture};
use crate::{Message, Shell, theme};

/// What the pictures were made from, so they're made again only when that changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    path: PathBuf,
    modified: Option<SystemTime>,
    /// The panel's share of the screen, and how much of it the fade takes, in percent.
    width: u16,
    fade: u32,
}

impl Key {
    /// None when the panel isn't set to a picture (or none is chosen).
    pub fn of(c: &Config, width: u16) -> Option<Key> {
        if c.switcher_panel_background != PanelBackground::Picture || c.switcher_panel_picture.is_empty() {
            return None;
        }
        let path = PathBuf::from(&c.switcher_panel_picture);
        Some(Key { modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(), path, width, fade: c.switcher_panel_fade.min(100) })
    }
}

#[derive(Debug, Clone)]
pub struct Ready {
    pub key: Key,
    /// The panel's picture for each screen; None when the file can't be read.
    pub pictures: Option<Arc<Vec<ScreenPicture>>>,
}

impl Ready {
    /// Whether there's one for this screen (or there can't be).
    pub fn has(&self, screen: (f32, f32), scale: f32, width: u16) -> bool {
        self.pictures.as_ref().is_none_or(|v| v.iter().any(|p| p.is_for(panel_size(screen, scale, width), scale)))
    }
}

/// The panel's size on a screen, its width rounded up to whole pixels so no gap shows beside it.
fn panel_size(screen: (f32, f32), scale: f32, width: u16) -> (f32, f32) {
    ((screen.0 * width as f32 / 100.0 * scale).ceil() / scale, screen.1)
}

/// Read the picture and lay it out for the panel on each screen. Slow: off the UI thread.
pub fn make(key: Key) -> Ready {
    let pictures = wallpaper::decode(&key.path).map(|src| {
        let lay = |(screen, scale): ((f32, f32), f32)| {
            let mut t = wallpaper::screen_tiles(&src, Fit::Fill, [0, 0, 0], panel_size(screen, scale, key.width), scale);
            fade_tiles(&mut t, key.fade);
            ScreenPicture::from(t)
        };
        Arc::new(wallpaper::screen_sizes().into_iter().map(lay).collect())
    });
    Ready { key, pictures }
}

/// How opaque the background is at `x` (0 the left edge to 1 the right) with a fade over `fade` %.
fn fade_at(x: f32, fade: u32) -> f32 {
    if fade == 0 { 1.0 } else { (x * 100.0 / fade as f32).clamp(0.0, 1.0) }
}

fn fade_tiles(t: &mut Tiles, fade: u32) {
    if fade == 0 {
        return;
    }
    let full = t.width.max(1) as f32;
    for line in &mut t.rows {
        let mut left = 0;
        for (w, _, px) in line {
            for (i, p) in px.chunks_exact_mut(4).enumerate() {
                let x = left + i as u32 % *w;
                p[3] = (p[3] as f32 * fade_at((x as f32 + 0.5) / full, fade)).round() as u8;
            }
            left += *w;
        }
    }
}

impl Shell {
    /// Whether the panel is just the theme's colour, which text reads on.
    pub(crate) fn panel_plain(&self) -> bool {
        self.config.switcher_panel_background == PanelBackground::Theme && self.config.switcher_panel_fade == 0
    }

    /// The side panel's `content` on its background.
    pub(crate) fn panel_backed<'a>(&'a self, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        let c = &self.config;
        let opacity = c.switcher_panel_opacity.min(100) as f32 / 100.0;
        let fade = c.switcher_panel_fade.min(100);
        // still being made, or the file is gone: the theme's colour
        if c.switcher_panel_background == PanelBackground::Picture {
            if let Some(pictures) = self.panel_bg.as_ref().and_then(|b| b.pictures.clone()) {
                let plain = move || colour(theme::panel(), opacity, fade, Space::new().width(Length::Fill).height(Length::Fill));
                let picture = responsive(move |area| {
                    // the whole screen's height, cut off at the foot by a bar on that screen
                    let fits = |p: &&ScreenPicture| (p.logical.0 - area.width).abs() < 1.5 && p.logical.1 > area.height - 1.0;
                    match pictures.iter().filter(fits).min_by(|a, b| a.logical.1.total_cmp(&b.logical.1)) {
                        Some(p) => wall_tiles::placed(p.whole(opacity), 0.0, 0.0),
                        None => plain(),
                    }
                });
                return stack![picture, content.into()].width(Length::Fill).height(Length::Fill).into();
            }
        }
        let base = match (c.switcher_panel_background, crate::config::parse_hex(&c.switcher_panel_colour)) {
            (PanelBackground::Colour, Some(v)) => Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8),
            _ => theme::panel(),
        };
        colour(base, opacity, fade, content)
    }
}

/// `content` on a colour, with the panel's edge drawn unless it fades away.
fn colour<'a>(base: Color, opacity: f32, fade: u32, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let at = move |a: f32| Color { a: opacity * a, ..base };
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| {
            if fade == 0 {
                return container::Style { background: Some(at(1.0).into()), border: Border { color: theme::line(), width: 1.0, radius: 0.0.into() }, ..Default::default() };
            }
            // to the right
            let g = iced::gradient::Linear::new(iced::Degrees(90.0)).add_stop(0.0, at(0.0)).add_stop(fade as f32 / 100.0, at(1.0));
            container::Style { background: Some(iced::Gradient::from(g).into()), ..Default::default() }
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_across_the_tiles() {
        assert_eq!(fade_at(0.0, 0), 1.0);
        assert_eq!(fade_at(0.25, 50), 0.5);
        assert_eq!(fade_at(0.8, 50), 1.0);
        // wide enough for two tiles, so the second carries on where the first stopped
        let src = wallpaper::RgbaImage::from_pixel(4, 4, [9, 9, 9, 255].into());
        let mut t = wallpaper::screen_tiles(&src, Fit::Fill, [0, 0, 0], (1000.0, 8.0), 1.0);
        fade_tiles(&mut t, 100);
        let alpha = |tile: usize, x: usize| t.rows[0][tile].2[x * 4 + 3] as i32;
        assert_eq!(alpha(0, 0), 0);
        assert!((alpha(1, 0) - alpha(0, 511)).abs() <= 1);
        assert_eq!(alpha(1, 487), 255);
    }

    #[test]
    fn a_key_only_for_a_chosen_picture() {
        let mut c = Config::default();
        assert!(Key::of(&c, 40).is_none());
        c.switcher_panel_background = PanelBackground::Picture;
        assert!(Key::of(&c, 40).is_none());
        c.switcher_panel_picture = "/no/such.png".into();
        let k = Key::of(&c, 40).unwrap();
        // a file that can't be read is remembered as such, not tried again and again
        let r = make(k.clone());
        assert!(r.pictures.is_none() && r.key == k && r.has((1920.0, 1080.0), 1.0, 40));
    }
}
