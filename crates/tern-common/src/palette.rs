//! Tern's colours in each mode (dark, dim, light), shared by UniBar and Tern Settings. The
//! lock screen stays dark: its clock sits straight on the darkened wallpaper.

use serde::{Deserialize, Serialize};

/// How light Tern's panels, bar and settings are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Dark,
    /// Dark, but softer: slate grey instead of near black.
    Dim,
    Light,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Light, Mode::Dim, Mode::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Dark => "Dark",
            Mode::Dim => "Dim",
            Mode::Light => "Light",
        }
    }

    pub fn is_light(self) -> bool {
        self == Mode::Light
    }

    pub fn palette(self) -> &'static Palette {
        match self {
            Mode::Dark => &DARK,
            Mode::Dim => &DIM,
            Mode::Light => &LIGHT,
        }
    }

    /// Tell apps whether Tern is light or dark: GNOME's colour scheme, which GTK, libadwaita
    /// and the desktop portal pass on, and GTK 3's Adwaita theme when that's the one in use (a
    /// theme someone chose themselves is left alone). Runs in the background; without gsettings
    /// it does nothing.
    pub fn tell_apps(self) {
        std::thread::spawn(move || {
            let set = |key: &str, value: &str| {
                let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.interface", key, value]).status();
            };
            set("color-scheme", if self.is_light() { "default" } else { "prefer-dark" });
            if let Ok(out) = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "gtk-theme"]).output() {
                let now = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
                if now == "Adwaita" || now == "Adwaita-dark" {
                    set("gtk-theme", if self.is_light() { "Adwaita" } else { "Adwaita-dark" });
                }
            }
        });
    }

    /// For keeping the mode in an atomic.
    pub fn to_u8(self) -> u8 {
        self as u8
    }
    pub fn from_u8(v: u8) -> Mode {
        match v {
            1 => Mode::Dim,
            2 => Mode::Light,
            _ => Mode::Dark,
        }
    }
}

/// One mode's colours, as 0xrrggbb.
#[derive(Debug, PartialEq, Eq)]
pub struct Palette {
    /// The bar, menus and the settings window's background.
    pub panel: u32,
    /// Tern Settings' page list.
    pub sidebar: u32,
    /// Cards and fields.
    pub surface: u32,
    /// Hovered and chosen rows.
    pub surface2: u32,
    /// Edges and dividers.
    pub line: u32,
    pub text: u32,
    /// Labels and quieter text in UniBar.
    pub dim: u32,
    /// Hints in Tern Settings, a step quieter than `dim`.
    pub faint: u32,
    /// Secondary text on the side panel's cards: between `text` and `dim`.
    pub soft: u32,
    /// The side panel's cards, a step above the panel, and their edge.
    pub card: u32,
    pub card_line: u32,
    /// The veil over the desktop behind the overview and dialogs.
    pub scrim: u32,
    pub error: u32,
    /// Warnings short of an error: a low battery.
    pub warning: u32,
}

pub const DARK: Palette = Palette {
    panel: 0x0d1117,
    sidebar: 0x111720,
    surface: 0x1b222c,
    surface2: 0x232c38,
    line: 0x2e3947,
    text: 0xc9d2de,
    dim: 0x8b98aa,
    faint: 0x6f7d8f,
    soft: 0xa3aebd,
    card: 0x161c25,
    card_line: 0x232c38,
    scrim: 0x05080c,
    error: 0xe86868,
    warning: 0xe8c25a,
};

pub const DIM: Palette = Palette {
    panel: 0x1e242c,
    sidebar: 0x222932,
    surface: 0x2a313b,
    surface2: 0x343c47,
    line: 0x414b57,
    text: 0xd3dae3,
    dim: 0x9ca8b7,
    faint: 0x8693a3,
    soft: 0xb3bdc9,
    card: 0x262d36,
    card_line: 0x343c47,
    scrim: 0x10141a,
    error: 0xee7b7b,
    warning: 0xedcb6f,
};

pub const LIGHT: Palette = Palette {
    panel: 0xf4f6f9,
    sidebar: 0xeaeef2,
    surface: 0xffffff,
    surface2: 0xe6eaf0,
    line: 0xd2d9e1,
    text: 0x1f2630,
    dim: 0x566170,
    faint: 0x657182,
    soft: 0x3b4553,
    card: 0xffffff,
    card_line: 0xdce2e9,
    scrim: 0xe8ecf1,
    error: 0xc53b3b,
    warning: 0xa97c06,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio between two colours.
    fn contrast(a: u32, b: u32) -> f64 {
        let lum = |c: u32| {
            let ch = |v: u32| {
                let s = v as f64 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch((c >> 16) & 0xff) + 0.7152 * ch((c >> 8) & 0xff) + 0.0722 * ch(c & 0xff)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_is_readable_in_every_mode() {
        for m in Mode::ALL {
            let p = m.palette();
            for bg in [p.panel, p.surface, p.card, p.surface2] {
                assert!(contrast(p.text, bg) >= 7.0, "{m:?} text on {bg:06x}");
                assert!(contrast(p.dim, bg) >= 4.5, "{m:?} dim on {bg:06x}");
                assert!(contrast(p.soft, bg) >= 4.5, "{m:?} soft on {bg:06x}");
            }
            // hints are small but sit on the panel and cards, not on hovered rows
            for bg in [p.panel, p.surface, p.sidebar] {
                assert!(contrast(p.faint, bg) >= 3.5, "{m:?} faint on {bg:06x}");
            }
        }
    }

    #[test]
    fn mode_round_trips() {
        for m in Mode::ALL {
            assert_eq!(Mode::from_u8(m.to_u8()), m);
        }
    }
}
