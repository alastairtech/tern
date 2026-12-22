//! The Time & Weather page: the system timezone, your location (found with Open-Meteo's place
//! search) and how the weather is shown. Location and weather settings are saved in
//! `~/.config/tern/weather.toml`; the timezone is the system's, set with `timedatectl`.

use iced::widget::{button, column, row, text, text_input};
use iced::{Alignment, Border, Length, Task};
use tern_common::weather::{self, Place, Settings, TempUnit, WindUnit};

use crate::Message;
use crate::ui::{self, El};

#[derive(Debug, Clone)]
pub enum Msg {
    Query(String),
    Search,
    Found(Result<Vec<Place>, String>),
    Pick(Place),
    ClearPlace,
    Enabled(bool),
    Temp(TempUnit),
    Wind(WindUnit),
    Refresh(u32),
    Notify(bool),
    Preview(Result<weather::Weather, String>),
    PickZone(String),
    SetZone(String),
}

fn m(msg: Msg) -> Message {
    Message::TimeWeather(msg)
}

pub struct TimeWeather {
    cfg: Settings,
    query: String,
    searching: bool,
    results: Option<Result<Vec<Place>, String>>,
    preview: Option<Result<weather::Weather, String>>,
    zones: Vec<String>,
    /// The timezone picked in the list (to set).
    zone: Option<String>,
    current_zone: Option<String>,
    status: Option<Result<String, String>>,
}

/// The system timezone, from /etc/localtime (cheap enough to check every few seconds).
fn current_zone() -> Option<String> {
    let link = std::fs::read_link("/etc/localtime").ok()?;
    let s = link.to_string_lossy();
    s.split_once("zoneinfo/").map(|(_, z)| z.to_string()).or_else(weather::system_timezone)
}

fn preview(cfg: &Settings) -> Task<Message> {
    if cfg.place.is_none() {
        return Task::none();
    }
    let cfg = cfg.clone();
    Task::perform(async move { tokio::task::spawn_blocking(move || weather::fetch(&cfg)).await.unwrap_or_else(|e| Err(e.to_string())) }, |r| m(Msg::Preview(r)))
}

impl TimeWeather {
    pub fn zone(&self) -> &str {
        self.current_zone.as_deref().unwrap_or("")
    }

    pub fn new() -> (TimeWeather, Task<Message>) {
        let cfg = Settings::load();
        let task = preview(&cfg);
        let current_zone = current_zone();
        (
            TimeWeather { cfg, query: String::new(), searching: false, results: None, preview: None, zones: weather::timezones(), zone: current_zone.clone(), current_zone, status: None },
            task,
        )
    }

    /// The timezone may have been changed in the terminal.
    pub fn tick(&mut self) {
        let z = current_zone();
        if z != self.current_zone {
            self.current_zone = z.clone();
            self.zone = z;
            self.status = Some(Ok("Timezone changed".into()));
        }
    }

    fn save(&mut self) -> Task<Message> {
        match self.cfg.save() {
            Ok(()) => {
                self.status = None;
                preview(&self.cfg)
            }
            Err(e) => {
                self.status = Some(Err(format!("Couldn't save {}: {e}", weather::path().display())));
                Task::none()
            }
        }
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Query(q) => self.query = q,
            Msg::Search => {
                let q = self.query.trim().to_string();
                if q.len() < 2 {
                    return Task::none();
                }
                self.searching = true;
                return Task::perform(async move { tokio::task::spawn_blocking(move || weather::search(&q)).await.unwrap_or_else(|e| Err(e.to_string())) }, |r| m(Msg::Found(r)));
            }
            Msg::Found(r) => {
                self.searching = false;
                self.results = Some(r);
            }
            Msg::Pick(p) => {
                self.cfg.place = Some(p);
                self.results = None;
                self.query.clear();
                self.preview = None;
                return self.save();
            }
            Msg::ClearPlace => {
                self.cfg.place = None;
                self.preview = None;
                return self.save();
            }
            Msg::Enabled(b) => {
                self.cfg.enabled = b;
                return self.save();
            }
            Msg::Temp(t) => {
                self.cfg.temperature = t;
                return self.save();
            }
            Msg::Wind(w) => {
                self.cfg.wind = w;
                return self.save();
            }
            Msg::Refresh(n) => {
                self.cfg.refresh_min = n;
                return self.save();
            }
            Msg::Notify(b) => {
                self.cfg.notify = b;
                return self.save();
            }
            Msg::Preview(r) => self.preview = Some(r),
            Msg::PickZone(z) => self.zone = Some(z),
            Msg::SetZone(z) => self.status = Some(set_zone(&z)),
        }
        Task::none()
    }

    pub fn view(&self) -> El {
        let c = &self.cfg;
        let mut body = column![].spacing(12);

        // Timezone
        let mut tz = column![ui::row_with(
            "Timezone",
            &format!("Now {}", self.current_zone.as_deref().unwrap_or("unknown")),
            ui::pick(self.zones.clone(), self.zone.clone(), |z| m(Msg::PickZone(z)), 260.0, ui::font()),
        )];
        let picked = self.zone.clone().filter(|z| Some(z) != self.current_zone.as_ref());
        if let Some(z) = &picked {
            tz = tz.push(
                row![
                    text(format!("Change the system timezone to {z}? A terminal asks for your password.")).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                    ui::action("Set timezone", Some(m(Msg::SetZone(z.clone())))),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .padding(iced::Padding { bottom: 10.0, ..Default::default() }),
            );
        }
        if let Some(p) = &c.place {
            if !p.timezone.is_empty() && Some(&p.timezone) != self.current_zone.as_ref() && picked.as_ref() != Some(&p.timezone) {
                tz = tz.push(ui::divider()).push(ui::row_with(
                    &format!("{} is in {}", p.name, p.timezone),
                    "Your location is in another timezone",
                    ui::action("Use it", Some(m(Msg::SetZone(p.timezone.clone())))),
                ));
            }
        }
        body = body.push(ui::section("TIMEZONE")).push(ui::card(tz));

        // Location
        let mut loc = column![];
        match &c.place {
            Some(p) => {
                loc = loc.push(ui::row_with(&p.label(), &format!("{:.3}, {:.3}", p.latitude, p.longitude), ui::action("Clear", Some(m(Msg::ClearPlace)))));
            }
            None => loc = loc.push(ui::row_with("No location yet", "Search for your town or city for the weather", text(""))),
        }
        let input = text_input("Search for a place…", &self.query)
            .on_input(|q| m(Msg::Query(q)))
            .on_submit(m(Msg::Search))
            .padding([7, 10])
            .style(ui::input_style(false));
        loc = loc.push(ui::divider()).push(
            row![input, ui::action(if self.searching { "Searching…" } else { "Search" }, (!self.searching).then(|| m(Msg::Search)))]
                .spacing(8)
                .align_y(Alignment::Center)
                .padding([10, 0]),
        );
        match &self.results {
            Some(Ok(list)) if list.is_empty() => loc = loc.push(text("No places found").size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Ok(list)) => {
                let mut l = column![].spacing(2).padding(iced::Padding { bottom: 10.0, ..Default::default() });
                for p in list {
                    let tz = p.timezone.clone();
                    l = l.push(
                        button(
                            row![text(p.label()).color(ui::text_colour()).width(Length::Fill), text(tz).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())]
                                .spacing(10)
                                .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([7, 10])
                        .on_press(m(Msg::Pick(p.clone())))
                        .style(|_, st| button::Style {
                            background: matches!(st, button::Status::Hovered).then(|| ui::surface2().into()),
                            border: Border { radius: 6.0.into(), ..Default::default() },
                            ..Default::default()
                        }),
                    );
                }
                loc = loc.push(l);
            }
            Some(Err(e)) => loc = loc.push(text(format!("Couldn't search: {e}")).size(ui::SIZE - 1.0).color(ui::error())),
            None => {}
        }
        body = body.push(ui::section("LOCATION")).push(ui::card(loc));

        // Weather
        let mut w = column![ui::toggle_row("Show the weather", "In the overview's side panel, the calendar, and the bar if you add it there", c.enabled, |b| m(Msg::Enabled(b)))];
        w = w
            .push(ui::divider())
            .push(ui::choice(
                "Temperature",
                "",
                vec![("°C", c.temperature == TempUnit::Celsius, m(Msg::Temp(TempUnit::Celsius))), ("°F", c.temperature == TempUnit::Fahrenheit, m(Msg::Temp(TempUnit::Fahrenheit)))],
            ))
            .push(ui::divider())
            .push(ui::choice("Wind speed", "", WindUnit::ALL.iter().map(|u| (u.label(), c.wind == *u, m(Msg::Wind(*u)))).collect()))
            .push(ui::divider())
            .push(ui::choice(
                "Update every",
                "",
                [("15 min", 15), ("30 min", 30), ("1 hour", 60), ("3 hours", 180)].into_iter().map(|(n, v)| (n, c.refresh_min == v, m(Msg::Refresh(v)))).collect(),
            ))
            .push(ui::divider())
            .push(ui::toggle_row("Notify when the weather updates", "A notification with the weather now and today's forecast, each time it updates", c.notify, |b| m(Msg::Notify(b))));
        let now: String = match (&c.place, &self.preview) {
            (None, _) => "Choose a location to see the weather".into(),
            (Some(_), None) => "Getting the weather…".into(),
            (Some(p), Some(Ok(x))) => format!(
                "{} now: {} {:.0}{} {}, feels like {:.0}°, wind {:.0} {}",
                p.name,
                weather::symbol(x.code, x.is_day),
                x.temperature,
                c.temp_symbol(),
                weather::describe(x.code).to_lowercase(),
                x.feels_like,
                x.wind,
                c.wind.label()
            ),
            (Some(_), Some(Err(e))) => format!("Couldn't get the weather: {e}"),
        };
        w = w.push(ui::divider()).push(text(now).color(if matches!(self.preview, Some(Err(_))) { ui::error() } else { ui::text_colour() }).size(ui::SIZE).width(Length::Fill)).push(iced::widget::Space::new().height(10));
        body = body.push(ui::section("WEATHER")).push(ui::card(w));

        match &self.status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        body.push(text("Weather data by Open-Meteo.com (CC BY 4.0). Searching sends the name you type to Open-Meteo; the weather sends your location's coordinates.").size(ui::SIZE - 2.0).color(ui::dim()))
            .push(text(format!("Saved in {}", weather::path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()))
            .into()
    }
}

/// Set the system timezone in a terminal: timedatectl asks for your password there (polkit's
/// text agent), as the Tern session has no graphical one.
fn set_zone(zone: &str) -> Result<String, String> {
    if !zone.chars().all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c)) {
        return Err("That isn't a timezone name".into());
    }
    let script = format!("echo 'Setting the timezone to {zone}:'; timedatectl set-timezone {zone} && echo 'Done.' || echo 'It did not work.'; printf 'Press Enter to close. '; read x");
    let term = tern_common::home().join(".local/bin/tern-terminal");
    let term = if term.exists() { term.display().to_string() } else { "alacritty".into() };
    std::process::Command::new(term).args(["-e", "sh", "-c", &script]).spawn().map_err(|e| format!("Couldn't open a terminal: {e}"))?;
    Ok("A terminal is asking for your password to change the timezone".into())
}
