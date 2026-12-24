//! KDE Connect in the shell: the devices and what they can do, under the side panel's KDE
//! Connect tile and in the bar item's menu. The talking to it is in kdeconnect.rs.

use iced::widget::{column, container, row, scrollable, svg, text};
use iced::{Alignment, Border, Element, Length, Task};

use crate::kdeconnect::{self, Cmd, Device, Pair};
use crate::{Menu, Message, PaneSection, Shell, icons, pane_btn, settings_link, spawn, theme, truncate};

impl Shell {
    /// KDE Connect changed: a device came or went, its battery moved.
    pub(crate) fn on_kc(&mut self, s: kdeconnect::State) -> Task<Message> {
        self.kc = s;
        if self.kc.working() {
            return Task::none();
        }
        // turned off or the last device unpaired: nothing left to show
        let tile = if self.pane_open == Some(PaneSection::KdeConnect) { self.update(Message::PaneExpand(None)) } else { Task::none() };
        Task::batch([tile, self.update(Message::CloseKcMenu)])
    }

    pub(crate) fn toggle_kc_menu(&mut self) -> Task<Message> {
        if self.kc_menu.is_some() {
            return self.update(Message::CloseKcMenu);
        }
        if !self.kc.working() {
            // nothing to show yet: set it up
            spawn(&["tern-settings", "kdeconnect"]);
            return Task::none();
        }
        let close = self.close_menus();
        let (id, open) = Self::open_popup("tern-kdeconnect");
        self.kc_menu = Some(id);
        self.kc_said = None;
        Task::batch([close, open])
    }

    pub(crate) fn close_kc_menu(&mut self) -> Task<Message> {
        self.kc_menu.take().map_or_else(Task::none, |id| self.close_popup(id, Menu::KdeConnect))
    }

    pub(crate) fn kc_run(&mut self, cmd: Cmd) -> Task<Message> {
        // these open a window of their own, so get out of its way
        let away = matches!(cmd, Cmd::Messages(_));
        self.kc_busy = true;
        self.kc_said = matches!(cmd, Cmd::Browse(_)).then(|| Ok("Connecting to its files…".into()));
        let run = Task::perform(kdeconnect::run(cmd), Message::KcDone);
        if away { Task::batch([run, self.kc_leave()]) } else { run }
    }

    /// Pick files to send: the dialog is Tern Settings', which has the portal.
    pub(crate) fn kc_files(&mut self, id: &str) -> Task<Message> {
        spawn(&["tern-settings", "--send-files", id]);
        self.kc_leave()
    }

    /// Close the overview and the menu.
    pub(crate) fn kc_leave(&mut self) -> Task<Message> {
        let close = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
        Task::batch([close, self.update(Message::CloseKcMenu)])
    }

    /// The tile's second line.
    pub(crate) fn kc_sub(&self) -> String {
        match self.kc.connected() {
            Some(d) => match d.battery {
                Some((p, _)) => format!("{} · {p}%", truncate(&d.name, 16)),
                None => d.name.clone(),
            },
            None => "Not connected".into(),
        }
    }

    /// The paired devices, each with what it can do now.
    pub(crate) fn pane_kdeconnect(&self) -> Element<'_, Message> {
        let mut col = column![].spacing(14);
        for d in self.kc.devices.iter().filter(|d| matches!(d.pair, Pair::Yes | Pair::Asks)) {
            col = col.push(self.kc_device(d));
        }
        match &self.kc_said {
            Some(Ok(s)) if !s.is_empty() => col = col.push(text(s.clone()).size(theme::SIZE - 1.0).color(theme::accent())),
            Some(Err(e)) => col = col.push(text(e.clone()).size(theme::SIZE - 1.0).color(theme::error())),
            _ => {}
        }
        col.push(settings_link("KDE Connect settings", "kdeconnect")).into()
    }

    fn kc_device(&self, d: &Device) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let on = |c: Cmd| (!self.kc_busy).then_some(Message::KcRun(c));
        let id = d.id.clone();
        let colour = if d.reachable { theme::accent() } else { theme::dim() };
        let note = match (d.pair, &d.key) {
            (Pair::Asks, Some(k)) => format!("Wants to pair. Check it shows {k} too"),
            (Pair::Asks, None) => "Wants to pair with this computer".into(),
            _ => d.status(),
        };
        let head = row![
            svg(svg::Handle::from_memory(icons::of(self.config.icons).phone)).width(18).height(18).style(move |_, _| svg::Style { color: Some(colour) }),
            column![text(truncate(&d.name, 30)).color(if d.reachable { theme::text() } else { theme::soft() }), text(note).font(theme::mono()).size(small).color(theme::dim())].spacing(2).width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let mut buttons = row![].spacing(6);
        if d.pair == Pair::Asks {
            buttons = buttons.push(pane_btn("Accept", on(Cmd::Accept(id.clone())))).push(pane_btn("Reject", on(Cmd::Cancel(id))));
            return column![head, buttons].spacing(8).into();
        }
        if !d.reachable {
            return head.into();
        }
        let mut any = false;
        let mut add = |has: bool, label: &'static str, msg: Option<Message>| {
            if has {
                any = true;
                buttons = std::mem::replace(&mut buttons, row![]).push(pane_btn(label, msg));
            }
        };
        add(d.has("findmyphone"), "Ring", on(Cmd::Ring(id.clone())));
        add(d.has("clipboard"), "Send clipboard", on(Cmd::Clipboard(id.clone())));
        add(d.has("share"), "Send files…", Some(Message::KcFiles(id.clone())));
        add(d.has("sftp") && kdeconnect::can_browse(), "Browse files", on(Cmd::Browse(id.clone())));
        add(d.has("sms"), "Messages", on(Cmd::Messages(id.clone())));
        add(d.has("ping"), "Ping", on(Cmd::Ping(id)));
        if any { column![head, buttons.wrap().vertical_spacing(6)].spacing(8).into() } else { head.into() }
    }

    /// The bar item's menu.
    pub(crate) fn view_kc_menu(&self) -> Element<'_, Message> {
        let head = text("KDE Connect").size(theme::SIZE + 2.0).color(theme::text());
        let list = container(self.pane_kdeconnect()).padding(12).width(Length::Fill).style(|_| container::Style {
            background: Some(theme::surface().into()),
            border: Border { color: theme::line(), width: 1.0, radius: 10.0.into() },
            ..Default::default()
        });
        self.popup(column![head, scrollable(list).height(Length::Shrink)].spacing(12).into(), 380.0, Message::CloseKcMenu)
    }
}
