//! tern-wallpaper: draws the desktop wallpaper from ~/.config/tern/wallpaper.toml on every
//! output, on the background layer. Changes to the file (from Tern Settings) show within a
//! couple of seconds; a slideshow moves on by the clock, with the transition it's set to.
//!
//! A picture is laid out for each screen ahead of time, in tiles (wall_tiles), so it draws
//! in full on the first frame: a transition starts with both pictures there.

#[path = "../../tern-shell/src/wall_tiles.rs"]
mod wall_tiles;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use iced::widget::{Space, container, responsive, stack};
use iced::{Color, Element, Length, Size, Subscription, Task};
use iced_layershell::build_pattern::daemon;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use tern_common::wallpaper::{self, Fit, Source, Transition, Wallpaper};
use wall_tiles::{ScreenPicture, placed};

fn main() -> Result<(), iced_layershell::Error> {
    daemon(Wall::new, || "tern-wallpaper".to_string(), Wall::update, Wall::view)
        .subscription(Wall::subscription)
        .style(|_, _| iced::theme::Style { background_color: Color::BLACK, text_color: Color::WHITE })
        .settings(Settings {
            layer_settings: LayerShellSettings {
                size: Some((0, 0)),
                exclusive_zone: -1,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Background,
                keyboard_interactivity: KeyboardInteractivity::None,
                start_mode: StartMode::AllScreens,
                events_transparent: true,
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

/// What a picture on screen was made from: the source and blur, how it's fitted and on what
/// colour, and the screens it was laid out for.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    source: PathBuf,
    blur: u32,
    fit: Fit,
    colour: String,
    screens: Vec<((f32, f32), f32)>,
}

impl Key {
    /// Made from the same picture the same way (whatever the screens).
    fn same_look(&self, other: &(PathBuf, u32, Fit, String)) -> bool {
        (&self.source, self.blur, self.fit, &self.colour) == (&other.0, other.1, other.2, &other.3)
    }
}

/// The picture on screen, laid out for each screen.
#[derive(Debug, Clone)]
struct Shown {
    key: Key,
    pictures: Arc<Vec<ScreenPicture>>,
}

/// A transition under way: from what, which, since when, for how long.
#[derive(Debug, Clone)]
struct Moving {
    from: Arc<Vec<ScreenPicture>>,
    effect: Transition,
    start: Instant,
    length: Duration,
    frames: u32,
}

struct Wall {
    cfg: Wallpaper,
    modified: Option<SystemTime>,
    shown: Option<Shown>,
    moving: Option<Moving>,
    /// What's being prepared, so a slow one isn't started twice.
    preparing: Option<(PathBuf, u32, Fit, String)>,
    /// A screen drew with no picture laid out for it (just plugged in), and its size, for
    /// when niri can't say.
    missing: Arc<AtomicBool>,
    seen: Arc<Mutex<Vec<(f32, f32)>>>,
    seed: u64,
    /// The transition Random picked last.
    last: Transition,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    Frame,
    Prepared(Option<Shown>),
}

pub fn colour(hex: &str, fallback: u32) -> Color {
    let v = tern_common::parse_hex(hex).unwrap_or(fallback);
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn fill<'a>(c: Color) -> Element<'a, Message> {
    container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(c)).into()
}

impl Wall {
    fn new() -> (Self, Task<Message>) {
        let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        let mut w = Wall {
            cfg: Wallpaper::load(),
            modified: Wallpaper::modified(),
            shown: None,
            moving: None,
            preparing: None,
            missing: Arc::default(),
            seen: Arc::default(),
            seed,
            last: Transition::None,
        };
        let task = w.refresh();
        (w, task)
    }

    fn subscription(&self) -> Subscription<Message> {
        let tick = iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick);
        if self.moving.is_some() { Subscription::batch([tick, iced::time::every(Duration::from_millis(16)).map(|_| Message::Frame)]) } else { tick }
    }

    /// Start preparing the picture the settings call for, unless it's the one shown (laid out
    /// for every screen) or already being prepared.
    fn refresh(&mut self) -> Task<Message> {
        let d = &self.cfg.desktop;
        let Some(src) = wallpaper::desktop_image(d) else {
            self.shown = None;
            self.moving = None;
            return Task::none();
        };
        let want = (src, d.blur, d.fit, d.colour.clone());
        let missing = self.missing.load(Ordering::Relaxed);
        if (self.shown.as_ref().is_some_and(|s| s.key.same_look(&want)) && !missing) || self.preparing.as_ref() == Some(&want) {
            return Task::none();
        }
        self.missing.store(false, Ordering::Relaxed);
        self.preparing = Some(want.clone());
        let seen = self.seen.lock().map(|s| s.clone()).unwrap_or_default();
        Task::perform(async move { tokio::task::spawn_blocking(move || prepare(want, seen)).await.ok().flatten() }, Message::Prepared)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                let m = Wallpaper::modified();
                if m != self.modified {
                    self.modified = m;
                    self.cfg = Wallpaper::load();
                }
                return self.refresh();
            }
            Message::Frame => {
                if let Some(m) = &mut self.moving {
                    m.frames += 1;
                    if m.start.elapsed() >= m.length {
                        eprintln!("tern-wallpaper: {} done, {} frames in {:.1} s", m.effect.name(), m.frames, m.start.elapsed().as_secs_f32());
                        self.moving = None;
                    }
                }
            }
            Message::Prepared(s) => {
                self.preparing = None;
                let Some(new) = s else { return Task::none() };
                let (source, chosen, ms) = (self.cfg.desktop.source, self.cfg.desktop.transition, self.cfg.desktop.transition_ms);
                // a slideshow moving on to another picture: the transition from the last
                let from = self.shown.as_ref().filter(|old| source == Source::Slideshow && chosen != Transition::None && old.key.source != new.key.source).map(|old| old.pictures.clone());
                if let Some(from) = from {
                    let effect = if chosen == Transition::Random { self.random_effect() } else { chosen };
                    let length = Duration::from_millis(ms.clamp(100, 10_000) as u64);
                    eprintln!("tern-wallpaper: {} to {}", effect.name(), new.key.source.display());
                    self.moving = Some(Moving { from, effect, start: Instant::now(), length, frames: 0 });
                }
                self.shown = Some(new);
            }
            _ => {}
        }
        Task::none()
    }

    /// One of the transitions, not the same as the last time if it can help it.
    fn random_effect(&mut self) -> Transition {
        let n = Transition::EFFECTS.len() as u64;
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let mut i = self.seed % n;
        if Transition::EFFECTS[i as usize] == self.last {
            i = (i + 1 + self.seed / n % (n - 1)) % n;
        }
        self.last = Transition::EFFECTS[i as usize];
        self.last
    }

    fn view(&self, _id: iced::window::Id) -> Element<'_, Message> {
        let d = &self.cfg.desktop;
        let bg = colour(&d.colour, 0x0d1117);
        let base: Element<'_, Message> = match d.source {
            Source::Gradient => {
                let angle = iced::Radians((d.gradient_angle as f32).to_radians());
                let g = iced::gradient::Linear::new(angle).add_stop(0.0, colour(&d.gradient_from, 0x1b2b3f)).add_stop(1.0, colour(&d.gradient_to, 0x0d1117));
                container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(g)).into()
            }
            Source::Image | Source::Slideshow if self.shown.is_some() => {
                let now = self.shown.as_ref().map(|s| s.pictures.clone()).unwrap_or_default();
                let moving = self.moving.clone();
                let (missing, seen) = (self.missing.clone(), self.seen.clone());
                let pic = responsive(move |area| match wall_tiles::find(&now, area, 0.0) {
                    Some((pic, _)) => {
                        let from = moving.as_ref().and_then(|m| wall_tiles::find(&m.from, area, 0.0).map(|(p, _)| (p, m)));
                        match from {
                            Some((old, m)) => transition(old, pic, m.effect, ease((m.start.elapsed().as_secs_f32() / m.length.as_secs_f32()).min(1.0))),
                            None => placed(pic.whole(1.0), 0.0, 0.0),
                        }
                    }
                    None => {
                        // not laid out for this screen yet: the colour, and again for it
                        note_missing(&missing, &seen, area);
                        Space::new().into()
                    }
                });
                stack![fill(bg), pic].into()
            }
            _ => fill(bg),
        };
        let dim = d.dim.min(90) as f32 / 100.0;
        stack![base, fill(Color { a: dim, ..Color::BLACK })].into()
    }
}

fn note_missing(missing: &AtomicBool, seen: &Mutex<Vec<(f32, f32)>>, area: Size) {
    missing.store(true, Ordering::Relaxed);
    if let Ok(mut s) = seen.lock()
        && !s.contains(&(area.width, area.height))
    {
        s.push((area.width, area.height));
    }
}

/// Make the picture ready for every screen: blurred if it's set to be, decoded, and laid out.
/// Slow (call off the UI thread).
fn prepare((source, blur, fit, colour_hex): (PathBuf, u32, Fit, String), seen: Vec<(f32, f32)>) -> Option<Shown> {
    let file = wallpaper::blurred(&source, blur)?;
    let mut screens = wallpaper::screen_sizes();
    // screens niri didn't tell of (another compositor), as big as they drew
    for (w, h) in seen {
        if !screens.iter().any(|((sw, sh), _)| (sw - w).abs() < 1.0 && (sh - h).abs() < 1.0) {
            screens.push(((w, h), 1.0));
        }
    }
    let src = wallpaper::decode(&file)?;
    let c = colour(&colour_hex, 0x0d1117).into_rgba8();
    let pictures = screens.iter().map(|(size, scale)| ScreenPicture::from(wallpaper::screen_tiles(&src, fit, [c[0], c[1], c[2]], *size, *scale))).collect();
    Some(Shown { key: Key { source, blur, fit, colour: colour_hex, screens }, pictures: Arc::new(pictures) })
}

/// Slow at the ends, quick in the middle.
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Part way (`t`, 0 to 1) from `old` to `new` on one screen.
fn transition<'a>(old: &ScreenPicture, new: &ScreenPicture, effect: Transition, t: f32) -> Element<'a, Message> {
    let (w, h, s) = (new.width, new.height, new.scale);
    let whole = |p: &ScreenPicture, o: f32| placed(p.whole(o), 0.0, 0.0);
    // how much of the width has gone over
    let cut = ((t * w as f32).round() as u32).min(w);
    match effect {
        Transition::Crossfade => stack![whole(old, 1.0), whole(new, t)].into(),
        Transition::FadeBlack if t < 0.5 => stack![fill(Color::BLACK), whole(old, 1.0 - t * 2.0)].into(),
        Transition::FadeBlack => stack![fill(Color::BLACK), whole(new, t * 2.0 - 1.0)].into(),
        // the old goes off to the left as the new comes in behind it
        Transition::Slide => stack![placed(old.part((cut.min(old.width), 0), (old.width, old.height), 1.0), 0.0, 0.0), placed(new.part((0, 0), (cut, h), 1.0), (w - cut) as f32 / s, 0.0)].into(),
        Transition::Cover => stack![whole(old, 1.0), placed(new.part((0, 0), (cut, h), 1.0), (w - cut) as f32 / s, 0.0)].into(),
        Transition::Wipe => stack![whole(old, 1.0), placed(new.part((0, 0), (cut, h), 1.0), 0.0, 0.0)].into(),
        Transition::Blinds => {
            const BANDS: u32 = 8;
            let mut layers = vec![whole(old, 1.0)];
            for b in 0..BANDS {
                let (y0, y1) = (b * h / BANDS, (b + 1) * h / BANDS);
                let open = ((t * (y1 - y0) as f32).round() as u32).min(y1 - y0);
                if open > 0 {
                    layers.push(placed(new.part((0, y0), (w, y0 + open), 1.0), 0.0, y0 as f32 / s));
                }
            }
            iced::widget::Stack::with_children(layers).into()
        }
        Transition::Split => {
            let half = cut / 2;
            let (x0, x1) = (w / 2 - half.min(w / 2), (w / 2 + half).min(w));
            stack![whole(old, 1.0), placed(new.part((x0, 0), (x1, h), 1.0), x0 as f32 / s, 0.0)].into()
        }
        Transition::None | Transition::Random => whole(new, 1.0),
    }
}
