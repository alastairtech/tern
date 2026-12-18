//! The Wallpaper page: the desktop's and the lock screen's backgrounds, with live previews
//! and a thumbnail browser. Saves to ~/.config/tern/wallpaper.toml, which tern-wallpaper and
//! tern-lock read.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iced::widget::{Space, button, column, container, image, row, stack, text};
use iced::{Alignment, Border, Color, ContentFit, Length, Task};
use tern_common::wallpaper::{self, Fit, LockSource, Source, Wallpaper};

use crate::ui::{self, El};
use crate::Message;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Desktop,
    Lock,
}

/// Which colour field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hex {
    Colour,
    From,
    To,
    Lock,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tab(Target),
    Source(Source),
    LockSource(LockSource),
    /// Browse this folder (and, in a slideshow, show it).
    Folder(PathBuf),
    Thumb(u64, PathBuf, Option<PathBuf>),
    /// Use this image for the tab's target.
    Pick(PathBuf),
    Fit(Fit),
    Hex(Hex, String),
    Angle(f32),
    Interval(u32),
    /// The custom interval field, in minutes.
    IntervalText(String),
    NextPicture,
    Shuffle(bool),
    Transition(wallpaper::Transition),
    TransitionMs(u32),
    Blur(f32),
    Dim(f32),
    /// A slider was let go: save.
    Save,
    ChooseFile,
    AddFolder,
    ChoseFile(Result<Option<PathBuf>, String>),
    AddedFolder(Result<Option<PathBuf>, String>),
    Prepared(PathBuf, u32, Option<PathBuf>),
}

pub struct Wall {
    pub cfg: Wallpaper,
    tab: Target,
    folders: Vec<PathBuf>,
    folder: Option<PathBuf>,
    images: Vec<PathBuf>,
    thumbs: HashMap<PathBuf, PathBuf>,
    /// Which browse the thumbnails coming in belong to.
    generation: u64,
    job: Option<iced::task::Handle>,
    /// Blurred copies for the previews, by (source, radius).
    blurred: HashMap<(PathBuf, u32), PathBuf>,
    preparing: Vec<(PathBuf, u32)>,
    /// What is typed in the colour fields (saved only once it is a colour).
    hex: HashMap<Hex, String>,
    interval_text: String,
    /// The slideshow picture last shown in the preview, to notice when it changes.
    slide_now: Option<PathBuf>,
    pub error: Option<String>,
}

impl Wall {
    pub fn new() -> (Wall, Task<Message>) {
        let cfg = Wallpaper::load();
        let folders = cfg.picker_folders();
        let hex = HashMap::from([
            (Hex::Colour, cfg.desktop.colour.clone()),
            (Hex::From, cfg.desktop.gradient_from.clone()),
            (Hex::To, cfg.desktop.gradient_to.clone()),
            (Hex::Lock, cfg.lock.colour.clone()),
        ]);
        let interval_text = cfg.desktop.interval_min.to_string();
        let mut w = Wall {
            cfg,
            tab: Target::Desktop,
            folders,
            folder: None,
            images: vec![],
            thumbs: HashMap::new(),
            generation: 0,
            job: None,
            blurred: HashMap::new(),
            preparing: vec![],
            hex,
            interval_text,
            slide_now: None,
            error: None,
        };
        // start in the current picture's folder, or the slideshow's, or the first one
        let start = Path::new(&w.cfg.desktop.image)
            .parent()
            .filter(|p| p.is_dir() && !w.cfg.desktop.image.is_empty())
            .map(Path::to_path_buf)
            .or_else(|| Some(PathBuf::from(&w.cfg.desktop.folder)).filter(|p| p.is_dir()))
            .or_else(|| w.folders.first().cloned());
        let mut tasks = vec![];
        if let Some(f) = start {
            if !w.folders.contains(&f) {
                w.folders.push(f.clone());
            }
            tasks.push(w.browse(f));
        }
        tasks.push(w.prepare_previews());
        (w, Task::batch(tasks))
    }

    fn save(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.error = Some(format!("Couldn't save: {e}"));
        }
    }

    /// List a folder and make its thumbnails, four at a time, as a stream.
    fn browse(&mut self, folder: PathBuf) -> Task<Message> {
        if let Some(j) = self.job.take() {
            j.abort();
        }
        self.generation += 1;
        let generation = self.generation;
        self.images = wallpaper::images_in(&folder);
        self.folder = Some(folder);
        let todo: Vec<PathBuf> = self.images.iter().filter(|p| !self.thumbs.contains_key(*p)).cloned().collect();
        if todo.is_empty() {
            return Task::none();
        }
        let stream = iced::stream::channel(16, async move |mut out: iced::futures::channel::mpsc::Sender<(PathBuf, Option<PathBuf>)>| {
            use iced::futures::SinkExt;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let todo = std::sync::Arc::new(std::sync::Mutex::new(todo.into_iter()));
            for _ in 0..4 {
                let (tx, todo) = (tx.clone(), todo.clone());
                std::thread::spawn(move || loop {
                    let Some(p) = todo.lock().unwrap().next() else { break };
                    let t = wallpaper::thumbnail(&p);
                    if tx.send((p, t)).is_err() {
                        break; // the browse was replaced
                    }
                });
            }
            drop(tx);
            while let Some(item) = rx.recv().await {
                if out.send(item).await.is_err() {
                    break;
                }
            }
        });
        let (task, handle) = Task::run(stream, move |(p, t)| Message::Wall(Msg::Thumb(generation, p, t))).abortable();
        self.job = Some(handle);
        task
    }

    /// The image each preview shows, before blur.
    fn desktop_source(&self) -> Option<PathBuf> {
        wallpaper::desktop_image(&self.cfg.desktop)
    }

    fn lock_source(&self) -> Option<PathBuf> {
        match self.cfg.lock.source {
            LockSource::Desktop => self.desktop_source(),
            LockSource::Image => Some(PathBuf::from(&self.cfg.lock.image)).filter(|p| p.is_file()),
            LockSource::Colour => None,
        }
    }

    /// Make the blurred copies the previews need (the same files tern-wallpaper and
    /// tern-lock use, so they are ready for them too).
    fn prepare_previews(&mut self) -> Task<Message> {
        let wants = [(self.desktop_source(), self.cfg.desktop.blur), (self.lock_source(), self.cfg.lock.blur)];
        let mut tasks = vec![];
        for (src, r) in wants {
            let Some(src) = src else { continue };
            let key = (src.clone(), r);
            if r == 0 || self.blurred.contains_key(&key) || self.preparing.contains(&key) {
                continue;
            }
            self.preparing.push(key);
            tasks.push(Task::perform(
                async move {
                    let s = src.clone();
                    let out = tokio::task::spawn_blocking(move || wallpaper::blurred(&s, r)).await.ok().flatten();
                    (src, r, out)
                },
                |(s, r, o)| Message::Wall(Msg::Prepared(s, r, o)),
            ));
        }
        Task::batch(tasks)
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        let mut save = true;
        match msg {
            Msg::Tab(t) => {
                self.tab = t;
                save = false;
            }
            Msg::Source(s) => {
                self.cfg.desktop.source = s;
                if s == Source::Slideshow && self.cfg.desktop.folder.is_empty() {
                    if let Some(f) = &self.folder {
                        self.cfg.desktop.folder = f.to_string_lossy().into();
                    }
                }
            }
            Msg::LockSource(s) => self.cfg.lock.source = s,
            Msg::Folder(f) => {
                if self.tab == Target::Desktop && self.cfg.desktop.source == Source::Slideshow {
                    self.cfg.desktop.folder = f.to_string_lossy().into();
                    self.save();
                }
                return Task::batch([self.browse(f), self.prepare_previews()]);
            }
            Msg::Thumb(g, p, t) => {
                if let (true, Some(t)) = (g == self.generation, t) {
                    self.thumbs.insert(p, t);
                }
                return Task::none();
            }
            Msg::Pick(p) => {
                let p = p.to_string_lossy().to_string();
                match self.tab {
                    Target::Desktop => {
                        self.cfg.desktop.image = p;
                        self.cfg.desktop.source = Source::Image;
                    }
                    Target::Lock => {
                        self.cfg.lock.image = p;
                        self.cfg.lock.source = LockSource::Image;
                    }
                }
            }
            Msg::Fit(f) => self.cfg.desktop.fit = f,
            Msg::Hex(which, t) => {
                let ok = tern_common::parse_hex(&t).map(|v| format!("#{v:06x}"));
                self.hex.insert(which, t);
                let Some(v) = ok else { return Task::none() };
                let d = &mut self.cfg.desktop;
                match which {
                    Hex::Colour => d.colour = v,
                    Hex::From => d.gradient_from = v,
                    Hex::To => d.gradient_to = v,
                    Hex::Lock => self.cfg.lock.colour = v,
                }
            }
            Msg::Angle(v) => {
                self.cfg.desktop.gradient_angle = v.round() as u32;
                save = false;
            }
            Msg::Interval(m) => {
                self.cfg.desktop.interval_min = m;
                self.interval_text = m.to_string();
            }
            Msg::IntervalText(t) => {
                let digits: String = t.chars().filter(char::is_ascii_digit).take(5).collect();
                self.interval_text = digits.clone();
                match digits.parse::<u32>() {
                    Ok(m) if m >= 1 => self.cfg.desktop.interval_min = m,
                    _ => return Task::none(),
                }
            }
            Msg::NextPicture => self.cfg.desktop.slide_offset = self.cfg.desktop.slide_offset.wrapping_add(1),
            Msg::Shuffle(b) => self.cfg.desktop.shuffle = b,
            Msg::Transition(t) => self.cfg.desktop.transition = t,
            Msg::TransitionMs(ms) => self.cfg.desktop.transition_ms = ms,
            Msg::Blur(v) => {
                match self.tab {
                    Target::Desktop => self.cfg.desktop.blur = v.round() as u32,
                    Target::Lock => self.cfg.lock.blur = v.round() as u32,
                }
                save = false;
            }
            Msg::Dim(v) => {
                match self.tab {
                    Target::Desktop => self.cfg.desktop.dim = v.round() as u32,
                    Target::Lock => self.cfg.lock.dim = v.round() as u32,
                }
                save = false;
            }
            Msg::Save => {}
            Msg::ChooseFile => {
                let start = self.folder.clone();
                return Task::perform(crate::portal::pick_image(start), |r| Message::Wall(Msg::ChoseFile(r)));
            }
            Msg::AddFolder => return Task::perform(async { crate::portal::pick_folder("Add a wallpaper folder").await }, |r| Message::Wall(Msg::AddedFolder(r))),
            Msg::ChoseFile(r) => match r {
                Ok(Some(p)) => {
                    let mut t = self.update(Msg::Pick(p.clone()));
                    if let Some(dir) = p.parent().map(Path::to_path_buf) {
                        if !self.folders.contains(&dir) {
                            self.folders.push(dir.clone());
                        }
                        t = Task::batch([t, self.browse(dir)]);
                    }
                    return t;
                }
                Ok(None) => return Task::none(),
                Err(e) => {
                    self.error = Some(format!("No file dialog: {e}"));
                    return Task::none();
                }
            },
            Msg::AddedFolder(r) => match r {
                Ok(Some(dir)) => {
                    let s = dir.to_string_lossy().to_string();
                    if !self.cfg.folders.contains(&s) {
                        self.cfg.folders.push(s);
                        self.save();
                    }
                    if !self.folders.contains(&dir) {
                        self.folders.push(dir.clone());
                    }
                    return self.update(Msg::Folder(dir));
                }
                Ok(None) => return Task::none(),
                Err(e) => {
                    self.error = Some(format!("No file dialog: {e}"));
                    return Task::none();
                }
            },
            Msg::Prepared(s, r, out) => {
                self.preparing.retain(|k| *k != (s.clone(), r));
                if let Some(o) = out {
                    self.blurred.insert((s, r), o);
                }
                return Task::none();
            }
        }
        if save {
            self.save();
        }
        self.prepare_previews()
    }

    /// Called every couple of seconds: when the slideshow moves on, follow it in the preview.
    pub fn tick(&mut self) -> Task<Message> {
        if self.cfg.desktop.source != Source::Slideshow {
            return Task::none();
        }
        let now = self.desktop_source();
        if now == self.slide_now {
            return Task::none();
        }
        self.slide_now = now;
        self.prepare_previews()
    }

    // ---- view ----

    /// What to draw for an image in a preview: its blurred copy, else a thumbnail, else itself.
    fn preview_file(&self, src: &Path, blur: u32) -> PathBuf {
        if blur > 0 {
            if let Some(b) = self.blurred.get(&(src.to_path_buf(), blur)) {
                return b.clone();
            }
        }
        self.thumbs.get(src).cloned().unwrap_or_else(|| src.to_path_buf())
    }

    fn preview(&self, target: Target) -> El {
        let (w, h) = (300.0, 169.0);
        let d = &self.cfg.desktop;
        let solid = |c: Color| -> El { container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(c)).into() };
        let gradient = || -> El {
            let g = iced::gradient::Linear::new(iced::Radians((d.gradient_angle as f32).to_radians()))
                .add_stop(0.0, ui::colour(&d.gradient_from, 0x1b2b3f))
                .add_stop(1.0, ui::colour(&d.gradient_to, 0x0d1117));
            container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(g)).into()
        };
        let picture = |src: &Path, blur: u32, fit: Fit| -> El {
            let f = match fit {
                Fit::Fill => ContentFit::Cover,
                Fit::Fit => ContentFit::Contain,
                Fit::Stretch => ContentFit::Fill,
                Fit::Centre | Fit::Tile => ContentFit::ScaleDown,
            };
            let img = image(image::Handle::from_path(self.preview_file(src, blur))).content_fit(f).width(Length::Fill).height(Length::Fill);
            stack![solid(ui::colour(&d.colour, 0x0d1117)), container(img).center(Length::Fill)].into()
        };
        let (base, dim): (El, u32) = match target {
            Target::Desktop => (
                match (d.source, self.desktop_source()) {
                    (Source::Gradient, _) => gradient(),
                    (Source::Image | Source::Slideshow, Some(src)) => picture(&src, d.blur, d.fit),
                    _ => solid(ui::colour(&d.colour, 0x0d1117)),
                },
                d.dim,
            ),
            Target::Lock => {
                let l = &self.cfg.lock;
                let base = match (l.source, self.lock_source()) {
                    (LockSource::Colour, _) => solid(ui::colour(&l.colour, 0x0d1117)),
                    (_, Some(src)) => picture(&src, l.blur, Fit::Fill),
                    (LockSource::Desktop, None) if d.source == Source::Gradient => gradient(),
                    (LockSource::Desktop, None) => solid(ui::colour(&d.colour, 0x0d1117)),
                    (LockSource::Image, None) => solid(ui::colour(&l.colour, 0x0d1117)),
                };
                (base, l.dim)
            }
        };
        let shade = solid(Color { a: dim.min(90) as f32 / 100.0, ..Color::BLACK });
        let mut layers = stack![base, shade];
        if target == Target::Lock {
            let now = chrono::Local::now().format("%H:%M").to_string();
            layers = layers.push(
                container(
                    column![
                        text(now).font(ui::mono()).size(26).color(ui::accent()),
                        container(Space::new()).width(90).height(12).style(|_| container::Style {
                            border: Border { color: ui::accent(), width: 1.0, radius: 6.0.into() },
                            ..Default::default()
                        }),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .center(Length::Fill),
            );
        }
        let chosen = self.tab == target;
        let frame = container(layers).width(w).height(h).clip(true).style(move |_| container::Style {
            border: Border { color: if chosen { ui::accent() } else { ui::line() }, width: if chosen { 2.0 } else { 1.0 }, radius: 10.0.into() },
            ..Default::default()
        });
        let name = match target {
            Target::Desktop => "Desktop",
            Target::Lock => "Lock screen",
        };
        button(column![frame, text(name).color(if chosen { ui::text_colour() } else { ui::dim() })].spacing(8).align_x(Alignment::Center))
            .padding(0)
            .on_press(Message::Wall(Msg::Tab(target)))
            .style(|_, _| button::Style::default())
            .into()
    }

    fn browser(&self, selected: &str) -> El {
        let mut chips = row![].spacing(6);
        for f in &self.folders {
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| f.display().to_string());
            chips = chips.push(ui::chip(name, self.folder.as_ref() == Some(f), Message::Wall(Msg::Folder(f.clone()))));
        }
        chips = chips.push(ui::action("Add folder…", Some(Message::Wall(Msg::AddFolder))));
        chips = chips.push(ui::action("Choose a file…", Some(Message::Wall(Msg::ChooseFile))));

        let mut tiles = vec![];
        for p in &self.images {
            let chosen = p.to_string_lossy() == selected;
            let inner: El = match self.thumbs.get(p) {
                Some(t) => image(image::Handle::from_path(t)).content_fit(ContentFit::Cover).width(Length::Fill).height(Length::Fill).into(),
                None => container(text("…").color(ui::dim())).center(Length::Fill).into(),
            };
            let tile = container(inner).width(150).height(84).padding(if chosen { 3 } else { 1 }).clip(true).style(move |_| container::Style {
                background: Some(ui::panel().into()),
                border: Border { color: if chosen { ui::accent() } else { ui::line() }, width: if chosen { 3.0 } else { 1.0 }, radius: 8.0.into() },
                ..Default::default()
            });
            tiles.push(
                button(tile)
                    .padding(0)
                    .on_press(Message::Wall(Msg::Pick(p.clone())))
                    .style(|_, st| button::Style {
                        background: None,
                        border: Border { color: if matches!(st, button::Status::Hovered) { ui::text_colour() } else { Color::TRANSPARENT }, width: 1.0, radius: 9.0.into() },
                        ..Default::default()
                    })
                    .into(),
            );
        }
        let count = match &self.folder {
            Some(f) => format!("{} images in {}", self.images.len(), f.display()),
            None => "No wallpaper folders found yet: add one".into(),
        };
        let grid: El = if tiles.is_empty() { Space::new().height(0).into() } else { iced::widget::Row::from_vec(tiles).spacing(10).wrap().vertical_spacing(10).into() };
        column![iced::widget::Row::from_vec(vec![chips.wrap().vertical_spacing(6).into()]), text(count).size(ui::SIZE - 2.0).color(ui::dim()), grid]
            .spacing(12)
            .padding([12, 0])
            .into()
    }

    fn effects(&self, blur: u32, dim: u32) -> El {
        ui::card(column![
            ui::slider_row("Blur", blur, 0.0..=64.0, " px", |v| Message::Wall(Msg::Blur(v)), Message::Wall(Msg::Save)),
            ui::divider(),
            ui::slider_row("Dim", dim, 0.0..=80.0, " %", |v| Message::Wall(Msg::Dim(v)), Message::Wall(Msg::Save)),
        ])
    }

    fn hex_field(&self, which: Hex, title: &str, hint: &str) -> El {
        ui::hex_row(title, hint, self.hex.get(&which).map(String::as_str).unwrap_or(""), move |t| Message::Wall(Msg::Hex(which, t)))
    }

    pub fn view(&self) -> El {
        let previews = row![self.preview(Target::Desktop), self.preview(Target::Lock)].spacing(20);
        let mut body = column![container(previews).center_x(Length::Fill)].spacing(12);
        if let Some(e) = &self.error {
            body = body.push(text(e.clone()).color(ui::error()));
        }
        match self.tab {
            Target::Desktop => {
                let d = &self.cfg.desktop;
                let sources = [("Picture", Source::Image), ("Colour", Source::Colour), ("Gradient", Source::Gradient), ("Slideshow", Source::Slideshow)];
                body = body.push(ui::section("DESKTOP")).push(ui::card(ui::choice(
                    "Background",
                    "What the desktop shows",
                    sources.into_iter().map(|(n, s)| (n, d.source == s, Message::Wall(Msg::Source(s)))).collect(),
                )));
                match d.source {
                    Source::Image | Source::Slideshow => {
                        let mut opts = column![ui::choice(
                            "Fit",
                            match d.fit {
                                Fit::Fill => "Cover the screen, cropping the edges",
                                Fit::Fit => "Show all of it, with the colour around",
                                Fit::Stretch => "Stretch to the screen's shape",
                                Fit::Centre => "Actual size in the middle",
                                Fit::Tile => "Repeat at actual size",
                            },
                            Fit::ALL.into_iter().map(|f| (f.name(), d.fit == f, Message::Wall(Msg::Fit(f)))).collect(),
                        )];
                        if matches!(d.fit, Fit::Fit | Fit::Centre) {
                            opts = opts.push(ui::divider()).push(self.hex_field(Hex::Colour, "Background colour", "Around the picture"));
                        }
                        if d.source == Source::Slideshow {
                            let intervals = [(1, "1 min"), (5, "5 min"), (15, "15 min"), (30, "30 min"), (60, "1 h"), (180, "3 h"), (1440, "Daily")];
                            let folder = if d.folder.is_empty() { "Pick a folder below".to_string() } else { d.folder.clone() };
                            let next = chrono::DateTime::<chrono::Local>::from(wallpaper::next_change(d, std::time::SystemTime::now()));
                            let left = (next - chrono::Local::now()).num_seconds().max(0);
                            let left = match left {
                                s if s < 60 => "under a minute".to_string(),
                                s if s < 3600 => format!("{} min", s / 60 + 1),
                                s => format!("{} h {} min", s / 3600, (s % 3600) / 60),
                            };
                            let when = if next.date_naive() == chrono::Local::now().date_naive() {
                                next.format("%H:%M").to_string()
                            } else {
                                next.format("%a %H:%M").to_string()
                            };
                            let custom_bad = self.interval_text.parse::<u32>().map_or(true, |m| m < 1);
                            opts = opts
                                .push(ui::divider())
                                .push(ui::row_with("Folder", &folder, Space::new().width(0)))
                                .push(ui::divider())
                                .push(ui::choice(
                                    "Change every",
                                    "",
                                    intervals.into_iter().map(|(m, n)| (n, d.interval_min == m, Message::Wall(Msg::Interval(m)))).collect(),
                                ))
                                .push(ui::divider())
                                .push(ui::row_with(
                                    "Custom interval",
                                    if custom_bad { "A whole number of minutes, 1 or more" } else { "Any number of minutes" },
                                    row![
                                        iced::widget::text_input("30", &self.interval_text)
                                            .on_input(|t| Message::Wall(Msg::IntervalText(t)))
                                            .font(ui::mono())
                                            .width(72)
                                            .padding([6, 8])
                                            .align_x(iced::alignment::Horizontal::Right)
                                            .style(ui::input_style(custom_bad)),
                                        text("min").color(ui::dim()),
                                    ]
                                    .spacing(8)
                                    .align_y(Alignment::Center),
                                ))
                                .push(ui::divider())
                                .push(ui::row_with(
                                    &format!("Next change at {when}"),
                                    &format!("In {left}. Changes fall on the clock, so every 30 minutes means :00 and :30"),
                                    ui::action("Next picture", Some(Message::Wall(Msg::NextPicture))),
                                ))
                                .push(ui::divider())
                                .push(ui::toggle_row("Shuffle", "Random order rather than by name", d.shuffle, |b| Message::Wall(Msg::Shuffle(b))))
                                .push(ui::divider())
                                .push(ui::choice(
                                    "Transition",
                                    &format!("{}. Try it with Next picture", d.transition.about()),
                                    wallpaper::Transition::ALL.into_iter().map(|t| (t.name(), d.transition == t, Message::Wall(Msg::Transition(t)))).collect(),
                                ));
                            if d.transition != wallpaper::Transition::None {
                                let lengths = [(500, "Quick"), (1000, "Normal"), (2000, "Slow"), (4000, "Very slow")];
                                opts = opts.push(ui::divider()).push(ui::choice(
                                    "Transition length",
                                    &format!("{:.1} seconds", d.transition_ms as f32 / 1000.0),
                                    lengths.into_iter().map(|(ms, n)| (n, d.transition_ms == ms, Message::Wall(Msg::TransitionMs(ms)))).collect(),
                                ));
                            }
                        }
                        body = body.push(ui::card(opts));
                        body = body.push(ui::section("EFFECTS")).push(self.effects(d.blur, d.dim));
                        body = body.push(ui::section(if d.source == Source::Slideshow { "SLIDESHOW FOLDER" } else { "PICTURES" }));
                        let selected = if d.source == Source::Slideshow { String::new() } else { d.image.clone() };
                        body = body.push(self.browser(&selected));
                    }
                    Source::Colour => {
                        body = body.push(ui::card(self.hex_field(Hex::Colour, "Colour", "Hex, like #0d1117")));
                        body = body.push(ui::section("EFFECTS")).push(ui::card(ui::slider_row(
                            "Dim",
                            d.dim,
                            0.0..=80.0,
                            " %",
                            |v| Message::Wall(Msg::Dim(v)),
                            Message::Wall(Msg::Save),
                        )));
                    }
                    Source::Gradient => {
                        body = body.push(ui::card(column![
                            self.hex_field(Hex::From, "From", "Where the gradient starts"),
                            ui::divider(),
                            self.hex_field(Hex::To, "To", "Where it ends"),
                            ui::divider(),
                            ui::slider_row("Angle", d.gradient_angle, 0.0..=359.0, "°", |v| Message::Wall(Msg::Angle(v)), Message::Wall(Msg::Save)),
                        ]));
                    }
                }
            }
            Target::Lock => {
                let l = &self.cfg.lock;
                let sources = [("Same as desktop", LockSource::Desktop), ("Picture", LockSource::Image), ("Colour", LockSource::Colour)];
                body = body.push(ui::section("LOCK SCREEN")).push(ui::card(ui::choice(
                    "Background",
                    "Behind the clock and password field",
                    sources.into_iter().map(|(n, s)| (n, l.source == s, Message::Wall(Msg::LockSource(s)))).collect(),
                )));
                match l.source {
                    LockSource::Colour => {
                        body = body.push(ui::card(self.hex_field(Hex::Lock, "Colour", "Hex, like #0d1117")));
                    }
                    LockSource::Desktop | LockSource::Image => {
                        body = body.push(ui::section("EFFECTS")).push(self.effects(l.blur, l.dim));
                        if l.source == LockSource::Image {
                            body = body.push(ui::section("PICTURES")).push(self.browser(&l.image));
                        }
                    }
                }
            }
        }
        body.into()
    }
}
