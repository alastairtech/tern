//! tern-wallpaper: draws the desktop wallpaper from ~/.config/tern/wallpaper.toml on every
//! output, on the background layer. Changes to the file (from Tern Settings) show within a
//! couple of seconds; a slideshow moves on by the clock.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use iced::widget::{Space, column, container, image, responsive, row, stack};
use iced::{Color, ContentFit, Element, Length, Subscription, Task};
use iced_layershell::build_pattern::daemon;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use tern_common::wallpaper::{self, Fit, Source, Wallpaper};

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

/// The image on screen: which source and blur it was made from, the file to draw, its size.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    source: PathBuf,
    blur: u32,
    file: PathBuf,
    size: Option<(u32, u32)>,
}

struct Wall {
    cfg: Wallpaper,
    modified: Option<SystemTime>,
    shown: Option<Shown>,
    /// The source and blur being prepared, so a slow blur isn't started twice.
    preparing: Option<(PathBuf, u32)>,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    Prepared(Option<Shown>),
}

pub fn colour(hex: &str, fallback: u32) -> Color {
    let v = tern_common::parse_hex(hex).unwrap_or(fallback);
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Wall {
    fn new() -> (Self, Task<Message>) {
        let mut w = Wall { cfg: Wallpaper::load(), modified: Wallpaper::modified(), shown: None, preparing: None };
        let task = w.refresh();
        (w, task)
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick)
    }

    /// Start preparing the image the settings call for, if it isn't the one shown.
    fn refresh(&mut self) -> Task<Message> {
        let Some(src) = wallpaper::desktop_image(&self.cfg.desktop) else {
            self.shown = None;
            return Task::none();
        };
        let blur = self.cfg.desktop.blur;
        let want = (src.clone(), blur);
        if self.shown.as_ref().is_some_and(|s| (s.source.clone(), s.blur) == want) || self.preparing.as_ref() == Some(&want) {
            return Task::none();
        }
        self.preparing = Some(want);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let file = wallpaper::blurred(&src, blur)?;
                    let size = wallpaper::size_of(&file);
                    Some(Shown { source: src, blur, file, size })
                })
                .await
                .ok()
                .flatten()
            },
            Message::Prepared,
        )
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
            Message::Prepared(s) => {
                self.preparing = None;
                if s.is_some() {
                    self.shown = s;
                }
            }
            _ => {}
        }
        Task::none()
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
                let s = self.shown.clone().unwrap();
                stack![container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(bg)), picture(&s, d.fit)].into()
            }
            _ => container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(bg)).into(),
        };
        let dim = d.dim.min(90) as f32 / 100.0;
        stack![base, container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(Color { a: dim, ..Color::BLACK }))]
            .into()
    }
}

/// The image laid out by `fit`.
fn picture<'a>(s: &Shown, fit: Fit) -> Element<'a, Message> {
    let handle = image::Handle::from_path(&s.file);
    let full = |f: ContentFit| -> Element<'a, Message> {
        container(image(handle.clone()).content_fit(f).width(Length::Fill).height(Length::Fill)).center(Length::Fill).into()
    };
    match fit {
        Fit::Fill => full(ContentFit::Cover),
        Fit::Fit => full(ContentFit::Contain),
        Fit::Stretch => full(ContentFit::Fill),
        Fit::Centre => full(ContentFit::None),
        Fit::Tile => {
            let Some((w, h)) = s.size.filter(|(w, h)| *w > 0 && *h > 0) else { return full(ContentFit::None) };
            let handle = handle.clone();
            responsive(move |size| {
                let (cols, rows) = ((size.width / w as f32).ceil() as usize, (size.height / h as f32).ceil() as usize);
                let mut grid = column![];
                for _ in 0..rows.min(64) {
                    let mut r = row![];
                    for _ in 0..cols.min(64) {
                        r = r.push(image(handle.clone()).width(w as f32).height(h as f32));
                    }
                    grid = grid.push(r);
                }
                container(grid).clip(true).width(Length::Fill).height(Length::Fill).into()
            })
            .into()
        }
    }
}
