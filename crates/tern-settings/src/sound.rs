//! The Sound page: outputs and inputs (device, connector, volume, balance, mute), a speaker
//! test and a microphone level, the sound cards' profiles, each app's volume and output, the
//! volume keys, casting all sound to a Chromecast or Sonos, and the system sounds. Devices and apps go through PipeWire's PulseAudio side
//! (`pactl`), the microphone level through `parec`, and the system sounds are GNOME's settings
//! (gsettings), which GTK apps follow.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use iced::widget::{Space, column, container, row, slider, text};
use iced::{Alignment, Border, Length, Task};
use serde_json::Value;

use crate::Message;
use crate::config::Config;
use crate::ui::{self, El};

/// A connector on a device: speakers, headphones, a line in.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    pub name: String,
    pub description: String,
    /// Plugged in, or not known to be unplugged.
    pub available: bool,
}

/// An output (sink) or an input (source).
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub index: u32,
    pub name: String,
    pub description: String,
    /// The loudest channel, in percent.
    pub volume: u32,
    pub muted: bool,
    /// -1 all left to 1 all right.
    pub balance: f32,
    /// Two channels, left then right: balance can be set.
    pub stereo: bool,
    pub ports: Vec<Port>,
    pub port: Option<String>,
}

/// One way a sound card can run: which of its outputs and inputs are on.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub name: String,
    pub description: String,
    pub profiles: Vec<Profile>,
    pub active: String,
}

/// An app playing sound, or one recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub index: u32,
    pub app: String,
    pub volume: u32,
    pub muted: bool,
    /// The output (by index) it plays to; for a recording, the input.
    pub device: u32,
}

/// What PipeWire says now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// pactl is installed and the sound server answers.
    pub running: bool,
    pub sinks: Vec<Device>,
    pub sources: Vec<Device>,
    pub default_sink: String,
    pub default_source: String,
    pub cards: Vec<Card>,
    pub playing: Vec<Stream>,
    pub recording: Vec<Stream>,
    /// How casting is going, as tern-shell says.
    pub cast_status: String,
}

impl Snapshot {
    pub fn sink(&self) -> Option<&Device> {
        self.sinks.iter().find(|d| d.name == self.default_sink).or(self.sinks.first())
    }
    pub fn source(&self) -> Option<&Device> {
        self.sources.iter().find(|d| d.name == self.default_source).or(self.sources.first())
    }
}

/// GNOME's sound settings, when its schema is installed.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemSounds {
    pub event: bool,
    pub feedback: bool,
    pub theme: String,
    /// (folder name, shown name) of each sound theme installed.
    pub themes: Vec<(String, String)>,
}

/// The microphone level meter's own stream name, so it isn't listed as an app recording.
const METER: &str = "Tern Settings level meter";

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Box<Snapshot>),
    SysLoaded(Option<SystemSounds>),
    Output(String),
    Input(String),
    OutPort(String),
    InPort(String),
    /// Sliders move the sound at once; letting go lets the page read it back.
    OutVolume(f32),
    OutBalance(f32),
    InVolume(f32),
    Released,
    OutMute(bool),
    InMute(bool),
    /// Play a sound on one side ("left", "right") of the output.
    Test(&'static str),
    Profile(String, String),
    AppVolume(u32, f32),
    AppMute(u32, bool),
    AppOutput(u32, String),
    RecMute(u32, bool),
    Louder(bool),
    Step(f32),
    StepDone,
    Feedback(bool),
    EventSounds(bool),
    InputFeedback(bool),
    Theme(String),
    /// A change finished; read everything again.
    Done(Result<(), String>),
    /// Redraw the level meter and the spectrum.
    Meter,
    /// The equalizer: on or off, a preset, a band moved (live), and a band let go (saved).
    EqOn(bool),
    EqPreset(String),
    EqBand(usize, f32),
    EqSaved,
    EqSet(Result<(), String>),
    CastFind,
    CastFound(Vec<tern_common::cast::Device>),
    CastTo(String),
    CastOffset(f32),
    CastOffsetDone,
}

fn m(msg: Msg) -> Message {
    Message::Sound(msg)
}

/// A choice in a list: what's set, and what's shown.
#[derive(Debug, Clone, PartialEq)]
struct Opt {
    value: String,
    label: String,
}

impl std::fmt::Display for Opt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn opt(value: &str, label: &str) -> Opt {
    Opt { value: value.to_string(), label: label.to_string() }
}

/// The microphone's level, read from `parec` on a thread while the page is open.
#[derive(Default)]
struct Meter {
    source: String,
    level: Arc<AtomicU32>,
    stop: Option<Arc<AtomicBool>>,
}

impl Meter {
    fn start(&mut self, source: &str) {
        if self.stop.is_some() && self.source == source {
            return;
        }
        self.end();
        self.source = source.to_string();
        let child = Command::new("parec")
            .args(["--raw", "--format=s16le", "--channels=1", "--rate=16000", "--latency-msec=40"])
            .arg(format!("--device={source}"))
            .arg(format!("--client-name={METER}"))
            .arg(format!("--stream-name={METER}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let (level, quit) = (self.level.clone(), stop.clone());
        std::thread::spawn(move || {
            let Some(mut out) = child.stdout.take() else { return };
            // 40 ms of sound at a time
            let mut buf = [0u8; 1280];
            while !quit.load(Ordering::Relaxed) {
                let Ok(n) = out.read(&mut buf) else { break };
                if n == 0 {
                    break;
                }
                level.store(peak(&buf[..n & !1]).to_bits(), Ordering::Relaxed);
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        self.stop = Some(stop);
    }

    fn end(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        self.level.store(0f32.to_bits(), Ordering::Relaxed);
    }

    fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

/// The loudest sample in 16-bit sound, from 0 to 1.
fn peak(bytes: &[u8]) -> f32 {
    bytes.as_chunks::<2>().0.iter().map(|b| (i16::from_le_bytes(*b) as f32).abs() / 32768.0).fold(0.0, f32::max).min(1.0)
}

pub struct Sound {
    now: Option<Snapshot>,
    sys: Option<SystemSounds>,
    meter: Meter,
    /// What the meter shows: jumps up, falls back slowly.
    shown: f32,
    /// The spectrum at the top: what's playing, as read, and its bars as drawn.
    vis: tern_common::spectrum::Capture,
    bars: tern_common::spectrum::Bars,
    /// When a moved band was last sent to the equalizer (sent at most every 60 ms).
    eq_sent: Option<std::time::Instant>,
    /// EasyEffects is running (it takes every app's sound through itself).
    easyeffects: bool,
    open: bool,
    /// A slider is held: a read doesn't move it back under the pointer.
    holding: bool,
    error: Option<String>,
    /// The Chromecasts on the network (None while looking).
    casts: Option<Vec<tern_common::cast::Device>>,
}

/// A pactl command, run off the UI thread; an error is what pactl said.
fn pactl(args: Vec<String>) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let out = Command::new("pactl").args(&args).output().map_err(|e| format!("pactl: {e}"))?;
                if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        |r| m(Msg::Done(r)),
    )
}

/// The same, for changes made many times a second (sliders): nothing to read back.
fn pactl_quiet(args: Vec<String>) -> Task<Message> {
    Task::perform(
        async move {
            let _ = tokio::task::spawn_blocking(move || Command::new("pactl").args(&args).stdout(Stdio::null()).stderr(Stdio::null()).status()).await;
        },
        |_| Message::Noop,
    )
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// The two channels' volumes for a volume and a balance.
fn channels(volume: u32, balance: f32) -> (u32, u32) {
    let v = volume as f32;
    let b = balance.clamp(-1.0, 1.0);
    ((v * (1.0 - b).min(1.0)).round() as u32, (v * (1.0 + b).min(1.0)).round() as u32)
}

fn flag(b: bool) -> String {
    if b { "1" } else { "0" }.to_string()
}

impl Sound {
    pub fn new() -> Sound {
        Sound {
            now: None,
            sys: None,
            meter: Meter::default(),
            shown: 0.0,
            vis: Default::default(),
            bars: Default::default(),
            eq_sent: None,
            easyeffects: false,
            open: false,
            holding: false,
            error: None,
            casts: None,
        }
    }

    /// Read PipeWire again (on opening the page and every few seconds while it's open).
    pub fn refresh(&self) -> Task<Message> {
        if self.holding {
            return Task::none();
        }
        Task::perform(async { tokio::task::spawn_blocking(read).await.unwrap_or_default() }, |s| m(Msg::Loaded(Box::new(s))))
    }

    pub fn opened(&mut self) -> Task<Message> {
        self.open = true;
        self.easyeffects = tern_common::equalizer::easyeffects_running();
        let sys = Task::perform(async { tokio::task::spawn_blocking(read_system).await.ok().flatten() }, |s| m(Msg::SysLoaded(s)));
        Task::batch([self.refresh(), sys, self.find_casts()])
    }

    /// Look for Chromecasts (a second or so).
    fn find_casts(&mut self) -> Task<Message> {
        self.casts = None;
        Task::perform(async { tokio::task::spawn_blocking(tern_common::cast::discover).await.unwrap_or_default() }, |d| m(Msg::CastFound(d)))
    }

    /// Leaving the page: stop listening to the microphone.
    pub fn close(&mut self) {
        self.open = false;
        self.meter.end();
        self.shown = 0.0;
        self.vis.end();
        self.bars = Default::default();
    }

    /// The level meter or the spectrum wants redrawing.
    pub fn metering(&self) -> bool {
        self.open && (self.meter.stop.is_some() || self.vis.running() || self.bars.moving())
    }

    /// The drawing at the top of the page: the spectrum of what's playing.
    pub fn spectrum(&self, cfg: &Config, height: f32) -> El {
        let s = self.now.as_ref();
        let sink = s.and_then(|s| s.sink());
        let mut apps: Vec<String> = Vec::new();
        for a in s.map(|s| s.playing.as_slice()).unwrap_or_default().iter().filter(|a| !a.muted) {
            if !apps.contains(&a.app) {
                apps.push(a.app.clone());
            }
        }
        let gains = tern_common::equalizer::bands(&cfg.eq_gains);
        let shape = crate::spectrum::Spectrum {
            bars: self.bars.clone(),
            playing: apps.join(", "),
            output: sink.map(|d| d.description.clone()).unwrap_or_else(|| "No output".into()),
            volume: sink.map(|d| if d.muted { "Muted".to_string() } else { format!("{} %", d.volume) }).unwrap_or_default(),
            eq: (cfg.eq_on && gains.iter().any(|g| g.abs() > 0.01)).then_some(gains),
        };
        iced::widget::canvas(shape).width(Length::Fill).height(height).into()
    }

    /// Apply a change; the bool is true when the settings file should be saved and the volume
    /// keys written again.
    pub fn update(&mut self, cfg: &mut Config, msg: Msg) -> (Task<Message>, bool) {
        let t = match msg {
            Msg::Loaded(s) => {
                if let Some(src) = s.source().map(|d| d.name.clone()).filter(|_| self.open) {
                    self.meter.start(&src);
                }
                if let Some(sink) = s.sink().map(|d| d.name.clone()).filter(|_| self.open) {
                    self.vis.start(&format!("{sink}.monitor"), crate::spectrum::NAME);
                }
                self.now = Some(*s);
                Task::none()
            }
            Msg::SysLoaded(s) => {
                self.sys = s;
                Task::none()
            }
            Msg::Done(r) => {
                self.error = r.err().filter(|e| !e.is_empty());
                self.refresh()
            }
            Msg::Meter => {
                let l = self.meter.level();
                // up at once, down gently
                self.shown = if l > self.shown { l } else { (self.shown - 0.04).max(l) };
                self.bars.step(&self.vis.bands());
                Task::none()
            }
            Msg::EqOn(b) => {
                cfg.eq_on = b;
                self.easyeffects = tern_common::equalizer::easyeffects_running();
                return (Task::none(), true);
            }
            Msg::EqPreset(id) => {
                if let Some(p) = tern_common::equalizer::preset(&id) {
                    cfg.eq_preset = id;
                    cfg.eq_gains = p.gains.to_vec();
                    return (eq_live(cfg), true);
                }
                Task::none()
            }
            Msg::EqBand(i, v) => {
                let mut g = tern_common::equalizer::bands(&cfg.eq_gains);
                if i < g.len() {
                    // a little sticky at 0
                    g[i] = if v.abs() < 0.4 { 0.0 } else { (v * 2.0).round() / 2.0 };
                }
                cfg.eq_gains = g.to_vec();
                cfg.eq_preset = "custom".into();
                if self.eq_sent.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(60)) {
                    return (Task::none(), false);
                }
                self.eq_sent = Some(std::time::Instant::now());
                eq_live(cfg)
            }
            Msg::EqSaved => {
                self.eq_sent = None;
                return (eq_live(cfg), true);
            }
            Msg::EqSet(_) => Task::none(),
            Msg::CastFind => self.find_casts(),
            Msg::CastFound(d) => {
                self.casts = Some(d);
                Task::none()
            }
            Msg::CastTo(id) => {
                let name = self.casts.iter().flatten().find(|d| d.is(&id)).map(|d| d.name.clone());
                if id.is_empty() {
                    cfg.cast_device.clear();
                    tern_common::cast::write_status("");
                } else {
                    cfg.cast_name = name.unwrap_or_else(|| cfg.cast_name.clone());
                    cfg.cast_device = id;
                    tern_common::cast::write_status(&format!("Starting to cast to {}…", cfg.cast_name));
                }
                if let Some(s) = &mut self.now {
                    s.cast_status = tern_common::cast::read_status();
                }
                // tern-shell picks it up within a second; read again once it has
                let later = Task::perform(tokio::time::sleep(std::time::Duration::from_millis(2500)), |_| m(Msg::Released));
                return (later, true);
            }
            Msg::CastOffset(v) => {
                cfg.cast_offset_ms = ((v / 50.0).round() * 50.0) as i32;
                Task::none()
            }
            Msg::CastOffsetDone => return (Task::none(), true),
            Msg::Output(ref n) if !cfg.cast_device.is_empty() && n != tern_common::cast::SINK => {
                // another output: casting stops
                cfg.cast_device.clear();
                tern_common::cast::write_status("");
                return (self.device_change(cfg, msg), true);
            }
            Msg::Released => {
                self.holding = false;
                self.refresh()
            }
            Msg::Louder(b) => {
                cfg.volume_max = if b { 150 } else { 100 };
                // the output's volume comes down to the new most
                let over = self.now.as_ref().and_then(|s| s.sink()).filter(|d| d.volume > cfg.volume_max).map(|d| d.name.clone());
                return (over.map(|n| pactl(args(&["set-sink-volume", &n, &format!("{}%", cfg.volume_max)]))).unwrap_or_else(Task::none), true);
            }
            Msg::Step(v) => {
                cfg.volume_step = v.round().clamp(1.0, 10.0) as u32;
                Task::none()
            }
            Msg::StepDone => return (Task::none(), true),
            Msg::Feedback(b) => {
                cfg.volume_feedback = b;
                return (Task::none(), true);
            }
            Msg::EventSounds(b) => {
                self.sys.iter_mut().for_each(|s| s.event = b);
                gsettings("event-sounds", &b.to_string())
            }
            Msg::InputFeedback(b) => {
                self.sys.iter_mut().for_each(|s| s.feedback = b);
                gsettings("input-feedback-sounds", &b.to_string())
            }
            Msg::Theme(t) => {
                self.sys.iter_mut().for_each(|s| s.theme = t.clone());
                let set = gsettings("theme-name", &format!("'{t}'"));
                // the volume keys' click comes from the theme
                return (set, cfg.volume_feedback);
            }
            Msg::Test(side) => {
                let Some(sink) = self.now.as_ref().and_then(|s| s.sink()).map(|d| d.name.clone()) else { return (Task::none(), false) };
                if let Some(f) = test_sound(side) {
                    play(&sink, &f);
                }
                Task::none()
            }
            other => self.device_change(cfg, other),
        };
        (t, false)
    }

    /// Changes to the devices and apps: shown at once, then made.
    fn device_change(&mut self, cfg: &Config, msg: Msg) -> Task<Message> {
        let Some(s) = &mut self.now else { return Task::none() };
        let sink = s.sink().map(|d| d.name.clone()).unwrap_or_default();
        let source = s.source().map(|d| d.name.clone()).unwrap_or_default();
        let max = cfg.volume_max.clamp(100, 150) as f32;
        match msg {
            Msg::Output(n) => {
                s.default_sink = n.clone();
                pactl(args(&["set-default-sink", &n]))
            }
            Msg::Input(n) => {
                s.default_source = n.clone();
                pactl(args(&["set-default-source", &n]))
            }
            Msg::OutPort(p) => pactl(args(&["set-sink-port", &sink, &p])),
            Msg::InPort(p) => pactl(args(&["set-source-port", &source, &p])),
            Msg::OutVolume(v) => {
                self.holding = true;
                let Some(d) = s.sinks.iter_mut().find(|d| d.name == sink) else { return Task::none() };
                d.volume = v.round().clamp(0.0, max) as u32;
                set_sink_volume(d)
            }
            Msg::OutBalance(b) => {
                self.holding = true;
                let Some(d) = s.sinks.iter_mut().find(|d| d.name == sink) else { return Task::none() };
                // a little sticky in the middle
                let b = b / 100.0;
                d.balance = if b.abs() < 0.04 { 0.0 } else { b };
                set_sink_volume(d)
            }
            Msg::InVolume(v) => {
                self.holding = true;
                let Some(d) = s.sources.iter_mut().find(|d| d.name == source) else { return Task::none() };
                d.volume = v.round().clamp(0.0, 150.0) as u32;
                pactl_quiet(args(&["set-source-volume", &source, &format!("{}%", d.volume)]))
            }
            Msg::OutMute(b) => {
                s.sinks.iter_mut().filter(|d| d.name == sink).for_each(|d| d.muted = b);
                pactl(vec!["set-sink-mute".into(), sink, flag(b)])
            }
            Msg::InMute(b) => {
                s.sources.iter_mut().filter(|d| d.name == source).for_each(|d| d.muted = b);
                pactl(vec!["set-source-mute".into(), source, flag(b)])
            }
            Msg::Profile(card, p) => {
                s.cards.iter_mut().filter(|c| c.name == card).for_each(|c| c.active = p.clone());
                pactl(vec!["set-card-profile".into(), card, p])
            }
            Msg::AppVolume(i, v) => {
                self.holding = true;
                let v = v.round().clamp(0.0, max) as u32;
                s.playing.iter_mut().filter(|a| a.index == i).for_each(|a| a.volume = v);
                pactl_quiet(vec!["set-sink-input-volume".into(), i.to_string(), format!("{v}%")])
            }
            Msg::AppMute(i, b) => {
                s.playing.iter_mut().filter(|a| a.index == i).for_each(|a| a.muted = b);
                pactl(vec!["set-sink-input-mute".into(), i.to_string(), flag(b)])
            }
            Msg::AppOutput(i, n) => pactl(vec!["move-sink-input".into(), i.to_string(), n]),
            Msg::RecMute(i, b) => {
                s.recording.iter_mut().filter(|a| a.index == i).for_each(|a| a.muted = b);
                pactl(vec!["set-source-output-mute".into(), i.to_string(), flag(b)])
            }
            _ => Task::none(),
        }
    }

    pub fn view(&self, cfg: &Config) -> El {
        let Some(s) = &self.now else { return text("Asking PipeWire about your sound devices…").color(ui::dim()).into() };
        if !s.running {
            return ui::card(text("No sound server answered. Tern's sound goes through PipeWire (with pipewire-pulse) and its pactl command; install or start them to set sound up here.").color(ui::dim()));
        }
        let max = cfg.volume_max.clamp(100, 150);
        let mut col = column![
            ui::section("OUTPUT"),
            self.output(s, cfg),
            ui::section("CAST"),
            self.cast(s, cfg),
            ui::section("EQUALIZER"),
            self.equalizer(cfg),
            ui::section("INPUT"),
            self.input(s)
        ]
        .spacing(12);
        col = col.push(ui::section("APPS")).push(apps(s, max));
        col = col.push(ui::section("VOLUME KEYS")).push(ui::card(column![
            ui::slider_hint_row("Volume step", "How much each press of the volume keys changes it", cfg.volume_step.clamp(1, 10), 1.0..=10.0, " %", |x| m(Msg::Step(x)), m(Msg::StepDone)),
            ui::divider(),
            ui::toggle_row(
                "Click when the volume changes",
                "Play the sound theme's volume sound after each press of the volume keys, at the new volume",
                cfg.volume_feedback,
                |b| m(Msg::Feedback(b)),
            ),
        ]));
        let cards: Vec<&Card> = s.cards.iter().filter(|c| c.profiles.len() > 1).collect();
        if !cards.is_empty() {
            let mut list = column![text("What each sound card is set up as: which of its connectors are on, and for Bluetooth headsets, sound quality or a working microphone").size(ui::SIZE - 2.0).color(ui::dim())];
            for (i, c) in cards.into_iter().enumerate() {
                if i > 0 {
                    list = list.push(ui::divider());
                }
                let mut opts: Vec<Opt> = c.profiles.iter().filter(|p| p.available || p.name == c.active).map(|p| opt(&p.name, &p.description)).collect();
                if !opts.iter().any(|o| o.value == c.active) {
                    opts.push(opt(&c.active, &c.active));
                }
                let sel = opts.iter().find(|o| o.value == c.active).cloned();
                let card = c.name.clone();
                list = list.push(ui::row_with(&c.description, "Profile", ui::pick(opts, sel, move |o: Opt| m(Msg::Profile(card.clone(), o.value)), 300.0, ui::font())));
            }
            col = col.push(ui::section("DEVICES")).push(ui::card(list));
        }
        if let Some(sys) = &self.sys {
            let opts: Vec<Opt> = sys.themes.iter().map(|(v, l)| opt(v, l)).collect();
            let sel = opts.iter().find(|o| o.value == sys.theme).cloned();
            col = col.push(ui::section("SYSTEM SOUNDS")).push(ui::card(column![
                ui::toggle_row("Event sounds", "Sounds from apps for things happening: a message, an error, a download done", sys.event, |b| m(Msg::EventSounds(b))),
                ui::divider(),
                ui::toggle_row("Input feedback sounds", "Clicks as you press buttons and keys, in apps that make them", sys.feedback, |b| m(Msg::InputFeedback(b))),
                ui::divider(),
                ui::row_with("Sound theme", "Where those sounds, and the volume keys' click, come from", ui::pick(opts, sel, |o: Opt| m(Msg::Theme(o.value)), 240.0, ui::font())),
            ]));
        }
        if let Some(e) = &self.error {
            col = col.push(text(e.clone()).color(ui::error()));
        }
        col.into()
    }

    fn output(&self, s: &Snapshot, cfg: &Config) -> El {
        let Some(d) = s.sink() else { return ui::card(text("No outputs found: no speakers, headphones or HDMI sound").color(ui::dim())) };
        let max = cfg.volume_max.clamp(100, 150);
        let opts: Vec<Opt> = s.sinks.iter().map(|d| opt(&d.name, &d.description)).collect();
        let sel = opts.iter().find(|o| o.value == d.name).cloned();
        let mut card = column![ui::row_with("Output device", "Where sound plays", ui::pick(opts, sel, |o: Opt| m(Msg::Output(o.value)), 300.0, ui::font()))];
        if let Some(ports) = ports(d, Msg::OutPort) {
            card = card.push(ui::divider()).push(ports);
        }
        card = card
            .push(ui::divider())
            .push(volume_row("Volume", d.volume, d.muted, max as f32, |x| m(Msg::OutVolume(x)), m(Msg::OutMute(!d.muted))));
        if d.stereo {
            card = card.push(ui::divider()).push(balance_row(d.balance));
            if test_sound("left").is_some() {
                card = card.push(ui::divider()).push(ui::row_with(
                    "Test speakers",
                    "Plays a voice from each side in turn, to check they're the right way round",
                    row![ui::action("Left", Some(m(Msg::Test("left")))), ui::action("Right", Some(m(Msg::Test("right"))))].spacing(8),
                ));
            }
        }
        card = card.push(ui::divider()).push(ui::toggle_row(
            "Allow louder than 100%",
            "Lets the volume keys and sliders go up to 150%, for quiet speakers. Above 100% sound is amplified in software and can crackle",
            max > 100,
            |b| m(Msg::Louder(b)),
        ));
        ui::card(card)
    }

    /// Casting all of the computer's sound to a Chromecast, so the visualizer still sees it.
    fn cast(&self, s: &Snapshot, cfg: &Config) -> El {
        let casting = !cfg.cast_device.is_empty();
        let mut opts = vec![opt("", "Off: play on this computer")];
        let found = self.casts.as_deref().unwrap_or_default();
        opts.extend(found.iter().map(|d| opt(&d.id, &if d.model.is_empty() { d.name.clone() } else { format!("{} ({})", d.name, d.model) })));
        // a Sonos group is found by any of its speakers (it may be led by another now)
        let current = found.iter().find(|d| d.is(&cfg.cast_device)).map_or(cfg.cast_device.clone(), |d| d.id.clone());
        if casting && !found.iter().any(|d| d.id == current) {
            opts.push(opt(&cfg.cast_device, &cfg.cast_name));
        }
        let sel = opts.iter().find(|o| o.value == current).cloned();
        let look = if self.casts.is_none() { ui::action("Looking…", None) } else { ui::action("Look again", Some(m(Msg::CastFind))) };
        let hint = match &self.casts {
            Some(d) if d.is_empty() => "No Chromecasts, Google speakers or Sonos found on this network. Chromecasts are found with avahi (avahi-daemon running), and casting needs ffmpeg".to_string(),
            _ => "Plays all of this computer's sound on a Chromecast, Google TV, Nest speaker or Sonos, instead of here. Unlike casting from an app, the sound goes through this computer, so the visualizer moves with it".to_string(),
        };
        let mut card = column![ui::row_with("Cast to", &hint, row![ui::pick(opts, sel, |o: Opt| m(Msg::CastTo(o.value)), 300.0, ui::font()), look].spacing(8).align_y(Alignment::Center))];
        if !s.cast_status.is_empty() {
            let colour = if casting { ui::dim() } else { ui::error() };
            card = card.push(text(s.cast_status.clone()).size(ui::SIZE - 2.0).color(colour));
        }
        if casting {
            let v = cfg.cast_offset_ms.clamp(-1000, 1000);
            card = card.push(ui::divider()).push(
                row![
                    column![
                        text("Visualizer timing").color(ui::text_colour()),
                        text("The device plays a few seconds behind; the visualizer waits for it, as near as Tern can measure. Move this if it's still early (right) or late (left)")
                            .size(ui::SIZE - 2.0)
                            .color(ui::dim())
                    ]
                    .spacing(2)
                    .width(Length::FillPortion(2)),
                    styled_slider(-1000.0..=1000.0, v as f32, |x| m(Msg::CastOffset(x)), false).on_release(m(Msg::CastOffsetDone)).width(Length::FillPortion(3)),
                    text(format!("{v:+} ms")).font(ui::mono()).color(ui::dim()).width(80).align_x(iced::alignment::Horizontal::Right),
                ]
                .spacing(14)
                .align_y(Alignment::Center)
                .padding([10, 0]),
            );
        }
        ui::card(card)
    }

    fn equalizer(&self, cfg: &Config) -> El {
        use tern_common::equalizer::{BANDS, PRESETS, RANGE};
        let on = cfg.eq_on;
        let mut card = column![ui::toggle_row(
            "Equalizer",
            "Shapes everything played to your output, whichever it is. Boosts turn the overall level down a little so they don't distort",
            on,
            |b| m(Msg::EqOn(b)),
        )];
        if on && self.easyeffects {
            card = card.push(
                text("EasyEffects is running and takes every app's sound through itself, so it can pass this equalizer by. Use one or the other, or add \"Tern equalizer\" to EasyEffects' excluded apps")
                    .size(ui::SIZE - 2.0)
                    .color(ui::error()),
            );
        }
        let mut opts: Vec<Opt> = PRESETS.iter().map(|p| opt(p.id, p.name)).collect();
        if cfg.eq_preset == "custom" || tern_common::equalizer::preset(&cfg.eq_preset).is_none() {
            opts.push(opt("custom", "Custom"));
        }
        let sel = opts.iter().find(|o| o.value == cfg.eq_preset).cloned().or_else(|| opts.last().cloned());
        card = card.push(ui::divider()).push(ui::row_with(
            "Preset",
            "A starting point; move any band to make it your own",
            ui::pick(opts, sel, |o: Opt| if o.value == "custom" { Message::Noop } else { m(Msg::EqPreset(o.value)) }, 220.0, ui::font()),
        ));
        let gains = tern_common::equalizer::bands(&cfg.eq_gains);
        let mut bands = row![].spacing(4).width(Length::Fill);
        for (i, (f, g)) in BANDS.iter().zip(gains).enumerate() {
            let hz = if *f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") };
            let gain = if g.abs() < 0.05 { "0".to_string() } else { format!("{g:+.1}") };
            let c = if on { ui::accent() } else { ui::dim() };
            let s = iced::widget::vertical_slider(-RANGE..=RANGE, g, move |v| m(Msg::EqBand(i, v)))
                .step(0.5_f32)
                .height(150)
                .on_release(m(Msg::EqSaved))
                .style(move |_, _| slider::Style {
                    rail: slider::Rail { backgrounds: (c.into(), ui::line().into()), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
                    handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: c.into(), border_width: 2.0, border_color: ui::surface() },
                });
            bands = bands.push(
                column![
                    text(gain).font(ui::mono()).size(ui::SIZE - 2.0).color(if g.abs() < 0.05 { ui::dim() } else { ui::text_colour() }),
                    s,
                    text(hz).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()),
                ]
                .spacing(6)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            );
        }
        let scale = column![
            text(format!("+{RANGE:.0} dB")).font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim()),
            Space::new().height(Length::Fill),
            text("0").font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim()),
            Space::new().height(Length::Fill),
            text(format!("−{RANGE:.0} dB")).font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim()),
        ]
        .height(150)
        .align_x(Alignment::End);
        card = card.push(ui::divider()).push(container(row![container(scale).padding(iced::Padding { top: 22.0, ..Default::default() }), bands].spacing(10)).padding([12, 0]));
        ui::card(card)
    }

    fn input(&self, s: &Snapshot) -> El {
        let Some(d) = s.source() else { return ui::card(text("No inputs found: no microphone or line in").color(ui::dim())) };
        let opts: Vec<Opt> = s.sources.iter().map(|d| opt(&d.name, &d.description)).collect();
        let sel = opts.iter().find(|o| o.value == d.name).cloned();
        let mut card = column![ui::row_with("Input device", "The microphone apps hear", ui::pick(opts, sel, |o: Opt| m(Msg::Input(o.value)), 300.0, ui::font()))];
        if let Some(ports) = ports(d, Msg::InPort) {
            card = card.push(ui::divider()).push(ports);
        }
        card = card.push(ui::divider()).push(volume_row("Volume", d.volume, d.muted, 150.0, |x| m(Msg::InVolume(x)), m(Msg::InMute(!d.muted))));
        if self.meter.stop.is_some() {
            card = card.push(ui::divider()).push(level_row(if d.muted { 0.0 } else { self.shown }));
        }
        ui::card(card)
    }
}

/// A device's connectors to choose from, when it has more than one.
fn ports(d: &Device, msg: fn(String) -> Msg) -> Option<El> {
    if d.ports.len() < 2 {
        return None;
    }
    let names: Vec<String> = d.ports.iter().map(|p| if p.available { p.description.clone() } else { format!("{} (unplugged)", p.description) }).collect();
    Some(ui::choice(
        "Connector",
        "Which of its connectors to use; it usually switches by itself when you plug something in",
        d.ports.iter().zip(&names).map(|(p, n)| (n.as_str(), d.port.as_deref() == Some(p.name.as_str()), m(msg(p.name.clone())))).collect(),
    ))
}

fn styled_slider<'a>(range: std::ops::RangeInclusive<f32>, v: f32, f: impl Fn(f32) -> Message + 'a, dim: bool) -> iced::widget::Slider<'a, f32, Message> {
    slider(range, v, f).step(1.0_f32).on_release(m(Msg::Released)).style(move |_, _| {
        let c = if dim { ui::dim() } else { ui::accent() };
        slider::Style {
            rail: slider::Rail { backgrounds: (c.into(), ui::line().into()), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
            handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: c.into(), border_width: 2.0, border_color: ui::surface() },
        }
    })
}

/// A volume: its slider (greyed when muted), the percent, and a mute button.
fn volume_row(title: &str, v: u32, muted: bool, max: f32, f: impl Fn(f32) -> Message + 'static, mute: Message) -> El {
    row![
        text(title.to_string()).color(ui::text_colour()).width(Length::FillPortion(2)),
        styled_slider(0.0..=max, v as f32, f, muted).width(Length::FillPortion(3)),
        text(format!("{v} %")).font(ui::mono()).color(if muted { ui::dim() } else { ui::text_colour() }).width(52).align_x(iced::alignment::Horizontal::Right),
        mute_button(muted, mute),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .padding([10, 0])
    .into()
}

fn mute_button(muted: bool, msg: Message) -> El {
    ui::chip(if muted { "Muted" } else { "Mute" }, muted, msg)
}

fn balance_row(b: f32) -> El {
    let pct = (b * 100.0).round() as i32;
    let said = match pct {
        0 => "Centre".to_string(),
        p if p < 0 => format!("{} % left", -p),
        p => format!("{p} % right"),
    };
    row![
        column![text("Balance").color(ui::text_colour()), text(said).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::FillPortion(2)),
        row![
            text("L").font(ui::mono()).color(ui::dim()),
            styled_slider(-100.0..=100.0, pct as f32, |x| m(Msg::OutBalance(x)), false).width(Length::Fill),
            text("R").font(ui::mono()).color(ui::dim()),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3)),
        Space::new().width(52 + 14 + 64),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .padding([10, 0])
    .into()
}

/// The microphone's level as a bar, in segments.
fn level_row(level: f32) -> El {
    const SEGS: usize = 30;
    // most speech peaks well under full scale: show it on a curve so it reaches across
    let lit = ((level.sqrt() * SEGS as f32).round() as usize).min(SEGS);
    let segs = row((0..SEGS).map(|i| {
        let on = i < lit;
        let hot = i >= SEGS * 9 / 10;
        container(Space::new())
            .width(Length::Fill)
            .height(10)
            .style(move |_| container::Style {
                background: Some(if on { if hot { ui::error() } else { ui::accent() } } else { ui::line() }.into()),
                border: Border { radius: 2.0.into(), ..Default::default() },
                ..Default::default()
            })
            .into()
    }))
    .spacing(3);
    row![
        column![text("Input level").color(ui::text_colour()), text("Speak to see it move").size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::FillPortion(2)),
        container(segs).width(Length::FillPortion(3)),
        Space::new().width(52 + 14 + 64),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .padding([10, 0])
    .into()
}

/// Each app playing sound, with its volume, mute and output; then apps recording.
fn apps(s: &Snapshot, max: u32) -> El {
    let mut list = column![];
    if s.playing.is_empty() {
        list = list.push(text("Nothing is playing sound just now. Apps show here while they do, to set each one's volume and output").size(ui::SIZE - 1.0).color(ui::dim()).width(Length::Fill));
    }
    let outputs: Vec<Opt> = s.sinks.iter().map(|d| opt(&d.name, &d.description)).collect();
    for (i, a) in s.playing.iter().enumerate() {
        if i > 0 {
            list = list.push(ui::divider());
        }
        let idx = a.index;
        list = list.push(volume_row(&a.app, a.volume, a.muted, max as f32, move |x| m(Msg::AppVolume(idx, x)), m(Msg::AppMute(idx, !a.muted))));
        if s.sinks.len() > 1 {
            let now = s.sinks.iter().find(|d| d.index == a.device).map(|d| opt(&d.name, &d.description));
            list = list.push(
                row![
                    text("Plays on").size(ui::SIZE - 1.0).color(ui::dim()).width(Length::FillPortion(2)),
                    container(ui::pick(outputs.clone(), now, move |o: Opt| m(Msg::AppOutput(idx, o.value)), 300.0, ui::font())).width(Length::FillPortion(3)),
                    Space::new().width(52 + 14 + 64),
                ]
                .spacing(14)
                .align_y(Alignment::Center)
                .padding(iced::Padding { bottom: 8.0, ..Default::default() }),
            );
        }
    }
    if !s.recording.is_empty() {
        list = list.push(ui::divider()).push(text("USING THE MICROPHONE").font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())).push(Space::new().height(4));
        for a in &s.recording {
            let idx = a.index;
            list = list.push(
                row![
                    text(a.app.clone()).color(ui::text_colour()).width(Length::Fill),
                    text(if a.muted { "Hears silence" } else { "Listening" }).size(ui::SIZE - 1.0).color(if a.muted { ui::dim() } else { ui::accent() }),
                    mute_button(a.muted, m(Msg::RecMute(idx, !a.muted))),
                ]
                .spacing(14)
                .align_y(Alignment::Center)
                .padding([6, 0]),
            );
        }
    }
    ui::card(list)
}

// --- reading ---

fn pactl_json(kind: &str) -> Option<Vec<Value>> {
    let out = Command::new("pactl").args(["-f", "json", "list", kind]).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout).ok()?.as_array().cloned()
}

fn pactl_line(arg: &str) -> String {
    Command::new("pactl").arg(arg).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Everything the page shows, from pactl.
pub fn read() -> Snapshot {
    let Some(sinks) = pactl_json("sinks") else { return Snapshot::default() };
    let sources = pactl_json("sources").unwrap_or_default();
    let cards = pactl_json("cards").unwrap_or_default();
    let inputs = pactl_json("sink-inputs").unwrap_or_default();
    let outputs = pactl_json("source-outputs").unwrap_or_default();
    Snapshot {
        running: true,
        // the equalizer passes sound on to the output; it isn't one to pick
        sinks: sinks.iter().filter_map(device).filter(|d| d.name != tern_common::equalizer::NODE).collect(),
        // monitors are the outputs heard back as inputs, not microphones
        sources: sources.iter().filter(|s| s["properties"]["device.class"].as_str() != Some("monitor")).filter_map(device).collect(),
        default_sink: pactl_line("get-default-sink"),
        default_source: pactl_line("get-default-source"),
        cards: cards.iter().filter_map(card).collect(),
        // speech-dispatcher keeps a silent stream open all the time
        playing: inputs.iter().filter_map(|v| stream(v, "sink")).filter(|s| !s.app.starts_with("speech-dispatcher")).collect(),
        recording: outputs
            .iter()
            .filter(|v| v["properties"]["stream.monitor"].as_str() != Some("true"))
            .filter_map(|v| stream(v, "source"))
            .filter(|s| s.app != METER && s.app != crate::spectrum::NAME && s.app != "Tern cast" && !s.app.is_empty())
            .collect(),
        cast_status: tern_common::cast::read_status(),
    }
}

/// The loudest channel's volume in percent.
fn volume(v: &Value) -> u32 {
    v.as_object().map(|m| m.values().filter_map(|c| c["value_percent"].as_str()?.trim_end_matches('%').trim().parse::<f32>().ok()).fold(0.0, f32::max)).unwrap_or(0.0).round() as u32
}

fn device(v: &Value) -> Option<Device> {
    let ports: Vec<Port> = v["ports"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    Some(Port {
                        name: p["name"].as_str()?.to_string(),
                        description: p["description"].as_str().unwrap_or("").to_string(),
                        available: p["availability"].as_str() != Some("not available"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Device {
        index: v["index"].as_u64()? as u32,
        name: v["name"].as_str()?.to_string(),
        description: v["description"].as_str().unwrap_or("Unknown device").to_string(),
        volume: volume(&v["volume"]),
        muted: v["mute"].as_bool().unwrap_or(false),
        balance: v["balance"].as_f64().unwrap_or(0.0) as f32,
        stereo: v["channel_map"].as_str() == Some("front-left,front-right"),
        port: v["active_port"].as_str().map(str::to_string),
        ports,
    })
}

fn card(v: &Value) -> Option<Card> {
    let mut profiles: Vec<(i64, Profile)> = v["profiles"]
        .as_object()?
        .iter()
        .map(|(name, p)| {
            let desc = p["description"].as_str().filter(|d| !d.is_empty()).unwrap_or(name);
            let desc = if name == "off" { "Off" } else { desc };
            (p["priority"].as_i64().unwrap_or(0), Profile { name: name.clone(), description: desc.to_string(), available: p["available"].as_bool().unwrap_or(true) })
        })
        .collect();
    // the best first, Off last
    profiles.sort_by_key(|(prio, p)| (p.name == "off", -prio));
    let props = &v["properties"];
    Some(Card {
        name: v["name"].as_str()?.to_string(),
        description: props["device.description"].as_str().or(props["device.product.name"].as_str()).or(v["name"].as_str()).unwrap_or("Sound card").to_string(),
        profiles: profiles.into_iter().map(|(_, p)| p).collect(),
        active: v["active_profile"].as_str().unwrap_or("").to_string(),
    })
}

fn stream(v: &Value, device_key: &str) -> Option<Stream> {
    let props = &v["properties"];
    let app = props["application.name"].as_str().or(props["media.name"].as_str()).unwrap_or("Unknown app").to_string();
    Some(Stream { index: v["index"].as_u64()? as u32, app, volume: volume(&v["volume"]), muted: v["mute"].as_bool().unwrap_or(false), device: v[device_key].as_u64().unwrap_or(u64::MAX) as u32 })
}

/// Send the equalizer's bands to the running one (nothing when it's off).
fn eq_live(cfg: &Config) -> Task<Message> {
    if !cfg.eq_on {
        return Task::none();
    }
    let g = tern_common::equalizer::bands(&cfg.eq_gains);
    Task::perform(async move { tokio::task::spawn_blocking(move || tern_common::equalizer::set_live(&g)).await.unwrap_or_else(|e| Err(e.to_string())) }, |r| m(Msg::EqSet(r)))
}

/// Set an output's channels from its volume and balance.
fn set_sink_volume(d: &Device) -> Task<Message> {
    let mut a = vec!["set-sink-volume".to_string(), d.name.clone()];
    if d.stereo {
        let (l, r) = channels(d.volume, d.balance);
        a.push(format!("{l}%"));
        a.push(format!("{r}%"));
    } else {
        a.push(format!("{}%", d.volume));
    }
    pactl_quiet(a)
}

// --- system sounds ---

const SCHEMA: &str = "org.gnome.desktop.sound";

fn gsettings_get(key: &str) -> Option<String> {
    let out = Command::new("gsettings").args(["get", SCHEMA, key]).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string())
}

fn gsettings(key: &'static str, value: &str) -> Task<Message> {
    let value = value.to_string();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let out = Command::new("gsettings").args(["set", SCHEMA, key, &value]).output().map_err(|e| format!("gsettings: {e}"))?;
                if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        |r| m(Msg::Done(r)),
    )
}

/// GNOME's sound settings and the sound themes installed; `None` without the schema.
fn read_system() -> Option<SystemSounds> {
    let event = gsettings_get("event-sounds")? == "true";
    let feedback = gsettings_get("input-feedback-sounds").is_some_and(|v| v == "true");
    let theme = gsettings_get("theme-name").unwrap_or_else(|| "freedesktop".into());
    let mut themes: Vec<(String, String)> = Vec::new();
    for dir in sound_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            let Ok(index) = std::fs::read_to_string(e.path().join("index.theme")) else { continue };
            if themes.iter().any(|(t, _)| *t == id) {
                continue;
            }
            let name = index.lines().find_map(|l| l.strip_prefix("Name=")).map(|n| n.trim().to_string()).unwrap_or_else(|| id.clone());
            themes.push((id, name));
        }
    }
    if !themes.iter().any(|(t, _)| *t == theme) {
        themes.push((theme.clone(), theme.clone()));
    }
    themes.sort_by_key(|t| t.1.to_lowercase());
    Some(SystemSounds { event, feedback, theme, themes })
}

/// Where sound themes live: yours first.
fn sound_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(h) = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share"))) {
        dirs.push(h.join("sounds"));
    }
    let sys = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').map(|d| std::path::Path::new(d).join("sounds")));
    dirs
}

/// A sound from the chosen sound theme (or freedesktop's), by its name in the sound naming
/// spec, like `audio-volume-change`.
pub fn theme_sound(name: &str) -> Option<String> {
    let theme = gsettings_get("theme-name").filter(|t| !t.is_empty());
    for t in theme.iter().map(String::as_str).chain(["freedesktop"]) {
        for d in sound_dirs() {
            for ext in ["oga", "ogg", "wav"] {
                let p = d.join(t).join("stereo").join(format!("{name}.{ext}"));
                if p.is_file() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

/// The voice for one side of the speaker test.
fn test_sound(side: &str) -> Option<String> {
    theme_sound(&format!("audio-channel-front-{side}")).or_else(|| {
        let p = format!("/usr/share/sounds/alsa/Front_{}.wav", if side == "left" { "Left" } else { "Right" });
        std::path::Path::new(&p).is_file().then_some(p)
    })
}

fn play(sink: &str, file: &str) {
    let ok = Command::new("paplay").arg(format!("--device={sink}")).arg(file).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok();
    if !ok {
        let _ = Command::new("pw-play").arg(format!("--target={sink}")).arg(file).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_turns_one_side_down() {
        assert_eq!(channels(80, 0.0), (80, 80));
        assert_eq!(channels(80, 0.5), (40, 80));
        assert_eq!(channels(80, -0.25), (80, 60));
        assert_eq!(channels(80, -1.0), (80, 0));
    }

    #[test]
    fn the_meter_reads_the_loudest_sample() {
        let s: Vec<u8> = [0i16, 1000, -16384, 200].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert!((peak(&s) - 0.5).abs() < 1e-3);
        assert_eq!(peak(&[]), 0.0);
    }

    #[test]
    fn devices_read_from_pactl() {
        let v: Value = serde_json::from_str(
            r#"{"index":3,"name":"alsa_output.x","description":"Speakers","mute":false,"balance":-0.5,"channel_map":"front-left,front-right",
            "volume":{"front-left":{"value_percent":"60%"},"front-right":{"value_percent":"30%"}},
            "active_port":"hp","ports":[{"name":"spk","description":"Speakers","availability":"availability unknown"},{"name":"hp","description":"Headphones","availability":"not available"}]}"#,
        )
        .unwrap();
        let d = device(&v).unwrap();
        assert_eq!((d.volume, d.stereo, d.port.as_deref()), (60, true, Some("hp")));
        assert!(d.ports[0].available && !d.ports[1].available);
    }

    #[test]
    fn profiles_best_first_and_off_last() {
        let v: Value = serde_json::from_str(
            r#"{"name":"c","active_profile":"a","properties":{"device.description":"Built-in Audio"},
            "profiles":{"off":{"description":"Off","priority":0,"available":true},"a":{"description":"Analog","priority":10,"available":true},"h":{"description":"HDMI","priority":50,"available":false}}}"#,
        )
        .unwrap();
        let c = card(&v).unwrap();
        assert_eq!(c.profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["h", "a", "off"]);
        assert_eq!(c.description, "Built-in Audio");
    }
}
