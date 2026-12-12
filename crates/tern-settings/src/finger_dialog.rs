//! The dialog that adds (or removes) one of your fingerprints: pick a finger on a pair of
//! hands, confirm with your password if Tern asks, then touch the reader until the drawn
//! fingerprint fills in.

use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, path::arc::Elliptical};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Border, Color, Length, Point, Radians, Rectangle, Renderer, Theme, Vector, mouse};
use tern_common::account::finger_name;

use crate::enroll::Event;
use crate::ui::{self, El};
use crate::Message;
use crate::users::Msg;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Choose,
    /// Waiting on polkit (Tern's password prompt) and the reader.
    Asking,
    Scanning,
    Done,
    Failed(String),
    /// Removing: asking, then gone.
    ConfirmRemove,
    Removing,
}

#[derive(Debug, Clone)]
pub struct Dialog {
    pub finger: String,
    pub step: Step,
    stages: u32,
    passed: u32,
    swipe: bool,
    /// Why the last touch didn't count.
    hint: Option<String>,
    /// Bumped for each try, so a new try is a new reader session.
    pub run: u64,
}

fn m(msg: Msg) -> Message {
    Message::Users(msg)
}

/// fprintd's names, as the hands are drawn: the left from little finger to thumb, the right
/// from thumb to little finger.
const LEFT: [(&str, &str); 5] = [("left-little-finger", "Little"), ("left-ring-finger", "Ring"), ("left-middle-finger", "Middle"), ("left-index-finger", "Index"), ("left-thumb", "Thumb")];
const RIGHT: [(&str, &str); 5] = [("right-thumb", "Thumb"), ("right-index-finger", "Index"), ("right-middle-finger", "Middle"), ("right-ring-finger", "Ring"), ("right-little-finger", "Little")];

impl Dialog {
    pub fn add(finger: String) -> Dialog {
        Dialog { finger, step: Step::Choose, stages: 0, passed: 0, swipe: false, hint: None, run: 0 }
    }

    pub fn remove(finger: String) -> Dialog {
        Dialog { step: Step::ConfirmRemove, ..Dialog::add(finger) }
    }

    pub fn start(&mut self) {
        self.step = Step::Asking;
        self.passed = 0;
        self.hint = None;
        self.run += 1;
    }

    /// The reader is in use while this is true (the subscription runs).
    pub fn reading(&self) -> bool {
        matches!(self.step, Step::Asking | Step::Scanning)
    }

    pub fn event(&mut self, e: Event) {
        match e {
            Event::Asking => self.step = Step::Asking,
            Event::Ready { stages, swipe } => {
                self.stages = stages;
                self.swipe = swipe;
                self.step = Step::Scanning;
            }
            Event::Passed => {
                self.passed = (self.passed + 1).min(self.stages.max(1));
                self.hint = None;
            }
            Event::Retry(why) => self.hint = Some(why),
            Event::Done => {
                self.passed = self.stages;
                self.step = Step::Done;
            }
            Event::Failed(why) => self.step = Step::Failed(why),
        }
    }

    fn progress(&self) -> f32 {
        match self.step {
            Step::Done => 1.0,
            _ if self.stages == 0 => 0.0,
            _ => self.passed as f32 / self.stages as f32,
        }
    }

    pub fn view(&self, enrolled: &[String], reader: &str) -> El {
        let name = finger_name(&self.finger).to_lowercase();
        let (title, body, buttons): (String, El, Vec<El>) = match &self.step {
            Step::Choose => (
                "Add a fingerprint".into(),
                column![text("Which finger? Pick one you'll find easy to put on the reader.").color(ui::dim()), hands(&self.finger, enrolled)].spacing(16).into(),
                vec![ui::action("Cancel", Some(m(Msg::CloseFinger))), primary("Start", Some(m(Msg::StartAdd)))],
            ),
            Step::Asking => (
                format!("Adding your {name}"),
                self.art_with("Getting the reader ready…", Some("If Tern asks for your password, type it to go on.")),
                vec![ui::action("Cancel", Some(m(Msg::CloseFinger)))],
            ),
            Step::Scanning => {
                let verb = if self.swipe { "Swipe" } else { "Touch" };
                let lead = if self.passed == 0 { format!("{verb} the reader with your {name}") } else { format!("Lift, then {} again", verb.to_lowercase()) };
                let count = format!("{} of {} {}", self.passed, self.stages, if self.swipe { "swipes" } else { "touches" });
                (format!("Adding your {name}"), self.art_with(&lead, Some(&self.hint.clone().unwrap_or(count))), vec![ui::action("Cancel", Some(m(Msg::CloseFinger)))])
            }
            Step::Done => (
                "Fingerprint added".into(),
                self.art_with(&format!("Your {name} is ready to use"), Some("Use it on the lock screen and wherever you've turned fingerprints on below.")),
                vec![primary("Done", Some(m(Msg::CloseFinger)))],
            ),
            Step::Failed(why) => (
                "Fingerprint not added".into(),
                self.art_with(why, None),
                vec![ui::action("Close", Some(m(Msg::CloseFinger))), primary("Try again", Some(m(Msg::StartAdd)))],
            ),
            Step::ConfirmRemove => (
                format!("Remove your {name}?"),
                text("It won't unlock the screen or confirm anything any more. You can add it again later.").color(ui::dim()).into(),
                vec![ui::action("Cancel", Some(m(Msg::CloseFinger))), danger("Remove", Some(m(Msg::RemoveFinger)))],
            ),
            Step::Removing => (format!("Removing your {name}"), text("If Tern asks for your password, type it to go on.").color(ui::dim()).into(), vec![]),
        };
        let mut foot = row![text(reader.to_string()).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill)].spacing(8).align_y(Alignment::Center);
        for b in buttons {
            foot = foot.push(b);
        }
        container(column![text(title).size(20).color(ui::text_colour()), body, foot].spacing(18))
            .width(460)
            .padding(24)
            .style(|_| container::Style {
                background: Some(ui::sidebar().into()),
                border: Border { color: ui::line(), width: 1.0, radius: 14.0.into() },
                shadow: iced::Shadow { color: Color { a: 0.5, ..Color::BLACK }, offset: Vector::new(0.0, 10.0), blur_radius: 30.0 },
                ..Default::default()
            })
            .into()
    }

    /// The fingerprint drawing with a line (or two) under it.
    fn art_with(&self, lead: &str, sub: Option<&str>) -> El {
        let failed = matches!(self.step, Step::Failed(_));
        let art = canvas(Art { lit: self.progress(), waiting: self.step == Step::Asking, failed }).width(Length::Fill).height(150);
        let mut c = column![art, text(lead.to_string()).size(ui::SIZE + 2.0).color(if failed { ui::error() } else { ui::text_colour() })].spacing(10).align_x(Alignment::Center);
        if let Some(s) = sub {
            let warn = self.hint.as_deref() == Some(s);
            c = c.push(text(s.to_string()).color(if warn { ui::accent() } else { ui::dim() }).align_x(Alignment::Center));
        }
        c.width(Length::Fill).into()
    }
}

fn canvas(a: Art) -> iced::widget::Canvas<Art, Message> {
    iced::widget::canvas(a)
}

fn styled(name: &str, m: Option<Message>, colour: Color) -> El {
    // light mode's red is deep: white reads better on it
    let fg = if ui::mode().is_light() && colour == ui::error() { Color::WHITE } else { ui::on_accent() };
    button(text(name.to_string()).color(fg))
        .padding([7, 16])
        .on_press_maybe(m)
        .style(move |_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) { Color { a: 0.85, ..colour } } else { colour }.into()),
            text_color: fg,
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn primary(name: &str, m: Option<Message>) -> El {
    styled(name, m, ui::accent())
}

fn danger(name: &str, m: Option<Message>) -> El {
    styled(name, m, ui::error())
}

/// Two hands of finger buttons; added fingers are ticked and can't be picked.
fn hands(chosen: &str, enrolled: &[String]) -> El {
    let hand = |title: &str, fingers: [(&'static str, &'static str); 5]| -> El {
        let mut r = row![].spacing(6);
        for (id, label) in fingers {
            let added = enrolled.iter().any(|e| e == id);
            let on = id == chosen;
            r = r.push(
                button(column![text(label).size(ui::SIZE - 1.0).color(if on { ui::text_colour() } else { ui::dim() }), text(if added { "added" } else { "" }).size(ui::SIZE - 3.0).color(ui::dim())].align_x(Alignment::Center).spacing(2).width(Length::Fill))
                    .width(Length::Fill)
                    .padding([8, 4])
                    .on_press_maybe((!added).then(|| m(Msg::PickFinger(id.to_string()))))
                    .style(move |_, st| button::Style {
                        background: Some(
                            if on {
                                Color { a: 0.16, ..ui::accent() }
                            } else if added {
                                ui::panel()
                            } else if matches!(st, button::Status::Hovered) {
                                ui::surface2()
                            } else {
                                ui::surface()
                            }
                            .into(),
                        ),
                        border: Border { color: if on { ui::accent() } else { ui::line() }, width: 1.0, radius: 8.0.into() },
                        ..Default::default()
                    }),
            );
        }
        column![ui::section(title), r].spacing(6).width(Length::Fill).into()
    };
    column![hand("LEFT HAND", LEFT), Space::new().height(2), hand("RIGHT HAND", RIGHT)].spacing(8).into()
}

/// A drawn fingerprint: its ridges light up from the middle out as touches are taken.
struct Art {
    lit: f32,
    waiting: bool,
    failed: bool,
}

const RIDGES: usize = 8;

impl canvas::Program<Message> for Art {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let c = Point::new(bounds.width / 2.0, bounds.height / 2.0 + 4.0);
        let lit = (self.lit * RIDGES as f32).round() as usize;
        let accent = ui::accent();
        for i in 0..RIDGES {
            let r = 7.0 + i as f32 * 8.5;
            // each ridge leaves a gap that turns as it grows, like a whorl
            let start = 0.55 + i as f32 * 0.22;
            let sweep = if i == 0 { 4.4 } else { 5.3 - (i % 3) as f32 * 0.35 };
            let path = Path::new(|p| {
                p.ellipse(Elliptical { center: c, radii: Vector::new(r * 0.78, r), rotation: Radians(0.0), start_angle: Radians(start), end_angle: Radians(start + sweep) });
            });
            let colour = if self.failed {
                Color { a: 0.7, ..ui::error() }
            } else if i < lit {
                accent
            } else if self.waiting {
                Color { a: 0.5, ..ui::dim() }
            } else {
                ui::line()
            };
            f.stroke(&path, Stroke::default().with_color(colour).with_width(3.0).with_line_cap(canvas::LineCap::Round));
        }
        vec![f.into_geometry()]
    }
}

/// Show the dialog over the page.
pub fn over(page: El, dialog: El) -> El {
    let scrim = iced::widget::opaque(container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::background(Color { a: 0.6, ..Color::BLACK })));
    iced::widget::stack![page, scrim, iced::widget::center(iced::widget::opaque(dialog))].into()
}
