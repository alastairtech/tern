//! What the keys are and what they say.
//!
//! The letter rows are keys by position (evdev codes), so they follow the keyboard layout in use:
//! QWERTZ, AZERTY, ñ, ö, å… each key is labelled with what the layout gives it. The symbol rows
//! are characters, each typed with whichever key and level (Shift, AltGr) gives it in the layout;
//! one the layout can't type is shown dimmed. The keymap is the seat's own (the compositor sends
//! it), so labels and typing match the physical keyboard exactly.

use xkbcommon::xkb;

/// evdev key codes (linux/input-event-codes.h).
pub mod code {
    pub const ESC: u32 = 1;
    pub const BACKSPACE: u32 = 14;
    pub const TAB: u32 = 15;
    pub const ENTER: u32 = 28;
    pub const LEFTCTRL: u32 = 29;
    pub const LEFTSHIFT: u32 = 42;
    pub const LEFTALT: u32 = 56;
    pub const SPACE: u32 = 57;
    pub const RIGHTALT: u32 = 100;
    pub const HOME: u32 = 102;
    pub const UP: u32 = 103;
    pub const PAGEUP: u32 = 104;
    pub const LEFT: u32 = 105;
    pub const RIGHT: u32 = 106;
    pub const END: u32 = 107;
    pub const DOWN: u32 = 108;
    pub const PAGEDOWN: u32 = 109;
    pub const DELETE: u32 = 111;
    pub const LEFTMETA: u32 = 125;
}

/// The keyboard layout: the seat's keymap and the layout (group) in use.
pub struct Layout {
    keymap: xkb::Keymap,
    pub group: u32,
}

impl std::fmt::Debug for Layout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Layout(group {})", self.group)
    }
}

/// A keysym with no text of its own (a dead key): what to show for it.
fn dead_label(name: &str) -> Option<&'static str> {
    Some(match name.strip_prefix("dead_")? {
        "grave" => "`",
        "acute" => "´",
        "circumflex" => "^",
        "tilde" => "~",
        "diaeresis" => "¨",
        "cedilla" => "¸",
        "ring" => "°",
        "caron" => "ˇ",
        "macron" => "¯",
        "breve" => "˘",
        "abovedot" => "˙",
        "doubleacute" => "˝",
        "ogonek" => "˛",
        _ => return None,
    })
}

impl Layout {
    pub fn from_string(keymap: &str) -> Option<Layout> {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_string(&ctx, keymap.to_string(), xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
        Some(Layout { keymap, group: 0 })
    }

    /// The layout given by names (a stand-in until the seat's keymap comes, and for tests).
    pub fn from_names(layout: &str, variant: &str) -> Option<Layout> {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&ctx, "", "", layout, variant, None, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
        Some(Layout { keymap, group: 0 })
    }

    pub fn groups(&self) -> u32 {
        self.keymap.num_layouts()
    }

    fn syms(&self, code: u32, level: u32) -> &[xkb::Keysym] {
        let key = xkb::Keycode::new(code + 8);
        let group = self.group.min(self.keymap.num_layouts_for_key(key).saturating_sub(1));
        self.keymap.key_get_syms_by_level(key, group, level)
    }

    /// The text a key gives at a level (0 plain, 1 Shift, 2 AltGr, 3 both), or what to show for a
    /// dead key; empty for none.
    pub fn label(&self, code: u32, level: u32) -> String {
        let Some(sym) = self.syms(code, level).first().copied() else { return String::new() };
        let t = xkb::keysym_to_utf8(sym);
        if !t.is_empty() && !t.chars().any(char::is_control) {
            return t;
        }
        dead_label(&xkb::keysym_get_name(sym)).unwrap_or_default().to_string()
    }

    /// The key and level that type a character in this layout, the plainest first. Only keys an
    /// X11 app can be sent too (evdev codes to 247: X keycodes stop at 255).
    pub fn find(&self, ch: char) -> Option<(u32, u32)> {
        let want = ch.to_string();
        let (min, max) = (self.keymap.min_keycode().raw(), self.keymap.max_keycode().raw().min(255));
        for level in 0..4 {
            for kc in min.max(9)..=max {
                let code = kc - 8;
                let key = xkb::Keycode::new(kc);
                let group = self.group.min(self.keymap.num_layouts_for_key(key).saturating_sub(1));
                if level >= self.keymap.num_levels_for_key(key, group) {
                    continue;
                }
                if self.syms(code, level).first().is_some_and(|s| xkb::keysym_to_utf8(*s) == want) {
                    return Some((code, level));
                }
            }
        }
        None
    }
}

/// The keys held to type at a level: Shift for 1, AltGr for 2, both for 3.
pub fn level_mods(level: u32) -> &'static [u32] {
    match level {
        1 => &[code::LEFTSHIFT],
        2 => &[code::RIGHTALT],
        3 => &[code::LEFTSHIFT, code::RIGHTALT],
        _ => &[],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Letters,
    Symbols,
    More,
    /// Digits, for number and phone fields.
    Numbers,
    /// The emoji picker (laid out apart, in main.rs).
    Emoji,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// A key by position: its label comes from the layout, Shift applies.
    Code(u32),
    /// A character, typed however the layout types it.
    Char(char),
    /// A key with a name of its own (Backspace, arrows…): code and label.
    Special(u32, &'static str),
    Shift,
    Ctrl,
    Alt,
    /// The Super (Windows) key, for the next key: Super+T and the like.
    Super,
    /// ↑ over ↓ in one key's room, as on a laptop.
    UpDown,
    Space,
    Page(Page),
    Hide,
}

impl Action {
    /// Held down, it types again and again.
    pub fn repeats(self) -> bool {
        matches!(self, Action::Code(_) | Action::Char(_) | Action::Special(..) | Action::Space)
    }

    /// The half of a split key that was pressed (UpDown: 0 the top, 1 the bottom).
    pub fn half(self, sub: u8) -> Action {
        match self {
            Action::UpDown if sub == 0 => Action::Special(code::UP, "↑"),
            Action::UpDown => Action::Special(code::DOWN, "↓"),
            a => a,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub action: Action,
    /// In units of an ordinary key.
    pub width: f32,
}

const fn k(action: Action, width: f32) -> Key {
    Key { action, width }
}

fn codes(r: std::ops::RangeInclusive<u32>) -> impl Iterator<Item = Key> {
    r.map(|c| k(Action::Code(c), 1.0))
}

fn chars(s: &str) -> impl Iterator<Item = Key> + '_ {
    s.chars().map(|c| k(Action::Char(c), 1.0))
}

const BACKSPACE: Key = k(Action::Special(code::BACKSPACE, "⌫"), 1.5);
const ENTER: Key = k(Action::Special(code::ENTER, "⏎"), 1.5);

/// The bottom row, the same on every page but the first key.
fn bottom(first: Key) -> Vec<Key> {
    vec![
        first,
        k(Action::Ctrl, 1.0),
        k(Action::Super, 1.0),
        k(Action::Alt, 1.0),
        k(Action::Space, 3.5),
        k(Action::Special(code::LEFT, "←"), 1.0),
        k(Action::UpDown, 1.0),
        k(Action::Special(code::RIGHT, "→"), 1.0),
        k(Action::Hide, 1.5),
    ]
}

/// A page's rows, top to bottom.
pub fn rows(page: Page) -> Vec<Vec<Key>> {
    let to = |p: Page, label: f32| k(Action::Page(p), label);
    match page {
        // the letter keys of a PC keyboard, by position: Q to ], A to ', Z to /
        Page::Letters => vec![
            codes(16..=26).chain([BACKSPACE]).collect(),
            codes(30..=40).chain([ENTER]).collect(),
            [k(Action::Shift, 1.5)].into_iter().chain(codes(44..=53)).chain([to(Page::Emoji, 1.0)]).collect(),
            bottom(to(Page::Symbols, 1.5)),
        ],
        Page::Symbols => vec![
            chars("1234567890").chain([k(Action::Char('-'), 1.0), BACKSPACE]).collect(),
            chars("@#$%&*()'\"").chain([k(Action::Char('+'), 1.0), ENTER]).collect(),
            [to(Page::More, 1.5)].into_iter().chain(chars("=/:;!?,._|")).chain([to(Page::More, 1.0)]).collect(),
            bottom(to(Page::Letters, 1.5)),
        ],
        Page::More => vec![
            [k(Action::Special(code::ESC, "Esc"), 1.0), k(Action::Special(code::TAB, "Tab"), 1.0)]
                .into_iter()
                .chain(chars("~`|\\^{}[]"))
                .chain([BACKSPACE])
                .collect(),
            chars("<>€£°§").chain([
                k(Action::Special(code::HOME, "Home"), 1.0),
                k(Action::Special(code::END, "End"), 1.0),
                k(Action::Special(code::PAGEUP, "PgUp"), 1.0),
                k(Action::Special(code::PAGEDOWN, "PgDn"), 1.0),
                k(Action::Special(code::DELETE, "Del"), 1.0),
                ENTER,
            ])
            .collect(),
            [to(Page::Symbols, 1.5)].into_iter().chain(chars("¡¿«»µ×÷±¬¦")).chain([to(Page::Symbols, 1.0)]).collect(),
            bottom(to(Page::Letters, 1.5)),
        ],
        Page::Numbers => vec![
            chars("123").chain([k(Action::Char('-'), 1.0), BACKSPACE]).collect(),
            chars("456").chain([k(Action::Char('+'), 1.0), ENTER]).collect(),
            chars("789.").chain([k(Action::Special(code::LEFT, "←"), 1.5)]).collect(),
            vec![to(Page::Letters, 1.0), k(Action::Char(','), 1.0), k(Action::Char('0'), 1.0), k(Action::Char('*'), 1.0), k(Action::Hide, 1.5)],
        ],
        // its own layout (main.rs), but as tall as the others
        Page::Emoji => rows(Page::Letters),
    }
}

/// A page's rows for the lock and login screens: a password field has no use for Ctrl, Alt,
/// Super, arrows or emoji, so the bottom row is the page key, a wide space bar and Hide, and the
/// emoji key is a second Shift.
pub fn rows_in(page: Page, in_app: bool) -> Vec<Vec<Key>> {
    let mut rows = rows(page);
    if !in_app {
        return rows;
    }
    for row in &mut rows {
        for k in row.iter_mut() {
            if k.action == Action::Page(Page::Emoji) {
                k.action = Action::Shift;
            }
        }
    }
    if let Some(last) = rows.last_mut() {
        if last.iter().any(|k| k.action == Action::Ctrl) {
            *last = vec![last[0], k(Action::Space, 9.5), k(Action::Hide, 1.5)];
        }
    }
    rows
}

/// The widest row of a page, in key units.
pub fn width(page: Page) -> f32 {
    rows(page).iter().map(|r| r.iter().map(|k| k.width).sum::<f32>()).fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_even() {
        for in_app in [false, true] {
            for page in [Page::Letters, Page::Symbols, Page::More, Page::Numbers] {
                let widths: Vec<f32> = rows_in(page, in_app).iter().map(|r| r.iter().map(|k| k.width).sum()).collect();
                assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01), "{page:?} {in_app}: {widths:?}");
            }
        }
        // no keys a password field can't use
        let all: Vec<Action> = rows_in(Page::Letters, true).concat().iter().map(|k| k.action).collect();
        assert!(!all.contains(&Action::Ctrl) && !all.contains(&Action::Page(Page::Emoji)) && !all.contains(&Action::UpDown));
    }

    // these need the system's xkb data (xkeyboard-config), as the compositor does
    #[test]
    fn labels_follow_the_layout() {
        let Some(us) = Layout::from_names("us", "") else { return };
        assert_eq!(us.label(16, 0), "q");
        assert_eq!(us.label(16, 1), "Q");
        assert_eq!(us.label(39, 0), ";");
        let Some(de) = Layout::from_names("de", "") else { return };
        assert_eq!(de.label(21, 0), "z", "QWERTZ");
        assert_eq!(de.label(39, 0), "ö");
        let Some(fr) = Layout::from_names("fr", "") else { return };
        assert_eq!(fr.label(16, 0), "a", "AZERTY");
    }

    #[test]
    fn finds_characters() {
        let Some(us) = Layout::from_names("us", "") else { return };
        assert_eq!(us.find('a'), Some((30, 0)));
        assert_eq!(us.find('@'), Some((3, 1)));
        assert_eq!(us.find('€'), None);
        let Some(fr) = Layout::from_names("fr", "") else { return };
        // AZERTY: digits need Shift
        assert_eq!(fr.find('1'), Some((2, 1)));
        // and € is AltGr+E
        assert_eq!(fr.find('€').map(|f| f.1), Some(2));
    }
}
