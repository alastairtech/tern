//! The Changelog dialog: CHANGELOG.md from the top of the checkout, built in, so it's the
//! changelog of the Tern that's installed. Only the few kinds of line the file uses are drawn:
//! the title, dated headings, paragraphs and bullet points, with **bold** and `code`.
//!
//! A bullet point can end with a comment, hidden on GitHub, naming the place on the desktop
//! where its change is: the dialog gives it a "See the change" button that opens it.
//!
//!   <!-- see: settings network -->         a Tern Settings page
//!   <!-- see: shell switcher show -->      a `tern-shell msg` command (the overview here)
//!   <!-- see: osk show -->                 the on-screen keyboard (show or emoji)
//!   <!-- see: app updates -->              this app's own Updates page (or settings)

use iced::widget::{Space, column, container, rich_text, row, span, text};
use iced::{Alignment, Border, Color, Font, Length};

use crate::ui::{self, El};

pub const TEXT: &str = include_str!("../../../CHANGELOG.md");

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Title(String),
    Heading(String),
    Para(Vec<Run>),
    Item(Vec<Run>, Option<See>),
}

/// Where on the desktop a change can be seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum See {
    /// A Tern Settings page, by its name on the command line.
    Settings(String),
    /// A `tern-shell msg` command, such as `switcher show` for the overview.
    Shell(Vec<String>),
    /// The on-screen keyboard: `show` or `emoji`.
    Osk(String),
    /// A page of this app: `updates` or `settings`.
    App(String),
}

impl See {
    /// From a comment's words after `see:`; None for anything else.
    fn parse(words: &str) -> Option<See> {
        let mut w = words.split_whitespace();
        let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-*+/^.()%".contains(c));
        let see = match w.next()? {
            "settings" => See::Settings(w.next().filter(|p| plain(p))?.to_string()),
            "shell" => {
                let args: Vec<String> = w.by_ref().map(str::to_string).collect();
                if args.is_empty() || args.len() > 3 || !args.iter().all(|a| plain(a)) {
                    return None;
                }
                return Some(See::Shell(args));
            }
            "osk" => See::Osk(w.next().filter(|c| matches!(*c, "show" | "emoji"))?.to_string()),
            "app" => See::App(w.next().filter(|v| matches!(*v, "updates" | "settings"))?.to_string()),
            _ => return None,
        };
        w.next().is_none().then_some(see)
    }
}

/// A line without its `<!-- see: … -->` comment, and where that points.
fn split_see(l: &str) -> (&str, Option<See>) {
    let Some(i) = l.find("<!--") else { return (l, None) };
    let inner = l[i + 4..].split("-->").next().unwrap_or("").trim();
    let see = inner.strip_prefix("see:").and_then(|w| See::parse(w.trim()));
    (l[..i].trim_end(), see)
}

/// A piece of a line, plain, bold or code.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub code: bool,
}

/// The file's lines as blocks; a paragraph's lines run together.
pub fn parse(md: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, out: &mut Vec<Block>| {
        if !para.trim().is_empty() {
            out.push(Block::Para(runs(para.trim())));
        }
        para.clear();
    };
    for line in md.lines() {
        let l = line.trim_end();
        if l.trim_start().starts_with("<!--") {
            // a note for whoever edits the file
            continue;
        }
        if let Some(t) = l.strip_prefix("# ") {
            flush(&mut para, &mut out);
            out.push(Block::Title(t.trim().into()));
        } else if let Some(t) = l.strip_prefix("## ").or_else(|| l.strip_prefix("### ")) {
            flush(&mut para, &mut out);
            out.push(Block::Heading(t.trim().into()));
        } else if let Some(t) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            flush(&mut para, &mut out);
            let (t, see) = split_see(t.trim());
            out.push(Block::Item(runs(t), see));
        } else if l.trim().is_empty() {
            flush(&mut para, &mut out);
        } else if let (Some(Block::Item(r, see)), true) = (out.last_mut(), para.is_empty() && line.starts_with("  ")) {
            // a bullet point carried on to the next line
            let (t, s) = split_see(l.trim());
            r.push(Run { text: " ".into(), bold: false, code: false });
            r.extend(runs(t));
            if s.is_some() {
                *see = s;
            }
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(l.trim());
        }
    }
    flush(&mut para, &mut out);
    out
}

/// `**bold**` and `` `code` `` in a line.
fn runs(s: &str) -> Vec<Run> {
    let mut out = Vec::new();
    let (mut bold, mut code) = (false, false);
    let mut cur = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if !code && rest.starts_with("**") {
            if !cur.is_empty() {
                out.push(Run { text: std::mem::take(&mut cur), bold, code });
            }
            bold = !bold;
            rest = &rest[2..];
        } else if rest.starts_with('`') {
            if !cur.is_empty() {
                out.push(Run { text: std::mem::take(&mut cur), bold, code });
            }
            code = !code;
            rest = &rest[1..];
        } else {
            let c = rest.chars().next().unwrap();
            cur.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !cur.is_empty() {
        out.push(Run { text: cur, bold, code });
    }
    out
}

fn line(r: &[Run]) -> El {
    let strong = Font { weight: iced::font::Weight::Semibold, ..ui::font() };
    let spans: Vec<_> = r
        .iter()
        .map(|r| {
            let s = span(r.text.clone()).color(if r.bold { ui::text_colour() } else { Color { a: 0.82, ..ui::text_colour() } });
            if r.code {
                s.font(ui::mono()).color(ui::accent())
            } else if r.bold {
                s.font(strong)
            } else {
                s
            }
        })
        .collect();
    rich_text(spans).on_link_click(|_: ()| crate::Message::Noop).width(Length::Fill).into()
}

/// The changelog, laid out for the dialog (without its title and opening paragraph, which
/// the dialog has its own of).
pub fn view() -> El {
    let mut col = column![].spacing(10);
    let mut first_heading = true;
    for b in parse(TEXT) {
        let el: El = match b {
            Block::Title(_) => continue,
            Block::Heading(h) => {
                let gap = if first_heading { 4.0 } else { 14.0 };
                first_heading = false;
                column![
                    Space::new().height(gap),
                    text(heading(&h)).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::accent()),
                    container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(ui::line())),
                ]
                .spacing(6)
                .into()
            }
            // the opening paragraph is for GitHub: the dialog has its own line under the title
            Block::Para(_) if first_heading => continue,
            Block::Para(r) => line(&r),
            Block::Item(r, see) => row![
                // a dot in the accent, level with the first line
                column![
                    Space::new().height(7),
                    container(Space::new().width(6).height(6)).style(|_| container::Style {
                        background: Some(Color { a: 0.8, ..ui::accent() }.into()),
                        border: Border { radius: 3.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ],
                match see {
                    Some(see) => column![line(&r), ui::action("See the change", Some(crate::Message::SeeChange(see)))].spacing(8).into(),
                    None => line(&r),
                }
            ]
            .spacing(12)
            .align_y(Alignment::Start)
            .padding(iced::Padding { left: 2.0, ..Default::default() })
            .into(),
        };
        col = col.push(el);
    }
    col.into()
}

/// A heading in small capitals, its version left as it is: "v0.1.4 · 21 DECEMBER 2026".
fn heading(h: &str) -> String {
    match h.split_once(' ') {
        Some((v, rest)) if v.starts_with('v') && v[1..].starts_with(|c: char| c.is_ascii_digit()) => format!("{v} {}", rest.to_uppercase()),
        _ if h.starts_with('v') && h[1..].starts_with(|c: char| c.is_ascii_digit()) => h.to_string(),
        _ => h.to_uppercase(),
    }
}

/// The title on the file's first line.
pub fn title() -> String {
    parse(TEXT).into_iter().find_map(|b| if let Block::Title(t) = b { Some(t) } else { None }).unwrap_or_else(|| "Changelog".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_changelog() {
        let blocks = parse(TEXT);
        assert!(matches!(blocks.first(), Some(Block::Title(_))));
        assert!(blocks.iter().filter(|b| matches!(b, Block::Item(..))).count() >= 10);
        // every place an entry points to is one the dialog understands
        let marked = TEXT.lines().filter(|l| l.starts_with("- ") && l.contains("<!-- see:")).count();
        assert_eq!(blocks.iter().filter(|b| matches!(b, Block::Item(_, Some(_)))).count(), marked);
        assert!(blocks.iter().any(|b| matches!(b, Block::Heading(_))));
    }

    #[test]
    fn bold_and_code() {
        let r = runs("**New.** Type `2 + 2` now");
        assert_eq!(r.iter().map(|r| (r.text.as_str(), r.bold, r.code)).collect::<Vec<_>>(), [("New.", true, false), (" Type ", false, false), ("2 + 2", false, true), (" now", false, false)]);
    }

    #[test]
    fn headings_keep_their_version() {
        assert_eq!(heading("v0.1.4 · 21 December 2026"), "v0.1.4 · 21 DECEMBER 2026");
        assert_eq!(heading("21 December 2026"), "21 DECEMBER 2026");
        assert_eq!(heading("v0.2.0"), "v0.2.0");
    }

    #[test]
    fn a_paragraph_runs_on() {
        assert_eq!(parse("one\ntwo\n\n- item"), [Block::Para(runs("one two")), Block::Item(runs("item"), None)]);
    }

    #[test]
    fn where_to_see_it() {
        let b = parse("<!-- a note -->\n- **New.** Thing <!-- see: settings network -->\n- Other <!-- see: shell switcher show -->\n- Bad <!-- see: rm -rf -->");
        assert_eq!(
            b,
            [
                Block::Item(runs("**New.** Thing"), Some(See::Settings("network".into()))),
                Block::Item(runs("Other"), Some(See::Shell(vec!["switcher".into(), "show".into()]))),
                Block::Item(runs("Bad"), None),
            ]
        );
        assert_eq!(See::parse("osk emoji"), Some(See::Osk("emoji".into())));
        assert_eq!(See::parse("osk; rm"), None);
        assert_eq!(See::parse("settings a b"), None);
    }
}
