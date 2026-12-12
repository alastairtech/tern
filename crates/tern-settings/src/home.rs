//! Home, where Tern Settings opens: a search over every setting, a line about this computer,
//! and the pages in their three groups. Every other page has a bar on top leading back here.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Length};
use tern_common::settings_index::{self as index, Group, Hit};

use crate::ui::{self, El};
use crate::{Message, Page, laptop, system};

/// The search field, to focus it from code.
pub const SEARCH_ID: &str = "tern-settings-search";

/// How many hits the search lists.
const MAX_HITS: usize = 12;

/// The settings matching the query, best first.
pub fn hits(query: &str) -> Vec<Hit> {
    index::search(query).into_iter().take(MAX_HITS).collect()
}

/// The page a hit opens.
pub fn page_of(hit: &Hit) -> Page {
    Page::from_arg(hit.page.arg).unwrap_or(Page::Home)
}

fn search_field(query: &str, placeholder: &str, width: f32) -> El {
    let field = text_input(placeholder, query)
        .id(SEARCH_ID)
        .on_input(Message::Search)
        .on_submit(Message::SearchSubmit)
        .size(ui::SIZE + 1.0)
        .padding([9, 12])
        .style(ui::input_style(false));
    row![text("⌕").size(ui::SIZE + 4.0).color(ui::dim()), field].spacing(8).align_y(Alignment::Center).width(width).into()
}

/// The bar above every page but Home: back to Home, the page's group, and the search.
pub fn top_bar(page: Page, query: &str) -> El {
    let group = page.info().map(|i| i.group.name()).unwrap_or("");
    let back = button(row![text("←").color(ui::accent()), text("Settings").color(ui::text_colour())].spacing(8))
        .padding([7, 12])
        .on_press(Message::Page(Page::Home))
        .style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) { ui::surface2() } else { ui::surface() }.into()),
            border: Border { color: ui::line(), width: 1.0, radius: 8.0.into() },
            ..Default::default()
        });
    container(
        row![back, text(format!("{group} ›")).color(ui::dim()), text(page.name()).color(ui::text_colour()), Space::new().width(Length::Fill), search_field(query, "Search settings", 260.0)]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding([12, 20])
    .width(Length::Fill)
    .style(|_| container::Style { background: Some(ui::sidebar().into()), border: Border { color: ui::line(), width: 0.0, radius: 0.0.into() }, ..Default::default() })
    .into()
}

/// Home: the title and search, then either the search's hits or this computer and the groups.
pub fn view(query: &str, info: &Option<system::Info>) -> El {
    let head = row![
        iced::widget::image(crate::LOGO.clone()).width(40).height(40),
        text("Tern Settings").size(22).font(ui::mono()).color(ui::accent()),
        Space::new().width(Length::Fill),
        search_field(query, "Search settings, like “gaps” or “firewall”", 420.0),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let body = if query.trim().is_empty() { column![computer(info), groups()].spacing(18).into() } else { results(query) };
    column![head, body].spacing(22).into()
}

/// A link-like row: a name over a dim line, lit when `lit`.
fn entry(name: String, sub: String, lit: bool, msg: Message) -> El {
    button(column![text(name).color(ui::text_colour()), text(sub).size(ui::SIZE - 2.0).color(ui::dim()).wrapping(iced::widget::text::Wrapping::None)].spacing(2).clip(true))
        .width(Length::Fill)
        .padding([8, 10])
        .on_press(msg)
        .style(move |_, st| button::Style {
            background: Some(
                if lit {
                    Color { a: 0.14, ..ui::accent() }
                } else if matches!(st, button::Status::Hovered) {
                    ui::surface2()
                } else {
                    Color::TRANSPARENT
                }
                .into(),
            ),
            border: Border { color: if lit { Color { a: 0.5, ..ui::accent() } } else { Color::TRANSPARENT }, width: 1.0, radius: 8.0.into() },
            ..Default::default()
        })
        .into()
}

/// This computer, drawn: a laptop in exploded view with its figures, each part leading to its page.
fn computer(info: &Option<system::Info>) -> El {
    let details = button(text("Details →").color(ui::accent())).padding([4, 8]).on_press(Message::Page(Page::System)).style(|_, st| button::Style {
        background: matches!(st, button::Status::Hovered).then(|| ui::surface2().into()),
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    });
    let head = row![container(ui::section("THIS COMPUTER")).width(Length::Fill), details].align_y(Alignment::Center);
    let drawing = iced::widget::canvas(laptop::Laptop { spec: laptop::Spec::of(info) }).width(Length::Fill).height(laptop::HEIGHT);
    container(column![head, drawing].spacing(6))
        .padding([12, 16])
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(ui::sidebar().into()), border: Border { color: ui::line(), width: 1.0, radius: 12.0.into() }, ..Default::default() })
        .into()
}

/// A row as tall as an entry, showing nothing.
fn blank() -> El {
    container(column![text(" "), text(" ").size(ui::SIZE - 2.0)].spacing(2)).padding([8, 10]).into()
}

/// The pages, three groups side by side, all as tall as the longest: blurbs are one line, so
/// every row is the same height, and shorter groups get blank rows.
fn groups() -> El {
    let count = |g: Group| index::PAGES.iter().filter(|p| p.group == g && p.arg != "system").count();
    let most = Group::ALL.into_iter().map(count).max().unwrap_or(0);
    let mut cols = row![].spacing(14);
    for g in Group::ALL {
        let mut list = column![container(ui::section(&g.name().to_uppercase())).padding([0, 10])].spacing(2);
        // This computer is the drawing above, not one of the list
        for p in index::PAGES.iter().filter(|p| p.group == g && p.arg != "system") {
            let Some(page) = Page::from_arg(p.arg) else { continue };
            list = list.push(entry(p.name.to_string(), p.short.to_string(), false, Message::Page(page)));
        }
        // invisible rows to match the longest group (stretching the card doesn't work in a scrolling page)
        for _ in count(g)..most {
            list = list.push(blank());
        }
        cols = cols.push(
            container(list)
                .padding([14, 8])
                .width(Length::FillPortion(1))
                .style(|_| container::Style { background: Some(ui::surface().into()), border: Border { color: ui::line(), width: 1.0, radius: 12.0.into() }, ..Default::default() }),
        );
    }
    cols.into()
}

/// What the search found; Enter opens the first.
fn results(query: &str) -> El {
    let hits = hits(query);
    if hits.is_empty() {
        return text(format!("No setting matches “{}”", query.trim())).color(ui::dim()).into();
    }
    let mut list = column![container(ui::section("SETTINGS")).padding([0, 10])].spacing(2);
    for (i, h) in hits.iter().enumerate() {
        list = list.push(entry(h.name().to_string(), h.place(), i == 0, Message::Page(page_of(h))));
    }
    list = list.push(container(text("Enter opens the first · Esc clears").size(ui::SIZE - 2.0).color(ui::dim())).padding([8, 10]));
    ui::card(container(list).padding([10, 0]))
}
