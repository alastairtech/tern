//! The Notifications page: where toasts pop up, how long they stay, do not disturb, which apps
//! may pop up, Tern's own toasts (Wi-Fi, Bluetooth, power) and the volume and brightness level.
//! Saved in UniBar's file (unibar.toml); tern-shell picks changes up within a second.

use iced::widget::{column, row, text};
use iced::{Alignment, Length};

use crate::Message;
use crate::config::{Config, NotifyPosition, OsdPosition};
use crate::ui::{self, El};

#[derive(Debug, Clone)]
pub enum Msg {
    Position(NotifyPosition),
    /// Sliders: saved on release.
    Seconds(f32),
    Max(f32),
    Save,
    Dnd(bool),
    History(bool),
    Mute(String, bool),
    Wifi(bool),
    Bluetooth(bool),
    Drives(bool),
    Power(bool),
    Osd(bool),
    OsdPosition(OsdPosition),
    Test,
    Reset,
}

fn m(msg: Msg) -> Message {
    Message::Notifications(msg)
}

/// Apps that have sent notifications (tern-shell notes them).
fn known_apps() -> Vec<String> {
    let mut apps: Vec<String> = std::fs::read_to_string(tern_common::config_dir().join("notify-apps"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    apps.sort_by_key(|a| a.to_lowercase());
    apps.dedup();
    apps
}

/// Apply a change; true when the settings should be saved now.
pub fn update(c: &mut Config, msg: Msg) -> bool {
    match msg {
        Msg::Position(p) => c.notify_position = p,
        Msg::Seconds(v) => {
            c.notify_seconds = v.round().clamp(2.0, 30.0) as u32;
            return false;
        }
        Msg::Max(v) => {
            c.notify_max = v.round().clamp(1.0, 8.0) as u32;
            return false;
        }
        Msg::Save => {}
        Msg::Dnd(b) => c.notify_dnd = b,
        Msg::History(b) => c.notify_history = b,
        Msg::Mute(app, muted) => {
            c.notify_muted_apps.retain(|a| !a.eq_ignore_ascii_case(&app));
            if muted {
                c.notify_muted_apps.push(app);
            }
        }
        Msg::Wifi(b) => c.notify_wifi = b,
        Msg::Bluetooth(b) => c.notify_bluetooth = b,
        Msg::Drives(b) => c.notify_drives = b,
        Msg::Power(b) => c.notify_power = b,
        Msg::Osd(b) => c.osd = b,
        Msg::OsdPosition(p) => c.osd_position = p,
        Msg::Test => {
            let _ = std::process::Command::new("notify-send")
                .args(["-a", "Tern Settings", "-i", "preferences-system-notifications", "This is a notification", "Notifications look like this. Click it, or let it go by itself."])
                .spawn();
            return false;
        }
        Msg::Reset => {
            let d = Config::default();
            c.notify_position = d.notify_position;
            c.notify_seconds = d.notify_seconds;
            c.notify_max = d.notify_max;
            c.notify_dnd = d.notify_dnd;
            c.notify_history = d.notify_history;
            c.notify_muted_apps = d.notify_muted_apps;
            c.notify_wifi = d.notify_wifi;
            c.notify_bluetooth = d.notify_bluetooth;
            c.notify_drives = d.notify_drives;
            c.notify_power = d.notify_power;
            c.osd = d.osd;
            c.osd_position = d.osd_position;
        }
    }
    true
}

pub fn view(c: &Config) -> El {
    let toasts = ui::card(column![
        ui::toggle_row("Do not disturb", "Only urgent notifications (like a low battery) pop up; the rest wait in the overview's side panel", c.notify_dnd, |b| m(Msg::Dnd(b))),
        ui::divider(),
        ui::choice("Position", "", NotifyPosition::ALL.iter().map(|p| (p.name(), c.notify_position == *p, m(Msg::Position(*p)))).collect()),
        ui::divider(),
        ui::slider_row("Show for", c.notify_seconds, 2.0..=30.0, " s", |x| m(Msg::Seconds(x)), m(Msg::Save)),
        text("Unless the app asks for another time. Several stack up: pointing at them spreads them out and keeps them there.").size(ui::SIZE - 2.0).color(ui::dim()),
        ui::divider(),
        ui::slider_row("At most", c.notify_max, 1.0..=8.0, " at once", |x| m(Msg::Max(x)), m(Msg::Save)),
        ui::divider(),
        ui::toggle_row("Keep in the side panel", "The overview's side panel lists recent notifications", c.notify_history, |b| m(Msg::History(b))),
        ui::divider(),
        ui::row_with("", "", ui::action("Send a test notification", Some(m(Msg::Test)))),
    ]);

    let apps = known_apps();
    let apps_card: El = if apps.is_empty() {
        ui::card(text("Apps appear here once they send a notification.").color(ui::dim()))
    } else {
        let mut col = column![];
        for (i, app) in apps.iter().enumerate() {
            if i > 0 {
                col = col.push(ui::divider());
            }
            let on = !c.notify_muted_apps.iter().any(|a| a.eq_ignore_ascii_case(app));
            let a = app.clone();
            col = col.push(ui::toggle_row(app, if on { "Pops up" } else { "Only in the side panel" }, on, move |b| m(Msg::Mute(a.clone(), !b))));
        }
        ui::card(col)
    };

    let system = ui::card(column![
        ui::toggle_row("Wi-Fi", "Connected to a network, or disconnected", c.notify_wifi, |b| m(Msg::Wifi(b))),
        ui::divider(),
        ui::toggle_row("Bluetooth", "A device connected or disconnected (when Bluetooth is in the bar)", c.notify_bluetooth, |b| m(Msg::Bluetooth(b))),
        ui::divider(),
        ui::toggle_row("Drives", "A USB drive or SD card ready to use, or safe to unplug", c.notify_drives, |b| m(Msg::Drives(b))),
        ui::divider(),
        ui::toggle_row("Power", "Charger plugged in or out. The low battery warning always shows", c.notify_power, |b| m(Msg::Power(b))),
    ]);

    let osd = ui::card(column![
        ui::toggle_row("Show volume and brightness", "A level for a moment when either changes", c.osd, |b| m(Msg::Osd(b))),
        ui::divider(),
        ui::choice("Position", "", OsdPosition::ALL.iter().map(|p| (p.name(), c.osd_position == *p, m(Msg::OsdPosition(*p)))).collect()),
    ]);

    column![
        ui::section("NOTIFICATIONS"),
        toasts,
        ui::section("APPS"),
        apps_card,
        ui::section("FROM TERN"),
        system,
        ui::section("VOLUME AND BRIGHTNESS"),
        osd,
        row![
            text("Saved in UniBar's settings; tern-shell uses them straight away.").size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
            ui::action("Reset", Some(m(Msg::Reset))),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .into()
}
