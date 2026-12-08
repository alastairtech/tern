//! The Overview page: how the Super+Tab window overview behaves. Its settings live in UniBar's
//! file (unibar.toml), so this page edits the UniBar page's copy of it, and tern-shell picks the
//! change up on its own.

use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Alignment, Border, Color, Length};

use crate::Message;
use crate::config::{Config, PanelCard};
use crate::ui::{self, El};

#[derive(Debug, Clone)]
pub enum Msg {
    SuperTap(bool),
    Sticky(bool),
    /// The hold slider moved; saved on release.
    Hold(f32),
    CycleSwitches(bool),
    SuperQ(bool),
    TypeToSearch(bool),
    Wallpaper(bool),
    /// The panel opacity slider moved; saved on release.
    PanelOpacity(f32),
    /// The window card shading slider moved; saved on release.
    CardOpacity(f32),
    PanelWidth(u32),
    /// The animation slider moved; saved on release.
    Anim(f32),
    /// The side panel's cards: shown or hidden, and dragged into order.
    CardShow(PanelCard, bool),
    CardDragStart(PanelCard),
    CardDragOver(usize),
    CardDragEnd,
    Save,
    Reset,
}

fn m(msg: Msg) -> Message {
    Message::Overview(msg)
}

/// Write binds.kdl again, adding or taking out the Super tap (after the settings are saved).
pub fn rebind() -> Result<(), String> {
    crate::niri::commit(&[(crate::keys::kdl_path(), crate::keys::binds_kdl(&crate::keys::Overrides::load()))])
}

/// Apply a change; true when the settings should be saved now.
pub fn update(c: &mut Config, drag: &mut Option<PanelCard>, msg: Msg) -> bool {
    match msg {
        Msg::CardShow(card, b) => {
            let mut v = c.cards();
            v.iter_mut().filter(|x| x.card == card).for_each(|x| x.show = b);
            c.panel_cards = v;
        }
        Msg::CardDragStart(card) => {
            *drag = Some(card);
            return false;
        }
        Msg::CardDragOver(i) => {
            let Some(card) = *drag else { return false };
            let mut v = c.cards();
            let Some(from) = v.iter().position(|x| x.card == card) else { return false };
            if from == i {
                return false;
            }
            let it = v.remove(from);
            v.insert(i.min(v.len()), it);
            c.panel_cards = v;
        }
        Msg::CardDragEnd => {
            *drag = None;
            return false;
        }
        Msg::SuperTap(b) => c.overview_on_super = b,
        Msg::Sticky(b) => c.switcher_sticky = b,
        Msg::Hold(v) => {
            c.switcher_hold_ms = ((v / 100.0).round() * 100.0) as u32;
            return false;
        }
        Msg::CycleSwitches(b) => c.switcher_cycle_switches = b,
        Msg::SuperQ(b) => c.switcher_super_q = b,
        Msg::TypeToSearch(b) => c.overview_type_to_search = b,
        Msg::Wallpaper(b) => c.switcher_wallpaper = b,
        Msg::PanelWidth(w) => c.switcher_panel_width = w,
        Msg::Anim(v) => {
            c.switcher_anim_ms = (v / 20.0).round() as u32 * 20;
            return false;
        }
        Msg::PanelOpacity(v) => {
            c.switcher_panel_opacity = v.round().clamp(0.0, 100.0) as u32;
            return false;
        }
        Msg::CardOpacity(v) => {
            c.switcher_card_opacity = v.round().clamp(0.0, 100.0) as u32;
            return false;
        }
        Msg::Save => {}
        Msg::Reset => {
            let d = Config::default();
            c.switcher_sticky = d.switcher_sticky;
            c.switcher_hold_ms = d.switcher_hold_ms;
            c.switcher_cycle_switches = d.switcher_cycle_switches;
            c.overview_on_super = d.overview_on_super;
            c.switcher_super_q = d.switcher_super_q;
            c.overview_type_to_search = d.overview_type_to_search;
            c.switcher_wallpaper = d.switcher_wallpaper;
            c.switcher_panel_opacity = d.switcher_panel_opacity;
            c.switcher_card_opacity = d.switcher_card_opacity;
            c.switcher_panel_width = d.switcher_panel_width;
            c.switcher_anim_ms = d.switcher_anim_ms;
            c.panel_cards = d.panel_cards;
        }
    }
    true
}

/// The side panel's cards, dragged into order, each shown or hidden.
fn cards(c: &Config, drag: Option<PanelCard>) -> El {
    let mut rows = column![text("Drag to reorder. Hidden cards are left out of the panel.").size(ui::SIZE - 2.0).color(ui::DIM)]
        .padding(iced::Padding { top: 10.0, bottom: 6.0, ..Default::default() });
    for (i, it) in c.cards().into_iter().enumerate() {
        let card = it.card;
        let held = drag == Some(card);
        let on = it.show;
        let pill = button(text(if on { "Shown" } else { "Hidden" }).size(ui::SIZE - 1.0).color(if on { ui::TEXT } else { ui::DIM }))
            .padding([3, 10])
            .on_press(m(Msg::CardShow(card, !on)))
            .style(move |_, st| button::Style {
                background: Some(
                    if on {
                        Color { a: 0.14, ..ui::accent() }
                    } else if matches!(st, button::Status::Hovered) {
                        ui::SURFACE2
                    } else {
                        ui::PANEL
                    }
                    .into(),
                ),
                border: Border { color: if on { Color { a: 0.6, ..ui::accent() } } else { ui::LINE }, width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
        let line = row![
            text("≡").size(ui::SIZE + 4.0).color(if held { ui::accent() } else { ui::DIM }).width(18),
            column![text(card.name()).color(if on { ui::TEXT } else { ui::DIM }), text(card.about()).size(ui::SIZE - 2.0).color(ui::DIM)].spacing(2).width(Length::Fill),
            pill,
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([8, 8]);
        let line = container(line).width(Length::Fill).style(move |_| container::Style {
            background: held.then(|| ui::SURFACE2.into()),
            border: Border { color: if held { ui::accent() } else { Color::TRANSPARENT }, width: 1.0, radius: 8.0.into() },
            ..Default::default()
        });
        rows = rows.push(
            mouse_area(line)
                .on_press(m(Msg::CardDragStart(card)))
                .on_enter(m(Msg::CardDragOver(i)))
                .on_release(m(Msg::CardDragEnd))
                .interaction(if drag.is_some() { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Grab }),
        );
    }
    ui::card(rows)
}

pub fn view(c: &Config, drag: Option<PanelCard>, status: &Option<Result<String, String>>) -> El {
    let supported = crate::niri::release_binds();
    let tap_hint = if supported {
        "Press and let go of Super by itself to open the overview; it stays open until you pick a window. Super+Tab is then a plain switcher"
    } else {
        "Needs a newer niri than this one (release bindings). Until then the Super+Tab settings below decide; this turns on by itself once niri can do it"
    };
    let tap = ui::card(ui::toggle_row("Tap Super for the overview", tap_hint, c.overview_on_super, |b| m(Msg::SuperTap(b))));
    let tap_active = supported && c.overview_on_super;
    let look = ui::card(column![
        ui::toggle_row(
            "Wallpaper behind the overview",
            "Show your desktop wallpaper (as the Wallpaper page sets it) instead of the dimmed windows you have open",
            c.switcher_wallpaper,
            |b| m(Msg::Wallpaper(b)),
        ),
        ui::divider(),
        ui::choice(
            "Side panel width",
            "Its share of the screen; the windows get the rest",
            [("20%", 20), ("25%", 25), ("30%", 30), ("35%", 35), ("40%", 40), ("45%", 45), ("50%", 50)].into_iter().map(|(n, w)| (n, c.switcher_panel_width == w, m(Msg::PanelWidth(w)))).collect(),
        ),
        ui::divider(),
        ui::slider_row("Side panel opacity", c.switcher_panel_opacity, 0.0..=100.0, " %", |x| m(Msg::PanelOpacity(x)), m(Msg::Save)),
        text("The panel with notifications, what's playing and quick settings. Lower lets the background show through; its cards stay solid")
            .size(ui::SIZE - 2.0)
            .color(ui::DIM),
        ui::divider(),
        ui::slider_row("Window card shading", c.switcher_card_opacity, 0.0..=100.0, " %", |x| m(Msg::CardOpacity(x)), m(Msg::Save)),
        text("How strongly each window's card is shaded in your accent colour, behind its name and title. Higher reads better over a busy background; the selected card is a little stronger")
            .size(ui::SIZE - 2.0)
            .color(ui::DIM),
        ui::divider(),
        ui::slider_row("Open and close animation", c.switcher_anim_ms, 0.0..=600.0, " ms", |x| m(Msg::Anim(x)), m(Msg::Save)),
        text("Windows zoom from where they are on the screen into the grid, and back to their place when it closes; the side panel slides in from the right. 0 turns it off")
            .size(ui::SIZE - 2.0)
            .color(ui::DIM),
    ]);
    let closing = ui::card(column![ui::toggle_row(
        "Super+Q closes the selected window",
        "With the overview open, Super+Q closes the window you've selected in it instead of the one behind it; elsewhere it closes the focused window as usual. Every window also has an X to click",
        c.switcher_super_q,
        |b| m(Msg::SuperQ(b)),
    )]);
    let typing = ui::card(column![ui::toggle_row(
        "Type to search",
        "Start typing with the overview open and it closes, opening the UniBar search with what you typed",
        c.overview_type_to_search,
        |b| m(Msg::TypeToSearch(b)),
    )]);
    let mut card = column![ui::toggle_row(
        "Stay open",
        "A quick press of Super+Tab leaves the overview open: pick a window with a click, the arrows or Enter, or close it with Esc",
        c.switcher_sticky,
        |b| m(Msg::Sticky(b)),
    )];
    if tap_active {
        let mut col = column![
            ui::section("SUPER"),
            tap,
            text("Super+Tab: a plain switcher. Hold Super, press Tab to move through windows, and let go to switch.").size(ui::SIZE - 1.0).color(ui::DIM),
            ui::section("BACKGROUND"),
            look,
            ui::section("SIDE PANEL"),
            cards(c, drag),
            ui::section("SEARCH"),
            typing,
            ui::section("CLOSING WINDOWS"),
            closing,
        ]
        .spacing(12);
        if let Some(Err(e)) = status {
            col = col.push(text(e.clone()).color(ui::ERROR));
        }
        return col.push(footer()).into();
    }
    if c.switcher_sticky {
        let hold_hint = if c.switcher_hold_ms == 0 {
            "Off: holding the keys keeps the overview open like a quick press".to_string()
        } else {
            format!("Hold Super+Tab for {:.1} s or more, and letting go of Super switches to the selected window", c.switcher_hold_ms as f64 / 1000.0)
        };
        card = card
            .push(ui::divider())
            .push(ui::slider_row("Hold to switch", c.switcher_hold_ms, 0.0..=5000.0, " ms", |x| m(Msg::Hold(x)), m(Msg::Save)))
            .push(text(hold_hint).size(ui::SIZE - 2.0).color(ui::DIM))
            .push(ui::divider())
            .push(ui::toggle_row(
                "Switch after cycling",
                "Press Tab again while holding Super to move through windows, and letting go of Super switches to the selected one",
                c.switcher_cycle_switches,
                |b| m(Msg::CycleSwitches(b)),
            ));
    }
    let mode = if !c.switcher_sticky {
        "Now: the overview closes as soon as you let go of Super, switching to the selected window."
    } else {
        "Now: a quick press stays open; holding or cycling switches when you let go of Super."
    };
    let mut col = column![
        ui::section("SUPER"),
        tap,
        ui::section("SUPER+TAB"),
        ui::card(card),
        text(mode).size(ui::SIZE - 1.0).color(ui::DIM),
        ui::section("BACKGROUND"),
        look,
        ui::section("SIDE PANEL"),
        cards(c, drag),
        ui::section("SEARCH"),
        typing,
        ui::section("CLOSING WINDOWS"),
        closing,
    ]
    .spacing(12);
    if let Some(Err(e)) = status {
        col = col.push(text(e.clone()).color(ui::ERROR));
    }
    col.push(footer()).into()
}

fn footer() -> El {
    iced::widget::row![
            text(format!("Saved in {} with UniBar's settings", crate::config::path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::DIM).width(iced::Length::Fill),
            ui::action("Reset", Some(m(Msg::Reset))),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .padding([8, 0])
        .into()
}
