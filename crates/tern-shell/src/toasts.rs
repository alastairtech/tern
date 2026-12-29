//! Toasts and the on-screen display: notifications pop up in a corner (apps' through `notify`,
//! and Tern's own: Wi-Fi, Bluetooth, power), and volume or brightness changes show a level at
//! the bottom of the screen. Notifications that aren't transient stay in the side panel.
//!
//! Several toasts stack up with the edges of the ones behind showing, and pointing at them
//! springs them apart into a list. The front one is against the screen's edge, so it doesn't
//! move from under the pointer as they do.

use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, image, mouse_area, progress_bar, row, svg};
use iced::{Alignment, Border, Color, Element, Length, Task, window};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption};

use crate::config::{NotifyPosition, OsdPosition};
use crate::notegroups::{NoteGroup, app_key, group_notes};
use crate::notify::{self, Icon, Note, Reason};

/// An action key on Tern's own notifications: open the path after it.
pub(crate) const OPEN: &str = "tern-open:";
use crate::{Message, Shell, text, theme};

pub const TOAST_W: u32 = 380;
/// A toast's height, and the extra for a second line of words and for a row of action buttons.
const TOAST_H: f32 = 64.0;
const LINE_H: f32 = 17.0;
const ACTIONS_H: f32 = 40.0;
const CORNER: f32 = 12.0;
/// Between toasts when they're spread out, and how much of each one behind shows when they're
/// stacked, how much narrower each is, and how many there are to see.
const GAP: f32 = 10.0;
const PEEK: f32 = 12.0;
const NARROWER: f32 = 0.05;
const BEHIND: usize = 2;
/// A new one comes this far, and one that goes slides this far as it fades, for this long.
const COME: f32 = 24.0;
const GO: f32 = 60.0;
const LEAVE: Duration = Duration::from_millis(220);
/// Toasts stay at least this long after the pointer leaves them.
const LINGER: Duration = Duration::from_millis(1500);
const OSD_LIFE: Duration = Duration::from_millis(1500);
const OSD_W: u32 = 300;
const OSD_H: u32 = 52;
/// Notifications kept in the side panel.
const HISTORY: usize = 50;
/// Lines of a notification's body the side panel shows before cutting it off.
const BODY_LINES: f32 = 8.0;

pub struct Toast {
    pub note: Note,
    /// When it goes; `None` stays until closed.
    pub until: Option<Instant>,
    /// Where it's drawn, on its way to its place; `None` until it's first been given one.
    pose: Option<Pose>,
}

/// A toast that's going, where it was, and since when.
pub struct Leaving {
    note: Note,
    at: Place,
    since: Instant,
}

/// Where a toast is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    /// From the screen's edge (the top, or the bottom with toasts down there).
    y: f32,
    height: f32,
    /// How much of the full width it has.
    width: f32,
    /// How opaque it is, and its words are.
    shown: f32,
    words: f32,
}

impl Place {
    fn each(self) -> [f32; 5] {
        [self.y, self.height, self.width, self.shown, self.words]
    }

    fn from([y, height, width, shown, words]: [f32; 5]) -> Place {
        Place { y, height, width, shown, words }
    }
}

/// A toast on springs: where it is, and how fast each part of that is changing.
#[derive(Debug, Clone, Copy)]
struct Pose {
    at: Place,
    speed: [f32; 5],
}

impl Pose {
    /// Along by `dt` seconds toward `to`; true once it's there.
    fn step(&mut self, to: Place, dt: f32) -> bool {
        const STIFF: f32 = 380.0;
        const DAMP: f32 = 34.0;
        let (mut at, to) = (self.at.each(), to.each());
        // small steps, so a late frame doesn't throw it
        let n = (dt / 0.004).ceil().max(1.0);
        for _ in 0..n as usize {
            for i in 0..5 {
                self.speed[i] += (STIFF * (to[i] - at[i]) - DAMP * self.speed[i]) * dt / n;
                at[i] += self.speed[i] * dt / n;
            }
        }
        // half a pixel, or a two-hundredth of the shares
        let near = |i: usize| if i < 2 { 0.5 } else { 0.005 };
        let there = (0..5).all(|i| (at[i] - to[i]).abs() < near(i) && self.speed[i].abs() < near(i) * 20.0);
        if there {
            (at, self.speed) = (to, [0.0; 5]);
        }
        self.at = Place::from(at);
        there
    }
}

/// The places of toasts this high, front to back: a list when `open`, else stacked, the front
/// one whole and the edges of the next ones past it.
fn places(heights: &[f32], open: bool) -> Vec<Place> {
    let Some(&front) = heights.first() else { return vec![] };
    let mut y = 0.0;
    heights
        .iter()
        .enumerate()
        .map(|(i, &height)| {
            if open {
                let at = Place { y, height, width: 1.0, shown: 1.0, words: 1.0 };
                y += height + GAP;
                return at;
            }
            let back = i.min(BEHIND) as f32;
            Place { y: back * PEEK, height: front, width: 1.0 - back * NARROWER, shown: if i > BEHIND { 0.0 } else { 1.0 }, words: if i == 0 { 1.0 } else { 0.0 } }
        })
        .collect()
}

/// The room those places need.
fn room(places: &[Place]) -> f32 {
    places.iter().filter(|p| p.shown > 0.0).map(|p| p.y + p.height).fold(0.0, f32::max)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OsdKind {
    Volume,
    Brightness,
}

pub struct Osd {
    pub kind: OsdKind,
    pub value: u8,
    pub muted: bool,
    pub until: Instant,
}

/// The buttons a toast shows: a lone short one fits beside the words, more go in a row under them.
fn toast_actions(n: &Note) -> (Option<&(String, String)>, Vec<&(String, String)>) {
    let all: Vec<&(String, String)> = n.actions.iter().filter(|(k, _)| k != "default").collect();
    match all[..] {
        [one] if one.1.chars().count() <= 12 => (Some(one), vec![]),
        _ => (None, all),
    }
}

/// The room for a toast's words, beside its button if it has one there.
fn words_width(n: &Note) -> f32 {
    TOAST_W as f32 - 116.0 - toast_actions(n).0.map_or(0.0, |(_, label)| 36.0 + 7.0 * label.chars().count() as f32)
}

/// What a toast says under its title, cut to the two lines there's room for (the side panel has
/// it in full), and whether it takes both.
fn toast_words(n: &Note) -> (String, bool) {
    // about 6.6 px a character
    let fits = (words_width(n) / 6.6) as usize;
    let words = n.body.split_whitespace().collect::<Vec<_>>().join(" ");
    let long = words.chars().count();
    // (lines break between words, so they aren't quite full)
    let most = 2 * fits - 6;
    if long > most {
        let cut: String = words.chars().take(most - 1).collect();
        return (format!("{}…", cut.trim_end()), true);
    }
    (words, long > fits)
}

/// The app and the time, or just the time when the title needs the room.
fn toast_when(n: &Note) -> String {
    let (app, time) = (crate::truncate(n.app.trim(), 16), n.time.format("%H:%M"));
    let whole = format!("{app} · {time}");
    let needs = 7.4 * n.summary.trim().chars().count() as f32 + 10.0 + 6.1 * whole.chars().count() as f32;
    if app.is_empty() || needs > words_width(n) { time.to_string() } else { whole }
}

fn toast_height(n: &Note) -> f32 {
    TOAST_H + if toast_words(n).1 { LINE_H } else { 0.0 } + if toast_actions(n).1.is_empty() { 0.0 } else { ACTIONS_H }
}

/// A row of a notification's action buttons (up to three), as toasts and the panel show them.
fn action_row<'a>(id: u32, actions: Vec<&(String, String)>) -> Element<'a, Message> {
    let mut r = row![].spacing(6);
    for (k, label) in actions.into_iter().take(3) {
        r = r.push(
            button(text(label.clone()).size(theme::SIZE - 1.0).color(theme::text()).center().width(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([5, 8])
                .on_press(Message::ToastAction(id, k.clone()))
                .style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                }),
        );
    }
    r.into()
}

/// A small borderless button that shows when hovered.
fn hover_btn(_: &iced::Theme, st: button::Status) -> button::Style {
    button::Style {
        background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
        border: Border { radius: 4.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A 1 px line between rows in a card.
fn rule<'a>() -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(1)).style(|_| container::Style { background: Some(theme::card_line().into()), ..Default::default() }).into()
}

/// A notification's picture at `size`.
pub fn note_icon<'a>(icon: &Option<Icon>, size: f32) -> Element<'a, Message> {
    faded_icon(icon, size, 1.0)
}

/// The same, `a` opaque.
fn faded_icon<'a>(icon: &Option<Icon>, size: f32, a: f32) -> Element<'a, Message> {
    match icon {
        Some(Icon::File(p)) if p.extension().is_some_and(|e| e == "svg") => svg(svg::Handle::from_path(p)).width(size).height(size).opacity(a).into(),
        Some(Icon::File(p)) => image(image::Handle::from_path(p)).width(size).height(size).opacity(a).into(),
        Some(Icon::Pixels(h)) => image(h.clone()).width(size).height(size).opacity(a).into(),
        Some(Icon::Glyph(g)) => svg(svg::Handle::from_memory(*g)).width(size * 0.8).height(size * 0.8).opacity(a).style(|_, _| svg::Style { color: Some(theme::accent()) }).into(),
        None => Space::new().width(size).height(size).into(),
    }
}

impl Shell {
    /// A notification arrived (from an app or Tern): keep it and maybe show it.
    pub(crate) fn push_note(&mut self, note: Note) -> Task<Message> {
        if note.app != "Tern" && !note.app.is_empty() {
            remember_app(&note.app);
        }
        if !note.transient && self.config.notify_history {
            match self.notes.iter_mut().find(|n| n.id == note.id) {
                Some(old) => *old = note.clone(),
                None => {
                    self.notes.push(note.clone());
                    if self.notes.len() > HISTORY {
                        self.notes.remove(0);
                        self.fix_notes_group();
                    }
                }
            }
        }
        // do not disturb: only critical ones pop up
        let muted = self.config.notify_muted_apps.iter().any(|a| a.eq_ignore_ascii_case(&note.app));
        if (self.config.notify_dnd || muted) && note.urgency < 2 {
            return Task::none();
        }
        let until = match (note.timeout, note.urgency) {
            (0, _) | (-1, 2) => None,
            (t, _) if t < 0 => Some(Instant::now() + Duration::from_secs(self.config.notify_seconds.clamp(2, 60) as u64)),
            (t, _) => Some(Instant::now() + Duration::from_millis(t as u64)),
        };
        match self.toasts.iter_mut().find(|t| t.note.id == note.id) {
            Some(t) => (t.note, t.until) = (note, until),
            None => {
                self.toasts.push(Toast { note, until, pose: None });
                // too many: the oldest that isn't critical goes
                while self.toasts.len() > self.config.notify_max.clamp(1, 8) as usize {
                    let i = self.toasts.iter().position(|t| t.note.urgency < 2).unwrap_or(0);
                    let id = self.toasts[i].note.id;
                    self.toast_leaves(id);
                }
            }
        }
        self.sync_toasts()
    }

    /// A toast of Tern's own.
    pub(crate) fn tern_toast(&mut self, summary: impl Into<String>, body: impl Into<String>, glyph: &'static [u8]) -> Task<Message> {
        self.push_note(Note::tern(summary, body, glyph))
    }

    /// The toasts front to back: urgent ones first, then the newest.
    fn toast_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.toasts.len()).rev().collect();
        order.sort_by_key(|i| self.toasts[*i].note.urgency < 2);
        order
    }

    /// The toasts' places, front to back.
    fn toast_places(&self) -> Vec<(usize, Place)> {
        let order = self.toast_order();
        let heights: Vec<f32> = order.iter().map(|i| toast_height(&self.toasts[*i].note)).collect();
        order.into_iter().zip(places(&heights, self.toast_hover)).collect()
    }

    /// Take a toast out of the stack, to fade away from where it is.
    fn toast_leaves(&mut self, id: u32) {
        let Some(i) = self.toasts.iter().position(|t| t.note.id == id) else { return };
        let t = self.toasts.remove(i);
        if let Some(p) = t.pose {
            self.toast_leaving.push(Leaving { note: t.note, at: p.at, since: Instant::now() });
        }
    }

    /// The pointer is over the toasts, or has left them: spread them out, or stack them again.
    pub(crate) fn toast_point(&mut self, over: bool) -> Task<Message> {
        if self.toast_hover && !over {
            let least = Instant::now() + LINGER;
            for t in &mut self.toasts {
                t.until = t.until.map(|u| u.max(least));
            }
        }
        self.toast_hover = over;
        self.sync_toasts()
    }

    /// Something about the toasts is moving (or is about to), so frames are needed.
    pub(crate) fn toasts_moving(&self) -> bool {
        self.toast_window.is_some() && self.toast_moving
    }

    /// Move the toasts along; once they're still, the surface shrinks to fit.
    pub(crate) fn toast_frame(&mut self) -> Task<Message> {
        let now = Instant::now();
        let dt = self.toast_frame_at.map_or(0.008, |t| (now - t).as_secs_f32()).min(0.05);
        let still = self.toast_step(dt);
        self.toast_moving = !still;
        self.toast_frame_at = (!still).then_some(now);
        if still { self.sync_toasts() } else { Task::none() }
    }

    /// Everything `dt` seconds on; true once it's all still.
    fn toast_step(&mut self, dt: f32) -> bool {
        self.toast_leaving.retain(|l| l.since.elapsed() < LEAVE);
        let mut still = self.toast_leaving.is_empty();
        for (i, to) in self.toast_places() {
            // a new one comes in from the edge
            let new = Pose { at: Place { y: to.y - COME, shown: 0.0, ..to }, speed: [0.0; 5] };
            still &= self.toasts[i].pose.get_or_insert(new).step(to, dt);
        }
        still
    }

    /// Open, resize or close the toast surface to fit.
    pub(crate) fn sync_toasts(&mut self) -> Task<Message> {
        let places: Vec<Place> = self.toast_places().into_iter().map(|(_, p)| p).collect();
        let mut h = room(&places).ceil() as u32;
        // anything out of place gets there first, with the room it has now
        let settled = self.toast_leaving.is_empty() && self.toast_places().iter().all(|(i, p)| self.toasts[*i].pose.is_some_and(|at| at.at == *p));
        if !settled {
            self.toast_moving = true;
            h = h.max(self.toast_room);
        }
        // moved in the settings: open it again in the new place
        if let Some(id) = self.toast_window.filter(|_| self.toast_pos != self.config.notify_position) {
            self.toast_window = None;
            (self.toast_hover, self.toast_room) = (false, 0);
            let open = self.sync_toasts();
            return Task::batch([Task::done(Message::RemoveWindow(id)), open]);
        }
        match (self.toast_window, h) {
            (Some(id), 0) => {
                self.toast_window = None;
                (self.toast_hover, self.toast_room) = (false, 0);
                Task::done(Message::RemoveWindow(id))
            }
            (None, 0) => Task::none(),
            (Some(_), h) if h == self.toast_room => Task::none(),
            (Some(id), h) => {
                self.toast_room = h;
                Task::done(Message::SizeChange { id, size: (TOAST_W, h) })
            }
            (None, h) => {
                self.toast_leaving.clear();
                self.toast_room = h;
                let pos = self.config.notify_position;
                let (anchor, margin) = match pos {
                    NotifyPosition::TopRight => (Anchor::Top | Anchor::Right, (10, 10, 0, 0)),
                    NotifyPosition::TopCenter => (Anchor::Top, (10, 0, 0, 0)),
                    NotifyPosition::TopLeft => (Anchor::Top | Anchor::Left, (10, 0, 0, 10)),
                    NotifyPosition::BottomRight => (Anchor::Bottom | Anchor::Right, (0, 10, 10, 0)),
                    NotifyPosition::BottomLeft => (Anchor::Bottom | Anchor::Left, (0, 0, 10, 10)),
                };
                self.toast_pos = pos;
                let (id, task) = Message::layershell_open(NewLayerShellSettings {
                    size: Some((TOAST_W, h)),
                    layer: Layer::Overlay,
                    anchor,
                    exclusive_zone: None,
                    margin: Some(margin),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    output_option: OutputOption::Active,
                    events_transparent: false,
                    namespace: Some("tern-notifications".into()),
                });
                self.toast_window = Some(id);
                task
            }
        }
    }

    /// Take a toast off the screen (it stays in the panel), telling the app why.
    pub(crate) fn drop_toast(&mut self, id: u32, reason: Option<Reason>) -> Task<Message> {
        self.toast_leaves(id);
        let tell = match (reason, &self.notify_bus) {
            (Some(r), Some(bus)) => {
                let bus = bus.clone();
                Task::perform(bus.closed(id, r), |_| Message::Noop)
            }
            _ => Task::none(),
        };
        Task::batch([self.sync_toasts(), tell])
    }

    /// Tell the app an action was chosen.
    pub(crate) fn invoke(&mut self, id: u32, key: String) -> Task<Message> {
        // Tern's own, to open a file or folder
        if let Some(path) = key.strip_prefix(OPEN) {
            crate::spawn(&["xdg-open", path]);
            self.notes.retain(|n| n.id != id);
            self.fix_notes_group();
            return self.drop_toast(id, None);
        }
        let resident = self.toasts.iter().find(|t| t.note.id == id).is_some_and(|t| t.note.resident)
            || self.notes.iter().find(|n| n.id == id).is_some_and(|n| n.resident);
        let tell = match &self.notify_bus {
            Some(bus) => Task::perform(bus.clone().action(id, key), |_| Message::Noop),
            None => Task::none(),
        };
        if resident {
            return tell;
        }
        self.notes.retain(|n| n.id != id);
        self.fix_notes_group();
        Task::batch([tell, self.drop_toast(id, Some(Reason::Dismissed))])
    }

    /// Back to the side panel's summary if the app it shows has no notifications left.
    pub(crate) fn fix_notes_group(&mut self) {
        if self.notes_group.as_ref().is_some_and(|k| !self.notes.iter().any(|n| &app_key(&n.app) == k)) {
            self.notes_group = None;
        }
    }

    /// Clear one app's notifications (by group key).
    pub(crate) fn clear_note_group(&mut self, key: &str) -> Task<Message> {
        let ids: Vec<u32> = self.notes.iter().filter(|n| app_key(&n.app) == key).map(|n| n.id).collect();
        self.notes.retain(|n| app_key(&n.app) != key);
        self.fix_notes_group();
        Task::batch(ids.into_iter().map(|id| self.drop_toast(id, Some(Reason::Dismissed))).collect::<Vec<_>>())
    }

    /// Expire toasts and the OSD.
    pub(crate) fn toast_tick(&mut self) -> Task<Message> {
        let now = Instant::now();
        // pointing at them keeps them all
        let hovered = self.toast_hover;
        let expired: Vec<u32> = self.toasts.iter().filter(|t| !hovered && t.until.is_some_and(|u| u <= now)).map(|t| t.note.id).collect();
        let mut tasks: Vec<Task<Message>> = expired.into_iter().map(|id| self.drop_toast(id, Some(Reason::Expired))).collect();
        if self.osd.as_ref().is_some_and(|o| o.until <= now) {
            self.osd = None;
            if let Some(id) = self.osd_window.take() {
                tasks.push(Task::done(Message::RemoveWindow(id)));
            }
        }
        Task::batch(tasks)
    }

    /// Show a level at the bottom of the screen.
    pub(crate) fn show_osd(&mut self, kind: OsdKind, value: u8, muted: bool) -> Task<Message> {
        if !self.config.osd {
            return Task::none();
        }
        self.osd = Some(Osd { kind, value, muted, until: Instant::now() + OSD_LIFE });
        if self.osd_window.is_some() {
            return Task::none();
        }
        let (anchor, margin) = match self.config.osd_position {
            OsdPosition::Bottom => (Anchor::Bottom, (0, 0, 90, 0)),
            OsdPosition::Centre => (Anchor::empty(), (0, 0, 0, 0)),
            OsdPosition::Top => (Anchor::Top, (70, 0, 0, 0)),
        };
        let (id, task) = Message::layershell_open(NewLayerShellSettings {
            size: Some((OSD_W, OSD_H)),
            layer: Layer::Overlay,
            anchor,
            exclusive_zone: None,
            margin: Some(margin),
            keyboard_interactivity: KeyboardInteractivity::None,
            output_option: OutputOption::Active,
            events_transparent: true,
            namespace: Some("tern-osd".into()),
        });
        self.osd_window = Some(id);
        task
    }

    pub(crate) fn view_toasts(&self) -> Element<'_, Message> {
        let area = iced::widget::responsive(move |size| {
            let bottom = matches!(self.toast_pos, NotifyPosition::BottomRight | NotifyPosition::BottomLeft);
            let corner = |p: Place, aside: f32| iced::Point::new((size.width - size.width * p.width) / 2.0 + aside, if bottom { size.height - p.y - p.height } else { p.y });
            let mut layers = iced::widget::Stack::new().width(Length::Fill).height(Length::Fill);
            for i in self.toast_order().into_iter().rev() {
                let t = &self.toasts[i];
                let Some(p) = t.pose.map(|p| p.at).filter(|p| p.shown > 0.01) else { continue };
                layers = layers.push(iced::widget::pin(self.toast_card(&t.note, p, size.width)).position(corner(p, 0.0)));
            }
            for l in &self.toast_leaving {
                let t = (l.since.elapsed().as_secs_f32() / LEAVE.as_secs_f32()).min(1.0);
                let p = Place { shown: l.at.shown * (1.0 - t), ..l.at };
                let side = if matches!(self.toast_pos, NotifyPosition::TopLeft | NotifyPosition::BottomLeft) { -GO } else { GO };
                layers = layers.push(iced::widget::pin(self.toast_card(&l.note, p, size.width)).position(corner(p, side * t * t)));
            }
            layers.into()
        });
        mouse_area(area).on_enter(Message::ToastHover(true)).on_exit(Message::ToastHover(false)).into()
    }

    /// One toast: its picture, title and words in a row with its button and a ✕.
    fn toast_card<'a>(&self, n: &'a Note, p: Place, full: f32) -> Element<'a, Message> {
        let a = p.shown.clamp(0.0, 1.0);
        // its words fade as it goes behind another
        let w = a * p.words.clamp(0.0, 1.0);
        let fade = move |c: Color| Color { a: c.a * w, ..c };
        let critical = n.urgency >= 2;
        let mix = |a: Color, b: Color, t: f32| Color::from_rgb(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t);
        // the ones behind are a shade apart from the front one
        let wash = move |t: f32| mix(theme::panel(), theme::text(), t);
        let back = wash(0.06 * (1.0 - p.words.clamp(0.0, 1.0)));
        let line = if critical { theme::error() } else { theme::line() };
        let inside: Element<'a, Message> = if w < 0.02 {
            Space::new().into()
        } else {
            // outlined, as Tern's other buttons; the ✕ shows its box when pointed at
            let boxed = move |st: button::Status, outlined: bool| {
                let over = matches!(st, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: (outlined || over).then(|| fade(if over { theme::surface2() } else { theme::surface() }).into()),
                    border: Border { color: if outlined { fade(if over { theme::accent() } else { theme::line() }) } else { Color::TRANSPARENT }, width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                }
            };
            let (beside, under) = toast_actions(n);
            let act = |(k, label): &'a (String, String), width: Length| {
                button(text(label.as_str()).size(theme::SIZE - 1.0).color(fade(theme::text())).wrapping(iced::widget::text::Wrapping::None).center().width(width))
                    .width(width)
                    .padding([5, 12])
                    .on_press(Message::ToastAction(n.id, k.clone()))
                    .style(move |_, st| boxed(st, true))
            };
            let title = text(n.summary.trim().replace('\n', " ")).size(theme::SIZE + 1.0).color(fade(theme::text()));
            let when = text(toast_when(n)).font(theme::mono()).size(theme::SIZE - 3.0).color(fade(theme::dim())).wrapping(iced::widget::text::Wrapping::None);
            let title = container(title.wrapping(iced::widget::text::Wrapping::None)).height(19).width(Length::Fill).clip(true);
            let mut words = column![row![title, when].spacing(10).align_y(Alignment::Center)].spacing(2).width(Length::Fill);
            let (body, both) = toast_words(n);
            if !body.is_empty() {
                let high = if both { 2.0 * LINE_H } else { LINE_H };
                words = words.push(container(text(body).size(theme::SIZE - 1.0).line_height(iced::Pixels(LINE_H)).color(fade(theme::dim()))).height(high).clip(true));
            }
            let picture: Element<'a, Message> = match &n.icon {
                Some(_) => faded_icon(&n.icon, 28.0, w),
                None => {
                    let c = if critical { theme::error() } else { theme::accent() };
                    svg(svg::Handle::from_memory(crate::icons::of(self.config.icons).bell)).width(20).height(20).opacity(w).style(move |_, _| svg::Style { color: Some(c) }).into()
                }
            };
            let cross = svg(svg::Handle::from_memory(crate::CLOSE_SVG)).width(12).height(12).opacity(w).style(|_, _| svg::Style { color: Some(theme::dim()) });
            let close = button(container(cross).center(Length::Fixed(24.0))).padding(0).on_press(Message::ToastClose(n.id)).style(move |_, st| boxed(st, false));
            let mut line = row![container(picture).center_x(28).center_y(28), words].spacing(12).align_y(Alignment::Center);
            if let Some(one) = beside {
                line = line.push(act(one, Length::Shrink));
            }
            line = line.push(close);
            let mut all = column![container(line).center_y(toast_height(n) - if under.is_empty() { 0.0 } else { ACTIONS_H })];
            if !under.is_empty() {
                let mut r = row![].spacing(8);
                for one in under.into_iter().take(3) {
                    r = r.push(act(one, Length::Fill));
                }
                all = all.push(r);
            }
            container(all).padding(iced::Padding { left: 16.0, right: 12.0, ..Default::default() }).into()
        };
        let card = container(inside).width(full * p.width).height(p.height).clip(true).style(move |_| container::Style {
            background: Some(Color { a, ..back }.into()),
            border: Border { color: Color { a: line.a * a, ..line }, width: 1.0, radius: CORNER.into() },
            ..Default::default()
        });
        mouse_area(card).on_press(Message::ToastClick(n.id)).interaction(iced::mouse::Interaction::Pointer).into()
    }

    pub(crate) fn view_osd(&self) -> Element<'_, Message> {
        let Some(o) = &self.osd else { return Space::new().into() };
        let g = crate::icons::of(self.config.icons);
        let glyph = match o.kind {
            OsdKind::Volume => g.volume(o.value, o.muted),
            OsdKind::Brightness => g.brightness,
        };
        // muted shows the level it will come back to, greyed
        let muted = o.muted;
        let track = progress_bar(0.0..=100.0, o.value.min(100) as f32).girth(6).length(Length::Fill).style(move |_| progress_bar::Style {
            background: theme::surface2().into(),
            bar: if muted { theme::dim() } else { theme::accent() }.into(),
            border: Border { radius: 3.0.into(), ..Default::default() },
        });
        let label = if o.muted { "Muted".to_string() } else { format!("{}%", o.value) };
        container(
            row![
                svg(svg::Handle::from_memory(glyph)).width(20).height(20).style(move |_, _| svg::Style { color: Some(if o.muted { theme::dim() } else { theme::accent() }) }),
                track,
                text(label).font(theme::mono()).size(theme::SIZE).color(theme::text()).width(52),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([0, 16])
        .center_y(Length::Fill)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color { a: 0.95, ..theme::panel() }.into()),
            border: Border { color: theme::line(), width: 1.0, radius: (OSD_H as f32 / 2.0).into() },
            ..Default::default()
        })
        .into()
    }

    /// The side panel's notifications, inside its card: the newest in full and a row per app,
    /// or one app's list.
    pub(crate) fn notes_panel(&self) -> Element<'_, Message> {
        if self.notes.is_empty() {
            return text("No notifications").color(theme::dim()).into();
        }
        let groups = group_notes(&self.notes);
        // one app's list
        if let Some(g) = self.notes_group.as_ref().and_then(|k| groups.iter().find(|g| &g.key == k)) {
            let back = button(
                row![
                    text("‹").size(theme::SIZE + 2.0).color(theme::dim()),
                    container(self.group_icon(g, 20.0)).center_x(20).center_y(20),
                    text(format!("{} · {}", g.name, g.notes.len())).color(theme::text()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([2, 6])
            .on_press(Message::NotesOpenGroup(None))
            .style(hover_btn);
            let clear = button(text("Clear").size(theme::SIZE - 2.0).color(theme::dim())).padding([2, 8]).on_press(Message::NotesClearGroup(g.key.clone())).style(|_, st| button::Style {
                background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { Color::TRANSPARENT }.into()),
                border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
            let mut col = column![row![back, Space::new().width(Length::Fill), clear].align_y(Alignment::Center)].spacing(4);
            for n in &g.notes {
                col = col.push(rule()).push(self.note_full(n, false, Some(g)));
            }
            return col.into();
        }
        // the newest in full, then one row per app
        let Some(latest) = self.notes.last() else { return Space::new().into() };
        let mut col = column![self.note_full(latest, true, groups.first())].spacing(6);
        if self.notes.len() > 1 {
            let mut rows = column![rule()];
            for g in &groups {
                let icon = self.group_icon(g, 20.0);
                let x = button(text("✕").size(theme::SIZE - 1.0).color(theme::dim())).padding([0, 6]).on_press(Message::NotesClearGroup(g.key.clone())).style(hover_btn);
                let line = row![
                    container(icon).center_x(20).center_y(20),
                    text(g.name).color(theme::text()).width(Length::Fill),
                    text(g.notes.len().to_string()).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()),
                    x,
                    text("›").size(theme::SIZE).color(theme::dim()),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                // the ✕ takes its own press, so it doesn't open the group too
                rows = rows.push(button(line).width(Length::Fill).padding([8, 4]).on_press(Message::NotesOpenGroup(Some(g.key.clone()))).style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                    border: Border { radius: 8.0.into(), ..Default::default() },
                    ..Default::default()
                }));
            }
            col = col.push(rows);
        }
        col.into()
    }

    /// An app's icon in the side panel: from its newest notification that has one, or a bell.
    fn group_icon<'a>(&self, g: &NoteGroup<'a>, size: f32) -> Element<'a, Message> {
        match g.notes.iter().find(|n| n.icon.is_some()) {
            Some(n) => note_icon(&n.icon, size),
            None => {
                let bell = crate::icons::of(self.config.icons).bell;
                svg(svg::Handle::from_memory(bell)).width(size * 0.8).height(size * 0.8).style(|_, _| svg::Style { color: Some(theme::dim()) }).into()
            }
        }
    }

    /// One notification in full: icon, app and time (or just the time), summary, body, actions;
    /// clicking it opens it. With no icon of its own it shows its app's.
    fn note_full<'a>(&self, n: &'a Note, show_app: bool, group: Option<&NoteGroup<'a>>) -> Element<'a, Message> {
        let x = button(text("✕").size(theme::SIZE - 1.0).color(theme::dim())).padding([0, 6]).on_press(Message::NoteRemove(n.id)).style(hover_btn);
        let time = n.time.format("%H:%M");
        let (head, title) = if show_app {
            (format!("{} · {time}", if n.app.trim().is_empty() { "Notification" } else { n.app.trim() }), Some(n.summary.clone()))
        } else {
            (format!("{} · {time}", n.summary), None)
        };
        let head_text = if show_app { text(head).size(theme::SIZE - 2.0).color(theme::dim()) } else { text(head).color(theme::text()) };
        let mut words = column![row![head_text.width(Length::Fill), x].align_y(Alignment::Center)].spacing(2).width(Length::Fill);
        if let Some(t) = title {
            words = words.push(text(t).color(theme::text()));
        }
        if !n.body.trim().is_empty() {
            words = words.push(container(text(n.body.trim().to_string()).size(theme::SIZE - 1.0).color(theme::dim())).max_height(BODY_LINES * (theme::SIZE - 1.0) * 1.3).clip(true));
        }
        let actions: Vec<&(String, String)> = n.actions.iter().filter(|(k, _)| k != "default").collect();
        if !actions.is_empty() {
            words = words.push(Space::new().height(4)).push(action_row(n.id, actions));
        }
        let icon = match group {
            Some(g) if n.icon.is_none() => self.group_icon(g, 32.0),
            _ => note_icon(&n.icon, 32.0),
        };
        let body = row![container(icon).center_x(32).center_y(32), words].spacing(10);
        let item = container(body).padding([8, 0]).width(Length::Fill);
        mouse_area(item).on_press(Message::ToastClick(n.id)).interaction(iced::mouse::Interaction::Pointer).into()
    }

    /// Whether this surface is one of ours.
    pub(crate) fn toast_view(&self, id: window::Id) -> Option<Element<'_, Message>> {
        if Some(id) == self.toast_window {
            Some(self.view_toasts())
        } else if Some(id) == self.osd_window {
            Some(self.view_osd())
        } else {
            None
        }
    }
}

/// Note an app that has sent notifications, for the settings page's list.
fn remember_app(app: &str) {
    let path = tern_common::config_dir().join("notify-apps");
    let known = std::fs::read_to_string(&path).unwrap_or_default();
    if known.lines().any(|l| l == app) || app.contains('\n') {
        return;
    }
    let _ = std::fs::create_dir_all(tern_common::config_dir());
    let _ = std::fs::write(&path, format!("{known}{app}\n"));
}

/// Handle what the notification service says.
pub fn on_event(shell: &mut Shell, e: notify::Event) -> Task<Message> {
    match e {
        notify::Event::Ready(bus) => {
            shell.notify_bus = Some(bus);
            Task::none()
        }
        notify::Event::Notify(n) => shell.push_note(n),
        notify::Event::Close(id) => {
            shell.notes.retain(|n| n.id != id);
            shell.fix_notes_group();
            shell.drop_toast(id, Some(Reason::Closed))
        }
        notify::Event::Unavailable(e) => {
            eprintln!("tern-shell: notifications: {e}");
            Task::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(app: &str, title: &str, body: &str, actions: &[&str]) -> Note {
        let mut n = Note::tern(title, body, crate::icons::of(crate::config::Config::default().icons).drive);
        n.app = app.into();
        n.actions = actions.iter().map(|a| (a.to_lowercase(), a.to_string())).collect();
        n
    }

    fn settle(sh: &mut Shell) -> usize {
        (1..2000).find(|_| sh.toast_step(0.008)).expect("the toasts settle")
    }

    #[test]
    fn stacked_toasts_peek_out_and_spread_into_a_list() {
        let heights = [64.0, 121.0, 64.0, 81.0];
        let stacked = places(&heights, false);
        // each a little further than the last, the fourth hidden
        assert_eq!(stacked.iter().map(|p| p.y + p.height).collect::<Vec<_>>(), [64.0, 76.0, 88.0, 88.0]);
        assert_eq!((stacked[2].shown, stacked[3].shown, room(&stacked)), (1.0, 0.0, 88.0));
        let open = places(&heights, true);
        for (a, b) in open.iter().zip(&open[1..]) {
            assert_eq!(b.y, a.y + a.height + GAP);
        }
        assert_eq!(room(&open), 330.0 + 3.0 * GAP);
        // the front one stays under the pointer
        assert_eq!(open[0], stacked[0]);
        assert_eq!(room(&places(&[], true)), 0.0);
    }

    #[test]
    fn the_newest_is_in_front_but_urgent_ones_first() {
        let mut sh = Shell::default();
        for (title, urgency) in [("a", 1), ("b", 2), ("c", 1)] {
            sh.toasts.push(Toast { note: Note { urgency, ..note("x", title, "", &[]) }, until: None, pose: None });
        }
        let titles = |sh: &Shell| sh.toast_order().iter().map(|i| sh.toasts[*i].note.summary.clone()).collect::<String>();
        assert_eq!(titles(&sh), "bca");
        settle(&mut sh);
        let id = sh.toasts[1].note.id;
        sh.toast_leaves(id);
        assert_eq!((titles(&sh).as_str(), sh.toast_leaving.len()), ("ca", 1));
        // not still while one is fading away
        assert!(!sh.toast_step(1.0));
    }

    #[test]
    fn toasts_spring_into_place_quickly() {
        let mut sh = Shell::default();
        for t in ["a", "b", "c"] {
            sh.toasts.push(Toast { note: note("x", t, "", &[]), until: None, pose: None });
        }
        settle(&mut sh);
        sh.toast_hover = true;
        let frames = settle(&mut sh);
        assert!((20..120).contains(&frames), "{frames} frames of 8 ms");
        for (i, p) in sh.toast_places() {
            assert_eq!(sh.toasts[i].pose.unwrap().at, p);
        }
    }

    #[test]
    fn a_lone_short_action_goes_beside_the_words() {
        let n = note("x", "Payment declined", "Try another card.", &["Default", "Retry"]);
        assert_eq!((toast_actions(&n).0.unwrap().1.as_str(), toast_height(&n)), ("Retry", TOAST_H));
        let n = note("x", "Saved", "file", &["Play", "Show in folder"]);
        assert_eq!((toast_actions(&n).0, toast_actions(&n).1.len(), toast_height(&n)), (None, 2, TOAST_H + ACTIONS_H));
        assert_eq!(toast_height(&note("x", "t", &"word ".repeat(20), &[])), TOAST_H + LINE_H);
    }

    #[test]
    fn long_words_are_cut_and_long_titles_get_the_room() {
        assert_eq!(toast_words(&note("x", "t", " two\nlines ", &[])), ("two lines".into(), false));
        let (cut, both) = toast_words(&note("x", "t", &"word ".repeat(60), &[]));
        assert!(both && cut.ends_with('…') && cut.chars().count() < 80);
        assert!(toast_when(&note("Signal", "Hello", "", &[])).starts_with("Signal · "));
        assert_eq!(toast_when(&note("Signal", "A title that needs all of the room", "", &[])).len(), 5);
    }

    /// Draws the toasts stacked, part way and spread out, to look at: run by hand with
    /// `--ignored` and TERN_SHOTS=a folder. Each is raw RGBA, 840x920.
    #[test]
    #[ignore]
    fn pictures() {
        use iced::advanced::renderer::Headless;
        use iced_runtime::user_interface::{Cache, UserInterface};
        let dir = std::env::var("TERN_SHOTS").expect("TERN_SHOTS");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut renderer = rt.block_on(<iced::Renderer as Headless>::new(theme::font(), iced::Pixels(theme::SIZE), Some("tiny-skia"))).expect("renderer");
        for (name, mode, pos) in [("dark", crate::config::Mode::Dark, NotifyPosition::TopRight), ("light", crate::config::Mode::Light, NotifyPosition::BottomRight)] {
            let mut sh = Shell::default();
            sh.config.mode = mode;
            theme::apply(&sh.config);
            sh.toast_pos = pos;
            let mut plain = note("Signal", "Kai joined your bench", "They can comment and copy, and this goes on long enough that it needs a second line to say it all, or more.", &[]);
            plain.icon = None;
            for n in [plain, note("Tern", "Screen recording saved", "recording-2026-12-27.mp4", &["Play", "Show in folder"]), note("Tern", "USB stick is ready", "ext4, 32 GB: open it from the bar", &[]), note("Shop", "Payment declined", "Try another card.", &["Retry"])] {
                sh.toasts.push(Toast { note: n, until: None, pose: None });
            }
            settle(&mut sh);
            for (step, frames) in [("stacked", 0), ("moving", 9), ("open", 500), ("closing", 0)] {
                sh.toast_hover = step != "stacked";
                for _ in 0..frames {
                    sh.toast_step(0.008);
                }
                if step == "closing" {
                    let id = sh.toasts[3].note.id;
                    sh.toast_leaves(id);
                    sh.toast_leaving[0].since -= LEAVE / 2;
                    for _ in 0..8 {
                        sh.toast_step(0.008);
                    }
                }
                let view = container(sh.view_toasts()).padding(20).width(420).height(460);
                let mut ui = UserInterface::build(view, iced::Size::new(420.0, 460.0), Cache::new(), &mut renderer);
                ui.draw(&mut renderer, &iced::Theme::Dark, &iced::advanced::renderer::Style { text_color: theme::text() }, iced::mouse::Cursor::Unavailable);
                let px = renderer.screenshot(iced::Size::new(840, 920), 2.0, Color::from_rgb8(0x5b, 0x76, 0x9b));
                std::fs::write(format!("{dir}/toast-{name}-{step}.rgba"), px).unwrap();
            }
        }
    }
}
