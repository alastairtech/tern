//! The search's looks (Settings → UniBar → Search → Style). Each arranges the same parts: the
//! field, the software categories, the results, you, your pinned apps and the buttons.

use std::ops::Range;

use iced::border::Radius;
use iced::font::Weight;
use iced::widget::column;

use super::*;
use config::{BarPosition, SearchPosition, SearchStyle};
use search::{Category, Group};

type El<'a> = Element<'a, Message>;

/// How a style draws its results.
struct Look {
    /// A row's height, its icon and its name's size.
    row: f32,
    icon: f32,
    text: f32,
    /// What it is under the name, rather than after it.
    two_lines: bool,
    /// Apps to a line of tiles (0: apps are rows too), and a tile's height and icon.
    cols: usize,
    tile: f32,
    tile_icon: f32,
}

const HEADING: f32 = 34.0;

fn look(style: SearchStyle) -> Look {
    let row = Look { row: 50.0, icon: 30.0, text: 15.0, two_lines: false, cols: 0, tile: 0.0, tile_icon: 0.0 };
    match style {
        SearchStyle::Slab => row,
        SearchStyle::Grid => Look { cols: 6, tile: 124.0, tile_icon: 56.0, ..row },
        SearchStyle::Rail => Look { row: 62.0, icon: 38.0, two_lines: true, ..row },
        SearchStyle::Shelf => Look { cols: 5, tile: 120.0, tile_icon: 52.0, ..row },
        SearchStyle::Headline => Look { row: 64.0, icon: 42.0, text: 32.0, ..row },
    }
}

/// Results of one kind, together.
struct Section {
    group: Group,
    items: Range<usize>,
    tiles: bool,
}

/// One line of results, to move along with the arrow keys: its items, and where it is down the
/// list. The shelf's open windows, beside the list, have no height in it.
struct Line {
    items: Range<usize>,
    top: f32,
}

fn weight(w: Weight) -> iced::Font {
    iced::Font { weight: w, ..theme::font() }
}

/// A colour mixed towards black: wells and footers, set into the panel.
fn well() -> Color {
    let p = theme::panel();
    if theme::mode().is_light() { theme::surface2() } else { Color { r: p.r * 0.7, g: p.g * 0.7, b: p.b * 0.7, a: 1.0 } }
}

fn tint() -> Color {
    Color { a: 0.16, ..theme::accent() }
}

fn glyph<'a>(icon: &'static [u8], px: f32, colour: Color) -> El<'a> {
    svg(svg::Handle::from_memory(icon)).width(px).height(px).style(move |_, _| svg::Style { color: Some(colour) }).into()
}

fn filled(c: Color, radius: impl Into<Radius>) -> container::Style {
    container::Style { background: Some(c.into()), border: Border { radius: radius.into(), ..Default::default() }, ..Default::default() }
}

/// A panel floating over the desktop.
fn floating(radius: f32) -> container::Style {
    container::Style {
        shadow: iced::Shadow { color: Color { a: 0.45, ..Color::BLACK }, offset: iced::Vector::new(0.0, 16.0), blur_radius: 48.0 },
        border: Border { color: Color { a: 0.6, ..theme::line() }, width: 1.0, radius: radius.into() },
        background: Some(theme::panel().into()),
        ..Default::default()
    }
}

fn rule<'a>() -> El<'a> {
    container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(Color { a: 0.6, ..theme::line() })).into()
}

/// A result's own icon, or its glyph in a box.
fn item_icon<'a>(item: &Item, px: f32, alpha: f32) -> El<'a> {
    match &item.icon {
        Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(px).height(px).opacity(alpha).into(),
        Some(p) => image(p).width(px).height(px).opacity(alpha).into(),
        // the gear, drawn: fonts' own is tiny
        None if item.glyph == "⚙" => container(glyph(GEAR_SVG, px * 0.56, Color { a: alpha, ..theme::soft() })).center(px).style(move |_| filled(theme::surface(), px * 0.25)).into(),
        None => container(text(item.glyph).font(theme::mono()).size(px * 0.5).color(Color { a: alpha, ..theme::ACCENT2 }))
            .center(px)
            .style(move |_| filled(theme::surface(), px * 0.25))
            .into(),
    }
}

/// A scrollbar that's just its handle, brighter while it's used.
fn thin_bar(t: &iced::Theme, st: scrollable::Status) -> scrollable::Style {
    let mut s = scrollable::default(t, st);
    let used = !matches!(st, scrollable::Status::Active { .. });
    s.vertical_rail.background = None;
    s.vertical_rail.border = Border::default();
    s.vertical_rail.scroller.background = if used { theme::dim() } else { theme::line() }.into();
    s.vertical_rail.scroller.border = Border { radius: 2.0.into(), ..Default::default() };
    s
}

/// A small label at the end of a row.
fn pill<'a>(label: &'a str, accent: bool) -> El<'a> {
    container(text(label).size(12).color(if accent { theme::accent() } else { theme::dim() }))
        .padding([3, 9])
        .style(move |_| filled(if accent { tint() } else { theme::surface() }, 10.0))
        .into()
}

impl Shell {
    // ---- what's listed, and moving through it

    /// Nothing typed and no category picked: what's open, then everything.
    fn browsing_all(&self) -> bool {
        self.search_category.is_none() && self.query.trim().is_empty()
    }

    fn search_sections(&self) -> Vec<Section> {
        let tiles = self.config.search_style.tiles();
        let mut out: Vec<Section> = Vec::new();
        for (i, item) in self.results.iter().enumerate() {
            match out.last_mut() {
                Some(s) if s.group == item.group => s.items.end = i + 1,
                _ => out.push(Section { group: item.group, items: i..i + 1, tiles: tiles && matches!(item.group, Group::Apps | Group::Windows) }),
            }
        }
        out
    }

    /// The shelf lists the open windows beside the results while browsing.
    fn search_aside(&self, s: &Section) -> bool {
        self.config.search_style == SearchStyle::Shelf && s.group == Group::Windows && self.browsing_all()
    }

    /// The lines of results in order, and the whole list's height.
    fn search_lines(&self) -> (Vec<Line>, f32) {
        let l = look(self.config.search_style);
        let (mut lines, mut y) = (Vec::new(), 0.0);
        for s in self.search_sections() {
            let aside = self.search_aside(&s);
            if self.search_category.is_none() && !aside {
                y += HEADING;
            }
            let per = if s.tiles && !aside { l.cols } else { 1 };
            for start in s.items.clone().step_by(per) {
                lines.push(Line { items: start..(start + per).min(s.items.end), top: y });
                if !aside {
                    y += if s.tiles { l.tile } else { l.row };
                }
            }
        }
        (lines, y)
    }

    /// The result a line up or down from the selected one, as far along it as can be.
    pub(super) fn search_line(&self, d: i32) -> usize {
        let (lines, _) = self.search_lines();
        let Some(at) = lines.iter().position(|l| l.items.contains(&self.selected)) else { return 0 };
        let to = &lines[(at as i32 + d).rem_euclid(lines.len() as i32) as usize].items;
        (to.start + self.selected - lines[at].items.start).min(to.end - 1)
    }

    /// Scroll the results so the selected one shows: as far down the list as its line is, which
    /// keeps the line in view whatever the list's height.
    pub(super) fn search_follow(&mut self) -> Task<Message> {
        // rows moving under a still pointer mustn't take the selection
        self.pointer_from = None;
        self.hover_armed = false;
        let (lines, total) = self.search_lines();
        let Some(at) = lines.iter().position(|l| l.items.contains(&self.selected)) else { return Task::none() };
        let last = lines.last().map_or(0.0, |l| l.top);
        let y = if at == 0 || total <= 0.0 || last <= 0.0 { 0.0 } else { (lines[at].top / last).min(1.0) };
        iced_runtime::widget::operation::snap_to(SEARCH_LIST_ID, scrollable::RelativeOffset { x: 0.0, y })
    }

    // ---- the parts

    /// The search field: a magnifier (or the run prefix, once typed) and the input.
    fn search_field(&self, size: f32, big: bool) -> El<'_> {
        let prefix = self.config.run_prefix();
        let running = self.query.trim_start().starts_with(prefix);
        let hint = if big { "Search".to_string() } else { format!("Search, or type {prefix} to run a command") };
        let input = text_input(&hint, &self.query)
            .id(INPUT_ID)
            .on_input(Message::Query)
            .on_submit(Message::Submit)
            .font(if big { weight(Weight::Bold) } else { theme::font() })
            .size(size)
            .padding(0)
            .style(|_, _| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: theme::dim(),
                placeholder: theme::dim(),
                value: theme::text(),
                selection: Color { a: 0.4, ..theme::accent() },
            });
        if big {
            return input.into();
        }
        let mark: El<'_> = if running {
            container(text(prefix.to_string()).font(theme::mono()).size(size + 2.0).color(theme::accent())).center_x(size + 4.0).into()
        } else {
            glyph(icons::of(self.config.icons).search, size + 4.0, theme::accent())
        };
        row![mark, input].spacing(12).align_y(Alignment::Center).into()
    }

    /// The categories to offer: which, its name, its icon, how many apps, and whether it's the
    /// one listed. Empty when they're turned off.
    fn search_cats(&self) -> Vec<(Option<Category>, &'static str, &'static [u8], usize, bool)> {
        if !self.config.search_categories || self.apps.is_empty() {
            return Vec::new();
        }
        let on = |c: Option<Category>| !self.search_power && self.query.trim().is_empty() && self.search_category == c;
        let count = |c: Category| self.apps.iter().filter(|a| a.categories.contains(&c)).count();
        std::iter::once((None, "All", search::ALL_ICON, self.apps.len(), on(None)))
            .chain(search::categories(&self.apps).into_iter().map(|c| (Some(c), c.label(), c.icon(), count(c), on(Some(c)))))
            .collect()
    }

    /// Categories down a side, with their icons.
    fn search_rail(&self, h: f32, counts: bool) -> El<'_> {
        column(self.search_cats().into_iter().map(|(c, label, icon, n, on)| {
            let colour = if on { theme::accent() } else { theme::soft() };
            let mut r = row![glyph(icon, 19.0, colour), text(label).size(14).font(weight(Weight::Medium)).color(colour).width(Length::Fill)].spacing(13).align_y(Alignment::Center);
            if counts {
                r = r.push(text(n.to_string()).size(12).color(theme::dim()));
            }
            button(container(r).center_y(Length::Fill))
                .width(Length::Fill)
                .height(h)
                .padding([0, 13])
                .on_press(Message::SearchCategory(c))
                .style(move |_, st| button::Style {
                    background: if on { Some(tint().into()) } else { matches!(st, button::Status::Hovered).then(|| Color { a: 0.6, ..theme::surface() }.into()) },
                    border: Border { radius: 11.0.into(), ..Default::default() },
                    ..Default::default()
                })
                .into()
        }))
        .spacing(2)
        .into()
    }

    /// A round-cornered icon button.
    fn search_button<'a>(icon: &'static [u8], m: Message, on: bool, size: f32) -> El<'a> {
        button(
            container(svg(svg::Handle::from_memory(icon)).width(18).height(18).style(move |_, st| svg::Style {
                color: Some(if on || matches!(st, svg::Status::Hovered) { theme::accent() } else { theme::soft() }),
            }))
            .center(Length::Fill),
        )
        .width(size)
        .height(size)
        .padding(0)
        .on_press(m)
        .style(move |_, st| button::Style {
            background: if on { Some(tint().into()) } else { matches!(st, button::Status::Hovered).then(|| theme::surface().into()) },
            border: Border { radius: 11.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
    }

    /// Software (when its store is installed), updates, settings and power.
    fn search_buttons(&self, size: f32) -> El<'_> {
        let b = |icon, m, on| Self::search_button(icon, m, on, size);
        let store = self.apps.iter().any(|a| a.id == STORE_ID).then(|| b(STORE_SVG, Message::LaunchPin(STORE_ID.into()), false));
        row![
            store,
            b(UPDATE_SVG, Message::SearchUpdates, false),
            b(GEAR_SVG, Message::SearchSettings, false),
            b(icons::of(self.config.icons).power, Message::SearchPower, self.search_power)
        ]
        .spacing(2)
        .into()
    }

    /// Your photo (Tern's logo stands in for one) and, unless there's no room, your name.
    fn search_me(&self, size: f32, name: bool) -> El<'_> {
        let (who, photo) = match &self.me {
            Some((n, _, p)) => (n.clone(), p.as_ref().map(|p| p.1.clone())),
            None => (std::env::var("USER").unwrap_or_default(), None),
        };
        let avatar = image(photo.unwrap_or_else(|| TERN_LOGO.clone())).width(size).height(size).border_radius(size / 2.0).content_fit(iced::ContentFit::Cover);
        row![avatar, name.then(|| text(truncate(&who, 18)).size(14).font(weight(Weight::Medium)).color(theme::text()))].spacing(10).align_y(Alignment::Center).into()
    }

    /// Your pinned apps: click to open, drag to reorder, right-click to unpin.
    fn search_pins(&self) -> El<'_> {
        // while one is dragged, the row shows where it would land
        let mut order: Vec<String> = self.shown_pins();
        if order.is_empty() {
            return text("Right-click an app to pin it here").size(12).color(theme::dim()).into();
        }
        let dragging = self.pin_drag.filter(|(from, moved)| *moved && *from < order.len()).map(|(from, _)| from);
        let mut shown_index: Vec<usize> = (0..order.len()).collect();
        if let Some(from) = dragging {
            let to = self.pin_slot(order.len());
            let id = order.remove(from);
            order.insert(to, id);
            let i = shown_index.remove(from);
            shown_index.insert(to, i);
        }
        let mut pins = row![].spacing(PIN_GAP).align_y(Alignment::Center);
        for (id, &orig) in order.iter().zip(&shown_index) {
            let Some(app) = self.apps.iter().find(|a| a.id == *id) else { continue };
            let icon: El<'_> = match &app.icon {
                Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(26).height(26).into(),
                Some(p) => image(p).width(26).height(26).into(),
                None => container(text(app.name.chars().next().unwrap_or('?').to_string()).color(theme::accent())).center(26).into(),
            };
            let lifted = dragging == Some(orig);
            let tile = container(icon).padding(6).style(move |_| filled(if lifted { tint() } else { Color::TRANSPARENT }, 9.0));
            let tile = mouse_area(tile)
                .on_press(Message::PinPress(orig))
                .on_right_press(Message::TogglePin(id.clone()))
                .interaction(if dragging.is_some() { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Pointer });
            let tip = container(text(format!("{}  ·  drag to move, right-click to unpin", app.name)).size(12).color(theme::text())).padding([5, 10]).style(|_| filled(theme::surface2(), 8.0));
            pins = pins.push(tooltip(tile, tip, if dragging.is_some() { tooltip::Position::FollowCursor } else { tooltip::Position::Top }).gap(4));
        }
        // the pointer's place over the pins (for dragging), and letting go anywhere on them
        let pins = mouse_area(pins).on_move(|p| Message::PinMove(p.x)).on_release(Message::PinRelease).on_exit(Message::PinLeave);
        scrollable(pins).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(0).scroller_width(0))).into()
    }

    /// The results (or the power button's tiles), filling the space they're given.
    fn search_results(&self) -> El<'_> {
        if self.search_power {
            return container(self.search_power_tiles()).padding([12, 4]).width(Length::Fill).height(Length::Fill).into();
        }
        if self.results.is_empty() {
            return container(text("Nothing matches that").size(15).color(theme::dim())).center_x(Length::Fill).padding([40, 0]).height(Length::Fill).into();
        }
        let l = look(self.config.search_style);
        let open: Vec<&str> = self.windows.iter().filter_map(|w| search::icon_for_app_id(&self.apps, &w.app_id)).map(|a| a.id.as_str()).collect();
        let is_open = |item: &Item| item.group == Group::Apps && item.app_id.as_deref().is_some_and(|id| open.contains(&id));
        let edge = if self.config.search_style == SearchStyle::Headline { 0.0 } else { 14.0 };
        let mut list = column![];
        for s in self.search_sections() {
            if self.search_aside(&s) {
                continue;
            }
            if self.search_category.is_none() {
                list = list.push(container(text(s.group.label()).size(13).font(weight(Weight::Medium)).color(theme::dim())).padding([0.0, edge]).align_y(Alignment::Center).height(HEADING));
            }
            if s.tiles {
                for start in s.items.clone().step_by(l.cols) {
                    let cells = (start..start + l.cols).map(|i| match self.results.get(i).filter(|_| i < s.items.end) {
                        Some(item) => self.search_tile(i, item, &l, is_open(item)),
                        None => Space::new().width(Length::FillPortion(1)).into(),
                    });
                    list = list.push(row(cells).height(l.tile));
                }
            } else {
                for i in s.items.clone() {
                    list = list.push(self.search_row(i, &self.results[i], &l, is_open(&self.results[i])));
                }
            }
        }
        let bar = scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(6);
        scrollable(list).id(SEARCH_LIST_ID).direction(scrollable::Direction::Vertical(bar)).style(thin_bar).width(Length::Fill).height(Length::Fill).into()
    }

    /// Make a result work: click or point at it, and right-click an app to pin or unpin it.
    fn search_hit<'a>(&self, i: usize, item: &Item, content: impl Into<El<'a>>) -> El<'a> {
        let area = mouse_area(content).on_press(Message::Activate(i)).on_enter(Message::Hover(i)).interaction(iced::mouse::Interaction::Pointer);
        match &item.app_id {
            Some(id) => area.on_right_press(Message::TogglePin(id.clone())).into(),
            None => area.into(),
        }
    }

    fn search_row<'a>(&'a self, i: usize, item: &'a Item, l: &Look, open: bool) -> El<'a> {
        let selected = i == self.selected;
        let headline = self.config.search_style == SearchStyle::Headline;
        let pinned = item.app_id.as_ref().is_some_and(|id| self.config.search_pins.contains(id));
        let name = truncate(&item.name, if headline { 34 } else { 44 });
        let sub = || text(if item.sub == item.name { String::new() } else { truncate_middle(&item.sub, 46) }).size(13).color(theme::dim()).wrapping(iced::widget::text::Wrapping::None);
        let inner: El<'a> = if headline {
            // the selected one stands out by its brightness alone
            let faded = Color { a: 0.75, ..theme::dim() };
            row![
                item_icon(item, l.icon, if selected { 1.0 } else { 0.5 }),
                text(name).size(l.text).font(weight(Weight::Bold)).color(if selected { theme::text() } else { faded }).wrapping(iced::widget::text::Wrapping::None),
                selected.then(|| container(sub()).padding(iced::Padding { top: 10.0, ..iced::Padding::ZERO }))
            ]
            .spacing(20)
            .align_y(Alignment::Center)
            .into()
        } else {
            let title = text(name).size(l.text).font(weight(Weight::Medium)).color(theme::text()).wrapping(iced::widget::text::Wrapping::None);
            let words: El<'a> = if l.two_lines && !item.sub.is_empty() && item.sub != item.name { column![title, sub()].spacing(3).into() } else if l.two_lines { title.into() } else { row![title, sub()].spacing(12).align_y(Alignment::Center).into() };
            let state = if item.focused { Some(pill("This window", false)) } else { open.then(|| pill("Open", true)) };
            // the pin button shows on the row you're on
            let pin = item.app_id.as_ref().filter(|_| selected).map(|id| {
                button(text(if pinned { "✓" } else { "+" }).size(15).center())
                    .width(26)
                    .height(26)
                    .padding(0)
                    .on_press(Message::TogglePin(id.clone()))
                    .style(move |_, st| {
                        let hover = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(if hover { theme::accent() } else { tint() }.into()),
                            text_color: if hover { theme::on_accent() } else { theme::accent() },
                            border: Border { radius: 13.0.into(), ..Default::default() },
                            ..Default::default()
                        }
                    })
            });
            row![item_icon(item, l.icon, 1.0), container(words).width(Length::Fill).clip(true), state, pin].spacing(15).align_y(Alignment::Center).into()
        };
        let lit = selected && !headline;
        let r = container(inner)
            .padding([0, if headline { 0 } else { 14 }])
            .height(l.row)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .style(move |_| filled(if lit { Color { a: 0.75, ..theme::surface2() } } else { Color::TRANSPARENT }, 12.0));
        self.search_hit(i, item, r)
    }

    /// An app (or an open window) as a large icon with its name.
    fn search_tile<'a>(&'a self, i: usize, item: &'a Item, l: &Look, open: bool) -> El<'a> {
        let selected = i == self.selected;
        let dot = open.then(|| container(Space::new()).width(6).height(6).style(|_| filled(theme::accent(), 3.0)));
        let line = |t: String, size: f32, c: Color| text(t).size(size).color(c).wrapping(iced::widget::text::Wrapping::None);
        let name = row![dot, line(truncate(&item.name, if open { 15 } else { 17 }), 13.0, theme::text()).font(weight(Weight::Medium))].spacing(6).align_y(Alignment::Center);
        // windows of one app are told apart by their titles
        let title = (item.group == Group::Windows).then(|| line(if item.sub == item.name { " ".into() } else { truncate(&item.sub, 19) }, 11.5, theme::dim()));
        let cell = container(column![item_icon(item, l.tile_icon, 1.0), column![name, title].spacing(2).align_x(Alignment::Center)].spacing(9).align_x(Alignment::Center))
            .center(Length::Fill)
            .clip(true)
            .style(move |_| filled(if selected { Color { a: 0.75, ..theme::surface2() } } else { Color::TRANSPARENT }, 16.0));
        self.search_hit(i, item, container(cell).padding(3).width(Length::FillPortion(1)).height(l.tile))
    }

    // ---- the styles

    /// The whole search: the chosen style over the desktop.
    pub(super) fn view_search(&self) -> El<'_> {
        let style = self.config.search_style;
        // Headline writes on the veil itself, so it's nearly solid
        let veil = if style == SearchStyle::Headline { Color { a: 0.93, ..theme::panel() } } else { theme::scrim() };
        let scrim = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(veil))).on_press(Message::CloseSearch);
        match style {
            SearchStyle::Headline => stack![scrim, self.search_headline()].into(),
            SearchStyle::Shelf => stack![scrim, self.search_shelf()].into(),
            _ if self.config.search_position == SearchPosition::Middle => stack![scrim, responsive(move |size| self.search_middle(style, size))].into(),
            _ => stack![scrim, self.search_at_bar(style)].into(),
        }
    }

    /// How far open it is, from 0 to 1, easing out.
    fn search_ease(&self) -> f32 {
        let t = self.search_anim.map_or(1.0, |at| (at.elapsed().as_secs_f32() / self.search_anim_len().as_secs_f32()).min(1.0));
        1.0 - (1.0 - t).powi(3)
    }

    /// A panel's size, with the field in it, before fitting it to the screen.
    fn search_size(&self, style: SearchStyle) -> (f32, f32) {
        match style {
            SearchStyle::Grid => (880.0, 640.0),
            SearchStyle::Rail => (if self.config.search_categories { 880.0 } else { 680.0 }, 568.0),
            _ => (720.0, 560.0),
        }
    }

    fn search_panel(&self, style: SearchStyle, field: bool) -> El<'_> {
        let content = match style {
            SearchStyle::Grid => self.search_grid(field),
            SearchStyle::Rail => self.search_rails(field),
            _ => self.search_slab(field),
        };
        let radius = if style == SearchStyle::Grid { 26.0 } else { 20.0 };
        mouse_area(container(content).width(Length::Fill).height(Length::Fill).style(move |_| floating(radius))).on_press(Message::Noop).into()
    }

    /// In the middle of the screen. It stays the same size as the results change, and widens out
    /// a little on opening.
    fn search_middle(&self, style: SearchStyle, size: iced::Size) -> El<'_> {
        let (w, h) = self.search_size(style);
        let w = w.min(size.width - 24.0).max(0.0) * (0.94 + 0.06 * self.search_ease());
        let h = h.min(size.height - 2.0 * theme::bar_height() as f32 - 24.0).max(0.0);
        container(container(self.search_panel(style, true)).width(w).height(h)).center(Length::Fill).into()
    }

    /// The field over the bar, with the panel under it (or over a bar at the bottom), on the left.
    fn search_at_bar(&self, style: SearchStyle) -> El<'_> {
        // A rounded, accent-bordered box over the bar. On opening it grows out of the bar's
        // search hint to the full width, easing out.
        let ease = self.search_ease();
        let bar_h = theme::bar_height() as f32;
        let box_h = (bar_h - 8.0).max(20.0);
        let fit = self.config.bar_width == config::BarWidth::Fit;
        let top = self.config.bar_position == BarPosition::Top;
        let hint_x = self.search_hint_x().map(|x| x - 12.0);
        let boxed = self.config.search_box;
        let strip = responsive(move |size| {
            const MARGIN: f32 = 8.0;
            let full_w = (size.width - 2.0 * MARGIN).max(0.0);
            let start_w = START_W.min(full_w);
            // in Fit the bar is centred, so grow out from the middle
            let start_x = match (fit, hint_x) {
                (false, Some(x)) => x,
                _ => (size.width - start_w) / 2.0,
            };
            let x = start_x + (MARGIN - start_x) * ease;
            let w = start_w + (full_w - start_w) * ease;
            let (x, w, h) = if boxed { (x, w, box_h) } else { (0.0, size.width, bar_h - 1.0) };
            let field_box = container(self.search_field(theme::bar_text() + 1.0, false))
                .padding([0, if boxed { 12 } else { 14 }])
                .center_y(Length::Fixed(h))
                .width(w)
                .style(move |_| container::Style {
                    background: Some(theme::panel().into()),
                    border: if boxed { Border { color: theme::accent(), width: 1.5, radius: (box_h / 2.0).min(10.0).into() } } else { Border::default() },
                    ..Default::default()
                });
            if !boxed {
                let line = container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::accent()));
                return if top { column![field_box, line].into() } else { column![line, field_box].into() };
            }
            row![Space::new().width(x.max(0.0)), field_box].height(Length::Fill).align_y(Alignment::Center).into()
        });
        let field = mouse_area(container(strip).width(Length::Fill).height(Length::Fixed(bar_h)).style(|_| container::background(theme::panel()))).on_press(Message::Noop);
        let (w, h) = self.search_size(style);
        // the field isn't in the panel here
        let panel = container(container(self.search_panel(style, false)).max_width(w).max_height(h - 64.0)).padding([8, 14]).height(Length::Fill).align_y(if top { Alignment::Start } else { Alignment::End });
        if top { column![field, panel].into() } else { column![panel, field].into() }
    }

    fn search_slab(&self, field: bool) -> El<'_> {
        let tabs = (self.config.search_categories && !self.apps.is_empty()).then(|| self.search_tabs());
        let foot = container(row![self.search_me(28.0, true), Space::new().width(Length::Fill), self.search_pins(), Space::new().width(6), self.search_buttons(40.0)].spacing(8).align_y(Alignment::Center))
            .padding(iced::Padding { left: 18.0, right: 10.0, ..iced::Padding::ZERO })
            .center_y(54)
            .style(|_| filled(well(), iced::border::bottom(19)));
        column![
            field.then(|| container(self.search_field(20.0, false)).padding([0, 24]).center_y(68)),
            tabs,
            rule(),
            container(self.search_results()).padding([6, 8]).height(Length::Fill),
            foot,
        ]
        .into()
    }

    /// The slab's tabs, spread across it, with the chosen one underlined.
    fn search_tabs(&self) -> El<'_> {
        let cells = self.search_cats().into_iter().map(|(c, label, _, _, on)| {
            let name = container(text(label).size(14).font(weight(Weight::Medium))).padding([0, 14]).align_y(Alignment::Center).height(42);
            let line = container(Space::new()).width(Length::Fill).height(2).style(move |_| filled(if on { theme::accent() } else { Color::TRANSPARENT }, 1.0));
            button(column![name, line].width(Length::Shrink))
                .padding(0)
                .on_press(Message::SearchCategory(c))
                .style(move |_, st| button::Style {
                    text_color: if on { theme::accent() } else if matches!(st, button::Status::Hovered) { theme::text() } else { theme::soft() },
                    ..Default::default()
                })
                .into()
        });
        container(row(cells).spacing(4)).padding([0, 10]).into()
    }

    fn search_grid(&self, field: bool) -> El<'_> {
        let cats = self.search_cats();
        // one control, with the chosen part raised
        let segments = (!cats.is_empty()).then(|| {
            let parts = cats.into_iter().map(|(c, label, _, _, on)| {
                button(container(text(label).size(13.5).font(weight(Weight::Medium))).center(Length::Fill))
                    .width(Length::FillPortion(1))
                    .height(38)
                    .padding(0)
                    .on_press(Message::SearchCategory(c))
                    .style(move |_, st| button::Style {
                        background: on.then(|| if theme::mode().is_light() { theme::surface() } else { theme::surface2() }.into()),
                        text_color: if on || matches!(st, button::Status::Hovered) { theme::text() } else { theme::soft() },
                        border: Border { radius: 11.0.into(), ..Default::default() },
                        ..Default::default()
                    })
                    .into()
            });
            container(row(parts)).padding(4).style(|_| filled(well(), 15.0))
        });
        let head: El<'_> = if field {
            let pill = container(self.search_field(16.0, false)).padding([0, 18]).center_y(50).width(Length::Fill).style(|_| filled(well(), 25.0));
            row![pill, self.search_buttons(46.0)].spacing(10).align_y(Alignment::Center).into()
        } else {
            row![self.search_me(30.0, true), Space::new().width(Length::Fill), self.search_pins(), self.search_buttons(42.0)].spacing(12).align_y(Alignment::Center).into()
        };
        let foot = field.then(|| row![self.search_me(30.0, true), Space::new().width(Length::Fill), self.search_pins()].align_y(Alignment::Center));
        column![head, segments, container(self.search_results()).height(Length::Fill), foot].spacing(14).padding(iced::Padding { top: 22.0, bottom: 16.0, left: 24.0, right: 24.0 }).into()
    }

    fn search_rails(&self, field: bool) -> El<'_> {
        let side = self.config.search_categories.then(|| {
            container(column![self.search_rail(44.0, true), Space::new().height(Length::Fill), container(self.search_me(30.0, true)).padding([4, 10])])
                .padding(14)
                .width(212)
                .height(Length::Fill)
                .style(|_| filled(well(), iced::border::left(19)))
        });
        let heading = if self.search_power {
            "Power"
        } else if !self.query.trim().is_empty() {
            "Results"
        } else {
            self.search_category.map_or("Everything", Category::label)
        };
        let title = || text(heading).size(24).font(weight(Weight::Bold)).color(theme::text());
        let top = if field {
            row![container(self.search_field(17.0, false)).width(Length::Fill), self.search_buttons(42.0)]
        } else {
            row![container(title()).width(Length::Fill), self.search_buttons(42.0)]
        };
        let second = if field {
            row![title(), Space::new().width(Length::Fill), self.search_pins()]
        } else {
            row![self.search_pins()]
        };
        let main = column![
            container(top.spacing(12).align_y(Alignment::Center)).padding(iced::Padding { left: 26.0, right: 14.0, ..iced::Padding::ZERO }).center_y(68),
            container(second.align_y(Alignment::Center)).padding(iced::Padding { left: if field { 26.0 } else { 20.0 }, right: 20.0, bottom: 6.0, top: 0.0 }),
            container(self.search_results()).padding(iced::Padding { left: 12.0, right: 8.0, bottom: 10.0, top: 0.0 }).height(Length::Fill),
        ];
        row![side, main.width(Length::Fill)].into()
    }

    /// The bar becomes the field, and a shelf slides out of it across the whole screen.
    fn search_shelf(&self) -> El<'_> {
        responsive(move |size| {
            let top = self.config.bar_position == BarPosition::Top;
            let field_h = (theme::bar_height() as f32).max(56.0);
            let h = (field_h + 440.0).min(size.height * 0.8);
            let field = container(self.search_field(17.0, false)).padding([0, 30]).center_y(field_h);
            let wide = size.width >= 1000.0;
            let cats = (self.config.search_categories && size.width >= 720.0).then(|| container(self.search_rail(43.0, false)).width(180));
            let windows: Vec<(u32, usize)> = self
                .results
                .iter()
                .enumerate()
                .filter(|(_, r)| r.group == Group::Windows && self.browsing_all())
                .filter_map(|(i, r)| if let Action::Focus(id) = r.action { Some((id, i)) } else { None })
                .collect();
            let side = wide.then(|| {
                let mut open = column![container(text("Open now").size(13).font(weight(Weight::Medium)).color(theme::dim())).align_y(Alignment::Center).height(HEADING)].spacing(5);
                if self.windows.is_empty() {
                    open = open.push(text("Nothing is open").size(14).color(theme::dim()));
                }
                let shown: Vec<(u32, Option<usize>)> =
                    if self.browsing_all() { windows.iter().map(|(id, i)| (*id, Some(*i))).collect() } else { self.windows.iter().take(self.config.running_limit as usize).map(|w| (w.id, None)).collect() };
                for (id, at) in shown {
                    let Some(w) = self.windows.iter().find(|w| w.id == id) else { continue };
                    let lit = at == Some(self.selected);
                    let named = search::app_name(&self.apps, &w.app_id);
                    let words = column![
                        text(truncate(&named, 22)).size(14).font(weight(Weight::Medium)).color(theme::text()).wrapping(iced::widget::text::Wrapping::None),
                        (w.title != named).then(|| text(truncate(&w.title, 28)).size(12).color(theme::dim()).wrapping(iced::widget::text::Wrapping::None))
                    ]
                    .spacing(1);
                    let r = container(row![app_icon(&self.apps, &w.app_id, 30.0), words].spacing(13).align_y(Alignment::Center))
                        .padding([0, 13])
                        .height(52)
                        .width(Length::Fill)
                        .align_y(Alignment::Center)
                        .clip(true)
                        .style(move |_| filled(if lit { theme::surface2() } else { theme::card() }, 13.0));
                    let mut hit = mouse_area(r).on_press(Message::SearchWindow(id)).interaction(iced::mouse::Interaction::Pointer);
                    if let Some(i) = at {
                        hit = hit.on_enter(Message::Hover(i));
                    }
                    open = open.push(hit);
                }
                let open = scrollable(open).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(0).scroller_width(0))).height(Length::Fill);
                column![open, self.search_pins(), row![self.search_me(34.0, false), Space::new().width(Length::Fill), self.search_buttons(42.0)].align_y(Alignment::Center)].spacing(10).width(272)
            });
            // with no room beside, what's there goes under the apps
            let below = (!wide).then(|| row![self.search_me(30.0, false), self.search_pins(), Space::new().width(Length::Fill), self.search_buttons(40.0)].spacing(12).align_y(Alignment::Center));
            let body = container(row![cats, column![container(self.search_results()).height(Length::Fill), below].spacing(10).width(Length::Fill), side].spacing(26))
                .padding(iced::Padding { top: 14.0, bottom: 18.0, left: 18.0, right: 28.0 })
                .height(Length::Fill);
            let inside = if top { column![field, rule(), body] } else { column![body, rule(), field] };
            let radius: Radius = if top { iced::border::bottom(26) } else { iced::border::top(26) };
            let shelf = mouse_area(container(inside).width(Length::Fill).height(h).style(move |_| container::Style { border: Border { radius, ..Default::default() }, ..floating(26.0) })).on_press(Message::Noop);
            let shelf = reveal::reveal(shelf, self.search_ease()).from_bottom(!top);
            container(shelf).height(Length::Fill).align_y(if top { Alignment::Start } else { Alignment::End }).into()
        })
        .into()
    }

    /// The whole screen: a big field, the categories in a line, and results in big type.
    fn search_headline(&self) -> El<'_> {
        let cats = self.search_cats();
        let words = (!cats.is_empty()).then(|| {
            row(cats.into_iter().map(|(c, label, _, _, on)| {
                button(text(label).size(17).font(weight(Weight::Medium)))
                    .padding([8, 0])
                    .on_press(Message::SearchCategory(c))
                    .style(move |_, st| button::Style {
                        text_color: if on { theme::accent() } else if matches!(st, button::Status::Hovered) { theme::text() } else { theme::dim() },
                        ..Default::default()
                    })
                    .into()
            }))
            .spacing(24)
            .wrap()
        });
        let foot = row![self.search_me(34.0, true), Space::new().width(Length::Fill), self.search_pins(), Space::new().width(14), self.search_buttons(44.0)].align_y(Alignment::Center);
        let page = column![self.search_field(60.0, true), words, container(self.search_results()).padding([14, 0]).height(Length::Fill), foot].spacing(8);
        let page = mouse_area(container(page).max_width(928.0).width(Length::Fill)).on_press(Message::Noop);
        container(page).center_x(Length::Fill).height(Length::Fill).padding(iced::Padding { top: theme::bar_height() as f32 + 44.0, bottom: 28.0, left: 24.0, right: 24.0 }).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_runtime::user_interface::UserInterface;

    fn shell(style: SearchStyle) -> Shell {
        let mut sh = Shell::default();
        sh.config.search_style = style;
        sh
    }

    fn items(groups: &[(Group, usize)]) -> Vec<Item> {
        let app = |id: usize| App { id: id.to_string(), name: id.to_string(), generic: String::new(), keywords: String::new(), wm_class: String::new(), cmd: String::new(), terminal: false, icon: None, categories: vec![Category::Games] };
        let mut n = 0;
        let mut out = Vec::new();
        for (g, count) in groups {
            for mut i in search::in_category(&(n..n + count).map(app).collect::<Vec<_>>(), Category::Games) {
                i.group = *g;
                out.push(i);
            }
            n += count;
        }
        out
    }

    #[test]
    fn arrows_move_by_line() {
        // rows: one at a time, round the ends
        let mut sh = shell(SearchStyle::Slab);
        sh.results = items(&[(Group::Apps, 3)]);
        assert_eq!((sh.search_line(1), sh.search_line(-1)), (1, 2));
        // tiles, six to a line: down keeps its place along the line, or the last there is
        let mut sh = shell(SearchStyle::Grid);
        sh.results = items(&[(Group::Apps, 8), (Group::Files, 2)]);
        sh.selected = 1;
        assert_eq!(sh.search_line(1), 7);
        sh.selected = 4;
        assert_eq!(sh.search_line(1), 7);
        // then the files, a row each
        sh.selected = 7;
        assert_eq!(sh.search_line(1), 8);
        sh.selected = 9;
        assert_eq!(sh.search_line(1), 0);
        // nothing found
        sh.results.clear();
        assert_eq!(sh.search_line(1), 0);
    }

    /// Draws every style to pictures, with this computer's apps, to look at: run by hand with
    /// `--ignored` and TERN_SHOTS=a folder. Each is raw RGBA, 1280x800.
    #[test]
    #[ignore]
    fn pictures() {
        use iced::advanced::renderer::Headless;
        let dir = std::env::var("TERN_SHOTS").expect("TERN_SHOTS");
        let (w, h) = (1280u32, 800u32);
        let apps = search::load_apps();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut renderer = rt.block_on(<iced::Renderer as Headless>::new(theme::font(), iced::Pixels(theme::SIZE), Some("tiny-skia"))).expect("renderer");
        let shoot = |renderer: &mut iced::Renderer, sh: &mut Shell, name: &str| {
            theme::apply(&sh.config);
            let _ = sh.refresh();
            let size = iced::Size::new(w as f32, h as f32);
            let mut ui = UserInterface::build(sh.view_search(), size, iced_runtime::user_interface::Cache::new(), renderer);
            ui.draw(renderer, &iced::Theme::Dark, &iced::advanced::renderer::Style { text_color: theme::text() }, iced::mouse::Cursor::Unavailable);
            let px = renderer.screenshot(iced::Size::new(w, h), 1.0, Color::from_rgb8(0x1b, 0x36, 0x6b));
            std::fs::write(format!("{dir}/{name}.rgba"), px).unwrap();
        };
        let fresh = |style| {
            let mut sh = shell(style);
            sh.config = config::Config { search_style: style, ..config::Config::load() };
            sh.apps = apps.clone();
            sh.refresh_me();
            sh.windows = [("app.zen_browser.zen", "Tern Desktop - Zen"), ("dev.warp.Warp", "~/Projects/tern"), ("com.spotify.Client", "Spotify")]
                .iter()
                .enumerate()
                .map(|(i, (a, t))| Window { id: i as u32, title: t.to_string(), app_id: a.to_string(), activated: i == 0 })
                .collect();
            sh.skip_window = Some(0);
            sh
        };
        use SearchStyle::*;
        for style in [Slab, Grid, Rail, Shelf, Headline] {
            let mut sh = fresh(style);
            sh.config.search_position = SearchPosition::Middle;
            shoot(&mut renderer, &mut sh, &format!("{style:?}-all"));
            sh.search_category = Some(Category::Games);
            shoot(&mut renderer, &mut sh, &format!("{style:?}-games"));
            sh.search_category = None;
            sh.query = "set".into();
            shoot(&mut renderer, &mut sh, &format!("{style:?}-typed"));
            let mut sh = fresh(style);
            sh.config.search_position = SearchPosition::Bar;
            shoot(&mut renderer, &mut sh, &format!("{style:?}-bar"));
            sh.config.bar_position = BarPosition::Bottom;
            sh.config.mode = config::Mode::Light;
            sh.search_power = true;
            shoot(&mut renderer, &mut sh, &format!("{style:?}-light"));
        }
    }
}
