//! Toasts and the on-screen display: notifications pop up at the top right (apps' through
//! `notify`, and Tern's own: Wi-Fi, Bluetooth, power), and volume or brightness changes show a
//! level at the bottom of the screen. Notifications that aren't transient stay in the side panel.

use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, image, mouse_area, progress_bar, row, svg};
use iced::{Alignment, Border, Color, Element, Length, Task, window};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption};

use crate::config::{NotifyPosition, OsdPosition};
use crate::notegroups::{NoteGroup, app_key, group_notes};
use crate::notify::{self, Icon, Note, Reason};
use crate::{Message, Shell, text, theme};

pub const TOAST_W: u32 = 380;
/// A toast's height, and the extra for a row of action buttons.
const TOAST_H: u32 = 92;
const ACTIONS_H: u32 = 36;
const GAP: u32 = 8;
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

fn toast_height(n: &Note) -> u32 {
    TOAST_H + if n.actions.iter().any(|(k, _)| k != "default") { ACTIONS_H } else { 0 }
}

/// A row of a notification's action buttons (up to three), as toasts and the panel show them.
fn action_row<'a>(id: u32, actions: Vec<&(String, String)>) -> Element<'a, Message> {
    let mut r = row![].spacing(6);
    for (k, label) in actions.into_iter().take(3) {
        r = r.push(
            button(text(label.clone()).size(theme::SIZE - 1.0).color(theme::TEXT).center().width(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([5, 8])
                .on_press(Message::ToastAction(id, k.clone()))
                .style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::SURFACE2 } else { theme::SURFACE }.into()),
                    border: Border { color: theme::LINE, width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                }),
        );
    }
    r.into()
}

/// The side panel's card look.
fn panel_card(_: &iced::Theme) -> container::Style {
    container::Style {
        background: Some(theme::SURFACE.into()),
        border: Border { color: theme::LINE, width: 1.0, radius: 8.0.into() },
        ..Default::default()
    }
}

/// A small borderless button that shows when hovered.
fn hover_btn(_: &iced::Theme, st: button::Status) -> button::Style {
    button::Style {
        background: matches!(st, button::Status::Hovered).then(|| theme::SURFACE2.into()),
        border: Border { radius: 4.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A 1 px line between rows in a card.
fn rule<'a>() -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(1)).style(|_| container::Style { background: Some(theme::LINE.into()), ..Default::default() }).into()
}

/// A notification's picture at `size`.
pub fn note_icon<'a>(icon: &Option<Icon>, size: f32) -> Element<'a, Message> {
    match icon {
        Some(Icon::File(p)) if p.extension().is_some_and(|e| e == "svg") => svg(svg::Handle::from_path(p)).width(size).height(size).into(),
        Some(Icon::File(p)) => image(image::Handle::from_path(p)).width(size).height(size).into(),
        Some(Icon::Pixels(h)) => image(h.clone()).width(size).height(size).into(),
        Some(Icon::Glyph(g)) => svg(svg::Handle::from_memory(*g)).width(size * 0.8).height(size * 0.8).style(|_, _| svg::Style { color: Some(theme::accent()) }).into(),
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
            Some(t) => *t = Toast { note, until },
            None => {
                self.toasts.push(Toast { note, until });
                // too many: the oldest that isn't critical goes
                while self.toasts.len() > self.config.notify_max.clamp(1, 8) as usize {
                    let i = self.toasts.iter().position(|t| t.note.urgency < 2).unwrap_or(0);
                    self.toasts.remove(i);
                }
            }
        }
        self.sync_toasts()
    }

    /// A toast of Tern's own.
    pub(crate) fn tern_toast(&mut self, summary: impl Into<String>, body: impl Into<String>, glyph: &'static [u8]) -> Task<Message> {
        self.push_note(Note::tern(summary, body, glyph))
    }

    /// Open, resize or close the toast surface to fit.
    pub(crate) fn sync_toasts(&mut self) -> Task<Message> {
        let h: u32 = self.toasts.iter().map(|t| toast_height(&t.note) + GAP).sum();
        // moved in the settings: open it again in the new place
        if let Some(id) = self.toast_window.filter(|_| self.toast_pos != self.config.notify_position) {
            self.toast_window = None;
            let open = self.sync_toasts();
            return Task::batch([Task::done(Message::RemoveWindow(id)), open]);
        }
        match (self.toast_window, h) {
            (Some(id), 0) => {
                self.toast_window = None;
                Task::done(Message::RemoveWindow(id))
            }
            (None, 0) => Task::none(),
            (Some(id), h) => Task::done(Message::SizeChange { id, size: (TOAST_W, h) }),
            (None, h) => {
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
        self.toasts.retain(|t| t.note.id != id);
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
        let hovered = self.toast_hover;
        let expired: Vec<u32> = self.toasts.iter().filter(|t| Some(t.note.id) != hovered && t.until.is_some_and(|u| u <= now)).map(|t| t.note.id).collect();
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
        let mut col = column![].spacing(GAP as f32);
        for t in &self.toasts {
            col = col.push(self.toast_card(&t.note));
        }
        container(col).width(Length::Fill).height(Length::Fill).into()
    }

    fn toast_card<'a>(&self, n: &'a Note) -> Element<'a, Message> {
        let critical = n.urgency >= 2;
        let close = button(text("✕").size(theme::SIZE - 1.0).color(theme::DIM)).padding([0, 6]).on_press(Message::ToastClose(n.id)).style(|_, st| button::Style {
            background: matches!(st, button::Status::Hovered).then(|| theme::SURFACE2.into()),
            border: Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        });
        let head = row![
            text(format!("{} · {}", if n.app.is_empty() { "Notification" } else { &n.app }, n.time.format("%H:%M"))).size(theme::SIZE - 2.0).color(theme::DIM).width(Length::Fill),
            close,
        ]
        .align_y(Alignment::Center);
        let words = column![
            head,
            text(n.summary.clone()).size(theme::SIZE + 1.0).color(theme::TEXT),
            container(text(n.body.clone()).size(theme::SIZE - 1.0).color(theme::DIM)).height(34).clip(true),
        ]
        .spacing(2)
        .width(Length::Fill);
        let mut body = column![row![note_icon(&n.icon, 40.0), words].spacing(12)].spacing(6);
        let actions: Vec<&(String, String)> = n.actions.iter().filter(|(k, _)| k != "default").collect();
        if !actions.is_empty() {
            body = body.push(action_row(n.id, actions));
        }
        let border = if critical { theme::ERROR } else { theme::LINE };
        let card = container(body).padding([10, 12]).width(Length::Fill).height(toast_height(n) as f32).style(move |_| container::Style {
            background: Some(Color { a: 0.97, ..theme::PANEL }.into()),
            border: Border { color: border, width: 1.0, radius: 10.0.into() },
            ..Default::default()
        });
        mouse_area(card).on_press(Message::ToastClick(n.id)).on_enter(Message::ToastHover(Some(n.id))).on_exit(Message::ToastHover(None)).into()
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
            background: theme::SURFACE2.into(),
            bar: if muted { theme::DIM } else { theme::accent() }.into(),
            border: Border { radius: 3.0.into(), ..Default::default() },
        });
        let label = if o.muted { "Muted".to_string() } else { format!("{}%", o.value) };
        container(
            row![
                svg(svg::Handle::from_memory(glyph)).width(20).height(20).style(move |_, _| svg::Style { color: Some(if o.muted { theme::DIM } else { theme::accent() }) }),
                track,
                text(label).font(theme::mono()).size(theme::SIZE).color(theme::TEXT).width(52),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([0, 16])
        .center_y(Length::Fill)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color { a: 0.95, ..theme::PANEL }.into()),
            border: Border { color: theme::LINE, width: 1.0, radius: (OSD_H as f32 / 2.0).into() },
            ..Default::default()
        })
        .into()
    }

    /// The side panel's notifications: the newest in full and a row per app, or one app's list.
    pub(crate) fn notes_panel(&self) -> Element<'_, Message> {
        if self.notes.is_empty() {
            let t = if self.config.notify_dnd { "No notifications · do not disturb is on" } else { "No notifications" };
            return container(text(t).color(theme::DIM)).padding(14).width(Length::Fill).style(panel_card).into();
        }
        let groups = group_notes(&self.notes);
        // one app's list
        if let Some(g) = self.notes_group.as_ref().and_then(|k| groups.iter().find(|g| &g.key == k)) {
            let back = button(
                row![
                    text("‹").size(theme::SIZE + 2.0).color(theme::DIM),
                    container(self.group_icon(g, 20.0)).center_x(20).center_y(20),
                    text(format!("{} · {}", g.name, g.notes.len())).color(theme::TEXT),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([2, 6])
            .on_press(Message::NotesOpenGroup(None))
            .style(hover_btn);
            let clear = button(text("Clear").size(theme::SIZE - 2.0).color(theme::DIM)).padding([2, 8]).on_press(Message::NotesClearGroup(g.key.clone())).style(|_, st| button::Style {
                background: Some(if matches!(st, button::Status::Hovered) { theme::SURFACE2 } else { Color::TRANSPARENT }.into()),
                border: Border { color: theme::LINE, width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
            let mut col = column![container(row![back, Space::new().width(Length::Fill), clear].align_y(Alignment::Center)).padding([6, 6])];
            for n in &g.notes {
                col = col.push(rule()).push(self.note_full(n, false, Some(g)));
            }
            return container(col).width(Length::Fill).style(panel_card).into();
        }
        // the newest in full, then one row per app
        let Some(latest) = self.notes.last() else { return Space::new().into() };
        let mut col = column![container(self.note_full(latest, true, groups.first())).width(Length::Fill).style(panel_card)].spacing(6);
        if self.notes.len() > 1 {
            let mut rows = column![];
            for (i, g) in groups.iter().enumerate() {
                if i > 0 {
                    rows = rows.push(rule());
                }
                let icon = self.group_icon(g, 20.0);
                let x = button(text("✕").size(theme::SIZE - 1.0).color(theme::DIM)).padding([0, 6]).on_press(Message::NotesClearGroup(g.key.clone())).style(hover_btn);
                let line = row![
                    container(icon).center_x(20).center_y(20),
                    text(g.name).color(theme::TEXT).width(Length::Fill),
                    text(format!("({})", g.notes.len())).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::DIM),
                    x,
                    text("›").size(theme::SIZE).color(theme::DIM),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                // the ✕ takes its own press, so it doesn't open the group too
                rows = rows.push(button(line).width(Length::Fill).padding([8, 10]).on_press(Message::NotesOpenGroup(Some(g.key.clone()))).style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::SURFACE2.into()),
                    border: Border { radius: 8.0.into(), ..Default::default() },
                    ..Default::default()
                }));
            }
            col = col.push(container(rows).width(Length::Fill).clip(true).style(panel_card));
        }
        col.into()
    }

    /// An app's icon in the side panel: from its newest notification that has one, or a bell.
    fn group_icon<'a>(&self, g: &NoteGroup<'a>, size: f32) -> Element<'a, Message> {
        match g.notes.iter().find(|n| n.icon.is_some()) {
            Some(n) => note_icon(&n.icon, size),
            None => {
                let bell = crate::icons::of(self.config.icons).bell;
                svg(svg::Handle::from_memory(bell)).width(size * 0.8).height(size * 0.8).style(|_, _| svg::Style { color: Some(theme::DIM) }).into()
            }
        }
    }

    /// One notification in full: icon, app and time (or just the time), summary, body, actions;
    /// clicking it opens it. With no icon of its own it shows its app's.
    fn note_full<'a>(&self, n: &'a Note, show_app: bool, group: Option<&NoteGroup<'a>>) -> Element<'a, Message> {
        let x = button(text("✕").size(theme::SIZE - 1.0).color(theme::DIM)).padding([0, 6]).on_press(Message::NoteRemove(n.id)).style(hover_btn);
        let time = n.time.format("%H:%M");
        let (head, title) = if show_app {
            (format!("{} · {time}", if n.app.trim().is_empty() { "Notification" } else { n.app.trim() }), Some(n.summary.clone()))
        } else {
            (format!("{} · {time}", n.summary), None)
        };
        let head_text = if show_app { text(head).size(theme::SIZE - 2.0).color(theme::DIM) } else { text(head).color(theme::TEXT) };
        let mut words = column![row![head_text.width(Length::Fill), x].align_y(Alignment::Center)].spacing(2).width(Length::Fill);
        if let Some(t) = title {
            words = words.push(text(t).color(theme::TEXT));
        }
        if !n.body.trim().is_empty() {
            words = words.push(container(text(n.body.trim().to_string()).size(theme::SIZE - 1.0).color(theme::DIM)).max_height(BODY_LINES * (theme::SIZE - 1.0) * 1.3).clip(true));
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
        let item = container(body).padding([8, 10]).width(Length::Fill);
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
