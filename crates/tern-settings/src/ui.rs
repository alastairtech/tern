//! Tern's look (the same colours as UniBar) and the rows the pages are made of.

use iced::widget::{Space, button, column, container, pick_list, row, slider, text, text_input, toggler};
use iced::{Alignment, Border, Color, Element, Font, Length};

use crate::Message;

const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub const PANEL: Color = rgb(0x0d1117);
pub const SIDEBAR: Color = rgb(0x111720);
pub const SURFACE: Color = rgb(0x1b222c);
pub const SURFACE2: Color = rgb(0x232c38);
pub const LINE: Color = rgb(0x2e3947);
pub const TEXT: Color = rgb(0xc9d2de);
pub const DIM: Color = rgb(0x6f7d8f);
pub const ERROR: Color = rgb(0xe86868);
pub const SIZE: f32 = 13.0;

static ACCENT_RGB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xf0a64a);
static FONTS: std::sync::RwLock<(Font, Font)> = std::sync::RwLock::new((Font::DEFAULT, Font::MONOSPACE));

pub fn accent() -> Color {
    let v = ACCENT_RGB.load(std::sync::atomic::Ordering::Relaxed);
    rgb(v)
}
pub fn font() -> Font {
    FONTS.read().unwrap().0
}
pub fn mono() -> Font {
    FONTS.read().unwrap().1
}
/// Take the accent colour and fonts from UniBar's settings.
pub fn apply(cfg: &crate::config::Config) {
    ACCENT_RGB.store(cfg.accent_rgb(), std::sync::atomic::Ordering::Relaxed);
    *FONTS.write().unwrap() = (crate::fonts::font(&cfg.font, Font::DEFAULT), crate::fonts::font(&cfg.mono_font, Font::MONOSPACE));
}

pub fn colour(hex: &str, fallback: u32) -> Color {
    rgb(tern_common::parse_hex(hex).unwrap_or(fallback))
}

pub type El = Element<'static, Message>;

/// A small grey heading above a card.
pub fn section(title: &str) -> El {
    text(title.to_string()).font(mono()).size(SIZE - 2.0).color(DIM).into()
}

pub fn card(content: impl Into<El>) -> El {
    container(content.into())
        .padding([4, 16])
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(SURFACE.into()), border: Border { color: LINE, width: 1.0, radius: 10.0.into() }, ..Default::default() })
        .into()
}

pub fn divider() -> El {
    container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(LINE)).into()
}

fn label(title: &str, hint: &str) -> El {
    let mut c = column![text(title.to_string()).color(TEXT)].spacing(2).width(Length::Fill);
    if !hint.is_empty() {
        c = c.push(text(hint.to_string()).size(SIZE - 2.0).color(DIM));
    }
    c.into()
}

/// A labelled row with a control on the right.
pub fn row_with(title: &str, hint: &str, control: impl Into<El>) -> El {
    row![label(title, hint), control.into()].spacing(14).align_y(Alignment::Center).padding([10, 0]).into()
}

pub fn toggle_row(title: &str, hint: &str, on: bool, f: impl Fn(bool) -> Message + 'static) -> El {
    row_with(
        title,
        hint,
        toggler(on).on_toggle(f).size(20.0).style(|_, st| {
            let on = matches!(st, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
            toggler::Style {
                background: if on { accent() } else { LINE }.into(),
                background_border_width: 0.0,
                background_border_color: Color::TRANSPARENT,
                foreground: if on { PANEL } else { DIM }.into(),
                foreground_border_width: 0.0,
                foreground_border_color: Color::TRANSPARENT,
                text_color: None,
                border_radius: None,
                padding_ratio: 0.1,
            }
        }),
    )
}

/// A slider that reports moves with `f` and the final value with `done` (to save once).
pub fn slider_row(
    title: &str,
    value: u32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
    f: impl Fn(f32) -> Message + 'static,
    done: Message,
) -> El {
    row![
        text(title.to_string()).color(TEXT).width(Length::FillPortion(2)),
        slider(range, value as f32, f).step(1.0_f32).on_release(done).width(Length::FillPortion(3)).style(|_, _| slider::Style {
            rail: slider::Rail { backgrounds: (accent().into(), LINE.into()), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
            handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: accent().into(), border_width: 2.0, border_color: SURFACE },
        }),
        text(format!("{value}{unit}")).font(mono()).color(DIM).width(64).align_x(iced::alignment::Horizontal::Right),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .padding([12, 0])
    .into()
}

/// A tinted button: the chosen one of a set, or a plain one.
pub fn chip(name: impl Into<String>, chosen: bool, m: Message) -> El {
    button(text(name.into()).color(if chosen { TEXT } else { DIM }))
        .padding([6, 14])
        .on_press(m)
        .style(move |_, st| button::Style {
            background: Some(
                if chosen {
                    Color { a: 0.14, ..accent() }
                } else if matches!(st, button::Status::Hovered) {
                    SURFACE2
                } else {
                    PANEL
                }
                .into(),
            ),
            border: Border { color: if chosen { Color { a: 0.6, ..accent() } } else { LINE }, width: 1.0, radius: 6.0.into() },
            ..Default::default()
        })
        .into()
}

/// One of several, as a row of buttons. A few short ones sit to the right of the title; more
/// go underneath it and wrap onto further lines when the window is narrow, so none are cut off.
pub fn choice(title: &str, hint: &str, options: Vec<(&str, bool, Message)>) -> El {
    let chars: usize = options.iter().map(|(n, _, _)| n.chars().count()).sum();
    let roomy = options.len() <= 3 && chars <= 24;
    let buttons = row(options.into_iter().map(|(n, c, m)| chip(n, c, m))).spacing(4);
    if roomy {
        return row_with(title, hint, buttons);
    }
    column![label(title, hint), buttons.wrap().vertical_spacing(4)].spacing(8).padding([10, 0]).into()
}

/// A plain outlined action button.
pub fn action(name: impl Into<String>, m: Option<Message>) -> El {
    button(text(name.into()).color(TEXT))
        .padding([7, 14])
        .on_press_maybe(m)
        .style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) { SURFACE2 } else { PANEL }.into()),
            text_color: TEXT,
            border: Border { color: LINE, width: 1.0, radius: 8.0.into() },
            ..Default::default()
        })
        .into()
}

pub fn input_style(bad: bool) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, st| text_input::Style {
        background: PANEL.into(),
        border: Border {
            color: if bad {
                ERROR
            } else if matches!(st, text_input::Status::Focused { .. }) {
                accent()
            } else {
                LINE
            },
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: DIM,
        placeholder: DIM,
        value: TEXT,
        selection: Color { a: 0.4, ..accent() },
    }
}

/// A hex colour field with a swatch of the colour.
pub fn hex_row(title: &str, hint: &str, value: &str, f: impl Fn(String) -> Message + 'static) -> El {
    let ok = tern_common::parse_hex(value).is_some();
    let col = colour(value, 0);
    let swatch = container(Space::new()).width(26).height(26).style(move |_| container::Style {
        background: ok.then(|| col.into()),
        border: Border { color: LINE, width: 1.0, radius: 6.0.into() },
        ..Default::default()
    });
    row_with(
        title,
        if ok { hint } else { "Not a colour yet: use #rrggbb or #rgb" },
        row![
            swatch,
            text_input("#0d1117", value).on_input(f).font(mono()).size(SIZE + 1.0).width(96).padding([6, 8]).style(input_style(!ok)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
}

pub fn pick<T: ToString + PartialEq + Clone + 'static>(options: Vec<T>, selected: Option<T>, f: impl Fn(T) -> Message + 'static, width: f32, font: Font) -> El {
    pick_list(options, selected, f)
        .font(font)
        .width(width)
        .padding([6, 10])
        .placeholder("Choose…")
        .style(|_, st| pick_list::Style {
            text_color: TEXT,
            placeholder_color: DIM,
            handle_color: DIM,
            background: PANEL.into(),
            border: Border {
                color: if matches!(st, pick_list::Status::Opened { .. } | pick_list::Status::Hovered) { accent() } else { LINE },
                width: 1.0,
                radius: 6.0.into(),
            },
        })
        .menu_style(|_| iced::overlay::menu::Style {
            background: SURFACE.into(),
            border: Border { color: LINE, width: 1.0, radius: 6.0.into() },
            text_color: TEXT,
            selected_text_color: PANEL,
            selected_background: accent().into(),
            shadow: Default::default(),
        })
        .into()
}
