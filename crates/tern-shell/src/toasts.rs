//! Toasts and the on-screen display: notifications pop up at the top right (apps' through
//! `notify`, and Tern's own: Wi-Fi, Bluetooth, power), and volume or brightness changes show a
//! level at the bottom of the screen. Notifications that aren't transient stay in the side panel.

use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, image, mouse_area, progress_bar, row, svg};
use iced::{Alignment, Border, Color, Element, Length, Task, window};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption};

use crate::config::{NotifyPosition, OsdPosition};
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
        Task::batch([tell, self.drop_toast(id, Some(Reason::Dismissed))])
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
            let mut r = row![].spacing(6);
            for (k, label) in actions.into_iter().take(3) {
                r = r.push(
                    button(text(label.clone()).size(theme::SIZE - 1.0).color(theme::TEXT).center().width(Length::Fill))
                        .width(Length::FillPortion(1))
                        .padding([5, 8])
                        .on_press(Message::ToastAction(n.id, k.clone()))
                        .style(|_, st| button::Style {
                            background: Some(if matches!(st, button::Status::Hovered) { theme::SURFACE2 } else { theme::SURFACE }.into()),
                            border: Border { color: theme::LINE, width: 1.0, radius: 6.0.into() },
                            ..Default::default()
                        }),
                );
            }
            body = body.push(r);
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

    /// The side panel's notifications: newest first, each with a close button; clear all.
    pub(crate) fn notes_panel(&self) -> Element<'_, Message> {
        let card_style = |_: &iced::Theme| container::Style {
            background: Some(theme::SURFACE.into()),
            border: Border { color: theme::LINE, width: 1.0, radius: 8.0.into() },
            ..Default::default()
        };
        if self.notes.is_empty() {
            let t = if self.config.notify_dnd { "No notifications · do not disturb is on" } else { "No notifications" };
            return container(text(t).color(theme::DIM)).padding(14).width(Length::Fill).style(card_style).into();
        }
        let mut col = column![].spacing(6);
        for n in self.notes.iter().rev().take(8) {
            let x = button(text("✕").size(theme::SIZE - 1.0).color(theme::DIM)).padding([0, 6]).on_press(Message::NoteRemove(n.id)).style(|_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then(|| theme::SURFACE2.into()),
                border: Border { radius: 4.0.into(), ..Default::default() },
                ..Default::default()
            });
            let mut words = column![
                row![text(format!("{} · {}", if n.app.is_empty() { "Notification" } else { &n.app }, n.time.format("%H:%M"))).size(theme::SIZE - 2.0).color(theme::DIM).width(Length::Fill), x]
                    .align_y(Alignment::Center),
                text(n.summary.clone()).color(theme::TEXT),
            ]
            .spacing(2)
            .width(Length::Fill);
            if !n.body.is_empty() {
                words = words.push(container(text(n.body.clone()).size(theme::SIZE - 1.0).color(theme::DIM)).max_height(36).clip(true));
            }
            let card = container(row![note_icon(&n.icon, 28.0), words].spacing(10)).padding([8, 10]).width(Length::Fill).style(card_style);
            col = col.push(mouse_area(card).on_press(Message::ToastClick(n.id)).interaction(iced::mouse::Interaction::Pointer));
        }
        if self.notes.len() > 8 {
            col = col.push(text(format!("and {} older", self.notes.len() - 8)).size(theme::SIZE - 2.0).color(theme::DIM));
        }
        col.into()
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
            shell.drop_toast(id, Some(Reason::Closed))
        }
        notify::Event::Unavailable(e) => {
            eprintln!("tern-shell: notifications: {e}");
            Task::none()
        }
    }
}
