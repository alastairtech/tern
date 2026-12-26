//! The UniBar page: the bar's settings (~/.config/tern/unibar.toml). UniBar notices the file
//! change and applies it straight away.

use iced::widget::{Space, button, column, container, mouse_area, row, svg, text, text_input};
use iced::{Alignment, Border, Color, Length};

use crate::config::{self, Accent, BarItem, BarMonitors, BarPosition, BarWidth, IconSet, Mode, SearchMonitors, SearchPosition, SearchStyle, WeekStart};
use crate::ui::{self, El};
use crate::{Message, icons};

const DEFAULT_FONT: &str = "Default";

#[derive(Debug, Clone)]
pub enum Msg {
    Automount(bool),
    BarHeight(f32),
    Mode(Mode),
    Accent(Accent),
    CustomAccent(String),
    Icons(IconSet),
    SearchBox(bool),
    SearchPosition(SearchPosition),
    SearchStyle(SearchStyle),
    SearchMonitors(SearchMonitors),
    BarPosition(BarPosition),
    BarWidth(BarWidth),
    Monitors(BarMonitors),
    MainMonitor(String),
    BarOpacity(f32),
    Font(String),
    MonoFont(String),
    ScaleWithBar(bool),
    TextSize(f32),
    IconSize(f32),
    SearchAnim(f32),
    ItemShow(BarItem, bool),
    ItemText(BarItem, bool),
    DragStart(BarItem),
    DragOver(usize),
    DragEnd,
    Clock24(bool),
    ShowDate(bool),
    WeekStart(WeekStart),
    WeekNumbers(bool),
    SearchFiles(bool),
    SearchSettings(bool),
    SearchCategories(bool),
    RunningLimit(f32),
    RunPrefix(String),
    Reset,
}

pub struct UniBar {
    pub cfg: config::Config,
    custom_hex: String,
    drag: Option<BarItem>,
    /// Installed (text, mono) font families.
    fonts: (Vec<String>, Vec<String>),
    /// The monitors that are on (connector, short name, area), for picking the main one.
    monitors: Vec<(String, String, f32)>,
}

fn m(msg: Msg) -> Message {
    Message::Bar(msg)
}

impl UniBar {
    pub fn new() -> UniBar {
        let cfg = config::Config::load();
        UniBar { custom_hex: cfg.custom_accent.clone(), cfg, drag: None, fonts: crate::fonts::installed(), monitors: crate::displays::monitors() }
    }

    /// Pick up edits made elsewhere (the file by hand), unless we are mid-drag.
    pub fn reload(&mut self) {
        if self.drag.is_none() {
            self.cfg = config::Config::load();
        }
    }

    pub fn update(&mut self, msg: Msg) {
        let c = &mut self.cfg;
        match msg {
            Msg::Automount(b) => c.drives_automount = b,
            Msg::DragStart(item) => {
                self.drag = Some(item);
                return;
            }
            Msg::DragOver(i) => {
                if let Some(item) = self.drag {
                    let mut v = c.items();
                    if let Some(from) = v.iter().position(|x| x.item == item) {
                        if from == i {
                            return;
                        }
                        let it = v.remove(from);
                        v.insert(i.min(v.len()), it);
                    }
                    c.bar_items = v;
                } else {
                    return;
                }
            }
            Msg::DragEnd => {
                self.drag = None;
                return;
            }
            Msg::BarHeight(v) => c.bar_height = v.round() as u32,
            Msg::Accent(a) => c.accent = a,
            // only a complete colour is applied and saved; the field keeps what was typed
            Msg::CustomAccent(t) => {
                self.custom_hex = t.clone();
                match config::parse_hex(&t) {
                    Some(rgb) => {
                        c.custom_accent = config::hex(rgb);
                        c.accent = Accent::Custom;
                    }
                    None => return,
                }
            }
            Msg::Icons(i) => c.icons = i,
            Msg::Mode(v) => {
                c.mode = v;
                crate::themes::tell_apps(v);
            }
            Msg::SearchBox(b) => c.search_box = b,
            Msg::SearchPosition(p) => c.search_position = p,
            Msg::SearchStyle(s) => c.search_style = s,
            Msg::SearchMonitors(v) => c.search_monitors = v,
            Msg::BarPosition(p) => c.bar_position = p,
            Msg::BarWidth(w) => c.bar_width = w,
            Msg::Monitors(v) => c.bar_monitors = v,
            Msg::MainMonitor(n) => c.main_monitor = n,
            Msg::BarOpacity(v) => c.bar_opacity = v.round() as u32,
            Msg::Font(f) => c.font = if f == DEFAULT_FONT { String::new() } else { f },
            Msg::MonoFont(f) => c.mono_font = if f == DEFAULT_FONT { String::new() } else { f },
            Msg::ScaleWithBar(b) => c.scale_with_bar = b,
            Msg::TextSize(v) => c.text_size = v.round() as u32,
            Msg::IconSize(v) => c.icon_size = v.round() as u32,
            Msg::SearchAnim(v) => c.search_anim_ms = (v / 20.0).round() as u32 * 20,
            Msg::ItemShow(item, b) => {
                let mut v = c.items();
                v.iter_mut().filter(|x| x.item == item).for_each(|x| x.show = b);
                c.bar_items = v;
            }
            Msg::ItemText(item, b) => {
                let mut v = c.items();
                v.iter_mut().filter(|x| x.item == item).for_each(|x| x.text = b);
                c.bar_items = v;
            }
            Msg::Clock24(b) => c.clock_24h = b,
            Msg::ShowDate(b) => c.show_date = b,
            Msg::WeekStart(w) => c.week_start = w,
            Msg::WeekNumbers(b) => c.week_numbers = b,
            Msg::SearchFiles(b) => c.search_files = b,
            Msg::SearchSettings(b) => c.search_settings = b,
            Msg::SearchCategories(b) => c.search_categories = b,
            Msg::RunningLimit(v) => c.running_limit = v.round() as u32,
            // keep the newest non-space character typed; an emptied field keeps the old one
            Msg::RunPrefix(t) => {
                if let Some(ch) = t.chars().rev().find(|c| !c.is_whitespace()) {
                    c.run_prefix = ch.to_string();
                }
            }
            Msg::Reset => {
                // the Overview and Notifications pages' settings share the file; their own Resets
                // handle them
                let d = config::Config::default();
                let old = std::mem::replace(c, d);
                *c = config::Config {
                    switcher_sticky: old.switcher_sticky,
                    switcher_hold_ms: old.switcher_hold_ms,
                    switcher_cycle_switches: old.switcher_cycle_switches,
                    overview_on_super: old.overview_on_super,
                    overview_super_double: old.overview_super_double,
                    switcher_super_q: old.switcher_super_q,
                    overview_type_to_search: old.overview_type_to_search,
                    overview_pick_key: old.overview_pick_key,
                    switcher_wallpaper: old.switcher_wallpaper,
                    switcher_panel_opacity: old.switcher_panel_opacity,
                    switcher_panel_background: old.switcher_panel_background,
                    switcher_panel_colour: old.switcher_panel_colour.clone(),
                    switcher_panel_picture: old.switcher_panel_picture.clone(),
                    switcher_panel_fade: old.switcher_panel_fade,
                    switcher_card_opacity: old.switcher_card_opacity,
                    switcher_card_colour: old.switcher_card_colour,
                    switcher_card_custom: old.switcher_card_custom.clone(),
                    switcher_select_colour: old.switcher_select_colour,
                    switcher_select_custom: old.switcher_select_custom.clone(),
                    switcher_select_opacity: old.switcher_select_opacity,
                    switcher_hide_lone_ws: old.switcher_hide_lone_ws,
                    switcher_style: old.switcher_style,
                    overview_uses_style: old.overview_uses_style,
                    switcher_panel_width: old.switcher_panel_width,
                    switcher_panel_fit: old.switcher_panel_fit,
                    switcher_anim_ms: old.switcher_anim_ms,
                    switcher_hidden_apps: old.switcher_hidden_apps.clone(),
                    panel_cards: old.panel_cards.clone(),
                    panel_settings_hidden: old.panel_settings_hidden.clone(),
                    panel_gpu: old.panel_gpu.clone(),
                    panel_net: old.panel_net.clone(),
                    panel_graphs: old.panel_graphs,
                    notify_position: old.notify_position,
                    notify_seconds: old.notify_seconds,
                    notify_max: old.notify_max,
                    notify_dnd: old.notify_dnd,
                    notify_history: old.notify_history,
                    notify_muted_apps: old.notify_muted_apps,
                    notify_wifi: old.notify_wifi,
                    notify_bluetooth: old.notify_bluetooth,
                    notify_drives: old.notify_drives,
                    notify_power: old.notify_power,
                    osd: old.osd,
                    osd_position: old.osd_position,
                    search_pins: old.search_pins,
                    volume_max: old.volume_max,
                    volume_step: old.volume_step,
                    volume_feedback: old.volume_feedback,
                    eq_on: old.eq_on,
                    eq_preset: old.eq_preset.clone(),
                    eq_gains: old.eq_gains.clone(),
                    cast_device: old.cast_device.clone(),
                    cast_name: old.cast_name.clone(),
                    cast_offset_ms: old.cast_offset_ms,
                    panel_spectrum: old.panel_spectrum,
                    visualizer_style: old.visualizer_style,
                    visualizer_info: old.visualizer_info,
                    weather_hourly: old.weather_hourly,
                    visualizer_cycle: old.visualizer_cycle,
                    visualizer_random: old.visualizer_random,
                    ..config::Config::default()
                };
                self.custom_hex = c.custom_accent.clone();
            }
        }
        ui::apply(&self.cfg);
        self.cfg.save();
    }

    /// Put a saved theme's mode, accent, icons and fonts in use.
    pub fn use_theme(&mut self, t: &crate::themes::Theme) {
        let c = &mut self.cfg;
        if c.mode != t.mode {
            crate::themes::tell_apps(t.mode);
        }
        c.mode = t.mode;
        c.accent = t.accent;
        if !t.custom_accent.is_empty() {
            c.custom_accent = t.custom_accent.clone();
            self.custom_hex = t.custom_accent.clone();
        }
        c.icons = t.icons;
        c.font = t.font.clone();
        c.mono_font = t.mono_font.clone();
        ui::apply(&self.cfg);
        self.cfg.save();
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    fn font_row(&self, title: &str, hint: &str, mono: bool) -> El {
        let (list, current, f): (&[String], &str, fn(String) -> Message) =
            if mono { (&self.fonts.1, &self.cfg.mono_font, |v| m(Msg::MonoFont(v))) } else { (&self.fonts.0, &self.cfg.font, |v| m(Msg::Font(v))) };
        let options: Vec<String> = std::iter::once(DEFAULT_FONT.to_string()).chain(list.iter().cloned()).collect();
        let selected = if current.is_empty() { DEFAULT_FONT.to_string() } else { current.to_string() };
        ui::row_with(title, hint, ui::pick(options, Some(selected), f, 220.0, if mono { ui::mono() } else { ui::font() }))
    }

    /// The UniBar page: the bar, its items, clock, sizes, search and drives.
    pub fn view(&self) -> El {
        self.sections().0
    }

    /// The accent colour, icons and fonts, for the Theme page.
    pub fn view_theme(&self) -> El {
        self.sections().1
    }

    /// The main monitor's short name, if there is one.
    fn main_label(&self) -> Option<String> {
        let screens: Vec<(String, f32)> = self.monitors.iter().map(|(n, _, a)| (n.clone(), *a)).collect();
        let main = config::main_monitor(&self.cfg.main_monitor, &screens)?;
        Some(self.monitors.iter().find(|m| m.0 == main).map_or(main.clone(), |m| m.1.clone()))
    }

    /// With more than one monitor, which is main: the biggest unless one is picked.
    fn main_monitor_pick(&self, hint: &str) -> El {
        let c = &self.cfg;
        let picked = self.monitors.iter().any(|m| m.0 == c.main_monitor);
        let mut options = vec![("Biggest".to_string(), !picked, m(Msg::MainMonitor(String::new())))];
        options.extend(self.monitors.iter().map(|(n, l, _)| (l.clone(), picked && c.main_monitor == *n, m(Msg::MainMonitor(n.clone())))));
        let options = options.iter().map(|(l, on, msg)| (l.as_str(), *on, msg.clone())).collect();
        ui::choice("Main monitor", hint, options)
    }

    /// On every monitor or the main one, and with more than one, which is main.
    fn monitors_choice(&self) -> El {
        let c = &self.cfg;
        let main = self.main_label();
        let hint = match (c.bar_monitors, &main) {
            (BarMonitors::All, _) => "Every monitor has its own bar".to_string(),
            (BarMonitors::Main, Some(n)) => format!("Just on the main monitor, now the {n}"),
            (BarMonitors::Main, None) => "Just on the main monitor".to_string(),
        };
        let mut col = column![ui::choice(
            "Show on",
            &hint,
            vec![
                ("All monitors", c.bar_monitors == BarMonitors::All, m(Msg::Monitors(BarMonitors::All))),
                ("Main monitor", c.bar_monitors == BarMonitors::Main, m(Msg::Monitors(BarMonitors::Main))),
            ],
        )]
        .spacing(12);
        if c.bar_monitors == BarMonitors::Main && self.monitors.len() > 1 {
            col = col.push(self.main_monitor_pick("The bar moves when it's plugged in or out"));
        }
        col.into()
    }

    /// Which monitors the search opens on; with the main one, which is main (unless the bar
    /// already asks).
    fn search_monitors_choice(&self) -> El {
        let c = &self.cfg;
        let hint = match (c.search_monitors, self.main_label()) {
            (SearchMonitors::All, _) => "On every monitor at once; type on the one you're using".to_string(),
            (SearchMonitors::Main, Some(n)) => format!("Always on the main monitor, now the {n}"),
            (SearchMonitors::Main, None) => "Always on the main monitor".to_string(),
            (SearchMonitors::Active, _) => "On the monitor you're using".to_string(),
        };
        let mut col = column![ui::choice(
            "Show on",
            &hint,
            vec![
                ("All monitors", c.search_monitors == SearchMonitors::All, m(Msg::SearchMonitors(SearchMonitors::All))),
                ("Main monitor", c.search_monitors == SearchMonitors::Main, m(Msg::SearchMonitors(SearchMonitors::Main))),
                ("Active monitor", c.search_monitors == SearchMonitors::Active, m(Msg::SearchMonitors(SearchMonitors::Active))),
            ],
        )]
        .spacing(12);
        if c.search_monitors == SearchMonitors::Main && c.bar_monitors != BarMonitors::Main && self.monitors.len() > 1 {
            col = col.push(self.main_monitor_pick("The same main monitor the bar uses when it's on just one"));
        }
        col.into()
    }

    fn sections(&self) -> (El, El) {
        let c = &self.cfg;
        let slider = |title: &str, v: u32, r: std::ops::RangeInclusive<f32>, unit: &str, f: fn(f32) -> Msg| ui::slider_row(title, v, r, unit, move |x| m(f(x)), Message::Noop);

        // bar
        let bar = ui::card(column![
            ui::choice(
                "Position",
                "Screen edge for the bar",
                vec![
                    ("Top", c.bar_position == BarPosition::Top, m(Msg::BarPosition(BarPosition::Top))),
                    ("Bottom", c.bar_position == BarPosition::Bottom, m(Msg::BarPosition(BarPosition::Bottom))),
                ]
            ),
            ui::divider(),
            ui::choice(
                "Width",
                "Across the screen, or just around its content",
                vec![
                    ("Full", c.bar_width == BarWidth::Full, m(Msg::BarWidth(BarWidth::Full))),
                    ("Fit", c.bar_width == BarWidth::Fit, m(Msg::BarWidth(BarWidth::Fit))),
                ]
            ),
            ui::divider(),
            self.monitors_choice(),
            ui::divider(),
            slider("Background opacity", c.bar_opacity, 0.0..=100.0, " %", Msg::BarOpacity),
            ui::divider(),
            slider("Height", c.bar_height, 24.0..=44.0, " px", Msg::BarHeight),
        ]);

        // items, dragged into order
        let mut item_rows = column![
            text("Drag to reorder. Search splits a full-width bar: items above it sit on the left, items below it on the right.")
                .size(ui::SIZE - 2.0)
                .color(ui::dim())
        ]
        .padding(iced::Padding { top: 10.0, bottom: 6.0, ..Default::default() });
        for (i, it) in c.items().into_iter().enumerate() {
            let item = it.item;
            let held = self.drag == Some(item);
            let pill = |label: &'static str, on: bool, msg: Message| -> El {
                button(text(label).size(ui::SIZE - 1.0).color(if on { ui::text_colour() } else { ui::dim() }))
                    .padding([3, 10])
                    .on_press(msg)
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
                    })
                    .into()
            };
            let text_switch: El = match item.text_hint() {
                Some(_) => pill("Text", it.text, m(Msg::ItemText(item, !it.text))),
                None => Space::new().width(52).into(),
            };
            let line = row![
                text("≡").size(ui::SIZE + 4.0).color(if held { ui::accent() } else { ui::dim() }).width(18),
                column![
                    text(item.name()).color(if it.show { ui::text_colour() } else { ui::dim() }),
                    text(item.text_hint().map(|h| format!("Text: {h}")).unwrap_or_else(|| item.about().into())).size(ui::SIZE - 2.0).color(ui::dim()),
                ]
                .spacing(2)
                .width(Length::Fill),
                text_switch,
                pill(if it.show { "Shown" } else { "Hidden" }, it.show, m(Msg::ItemShow(item, !it.show))),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding([8, 8]);
            let line = container(line).width(Length::Fill).style(move |_| container::Style {
                background: held.then(|| ui::surface2().into()),
                border: Border { color: if held { ui::accent() } else { Color::TRANSPARENT }, width: 1.0, radius: 8.0.into() },
                ..Default::default()
            });
            item_rows = item_rows.push(
                mouse_area(line)
                    .on_press(m(Msg::DragStart(item)))
                    .on_enter(m(Msg::DragOver(i)))
                    .on_release(m(Msg::DragEnd))
                    .interaction(if self.drag.is_some() { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Grab }),
            );
        }

        let clock = ui::card(column![
            ui::toggle_row("24-hour time", if c.clock_24h { "21:45" } else { "9:45 PM" }, c.clock_24h, |b| m(Msg::Clock24(b))),
            ui::divider(),
            ui::toggle_row("Show date", "Weekday, day and month before the time", c.show_date, |b| m(Msg::ShowDate(b))),
            ui::divider(),
            ui::choice(
                "Week starts on",
                "First column of the calendar",
                vec![
                    ("Mon", c.week_start == WeekStart::Monday, m(Msg::WeekStart(WeekStart::Monday))),
                    ("Sun", c.week_start == WeekStart::Sunday, m(Msg::WeekStart(WeekStart::Sunday))),
                    ("Sat", c.week_start == WeekStart::Saturday, m(Msg::WeekStart(WeekStart::Saturday))),
                ]
            ),
            ui::divider(),
            ui::toggle_row("Week numbers", "ISO week numbers beside the calendar", c.week_numbers, |b| m(Msg::WeekNumbers(b))),
        ]);

        // accent: 11 presets and Custom
        let swatch = |a: Accent| -> El {
            let rgb = a.preset_rgb().or_else(|| config::parse_hex(&c.custom_accent)).unwrap_or(0xf0a64a);
            let col = Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
            let chosen = c.accent == a;
            button(
                container(if a == Accent::Custom { text("+").size(ui::SIZE + 1.0).color(ui::on_accent()) } else { text("") }).center(26).style(move |_| container::Style {
                    background: Some(col.into()),
                    border: Border { color: if chosen { ui::text_colour() } else { Color::TRANSPARENT }, width: 2.0, radius: 13.0.into() },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .padding(4)
            .on_press(m(Msg::Accent(a)))
            .style(|_, _| button::Style::default())
            .into()
        };
        let swatches = iced::widget::Row::from_vec(Accent::PRESETS.into_iter().chain([Accent::Custom]).map(swatch).collect()).spacing(2);
        let hex_ok = config::parse_hex(&self.custom_hex).is_some();
        let custom = ui::row_with(
            "Custom colour",
            if hex_ok { "Hex, like #b48cf0 or #f80. Picks Custom as you type" } else { "Not a colour yet: use #rrggbb or #rgb" },
            text_input("#b48cf0", &self.custom_hex)
                .on_input(|t| m(Msg::CustomAccent(t)))
                .font(ui::mono())
                .size(ui::SIZE + 1.0)
                .width(96)
                .padding([6, 8])
                .style(ui::input_style(!hex_ok)),
        );

        // four to a row, so the names stay readable
        const PER_ROW: usize = 4;
        let mut icon_sets = column![].spacing(10);
        let mut set_row = row![].spacing(10);
        for (i, set) in IconSet::ALL.into_iter().enumerate() {
            let chosen = c.icons == set;
            let g = icons::of(set);
            let glyph = move |bytes: &'static [u8]| {
                svg(svg::Handle::from_memory(bytes)).width(18).height(18).style(move |_, _| svg::Style { color: Some(if chosen { ui::text_colour() } else { ui::dim() }) })
            };
            set_row = set_row.push(
                button(
                    column![
                        row![glyph(g.volume[2]), glyph(g.battery_medium), glyph(g.wifi[3])].spacing(8),
                        text(set.name()).size(ui::SIZE - 2.0).color(if chosen { ui::text_colour() } else { ui::dim() }),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([12, 6])
                .on_press(m(Msg::Icons(set)))
                .style(move |_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { ui::surface2() } else { ui::panel() }.into()),
                    border: Border { color: if chosen { ui::accent() } else { ui::line() }, width: if chosen { 2.0 } else { 1.0 }, radius: 8.0.into() },
                    ..Default::default()
                }),
            );
            if (i + 1) % PER_ROW == 0 {
                icon_sets = icon_sets.push(std::mem::replace(&mut set_row, row![].spacing(10)));
            }
        }
        let left = IconSet::ALL.len() % PER_ROW;
        if left > 0 {
            // empty places keep the last row's buttons as wide as the others
            for _ in left..PER_ROW {
                set_row = set_row.push(Space::new().width(Length::Fill));
            }
            icon_sets = icon_sets.push(set_row);
        }

        let fonts = column![
            self.font_row("Text", "Bar, search and Tern Settings", false),
            ui::divider(),
            self.font_row("Numbers", "Clock, battery, volume and labels", true),
        ];
        let mut sizes = column![
            ui::toggle_row("Scale with bar", "Text and icons grow and shrink with the bar height", c.scale_with_bar, |b| m(Msg::ScaleWithBar(b))),
        ];
        if c.scale_with_bar {
            sizes = sizes.push(ui::divider()).push(
                container(text(format!("Now {} px text, {} px icons at a {} px bar", c.bar_text_size(), c.bar_icon_size(), c.bar_height)).size(ui::SIZE - 2.0).color(ui::dim()))
                    .padding([10, 0]),
            );
        } else {
            sizes = sizes
                .push(ui::divider())
                .push(slider("Text size", c.text_size, 10.0..=24.0, " px", Msg::TextSize))
                .push(ui::divider())
                .push(slider("Icon size", c.icon_size, 12.0..=32.0, " px", Msg::IconSize));
        }

        let search = ui::card(column![
            search_styles(c.search_style),
            ui::divider(),
            if c.search_style.placed() {
                ui::choice(
                    "Position",
                    "Where the search and its list of apps open: over the bar, or in the middle of the screen",
                    vec![
                        ("With the bar", c.search_position == SearchPosition::Bar, m(Msg::SearchPosition(SearchPosition::Bar))),
                        ("Middle", c.search_position == SearchPosition::Middle, m(Msg::SearchPosition(SearchPosition::Middle))),
                    ],
                )
            } else {
                let place = if c.search_style == SearchStyle::Shelf { "The shelf always slides out of the bar" } else { "Headline always fills the screen" };
                ui::row_with("Position", place, iced::widget::Space::new())
            },
            ui::divider(),
            self.search_monitors_choice(),
            ui::divider(),
            ui::toggle_row("Rounded box", "An accent-bordered box instead of a flat strip", c.search_box, |b| m(Msg::SearchBox(b))),
            ui::divider(),
            slider("Open animation", c.search_anim_ms, 0.0..=600.0, " ms", Msg::SearchAnim),
            ui::divider(),
            ui::toggle_row("Software categories", "A row of categories at the top of the search, like Internet or Games: click one to list its apps", c.search_categories, |b| m(Msg::SearchCategories(b))),
            ui::divider(),
            ui::toggle_row("Search files", "Look through file names in your home folder (3+ letters)", c.search_files, |b| m(Msg::SearchFiles(b))),
            ui::divider(),
            ui::toggle_row("Search Tern Settings", "Find a setting by name and open its page, like “gaps” or “dark”", c.search_settings, |b| m(Msg::SearchSettings(b))),
            ui::divider(),
            slider("Running apps listed", c.running_limit, 3.0..=12.0, "", Msg::RunningLimit),
            ui::divider(),
            ui::row_with(
                "Run command prefix",
                &format!("Start the search with {} to run the rest in a shell", c.run_prefix()),
                text_input(">", &c.run_prefix)
                    .on_input(|t| m(Msg::RunPrefix(t)))
                    .font(ui::mono())
                    .size(ui::SIZE + 3.0)
                    .align_x(iced::alignment::Horizontal::Center)
                    .width(44)
                    .padding([6, 4])
                    .style(ui::input_style(false)),
            ),
        ]);

        // light, dim and dark, each drawn in its own colours
        let mut modes = row![].spacing(10);
        for mode in Mode::ALL {
            let chosen = c.mode == mode;
            let p = mode.palette();
            let rgb = |v: u32| Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8);
            let (panel, surface, line, fg, dim) = (rgb(p.panel), rgb(p.surface), rgb(p.line), rgb(p.text), rgb(p.dim));
            let stripe = move |w: f32, col: Color| {
                container(text("")).width(w).height(5).style(move |_| container::Style { background: Some(col.into()), border: Border { radius: 2.5.into(), ..Default::default() }, ..Default::default() })
            };
            let picture = container(
                container(column![stripe(46.0, fg), stripe(30.0, dim), stripe(20.0, ui::accent())].spacing(5))
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(move |_| container::Style { background: Some(surface.into()), border: Border { color: line, width: 1.0, radius: 5.0.into() }, ..Default::default() }),
            )
            .padding(8)
            .width(Length::Fill)
            .style(move |_| container::Style { background: Some(panel.into()), border: Border { radius: 6.0.into(), ..Default::default() }, ..Default::default() });
            modes = modes.push(
                button(column![picture, text(mode.name()).size(ui::SIZE - 1.0).color(if chosen { ui::text_colour() } else { ui::dim() })].spacing(8).align_x(Alignment::Center))
                    .width(Length::Fill)
                    .padding(6)
                    .on_press(m(Msg::Mode(mode)))
                    .style(move |_, st| button::Style {
                        background: Some(if matches!(st, button::Status::Hovered) { ui::surface2() } else { ui::panel() }.into()),
                        border: Border { color: if chosen { ui::accent() } else { ui::line() }, width: if chosen { 2.0 } else { 1.0 }, radius: 9.0.into() },
                        ..Default::default()
                    }),
            );
        }

        let theme = column![
            ui::section("MODE"),
            ui::card(column![
                container(modes).padding([12, 0]),
                ui::divider(),
                container(text("UniBar, its menus and panels, and Tern Settings. Apps that follow the system's light or dark setting change too").size(ui::SIZE - 2.0).color(ui::dim()))
                    .padding([10, 0]),
            ]),
            ui::section("ACCENT COLOUR"),
            ui::card(column![container(swatches).padding([10, 0]), ui::divider(), custom]),
            ui::section("ICONS"),
            ui::card(container(icon_sets).padding([12, 0])),
            ui::section("FONTS"),
            ui::card(fonts),
        ]
        .spacing(12)
        .into();

        let page = column![
            ui::section("BAR"),
            bar,
            ui::section("ITEMS"),
            ui::card(item_rows),
            ui::section("CLOCK"),
            clock,
            ui::section("SIZES"),
            ui::card(sizes),
            ui::section("SEARCH"),
            search,
            ui::section("DRIVES"),
            ui::card(ui::toggle_row(
                "Mount drives when they're plugged in",
                "USB drives and SD cards open by themselves, ready in the bar's Drives menu. Not while the screen is locked: one plugged in then waits until you unlock",
                c.drives_automount,
                |b| m(Msg::Automount(b)),
            )),
            row![
                text(config::path().display().to_string()).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                ui::action("Reset UniBar to defaults", Some(m(Msg::Reset))),
            ]
            .align_y(Alignment::Center)
            .padding([8, 0]),
        ]
        .spacing(12)
        .into();
        (page, theme)
    }
}

/// The search's styles, each a small drawing of how it's laid out.
fn search_styles(chosen: SearchStyle) -> El {
    // the field, the categories (the chosen one in the accent colour), then rows or tiles
    let rows = |x: u32, y: u32, w: u32, n: u32, gap: u32| (0..n).map(|i| format!(r#"<rect class="r" x="{x}" y="{}" width="{w}" height="5" rx="2.5"/>"#, y + i * gap)).collect::<String>();
    let tiles = |x: u32, y: u32, cols: u32, lines: u32, gap: u32| {
        (0..cols * lines).map(|i| format!(r#"<rect class="r" x="{}" y="{}" width="9" height="9" rx="3"/>"#, x + i % cols * gap, y + i / cols * 15)).collect::<String>()
    };
    let words = |x: u32, y: u32, n: u32| (0..n).map(|i| format!(r#"<rect class="{}" x="{}" y="{y}" width="10" height="3" rx="1.5"/>"#, if i == 0 { "a" } else { "r" }, x + i * 14)).collect::<String>();
    let side = |x: u32, y: u32, n: u32| (0..n).map(|i| format!(r#"<rect class="{}" x="{x}" y="{}" width="18" height="4" rx="2"/>"#, if i == 0 { "a" } else { "r" }, y + i * 8)).collect::<String>();
    let all = [
        (SearchStyle::Slab, "Slab", "Tabs over a list", format!(r#"<rect class="p" x="24" y="10" width="72" height="56" rx="6"/><rect class="r" x="30" y="16" width="34" height="4" rx="2"/>{}{}"#, words(30, 26, 4), rows(30, 35, 60, 3, 9))),
        (SearchStyle::Grid, "Grid", "Large icons", format!(r#"<rect class="p" x="18" y="8" width="84" height="60" rx="8"/><rect class="r" x="24" y="13" width="72" height="6" rx="3"/>{}{}"#, words(25, 24, 5), tiles(27, 33, 4, 2, 19))),
        (SearchStyle::Rail, "Rail", "Categories beside", format!(r#"<rect class="p" x="16" y="10" width="88" height="56" rx="6"/>{}<rect class="r" x="48" y="16" width="30" height="4" rx="2"/>{}"#, side(22, 17, 5), rows(48, 27, 50, 4, 9))),
        (SearchStyle::Shelf, "Shelf", "Out of the bar", format!(r#"<path class="p" d="M0 0h120v44a8 8 0 0 1-8 8H8a8 8 0 0 1-8-8z"/><rect class="r" x="8" y="5" width="40" height="4" rx="2"/>{}{}{}"#, side(8, 17, 4), tiles(38, 17, 3, 2, 16), rows(90, 17, 22, 3, 9))),
        (SearchStyle::Headline, "Headline", "The whole screen", format!(r#"<rect class="p" x="0" y="0" width="120" height="76"/><rect class="r" x="16" y="11" width="50" height="10" rx="3"/>{}{}"#, words(16, 28, 5), [38, 50, 62].iter().zip([60, 44, 52]).map(|(y, w)| format!(r#"<rect class="r" x="16" y="{y}" width="{w}" height="7" rx="2"/>"#)).collect::<String>())),
    ];
    let hex = |c: Color| format!("#{:02x}{:02x}{:02x}", (c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8);
    let cards = all.into_iter().map(|(style, name, about, drawing)| {
        let on = style == chosen;
        let drawing = drawing
            .replace(r#"class="p""#, &format!(r#"fill="{}""#, hex(ui::panel())))
            .replace(r#"class="r""#, &format!(r#"fill="{}""#, hex(ui::line())))
            .replace(r#"class="a""#, &format!(r#"fill="{}""#, hex(ui::accent())));
        let art = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 76">{drawing}</svg>"#);
        let picture = container(iced::widget::svg(iced::widget::svg::Handle::from_memory(art.into_bytes())).width(110).height(70))
            .clip(true)
            .style(|_| container::Style { background: Some(ui::surface2().into()), border: Border { radius: 7.0.into(), ..Default::default() }, ..Default::default() });
        let words = column![text(name).color(if on { ui::accent() } else { ui::text_colour() }), text(about).size(ui::SIZE - 2.0).color(ui::dim())].spacing(1);
        button(column![picture, words].spacing(7).width(110))
            .padding(7)
            .on_press(m(Msg::SearchStyle(style)))
            .style(move |_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then(|| ui::surface2().into()),
                border: Border { color: if on { ui::accent() } else { Color::TRANSPARENT }, width: 1.5, radius: 11.0.into() },
                ..Default::default()
            })
            .into()
    });
    column![ui::row_with("Style", "How the search looks", iced::widget::Space::new()), row(cards).spacing(4).wrap().vertical_spacing(6)].spacing(4).padding(iced::Padding { bottom: 10.0, ..iced::Padding::ZERO }).into()
}
