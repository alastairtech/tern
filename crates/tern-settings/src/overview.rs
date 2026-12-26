//! The Overview page: how the Super+Tab window overview behaves. Its settings live in UniBar's
//! file (unibar.toml), so this page edits the UniBar page's copy of it, and tern-shell picks the
//! change up on its own.

use iced::widget::{button, column, container, mouse_area, row, svg, text};
use iced::{Alignment, Border, Color, Length, Task};

use crate::Message;
use crate::config::{Config, HotCorner, OverviewColour, OverviewMonitors, OverviewPickKey, PanelBackground, PanelCard, PanelSetting, SwitcherStyle, SysGraphs};
use crate::ui::{self, El};

/// The side panel list's own state: the card being dragged, and the one whose settings (its
/// cog) are open, with the GPUs and network interfaces found when it opened.
#[derive(Default)]
pub struct State {
    drag: Option<PanelCard>,
    open: Option<PanelCard>,
    gpus: Vec<crate::hw::Gpu>,
    nets: Vec<String>,
    /// Why the file dialog for the panel's picture didn't open.
    picture_error: Option<String>,
}

/// A choice in a list: what's saved, and what's shown.
#[derive(Debug, Clone, PartialEq)]
struct Opt {
    value: String,
    label: String,
}

impl std::fmt::Display for Opt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The System card's graphs: history or bars.
    PanelGraphs(SysGraphs),
    /// Super by itself: off, one tap or a double tap opens the overview.
    SuperTap(SuperTap),
    Sticky(bool),
    /// The hold slider moved; saved on release.
    Hold(f32),
    CycleSwitches(bool),
    SuperQ(bool),
    TypeToSearch(bool),
    /// The key that switches to the selected window.
    PickKey(OverviewPickKey),
    Wallpaper(bool),
    Monitors(OverviewMonitors),
    HotCorner(HotCorner),
    /// The panel opacity slider moved; saved on release.
    PanelOpacity(f32),
    /// What the side panel is drawn on, and its own colour as typed.
    PanelBackground(PanelBackground),
    PanelHex(String),
    /// Ask for the panel's picture, and the answer.
    ChoosePanelPicture,
    ChosePanelPicture(Result<Option<std::path::PathBuf>, String>),
    /// The fade slider moved; saved on release.
    PanelFade(f32),
    /// The window card shading slider moved; saved on release.
    CardOpacity(f32),
    /// The other windows' cards: accent or custom, and the custom colour as typed.
    CardColour(OverviewColour),
    CardHex(String),
    /// The selected window's card: accent or custom, the colour as typed, and its shading
    /// (saved on release).
    SelectColour(OverviewColour),
    SelectHex(String),
    SelectOpacity(f32),
    /// Leave the workspace number off the cards when a monitor has one workspace.
    HideLoneWs(bool),
    /// Super+Tab as the grid or a carousel.
    Style(SwitcherStyle),
    /// The overview opens in that style too.
    StyleOverview(bool),
    PanelWidth(u32),
    /// Shrink the side panel to fit instead of scrolling.
    PanelFit(bool),
    /// The animation slider moved; saved on release.
    Anim(f32),
    /// The side panel's cards: shown or hidden, and dragged into order.
    CardShow(PanelCard, bool),
    CardDragStart(PanelCard),
    CardDragOver(usize),
    CardDragEnd,
    /// A card's cog: open or close its settings.
    CardSettings(PanelCard),
    /// The System card's GPU and network interface ("" for the usual one, "none" for none).
    PanelGpu(String),
    PanelNet(String),
    /// The Now playing card's spectrum behind it.
    PanelSpectrum(bool),
    /// An item on the Settings card shown or hidden.
    PanelSettingShow(PanelSetting, bool),
    Save,
    Reset,
}

/// What tapping Super by itself does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SuperTap {
    Off,
    Once,
    Twice,
}

impl SuperTap {
    fn of(c: &Config) -> SuperTap {
        match (c.overview_on_super, c.overview_super_double) {
            (false, _) => SuperTap::Off,
            (true, false) => SuperTap::Once,
            (true, true) => SuperTap::Twice,
        }
    }
}

fn m(msg: Msg) -> Message {
    Message::Overview(msg)
}

/// Write binds.kdl again, adding or taking out the Super tap (after the settings are saved).
pub fn rebind() -> Result<(), String> {
    crate::niri::commit(&[(crate::keys::kdl_path(), crate::keys::binds_kdl(&crate::keys::Overrides::load()))])
}

/// Ask for the side panel's picture, starting beside the one in use.
pub fn choose_panel_picture(c: &Config) -> Task<Message> {
    let start = std::path::Path::new(&c.switcher_panel_picture).parent().map(|p| p.to_path_buf());
    Task::perform(crate::portal::pick_image_titled("Choose the side panel's background", start), |r| m(Msg::ChosePanelPicture(r)))
}

/// Apply a change; true when the settings should be saved now.
pub fn update(c: &mut Config, st: &mut State, msg: Msg) -> bool {
    let drag = &mut st.drag;
    match msg {
        Msg::CardSettings(card) => {
            st.open = if st.open == Some(card) { None } else { Some(card) };
            if st.open == Some(PanelCard::System) {
                st.gpus = crate::hw::gpus();
                st.nets = crate::hw::interfaces();
            }
            return false;
        }
        Msg::PanelGpu(v) => c.panel_gpu = v,
        Msg::PanelNet(v) => c.panel_net = v,
        Msg::PanelGraphs(g) => c.panel_graphs = g,
        Msg::PanelSpectrum(b) => c.panel_spectrum = b,
        Msg::PanelSettingShow(item, show) => {
            c.panel_settings_hidden.retain(|h| *h != item);
            if !show {
                c.panel_settings_hidden.push(item);
            }
        }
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
        Msg::SuperTap(t) => {
            c.overview_on_super = t != SuperTap::Off;
            if t != SuperTap::Off {
                c.overview_super_double = t == SuperTap::Twice;
            }
        }
        Msg::Sticky(b) => c.switcher_sticky = b,
        Msg::Hold(v) => {
            c.switcher_hold_ms = ((v / 100.0).round() * 100.0) as u32;
            return false;
        }
        Msg::CycleSwitches(b) => c.switcher_cycle_switches = b,
        Msg::SuperQ(b) => c.switcher_super_q = b,
        Msg::TypeToSearch(b) => c.overview_type_to_search = b,
        Msg::PickKey(k) => c.overview_pick_key = k,
        Msg::Wallpaper(b) => c.switcher_wallpaper = b,
        Msg::Monitors(v) => c.overview_monitors = v,
        Msg::HotCorner(v) => c.hot_corner = v,
        Msg::PanelWidth(w) => c.switcher_panel_width = w,
        Msg::PanelFit(b) => c.switcher_panel_fit = b,
        Msg::Anim(v) => {
            c.switcher_anim_ms = (v / 20.0).round() as u32 * 20;
            return false;
        }
        Msg::PanelOpacity(v) => {
            c.switcher_panel_opacity = v.round().clamp(0.0, 100.0) as u32;
            return false;
        }
        Msg::PanelBackground(b) => c.switcher_panel_background = b,
        Msg::PanelHex(t) => c.switcher_panel_colour = t.trim().to_string(),
        // opens the dialog, in main.rs
        Msg::ChoosePanelPicture => return false,
        Msg::ChosePanelPicture(r) => {
            st.picture_error = None;
            match r {
                Ok(Some(p)) => {
                    c.switcher_panel_picture = p.to_string_lossy().into_owned();
                    c.switcher_panel_background = PanelBackground::Picture;
                }
                Ok(None) => return false,
                Err(e) => {
                    st.picture_error = Some(e);
                    return false;
                }
            }
        }
        Msg::PanelFade(v) => {
            c.switcher_panel_fade = v.round().clamp(0.0, 100.0) as u32;
            return false;
        }
        Msg::CardOpacity(v) => {
            c.switcher_card_opacity = v.round().clamp(0.0, 100.0) as u32;
            return false;
        }
        Msg::CardColour(v) => c.switcher_card_colour = v,
        Msg::CardHex(t) => c.switcher_card_custom = t.trim().to_string(),
        Msg::SelectColour(v) => c.switcher_select_colour = v,
        Msg::SelectHex(t) => c.switcher_select_custom = t.trim().to_string(),
        Msg::HideLoneWs(b) => c.switcher_hide_lone_ws = b,
        Msg::SelectOpacity(v) => {
            c.switcher_select_opacity = v.round().clamp(0.0, 100.0) as u32;
            return false;
        }
        Msg::Style(v) => c.switcher_style = v,
        Msg::StyleOverview(b) => c.overview_uses_style = b,
        Msg::Save => {}
        Msg::Reset => {
            let d = Config::default();
            c.switcher_sticky = d.switcher_sticky;
            c.switcher_hold_ms = d.switcher_hold_ms;
            c.switcher_cycle_switches = d.switcher_cycle_switches;
            c.overview_on_super = d.overview_on_super;
            c.overview_super_double = d.overview_super_double;
            c.switcher_super_q = d.switcher_super_q;
            c.overview_type_to_search = d.overview_type_to_search;
            c.overview_pick_key = d.overview_pick_key;
            c.switcher_wallpaper = d.switcher_wallpaper;
            c.switcher_panel_opacity = d.switcher_panel_opacity;
            c.switcher_panel_background = d.switcher_panel_background;
            c.switcher_panel_colour = d.switcher_panel_colour;
            c.switcher_panel_picture = d.switcher_panel_picture;
            c.switcher_panel_fade = d.switcher_panel_fade;
            c.switcher_card_opacity = d.switcher_card_opacity;
            c.switcher_card_colour = d.switcher_card_colour;
            c.switcher_card_custom = d.switcher_card_custom;
            c.switcher_select_colour = d.switcher_select_colour;
            c.switcher_select_custom = d.switcher_select_custom;
            c.switcher_select_opacity = d.switcher_select_opacity;
            c.switcher_hide_lone_ws = d.switcher_hide_lone_ws;
            c.switcher_style = d.switcher_style;
            c.overview_uses_style = d.overview_uses_style;
            c.switcher_panel_width = d.switcher_panel_width;
            c.switcher_panel_fit = d.switcher_panel_fit;
            c.switcher_anim_ms = d.switcher_anim_ms;
            c.panel_cards = d.panel_cards;
            c.panel_settings_hidden = d.panel_settings_hidden;
            c.panel_gpu = d.panel_gpu;
            c.panel_net = d.panel_net;
            c.panel_graphs = d.panel_graphs;
            c.panel_spectrum = d.panel_spectrum;
        }
    }
    true
}

/// The side panel's cards, dragged into order, each shown or hidden.
fn cards(c: &Config, st: &State) -> El {
    let drag = st.drag;
    let mut rows = column![text("Drag to reorder. Hidden cards are left out of the panel.").size(ui::SIZE - 2.0).color(ui::dim())]
        .padding(iced::Padding { top: 10.0, bottom: 6.0, ..Default::default() });
    for (i, it) in c.cards().into_iter().enumerate() {
        let card = it.card;
        let held = drag == Some(card);
        let on = it.show;
        let pill = button(text(if on { "Shown" } else { "Hidden" }).size(ui::SIZE - 1.0).color(if on { ui::text_colour() } else { ui::dim() }))
            .padding([3, 10])
            .on_press(m(Msg::CardShow(card, !on)))
            .style(move |_, st| button::Style {
                background: Some(
                    if on {
                        Color { a: 0.14, ..ui::accent() }
                    } else if matches!(st, button::Status::Hovered) {
                        ui::surface2()
                    } else {
                        ui::panel()
                    }
                    .into(),
                ),
                border: Border { color: if on { Color { a: 0.6, ..ui::accent() } } else { ui::line() }, width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
        let mut line = row![
            text("≡").size(ui::SIZE + 4.0).color(if held { ui::accent() } else { ui::dim() }).width(18),
            column![text(card.name()).color(if on { ui::text_colour() } else { ui::dim() }), text(card.about()).size(ui::SIZE - 2.0).color(ui::dim())].spacing(2).width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([8, 8]);
        if matches!(card, PanelCard::System | PanelCard::NowPlaying | PanelCard::Settings) {
            let open = st.open == Some(card);
            let cog = svg(svg::Handle::from_memory(crate::icons::of(c.icons).settings))
                .width(16)
                .height(16)
                .style(move |_, s| svg::Style { color: Some(if open || matches!(s, svg::Status::Hovered) { ui::text_colour() } else { ui::dim() }) });
            line = line.push(
                button(cog)
                    .padding(6)
                    .on_press(m(Msg::CardSettings(card)))
                    .style(move |_, s| button::Style {
                        background: (open || matches!(s, button::Status::Hovered)).then(|| ui::surface2().into()),
                        border: Border { color: if open { ui::line() } else { Color::TRANSPARENT }, width: 1.0, radius: 6.0.into() },
                        ..Default::default()
                    }),
            );
        }
        let line = line.push(pill);
        let line = container(line).width(Length::Fill).style(move |_| container::Style {
            background: held.then(|| ui::surface2().into()),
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
        if card == PanelCard::System && st.open == Some(card) {
            rows = rows.push(system_settings(c, st));
        }
        if card == PanelCard::Settings && st.open == Some(card) {
            let mut items = column![].spacing(2);
            for item in PanelSetting::ALL {
                items = items.push(ui::toggle_row(item.name(), item.about(), c.shows(item), move |b| m(Msg::PanelSettingShow(item, b))));
            }
            rows = rows.push(container(items).padding(iced::Padding { top: 0.0, right: 12.0, bottom: 4.0, left: 34.0 }).width(Length::Fill));
        }
        if card == PanelCard::NowPlaying && st.open == Some(card) {
            rows = rows.push(
                container(ui::toggle_row(
                    "Spectrum behind it",
                    "A soft, see-through spectrum of what's playing, in your accent colour, moving behind the card",
                    c.panel_spectrum,
                    |b| m(Msg::PanelSpectrum(b)),
                ))
                .padding(iced::Padding { top: 0.0, right: 12.0, bottom: 4.0, left: 34.0 })
                .width(Length::Fill),
            );
        }
    }
    ui::card(rows)
}

/// Under the System card's row, when its cog is open: which GPU and network interface it shows.
fn system_settings(c: &Config, st: &State) -> El {
    let opt = |value: &str, label: String| Opt { value: value.to_string(), label };
    let list = |chosen: &str, auto: &str, found: Vec<Opt>| {
        let mut v = vec![opt("", auto.to_string())];
        v.extend(found);
        if !chosen.is_empty() && chosen != "none" && !v.iter().any(|o| o.value == chosen) {
            v.push(opt(chosen, format!("{chosen} (not found)")));
        }
        v.push(opt("none", "Don't show".into()));
        let sel = v.iter().find(|o| o.value == chosen).cloned();
        (v, sel)
    };
    let gpus = st.gpus.iter().map(|g| opt(&g.id, format!("{} ({})", g.name, g.id))).collect();
    let (gpu_opts, gpu_sel) = list(&c.panel_gpu, "Automatic: the one drawing the desktop", gpus);
    let nets = st.nets.iter().map(|n| opt(n, n.clone())).collect();
    let (net_opts, net_sel) = list(&c.panel_net, "Automatic: the one the internet is on", nets);
    let body = column![
        ui::choice(
            "Graphs",
            "History: the last five minutes as a line. Bars: how busy each is right now",
            [("History", SysGraphs::History), ("Bars", SysGraphs::Bars)].into_iter().map(|(n, g)| (n, c.panel_graphs == g, m(Msg::PanelGraphs(g)))).collect(),
        ),
        ui::divider(),
        ui::row_with(
            "GPU",
            "How busy it is. Intel cards report the time they're awake, which runs a little above their real use",
            ui::pick(gpu_opts, gpu_sel, |o: Opt| m(Msg::PanelGpu(o.value)), 300.0, ui::font()),
        ),
        ui::divider(),
        ui::row_with(
            "Network",
            "What comes in and goes out, together on one graph",
            ui::pick(net_opts, net_sel, |o: Opt| m(Msg::PanelNet(o.value)), 300.0, ui::font()),
        ),
    ];
    container(body)
        .padding(iced::Padding { top: 0.0, right: 12.0, bottom: 4.0, left: 34.0 })
        .width(Length::Fill)
        .into()
}

/// What the side panel is drawn on, with the colour or the picture under it.
fn panel_background(c: &Config, st: &State) -> El {
    let chosen = c.switcher_panel_background;
    let mut col = column![ui::choice(
        "Side panel background",
        "The theme's colour, one of your own, or a picture",
        [("Theme", PanelBackground::Theme), ("Colour", PanelBackground::Colour), ("Picture", PanelBackground::Picture)].into_iter().map(|(n, v)| (n, chosen == v, m(Msg::PanelBackground(v)))).collect(),
    )];
    match chosen {
        PanelBackground::Theme => {}
        PanelBackground::Colour => col = col.push(ui::hex_row("Panel colour", "Hex, like #1b2430", &c.switcher_panel_colour, |t| m(Msg::PanelHex(t)))),
        PanelBackground::Picture => {
            let p = std::path::Path::new(&c.switcher_panel_picture);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            let hint = match &name {
                None => "None chosen yet, so the panel keeps the theme's colour",
                Some(_) if !p.is_file() => "This file is gone, so the panel keeps the theme's colour",
                Some(_) => "Cropped to fill the panel",
            };
            col = col.push(ui::row_with(name.as_deref().unwrap_or("Panel picture"), hint, ui::action("Choose…", Some(m(Msg::ChoosePanelPicture)))));
            if let Some(e) = &st.picture_error {
                col = col.push(text(format!("Couldn't open the file dialog: {e}")).size(ui::SIZE - 1.0).color(ui::error()));
            }
        }
    }
    col.into()
}

/// Accent or Custom for a card colour, with the hex field under it when it's Custom.
fn colour_choice(title: &str, hint: &str, chosen: OverviewColour, hex: &str, pick: fn(OverviewColour) -> Msg, typed: fn(String) -> Msg) -> El {
    let mut col = column![ui::choice(
        title,
        hint,
        [("Accent", OverviewColour::Accent), ("Custom", OverviewColour::Custom)].into_iter().map(|(n, v)| (n, chosen == v, m(pick(v)))).collect(),
    )];
    if chosen == OverviewColour::Custom {
        col = col.push(ui::hex_row("Colour", "Hex, like #7fc8ff or #f80", hex, move |t| m(typed(t))));
    }
    col.into()
}

/// The window cards: the selected one's colour and shading, and the others'.
fn cards_look(c: &Config) -> El {
    ui::card(column![
        colour_choice(
            "Selected window",
            "The colour of the selected window's card and its outline",
            c.switcher_select_colour,
            &c.switcher_select_custom,
            Msg::SelectColour,
            Msg::SelectHex,
        ),
        ui::slider_row("Selected window shading", c.switcher_select_opacity, 0.0..=100.0, " %", |x| m(Msg::SelectOpacity(x)), m(Msg::Save)),
        text("How strongly the selected card is shaded behind its picture, name and title; its outline is always solid").size(ui::SIZE - 2.0).color(ui::dim()),
        ui::divider(),
        colour_choice("Other windows", "The colour of every other window's card", c.switcher_card_colour, &c.switcher_card_custom, Msg::CardColour, Msg::CardHex),
        ui::slider_row("Other windows shading", c.switcher_card_opacity, 0.0..=100.0, " %", |x| m(Msg::CardOpacity(x)), m(Msg::Save)),
        text("Higher reads better over a busy background; 0 leaves just the picture and its name. The window you came from is a little stronger")
            .size(ui::SIZE - 2.0)
            .color(ui::dim()),
        ui::divider(),
        ui::toggle_row(
            "Hide workspace number with one workspace",
            "Leave the number off each card on a monitor that has only one workspace",
            c.switcher_hide_lone_ws,
            |b| m(Msg::HideLoneWs(b)),
        ),
    ])
}

/// Super+Tab as the overview's grid or a 3D style, and whether the overview opens that way too.
fn style_choice(c: &Config) -> El {
    let style = ui::choice(
        "Super+Tab style",
        match c.switcher_style {
            SwitcherStyle::Grid => "Every window in a grid beside the side panel",
            SwitcherStyle::Carousel => "The windows round a ring in perspective, turning to bring the selected one to the front as you press Tab. The side panel stays",
            SwitcherStyle::Cards => "The windows as a deck of slanted cards filling the space: each Tab sends the front one to the back and the rest step forward. The side panel stays",
        },
        [("Grid", SwitcherStyle::Grid), ("Carousel", SwitcherStyle::Carousel), ("3D cards", SwitcherStyle::Cards)].into_iter().map(|(n, v)| (n, c.switcher_style == v, m(Msg::Style(v)))).collect(),
    );
    if c.switcher_style == SwitcherStyle::Grid {
        return style;
    }
    column![
        style,
        ui::divider(),
        ui::toggle_row(
            "Use this style for the overview too",
            "Opening the overview with a Super tap, the hot corner or a gesture shows this style as well. Off: those open the grid, where you can drag windows onto workspaces",
            c.overview_uses_style,
            |b| m(Msg::StyleOverview(b)),
        ),
    ]
    .into()
}

pub fn view(c: &Config, st: &State, status: &Option<Result<String, String>>) -> El {
    let supported = crate::niri::release_binds();
    let tap_now = SuperTap::of(c);
    let tap_hint = if !supported {
        "Needs a newer niri than this one (release bindings). Until then the Super+Tab settings below decide; this turns on by itself once niri can do it"
    } else {
        match tap_now {
            SuperTap::Off => "Off: Super by itself does nothing, and Super+Tab opens the overview",
            SuperTap::Once => "Press and let go of Super by itself to open the overview; it stays open until you pick a window. Super+Tab is then a plain switcher",
            SuperTap::Twice => "Tap Super twice quickly to open the overview, so a single tap does nothing; it stays open until you pick a window. Super+Tab is then a plain switcher",
        }
    };
    let tap = ui::card(ui::choice(
        "Tap Super for the overview",
        tap_hint,
        [("Once", SuperTap::Once), ("Twice", SuperTap::Twice), ("Off", SuperTap::Off)].into_iter().map(|(n, v)| (n, tap_now == v, m(Msg::SuperTap(v)))).collect(),
    ));
    let tap_active = supported && c.overview_on_super;
    let corner = ui::card(ui::choice(
        "Hot corner",
        match c.hot_corner {
            HotCorner::Off => "Off: open the overview with the keyboard only",
            _ => "Push the pointer into this corner of any monitor to open the overview. Not over a fullscreen window, so games and videos don't open it",
        },
        [("Top left", HotCorner::TopLeft), ("Top right", HotCorner::TopRight), ("Bottom left", HotCorner::BottomLeft), ("Bottom right", HotCorner::BottomRight), ("Off", HotCorner::Off)]
            .into_iter()
            .map(|(n, v)| (n, c.hot_corner == v, m(Msg::HotCorner(v))))
            .collect(),
    ));
    let monitors = ui::card(ui::choice(
        "With more than one monitor",
        match c.overview_monitors {
            OverviewMonitors::All => "Every window, every monitor's workspaces and the side panel, on the monitor you're using",
            OverviewMonitors::Each => "Each monitor shows the windows and workspaces on it; the side panel stays on the one you're using",
            OverviewMonitors::Active => "Only the monitor you're using, with just its windows and workspaces; the others stay as they are",
        },
        [("All on one", OverviewMonitors::All), ("Each on its own", OverviewMonitors::Each), ("Active only", OverviewMonitors::Active)]
            .into_iter()
            .map(|(n, v)| (n, c.overview_monitors == v, m(Msg::Monitors(v))))
            .collect(),
    ));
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
        ui::toggle_row(
            "Shrink the side panel to fit",
            "When its cards are taller than the screen, draw them smaller so they all show without scrolling (down to 60%)",
            c.switcher_panel_fit,
            |b| m(Msg::PanelFit(b)),
        ),
        ui::divider(),
        panel_background(c, st),
        ui::divider(),
        ui::slider_row("Side panel opacity", c.switcher_panel_opacity, 0.0..=100.0, " %", |x| m(Msg::PanelOpacity(x)), m(Msg::Save)),
        text("The panel with notifications, what's playing and quick settings. Lower lets what's behind it show through its colour or picture; its cards stay solid")
            .size(ui::SIZE - 2.0)
            .color(ui::dim()),
        ui::divider(),
        ui::slider_row("Fade from the left", c.switcher_panel_fade, 0.0..=100.0, " %", |x| m(Msg::PanelFade(x)), m(Msg::Save)),
        text("The side panel's background starts clear at its left edge and fades in over this much of its width. 0 turns it off")
            .size(ui::SIZE - 2.0)
            .color(ui::dim()),
        ui::divider(),
        ui::slider_row("Open and close animation", c.switcher_anim_ms, 0.0..=600.0, " ms", |x| m(Msg::Anim(x)), m(Msg::Save)),
        text("Windows zoom from where they are on the screen into the grid, and back to their place when it closes; the side panel slides in from the right. 0 turns it off")
            .size(ui::SIZE - 2.0)
            .color(ui::dim()),
    ]);
    let closing = ui::card(column![ui::toggle_row(
        "Super+Q closes the selected window",
        "With the overview open, Super+Q closes the window you've selected in it instead of the one behind it; elsewhere it closes the focused window as usual. Every window also has an X to click",
        c.switcher_super_q,
        |b| m(Msg::SuperQ(b)),
    )]);
    let pick = ui::card(ui::choice(
        "Switch with",
        match c.overview_pick_key {
            OverviewPickKey::Enter => "Enter switches to the window selected with the arrows or Tab",
            OverviewPickKey::Space => "The space bar switches to the window selected with the arrows or Tab",
            OverviewPickKey::Both => "Enter or the space bar switches to the window selected with the arrows or Tab",
        },
        [("Enter", OverviewPickKey::Enter), ("Space", OverviewPickKey::Space), ("Both", OverviewPickKey::Both)]
            .into_iter()
            .map(|(n, v)| (n, c.overview_pick_key == v, m(Msg::PickKey(v))))
            .collect(),
    ));
    let typing = ui::card(column![ui::toggle_row(
        "Type to search",
        "Start typing with the overview open and it closes, opening the UniBar search with what you typed",
        c.overview_type_to_search,
        |b| m(Msg::TypeToSearch(b)),
    )]);
    let mut card = column![style_choice(c), ui::divider(), ui::toggle_row(
        "Stay open",
        "A quick press of Super+Tab leaves the overview open: pick a window with a click, or the arrows and Enter or Space (as set below), or close it with Esc (Super+Esc too, while you hold Super)",
        c.switcher_sticky,
        |b| m(Msg::Sticky(b)),
    )];
    if tap_active {
        let mut col = column![
            ui::section("SUPER"),
            tap,
            ui::section("SUPER+TAB"),
            ui::card(style_choice(c)),
            text("Super+Tab: a plain switcher. Hold Super, press Tab to move through windows, and let go to switch.").size(ui::SIZE - 1.0).color(ui::dim()),
            ui::section("MOUSE"),
            corner,
            ui::section("BACKGROUND"),
            look,
            ui::section("WINDOW CARDS"),
            cards_look(c),
            ui::section("MONITORS"),
            monitors,
            ui::section("SIDE PANEL"),
            cards(c, st),
            ui::section("PICKING A WINDOW"),
            pick,
            ui::section("SEARCH"),
            typing,
            ui::section("CLOSING WINDOWS"),
            closing,
        ]
        .spacing(12);
        if let Some(Err(e)) = status {
            col = col.push(text(e.clone()).color(ui::error()));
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
            .push(text(hold_hint).size(ui::SIZE - 2.0).color(ui::dim()))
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
        text(mode).size(ui::SIZE - 1.0).color(ui::dim()),
        ui::section("MOUSE"),
        corner,
        ui::section("BACKGROUND"),
        look,
        ui::section("WINDOW CARDS"),
        cards_look(c),
        ui::section("MONITORS"),
        monitors,
        ui::section("SIDE PANEL"),
        cards(c, st),
        ui::section("PICKING A WINDOW"),
        pick,
        ui::section("SEARCH"),
        typing,
        ui::section("CLOSING WINDOWS"),
        closing,
    ]
    .spacing(12);
    if let Some(Err(e)) = status {
        col = col.push(text(e.clone()).color(ui::error()));
    }
    col.push(footer()).into()
}

fn footer() -> El {
    iced::widget::row![
            text(format!("Saved in {} with UniBar's settings", crate::config::path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()).width(iced::Length::Fill),
            ui::action("Reset", Some(m(Msg::Reset))),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .padding([8, 0])
        .into()
}
