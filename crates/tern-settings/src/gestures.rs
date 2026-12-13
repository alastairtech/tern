//! The Touchscreen gestures page: what a finger swiping in from each edge of the screen does,
//! and three or four fingers swiping or tapping together. Saved in gestures.toml, and written to
//! touch.kdl as niri binds (tern_common::gestures).

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Length};
use tern_common::gestures::{self, Action, Choice, Gesture};

use crate::Message;
use crate::ui::{self, El};

#[derive(Debug, Clone)]
pub enum Msg {
    Does(&'static str, Action),
    /// A command, as it's typed (saved on Enter).
    Value(&'static str, String),
    Save,
    Reset,
}

fn m(msg: Msg) -> Message {
    Message::Gestures(msg)
}

pub struct Gestures {
    settings: gestures::Settings,
    touchscreen: bool,
    /// Whether the session's niri has the gestures (Tern's patched niri, running).
    niri: bool,
    status: Option<Result<String, String>>,
}

impl Gestures {
    pub fn new() -> Gestures {
        Gestures { settings: gestures::Settings::load(), touchscreen: tern_common::osk::has_touchscreen(), niri: gestures::niri_has_gestures(), status: None }
    }

    /// For the page's drawing: what each edge and three-finger swipe does.
    pub fn summary(&self) -> Vec<(&'static str, String)> {
        gestures::EDGES.iter().chain(gestures::THREE.iter().take(4)).map(|g| (g.key, self.settings.get(g.key).does.name().to_string())).collect()
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Does(key, does) => {
                let mut c = self.settings.get(key);
                c.does = does;
                self.settings.set(key, c);
            }
            Msg::Value(key, value) => {
                let mut c = self.settings.get(key);
                c.value = value;
                self.settings.set(key, c);
                return;
            }
            Msg::Save => {}
            Msg::Reset => self.settings = gestures::Settings::default(),
        }
        self.save();
    }

    fn save(&mut self) {
        self.status = Some(match self.settings.save() {
            Ok(()) => gestures::write_touch().map(|()| if self.niri { "Saved".into() } else { "Saved: it applies once the niri “tern niri” builds is running".into() }),
            Err(e) => Err(format!("Couldn't save {}: {e}", gestures::path().display())),
        });
    }

    fn line(&self, g: &'static Gesture) -> El {
        let c: Choice = self.settings.get(g.key);
        let key = g.key;
        let mut r = row![
            text(g.name).color(ui::text_colour()).width(150),
            ui::pick(Action::ALL.to_vec(), Some(c.does), move |a| m(Msg::Does(key, a)), 200.0, ui::font()),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([8, 0]);
        if c.does == Action::Command {
            r = r.push(
                text_input("a command", &c.value)
                    .on_input(move |t| m(Msg::Value(key, t)))
                    .on_submit(m(Msg::Save))
                    .font(ui::mono())
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(ui::input_style(false)),
            );
        }
        r.into()
    }

    fn card(&self, list: &'static [Gesture]) -> El {
        let mut c = column![];
        for (i, g) in list.iter().enumerate() {
            if i > 0 {
                c = c.push(ui::divider());
            }
            c = c.push(self.line(g));
        }
        ui::card(c)
    }

    pub fn view(&self) -> El {
        let note = |s: &str| text(s.to_string()).size(ui::SIZE - 1.0).color(ui::dim());
        let mut body = column![].spacing(12);
        if !self.touchscreen {
            body = body.push(note("No touchscreen found. These apply when one is connected."));
        }
        if !self.niri {
            body = body.push(text("These need the niri “tern niri” builds, running: build it, then log in again.").size(ui::SIZE - 1.0).color(ui::error()));
        }
        body = body
            .push(ui::section("SWIPE IN FROM AN EDGE"))
            .push(note("One finger, starting at the screen's edge. A touch at an edge with a swipe set waits a moment to see whether it's the swipe, so apps get a tap there a little late."))
            .push(self.card(&gestures::EDGES))
            .push(ui::section("THREE FINGERS"))
            .push(note("Windows follow your fingers: swiping left brings in the column on the right. With anything set for three fingers, apps don't see three fingers at all."))
            .push(self.card(&gestures::THREE))
            .push(ui::section("FOUR FINGERS"))
            .push(self.card(&gestures::FOUR));
        match &self.status {
            Some(Ok(s)) => body = body.push(note(s)),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        body.push(
            row![
                text(format!("Saved in {}, applied through {}", gestures::path().display(), gestures::touch_kdl_path().display()))
                    .font(ui::mono())
                    .size(ui::SIZE - 2.0)
                    .color(ui::dim())
                    .width(Length::Fill),
                ui::action("Reset to defaults", Some(m(Msg::Reset))),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([8, 0]),
        )
        .into()
    }
}
