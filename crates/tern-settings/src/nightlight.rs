//! The Displays page's night light: on or off, from sunset to sunrise or at set times, and how
//! warm. Saved in UniBar's file (unibar.toml); tern-shell runs wlsunset to match.

use iced::widget::{column, row, text};

use crate::Message;
use crate::config::{Config, NightSchedule};
use crate::ui::{self, El};

#[derive(Debug, Clone)]
pub enum Msg {
    On(bool),
    Schedule(NightSchedule),
    From(String),
    To(String),
    /// The slider: saved on release.
    Warmth(f32),
    Save,
}

fn m(msg: Msg) -> Message {
    Message::Night(msg)
}

/// Change the settings. True when they should be saved now.
pub fn update(c: &mut Config, msg: Msg) -> bool {
    match msg {
        Msg::On(b) => c.night_light = b,
        Msg::Schedule(s) => c.night_light_schedule = s,
        Msg::From(t) => c.night_light_from = t,
        Msg::To(t) => c.night_light_to = t,
        Msg::Warmth(v) => {
            c.night_light_warmth = ((v / 100.0).round() * 100.0) as u32;
            return false;
        }
        Msg::Save => {}
    }
    true
}

/// Every quarter hour, for the time pickers.
fn times() -> Vec<String> {
    (0..24 * 4).map(|q| format!("{:02}:{:02}", q / 4, q % 4 * 15)).collect()
}

/// A saved time as the pickers show it ("7:00" as "07:00"); one between quarter hours is added
/// to the list so it still shows.
fn shown(s: &str) -> String {
    Config::parse_hhmm(s).map_or_else(|| s.to_string(), |v| format!("{:02}:{:02}", v / 60, v % 60))
}

fn wlsunset_installed() -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("wlsunset").is_file()))
}

/// The Night light section: a heading and one card.
pub fn view(c: &Config) -> El {
    let mut card = column![ui::toggle_row("Night light", "Warmer colours in the evening, easier on the eyes and on sleep", c.night_light, |b| m(Msg::On(b)))];
    if !wlsunset_installed() {
        card = card.push(ui::divider()).push(
            row![
                column![
                    text("wlsunset isn't installed").color(ui::error()),
                    text("The night light needs it: sudo pacman -S wlsunset").font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()),
                ]
                .spacing(2)
            ]
            .padding([10, 0]),
        );
    }
    if c.night_light {
        let schedule = c.night_light_schedule;
        let sun = schedule == NightSchedule::Sun;
        let place = tern_common::weather::Settings::load().place;
        let hint = match (schedule, &place) {
            (NightSchedule::Manual, _) => "Warmer now, until you turn it off".to_string(),
            (NightSchedule::Sun, Some(p)) => format!("On at sunset, off at sunrise in {}", p.name),
            (NightSchedule::Sun, None) => "On at sunset, off at sunrise where you are".to_string(),
            (NightSchedule::Times, _) => "On and off at the times you choose".to_string(),
        };
        card = card.push(ui::divider()).push(ui::choice(
            "Schedule",
            &hint,
            vec![
                ("Manual", schedule == NightSchedule::Manual, m(Msg::Schedule(NightSchedule::Manual))),
                ("Sunset–sunrise", sun, m(Msg::Schedule(NightSchedule::Sun))),
                ("Set times", schedule == NightSchedule::Times, m(Msg::Schedule(NightSchedule::Times))),
            ],
        ));
        if sun && place.is_none() {
            card = card.push(ui::divider()).push(ui::row_with(
                "Your location",
                &format!("Not set, so it comes on at {} and goes off at {}", shown(&c.night_light_from), shown(&c.night_light_to)),
                ui::action("Set location", Some(Message::Page(crate::Page::TimeWeather))),
            ));
        }
        if schedule == NightSchedule::Times {
            let pick = |now: &str, f: fn(String) -> Msg| {
                let mut options = times();
                let now = shown(now);
                if !options.contains(&now) {
                    options.push(now.clone());
                    options.sort();
                }
                ui::pick(options, Some(now), move |t| m(f(t)), 110.0, ui::mono())
            };
            card = card
                .push(ui::divider())
                .push(ui::row_with("Comes on", "Fades in over 20 minutes", pick(&c.night_light_from, Msg::From)))
                .push(ui::divider())
                .push(ui::row_with("Goes off", "Back to normal colours", pick(&c.night_light_to, Msg::To)));
        }
        card = card.push(ui::divider()).push(ui::slider_hint_row(
            "Colour temperature",
            "Lower is warmer. Daylight is 6500 K",
            c.night_light_warmth,
            2500.0..=5500.0,
            " K",
            |v| m(Msg::Warmth(v)),
            m(Msg::Save),
        ));
    }
    column![ui::section("NIGHT LIGHT"), ui::card(card)].spacing(12).into()
}
