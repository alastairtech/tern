//! UniBar settings, stored in ~/.config/tern/unibar.toml and changed from the settings window.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
pub use tern_common::palette::Mode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    Amber,
    Teal,
    Blue,
    Rose,
    Green,
    Red,
    Coral,
    Yellow,
    Mint,
    Violet,
    Orchid,
    /// The colour in `Config::custom_accent`.
    Custom,
}

impl Accent {
    /// The built-in colours, in the order the settings window shows them.
    pub const PRESETS: [Accent; 11] = [
        Accent::Amber,
        Accent::Yellow,
        Accent::Green,
        Accent::Mint,
        Accent::Teal,
        Accent::Blue,
        Accent::Violet,
        Accent::Orchid,
        Accent::Rose,
        Accent::Red,
        Accent::Coral,
    ];

    /// The colour of a built-in accent; `None` for `Custom`.
    pub fn preset_rgb(self) -> Option<u32> {
        Some(match self {
            Accent::Amber => 0xf0a64a,
            Accent::Teal => 0x5cc8c2,
            Accent::Blue => 0x6aa7f8,
            Accent::Rose => 0xec7a9c,
            Accent::Green => 0x8ccf7e,
            Accent::Red => 0xe86868,
            Accent::Coral => 0xf28c6c,
            Accent::Yellow => 0xe6cf62,
            Accent::Mint => 0x6fd8b0,
            Accent::Violet => 0xa891f5,
            Accent::Orchid => 0xd683e0,
            Accent::Custom => return None,
        })
    }
}

/// Parse a hex colour: `#rrggbb`, `rrggbb`, `#rgb` or `rgb`.
pub fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match h.len() {
        6 => u32::from_str_radix(h, 16).ok(),
        3 => {
            let v = u32::from_str_radix(h, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            Some((r * 0x11) << 16 | (g * 0x11) << 8 | b * 0x11)
        }
        _ => None,
    }
}

pub fn hex(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

/// Which monitors UniBar is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarMonitors {
    #[default]
    All,
    /// Just the main monitor (see `main_monitor`).
    Main,
}

/// The main monitor among those connected (connector and area in logical pixels): `pick` if
/// it's connected, else the biggest (the first of equals).
pub fn main_monitor(pick: &str, screens: &[(String, f32)]) -> Option<String> {
    if let Some((n, _)) = screens.iter().find(|(n, _)| !pick.is_empty() && n == pick) {
        return Some(n.clone());
    }
    screens.iter().fold(None::<&(String, f32)>, |best, s| if best.is_none_or(|b| s.1 > b.1) { Some(s) } else { best }).map(|(n, _)| n.clone())
}

/// The screen corner that opens the overview when the pointer is pushed into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HotCorner {
    Off,
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// With more than one monitor, where the overview opens and what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverviewMonitors {
    /// On the monitor you're using: every window, every monitor's workspaces, the side panel.
    #[default]
    All,
    /// On every monitor, each with its own windows and workspaces; the side panel on the one
    /// you're using.
    Each,
    /// Just on the monitor you're using, with just its windows and workspaces.
    Active,
}

/// The key that switches to the window selected in the overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverviewPickKey {
    #[default]
    Enter,
    Space,
    /// Either of them.
    Both,
}

impl OverviewPickKey {
    pub fn enter(self) -> bool {
        self != OverviewPickKey::Space
    }

    pub fn space(self) -> bool {
        self != OverviewPickKey::Enter
    }
}

/// A colour in the overview: the accent, or one of your own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverviewColour {
    #[default]
    Accent,
    Custom,
}

/// What the overview's side panel is drawn on: the theme's colour, one of your own, or a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelBackground {
    #[default]
    Theme,
    Colour,
    Picture,
}

/// How Super+Tab (and the overview, if so set) shows the windows beside the side panel: the
/// overview's grid, a carousel (a ring of them turning in perspective), or a deck of 3D cards
/// gone through one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SwitcherStyle {
    #[default]
    Grid,
    Carousel,
    Cards,
}

/// Which screen edge the bar sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarPosition {
    Top,
    Bottom,
}

/// Where the search (and its list of apps) opens: over the bar, or in the middle of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchPosition {
    #[default]
    Bar,
    Middle,
}

/// The search's look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchStyle {
    /// One panel: tabs of categories, a list, and you, your pins and the buttons under it.
    #[default]
    Slab,
    /// Apps as large icons.
    Grid,
    /// Categories down the left, results beside them.
    Rail,
    /// A full-width shelf out of the bar.
    Shelf,
    /// The whole screen, in big type.
    Headline,
}

impl SearchStyle {
    /// Shows apps as tiles, several to a line.
    pub fn tiles(self) -> bool {
        matches!(self, SearchStyle::Grid | SearchStyle::Shelf)
    }
    /// Opens where `SearchPosition` says; the others have a place of their own.
    pub fn placed(self) -> bool {
        !matches!(self, SearchStyle::Shelf | SearchStyle::Headline)
    }
}

/// Which monitors the search opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMonitors {
    /// Every monitor; you type on the one you're using.
    All,
    /// The main monitor (see `main_monitor`).
    Main,
    /// The monitor you're using.
    #[default]
    Active,
}

/// Whether the bar spans the screen or only its content's width, centred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarWidth {
    Full,
    Fit,
}

/// Where notifications pop up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotifyPosition {
    #[default]
    TopRight,
    TopCenter,
    TopLeft,
    BottomRight,
    BottomLeft,
}

impl NotifyPosition {
    pub const ALL: [NotifyPosition; 5] = [NotifyPosition::TopRight, NotifyPosition::TopCenter, NotifyPosition::TopLeft, NotifyPosition::BottomRight, NotifyPosition::BottomLeft];

    pub fn name(self) -> &'static str {
        match self {
            NotifyPosition::TopRight => "Top right",
            NotifyPosition::TopCenter => "Top centre",
            NotifyPosition::TopLeft => "Top left",
            NotifyPosition::BottomRight => "Bottom right",
            NotifyPosition::BottomLeft => "Bottom left",
        }
    }
}

/// When the night light is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NightSchedule {
    /// No schedule: on is warmer now, until it's turned off.
    Manual,
    /// From sunset to sunrise where you are (the Time & weather page's place).
    Sun,
    /// From `night_light_from` to `night_light_to`.
    Times,
}

/// Where the volume and brightness level shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OsdPosition {
    Bottom,
    Centre,
    Top,
}

impl OsdPosition {
    pub const ALL: [OsdPosition; 3] = [OsdPosition::Bottom, OsdPosition::Centre, OsdPosition::Top];

    pub fn name(self) -> &'static str {
        match self {
            OsdPosition::Bottom => "Bottom",
            OsdPosition::Centre => "Centre",
            OsdPosition::Top => "Top",
        }
    }
}

/// Something the bar can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarItem {
    Workspaces,
    Search,
    Network,
    Bluetooth,
    Weather,
    Volume,
    Battery,
    Clock,
    Power,
    /// Apps' tray icons.
    Tray,
    /// Take a screenshot; the latest ones.
    Screenshot,
    /// What you've copied.
    Clipboard,
    /// Notifications you've had, and do not disturb.
    Notifications,
    /// Removable drives, while one is plugged in.
    Drives,
    /// Show or hide the on-screen keyboard.
    Keyboard,
    /// Your phone through KDE Connect, once one is paired.
    KdeConnect,
}

impl BarItem {
    /// The default order.
    pub const ALL: [BarItem; 16] = [
        BarItem::Workspaces,
        BarItem::Search,
        BarItem::Tray,
        BarItem::Screenshot,
        BarItem::Clipboard,
        BarItem::Drives,
        BarItem::Keyboard,
        BarItem::Network,
        BarItem::Bluetooth,
        BarItem::KdeConnect,
        BarItem::Weather,
        BarItem::Volume,
        BarItem::Battery,
        BarItem::Notifications,
        BarItem::Clock,
        BarItem::Power,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BarItem::Workspaces => "Workspaces",
            BarItem::Search => "Search",
            BarItem::Network => "Wi-Fi",
            BarItem::Bluetooth => "Bluetooth",
            BarItem::Weather => "Weather",
            BarItem::Volume => "Volume",
            BarItem::Battery => "Battery",
            BarItem::Clock => "Clock",
            BarItem::Power => "Power",
            BarItem::Tray => "Tray",
            BarItem::Screenshot => "Screenshot",
            BarItem::Clipboard => "Clipboard",
            BarItem::Notifications => "Notifications",
            BarItem::Drives => "Drives",
            BarItem::Keyboard => "Keyboard",
            BarItem::KdeConnect => "KDE Connect",
        }
    }

    /// What it is, for items without text.
    pub fn about(self) -> &'static str {
        match self {
            BarItem::Workspaces => "Dots; click one to switch",
            BarItem::Power => "Lock, suspend, log out, restart, shut down",
            BarItem::Weather => "Set the place on the Time & weather page; click for the forecast",
            BarItem::Tray => "Apps' icons; right-click one for its menu",
            BarItem::Screenshot => "Screen, window or area, and the latest screenshots",
            BarItem::Clipboard => "What you've copied; click one to copy it again (Super+V)",
            BarItem::Notifications => "A bell, or a moon with do not disturb on; click for your notifications",
            BarItem::Drives => "USB drives and SD cards, while one is plugged in; click to open or remove one",
            BarItem::KdeConnect => "Your phone, once KDE Connect is on with a device paired (set it up on the KDE Connect page)",
            BarItem::Keyboard => "The on-screen keyboard, for a touchscreen: tap to show or hide it",
            _ => "",
        }
    }

    /// What its text is, for the settings window; `None` if it has none.
    pub fn text_hint(self) -> Option<&'static str> {
        match self {
            BarItem::Workspaces => None,
            BarItem::Search => Some("\"Search apps, windows, files\""),
            BarItem::Network => Some("Network name"),
            BarItem::Bluetooth => Some("Connected device"),
            BarItem::KdeConnect => Some("Its battery level"),
            BarItem::Weather => Some("Temperature"),
            BarItem::Volume => Some("Volume level"),
            BarItem::Battery => Some("Charge percentage"),
            BarItem::Clock => Some("Date and time"),
            BarItem::Drives => Some("Drive name"),
            BarItem::Notifications => Some("How many there are"),
            BarItem::Power | BarItem::Tray | BarItem::Screenshot | BarItem::Clipboard | BarItem::Keyboard => None,
        }
    }
}

/// An item in the side panel's Settings card: a tile or a slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelSetting {
    Wifi,
    Bluetooth,
    NightLight,
    Mode,
    Screenshot,
    Clipboard,
    Wallpaper,
    KdeConnect,
    Volume,
    Brightness,
}

impl PanelSetting {
    /// In the card's order.
    pub const ALL: [PanelSetting; 10] = [
        PanelSetting::Wifi,
        PanelSetting::Bluetooth,
        PanelSetting::NightLight,
        PanelSetting::Mode,
        PanelSetting::Screenshot,
        PanelSetting::Clipboard,
        PanelSetting::Wallpaper,
        PanelSetting::KdeConnect,
        PanelSetting::Volume,
        PanelSetting::Brightness,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PanelSetting::Wifi => "Wi-Fi",
            PanelSetting::Bluetooth => "Bluetooth",
            PanelSetting::NightLight => "Night light",
            PanelSetting::Mode => "Mode",
            PanelSetting::Screenshot => "Screenshot",
            PanelSetting::Clipboard => "Clipboard",
            PanelSetting::Wallpaper => "Wallpaper",
            PanelSetting::KdeConnect => "KDE Connect",
            PanelSetting::Volume => "Volume",
            PanelSetting::Brightness => "Brightness",
        }
    }

    /// What it is, for its switch in Settings → Overview.
    pub fn about(self) -> &'static str {
        match self {
            PanelSetting::Wifi => "Turn Wi-Fi on or off, and pick a network",
            PanelSetting::Bluetooth => "Turn Bluetooth on or off, and connect devices",
            PanelSetting::NightLight => "Warmer colours at night, and when",
            PanelSetting::Mode => "Light, dim or dark",
            PanelSetting::Screenshot => "Take a screenshot or recording, and see recent ones",
            PanelSetting::Clipboard => "What you've copied lately",
            PanelSetting::Wallpaper => "Click for the next picture in your wallpaper's folder",
            PanelSetting::KdeConnect => "Your phone: ring it, send files and more (once KDE Connect is on with a device paired)",
            PanelSetting::Volume => "The volume slider",
            PanelSetting::Brightness => "The screen brightness slider",
        }
    }

    /// A tile (the rest are sliders).
    pub fn is_tile(self) -> bool {
        !matches!(self, PanelSetting::Volume | PanelSetting::Brightness)
    }
}

/// A card in the overview's side panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelCard {
    Notifications,
    NowPlaying,
    Wallpaper,
    Weather,
    Battery,
    Settings,
    System,
}

impl PanelCard {
    /// The default order.
    pub const ALL: [PanelCard; 7] = [PanelCard::Notifications, PanelCard::NowPlaying, PanelCard::Wallpaper, PanelCard::Weather, PanelCard::Battery, PanelCard::Settings, PanelCard::System];

    pub fn name(self) -> &'static str {
        match self {
            PanelCard::Notifications => "Notifications",
            PanelCard::NowPlaying => "Now playing",
            PanelCard::Wallpaper => "Wallpaper",
            PanelCard::Weather => "Weather",
            PanelCard::Battery => "Battery",
            PanelCard::Settings => "Settings",
            PanelCard::System => "System",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            PanelCard::Notifications => "Notifications you've had, and do not disturb",
            PanelCard::NowPlaying => "The music or video playing, with its controls",
            PanelCard::Wallpaper => "The pictures in your wallpaper's folder, six at a time: click one to use it",
            PanelCard::Weather => "Beside the clock at the top; click it for the week or the next hours (set the place on the Time & weather page)",
            PanelCard::Battery => "Charge, time left and the power mode (on laptops)",
            PanelCard::Settings => "Wi-Fi, Bluetooth, night light, light or dark, screenshots, clipboard, wallpaper, KDE Connect, volume and brightness: the cog chooses which",
            PanelCard::System => "CPU, memory, GPU and network over the last five minutes",
        }
    }
}

/// A side panel card's place, and whether it shows.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PanelCardCfg {
    pub card: PanelCard,
    #[serde(default = "yes")]
    pub show: bool,
}

/// One bar item's place and look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarItemCfg {
    pub item: BarItem,
    #[serde(default = "yes")]
    pub show: bool,
    /// Show its text next to its icon.
    #[serde(default = "yes")]
    pub text: bool,
}

fn yes() -> bool {
    true
}

/// How the side panel's System card draws CPU, memory, GPU and network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SysGraphs {
    /// The last five minutes, as a line.
    History,
    /// How busy it is now, as a bar.
    Bars,
}

/// The first day of the week in the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeekStart {
    Monday,
    Sunday,
    Saturday,
}

impl WeekStart {
    pub fn weekday(self) -> chrono::Weekday {
        match self {
            WeekStart::Monday => chrono::Weekday::Mon,
            WeekStart::Sunday => chrono::Weekday::Sun,
            WeekStart::Saturday => chrono::Weekday::Sat,
        }
    }
}

/// Which bundled icon set draws the bar's volume and battery icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconSet {
    Lucide,
    Tabler,
    Phosphor,
    Material,
    Fluent,
    Mdi,
    Iconoir,
}

impl IconSet {
    pub const ALL: [IconSet; 7] = [IconSet::Lucide, IconSet::Tabler, IconSet::Phosphor, IconSet::Material, IconSet::Fluent, IconSet::Mdi, IconSet::Iconoir];

    pub fn name(self) -> &'static str {
        match self {
            IconSet::Lucide => "Lucide",
            IconSet::Tabler => "Tabler",
            IconSet::Phosphor => "Phosphor",
            IconSet::Material => "Material",
            IconSet::Fluent => "Fluent",
            IconSet::Mdi => "MDI",
            IconSet::Iconoir => "Iconoir",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub bar_height: u32,
    pub bar_position: BarPosition,
    pub bar_width: BarWidth,
    /// Opacity of the bar's background in percent; text and icons stay solid.
    pub bar_opacity: u32,
    /// Light, dim or dark panels, bar and settings.
    pub mode: Mode,
    pub accent: Accent,
    /// Used when `accent` is `custom`, as `#rrggbb`.
    pub custom_accent: String,
    pub icons: IconSet,
    /// Font family for text; empty means the system's default sans-serif.
    pub font: String,
    /// Font family for numbers and labels (clock, battery, section titles); empty means the system monospace.
    pub mono_font: String,
    /// Size the bar's text and icons in proportion to the bar height, instead of `text_size`/`icon_size`.
    pub scale_with_bar: bool,
    /// Bar and search box text size in px when not scaling with the bar.
    pub text_size: u32,
    /// Bar icon size in px when not scaling with the bar.
    pub icon_size: u32,
    /// Search field as a rounded, accent-bordered box (off: a flat strip with an accent line).
    pub search_box: bool,
    /// How long the search box takes to grow out of the bar; 0 turns the animation off.
    pub search_anim_ms: u32,
    /// Where the search opens.
    pub search_position: SearchPosition,
    pub search_style: SearchStyle,
    /// Which monitors the search opens on.
    pub search_monitors: SearchMonitors,
    /// The bar's items in order, with whether each is shown and has its text.
    /// Empty means the default order (see `items`).
    pub bar_items: Vec<BarItemCfg>,
    // Before `bar_items`: still read, so hidden items stay hidden, but no longer written.
    #[serde(skip_serializing)]
    pub show_workspaces: bool,
    #[serde(skip_serializing)]
    pub show_volume: bool,
    #[serde(skip_serializing)]
    pub show_network: bool,
    #[serde(skip_serializing)]
    pub show_battery: bool,
    pub clock_24h: bool,
    pub show_date: bool,
    pub week_start: WeekStart,
    /// ISO 8601 week numbers beside the calendar's rows.
    pub week_numbers: bool,
    pub search_files: bool,
    /// The search finds Tern Settings' pages and settings too.
    pub search_settings: bool,
    /// A row of software categories at the top of the search, each listing its apps.
    pub search_categories: bool,
    pub running_limit: u32,
    /// Typing this character first in the search runs the rest as a shell command.
    pub run_prefix: String,
    /// Super+Tab overview: a quick press leaves it open until you pick a window.
    pub switcher_sticky: bool,
    /// Holding Super+Tab at least this long (ms) makes letting go of Super switch, as a
    /// classic switcher does. 0: holding never does.
    pub switcher_hold_ms: u32,
    /// Pressing Tab again while holding Super makes letting go of Super switch.
    pub switcher_cycle_switches: bool,
    /// Tapping Super alone opens the overview (kept open), when niri can bind it; Super+Tab
    /// is then a plain switcher.
    pub overview_on_super: bool,
    /// With `overview_on_super`: it takes two taps of Super in quick succession, not one.
    pub overview_super_double: bool,
    /// Super+Q closes the window selected in the overview (not the one behind it).
    pub switcher_super_q: bool,
    /// Typing in the overview closes it and opens the search with what was typed.
    pub overview_type_to_search: bool,
    /// The key that switches to the selected window: Enter, Space or either.
    pub overview_pick_key: OverviewPickKey,
    /// Show the desktop wallpaper behind the overview instead of the dimmed windows.
    pub switcher_wallpaper: bool,
    /// On every monitor, or just the main one.
    pub bar_monitors: BarMonitors,
    /// The monitor that counts as main (its connector, "DP-2"); empty for the biggest.
    pub main_monitor: String,
    /// With several monitors: every window on one, each monitor its own, or just the active one.
    pub overview_monitors: OverviewMonitors,
    /// The corner that opens the overview, on every monitor (or off).
    pub hot_corner: HotCorner,
    /// Opacity of the overview's side panel (notifications, media, quick settings), in percent.
    pub switcher_panel_opacity: u32,
    /// What it's drawn on, with the colour (`#rrggbb`) and the picture's file for those choices.
    pub switcher_panel_background: PanelBackground,
    pub switcher_panel_colour: String,
    pub switcher_panel_picture: String,
    /// The background fades in from clear at the panel's left edge over this share of its width,
    /// in percent. 0: no fade.
    pub switcher_panel_fade: u32,
    /// How strongly the overview's window cards are shaded in the accent colour, in percent
    /// (the selected card a little more).
    pub switcher_card_opacity: u32,
    /// The colour of the other windows' cards (accent, or `switcher_card_custom` as `#rrggbb`).
    pub switcher_card_colour: OverviewColour,
    pub switcher_card_custom: String,
    /// The selected window's card: its colour (accent, or `switcher_select_custom`) and how
    /// strongly it's shaded, in percent.
    pub switcher_select_colour: OverviewColour,
    pub switcher_select_custom: String,
    pub switcher_select_opacity: u32,
    /// Leave the workspace number off the overview's window cards on a monitor with only one
    /// workspace (niri's spare empty one not counted).
    pub switcher_hide_lone_ws: bool,
    /// Super+Tab's windows as the overview's grid, a carousel ring or a deck of 3D cards (the
    /// side panel and workspaces show with each).
    pub switcher_style: SwitcherStyle,
    /// The overview opens in `switcher_style` too (a Super tap, the hot corner, a gesture), not
    /// always as the grid.
    pub overview_uses_style: bool,
    /// The overview's side panel's share of the screen width, in percent (20 to 50).
    pub switcher_panel_width: u32,
    /// Shrink the side panel's cards to fit its height instead of scrolling (down to 60%).
    pub switcher_panel_fit: bool,
    /// How long the overview takes to open and close (ms): windows zoom between their place on
    /// the screen and the grid, and the side panel slides in. 0: no animation.
    pub switcher_anim_ms: u32,
    /// App ids the overview leaves out (its grid and workspace previews). Only in the file.
    pub switcher_hidden_apps: Vec<String>,
    /// The side panel's cards in order, and which show (Overview page); see [`Config::cards`].
    pub panel_cards: Vec<PanelCardCfg>,
    /// The Settings card's items hidden with its cog (new items show until hidden).
    pub panel_settings_hidden: Vec<PanelSetting>,
    /// The GPU the System card shows, by PCI address: empty for the one drawing the desktop,
    /// "none" to leave it out.
    pub panel_gpu: String,
    /// The network interface the System card shows: empty for the one the internet is on,
    /// "none" to leave it out.
    pub panel_net: String,
    /// The System card's graphs: the last five minutes, or bars of the use now.
    pub panel_graphs: SysGraphs,
    /// Notifications (Settings → Notifications): where toasts appear, how long they stay
    /// (seconds, when the app doesn't say), how many at once, do not disturb, keeping them in
    /// the side panel, and apps whose notifications don't pop up.
    pub notify_position: NotifyPosition,
    /// Screen recordings take in the sound from the speakers.
    pub record_sound: bool,
    pub notify_seconds: u32,
    pub notify_max: u32,
    pub notify_dnd: bool,
    pub notify_history: bool,
    pub notify_muted_apps: Vec<String>,
    /// Tern's own toasts: Wi-Fi, Bluetooth, power.
    pub notify_wifi: bool,
    pub notify_bluetooth: bool,
    /// A drive mounted by itself, or ready to pull out.
    pub notify_drives: bool,
    /// Mount removable drives when they're plugged in (not while the screen is locked).
    pub drives_automount: bool,
    pub notify_power: bool,
    /// The volume and brightness level.
    pub osd: bool,
    pub osd_position: OsdPosition,
    /// Warmer colours at night, through wlsunset.
    pub night_light: bool,
    pub night_light_schedule: NightSchedule,
    /// With the `times` schedule: when it comes on and goes off, as HH:MM.
    pub night_light_from: String,
    pub night_light_to: String,
    /// How warm it gets, as a colour temperature in kelvin (daytime is 6500).
    pub night_light_warmth: u32,
    /// Apps pinned to the top of the search (desktop ids, in order). Right-click an app there to
    /// pin or unpin it.
    pub search_pins: Vec<String>,
    /// Sound (Settings → Sound): how loud the volume keys and sliders go (100, or up to 150 for
    /// quiet speakers), how much each volume key press changes it, and a click from the sound
    /// theme when a key changes it.
    pub volume_max: u32,
    pub volume_step: u32,
    pub volume_feedback: bool,
    /// The equalizer (Settings → Sound): on or off, the preset chosen ("custom" once a band is
    /// moved), and the ten bands' gains in dB (see tern_common::equalizer).
    pub eq_on: bool,
    pub eq_preset: String,
    pub eq_gains: Vec<f32>,
    /// Casting all sound to a Chromecast (Settings → Sound → Cast): its id (empty: not
    /// casting) and name, and how much later (or, below 0, sooner) than measured the
    /// visualizer shows the sound while casting, in ms.
    pub cast_device: String,
    pub cast_name: String,
    pub cast_offset_ms: i32,
    /// A soft spectrum of what's playing, in the accent, behind the side panel's Now playing
    /// card (Overview page, the card's cog).
    pub panel_spectrum: bool,
    /// The fullscreen visualizer: the style last shown, and whether what's playing shows (T).
    pub visualizer_style: u32,
    pub visualizer_info: bool,
    /// The side panel's forecast shows the next hours rather than the week.
    pub weather_hourly: bool,
    /// Moving on to the next style every minute, crossfading (C).
    pub visualizer_cycle: bool,
    /// The next style picked at random (R).
    pub visualizer_random: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bar_height: 30,
            bar_position: BarPosition::Bottom,
            bar_width: BarWidth::Full,
            bar_opacity: 95,
            // Tern's own theme (the Theme page; the cursor is in session/look.toml)
            mode: Mode::Dim,
            accent: Accent::Blue,
            custom_accent: "#b48cf0".into(),
            icons: IconSet::Material,
            font: "Adwaita Sans".into(),
            mono_font: "Adwaita Mono".into(),
            scale_with_bar: false,
            text_size: 13,
            icon_size: 15,
            search_box: true,
            search_anim_ms: 220,
            search_position: SearchPosition::Bar,
            search_style: SearchStyle::Slab,
            search_monitors: SearchMonitors::Active,
            bar_items: Vec::new(),
            show_workspaces: true,
            show_volume: true,
            show_network: true,
            show_battery: true,
            clock_24h: true,
            show_date: true,
            week_start: WeekStart::Monday,
            week_numbers: false,
            search_files: true,
            search_settings: true,
            search_categories: true,
            running_limit: 8,
            run_prefix: ">".into(),
            switcher_sticky: true,
            switcher_hold_ms: 2000,
            switcher_cycle_switches: true,
            overview_on_super: true,
            overview_super_double: false,
            switcher_super_q: true,
            overview_type_to_search: true,
            overview_pick_key: OverviewPickKey::Enter,
            switcher_wallpaper: false,
            overview_monitors: OverviewMonitors::All,
            hot_corner: HotCorner::TopLeft,
            bar_monitors: BarMonitors::All,
            main_monitor: String::new(),
            switcher_panel_opacity: 95,
            switcher_panel_background: PanelBackground::Theme,
            switcher_panel_colour: "#1b2430".into(),
            switcher_panel_picture: String::new(),
            switcher_panel_fade: 0,
            switcher_card_opacity: 20,
            switcher_card_colour: OverviewColour::Accent,
            switcher_card_custom: "#000000".into(),
            switcher_select_colour: OverviewColour::Accent,
            switcher_select_custom: "#ffffff".into(),
            switcher_select_opacity: 35,
            switcher_hide_lone_ws: true,
            switcher_style: SwitcherStyle::Grid,
            overview_uses_style: false,
            switcher_panel_width: 40,
            switcher_panel_fit: false,
            switcher_anim_ms: 260,
            switcher_hidden_apps: Vec::new(),
            panel_cards: Vec::new(),
            panel_settings_hidden: Vec::new(),
            panel_gpu: String::new(),
            panel_net: String::new(),
            notify_position: NotifyPosition::TopRight,
            record_sound: false,
            notify_seconds: 6,
            notify_max: 4,
            notify_dnd: false,
            notify_history: true,
            notify_muted_apps: Vec::new(),
            notify_wifi: true,
            notify_bluetooth: true,
            notify_drives: true,
            drives_automount: true,
            notify_power: true,
            osd: true,
            osd_position: OsdPosition::Bottom,
            night_light: false,
            night_light_schedule: NightSchedule::Manual,
            night_light_from: "20:00".into(),
            night_light_to: "07:00".into(),
            night_light_warmth: 4000,
            search_pins: Vec::new(),
            volume_max: 150,
            volume_step: 3,
            volume_feedback: false,
            eq_on: false,
            eq_preset: "flat".into(),
            eq_gains: Vec::new(),
            cast_device: String::new(),
            cast_name: String::new(),
            cast_offset_ms: 0,
            panel_spectrum: true,
            panel_graphs: SysGraphs::History,
            visualizer_style: 0,
            visualizer_info: false,
            weather_hourly: false,
            visualizer_cycle: false,
            visualizer_random: false,
        }
    }
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("tern/unibar.toml")
}

/// Marks the Super-tap binding in the Tern session's binds.kdl (written by Tern Settings when
/// niri supports release bindings).
pub const SUPER_TAP_MARK: &str = "// tern: tap Super for the overview";

/// Is tapping Super bound to the overview in the Tern session?
/// Marks the Super+Q binding Tern Settings points at tern-shell.
pub const SUPER_Q_MARK: &str = "// tern: closes the overview's selected window";

pub fn super_tap_bound() -> bool {
    std::fs::read_to_string(path().with_file_name("binds.kdl")).is_ok_and(|t| t.contains(SUPER_TAP_MARK))
}

impl Config {
    pub fn load() -> Config {
        match std::fs::read_to_string(path()) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("tern-shell: ignoring bad {}: {e}", path().display());
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match toml::to_string_pretty(self) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&p, format!("# UniBar settings. Edited by the settings window; hand edits apply on restart.\n{text}")) {
                    eprintln!("tern-shell: could not save {}: {e}", p.display());
                }
            }
            Err(e) => eprintln!("tern-shell: could not encode settings: {e}"),
        }
    }

    /// A night light time as minutes after midnight, if it's a real HH:MM.
    pub fn parse_hhmm(s: &str) -> Option<u32> {
        let (h, m) = s.trim().split_once(':')?;
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    }

    /// The accent colour in use. A bad custom colour falls back to amber.
    pub fn accent_rgb(&self) -> u32 {
        self.accent.preset_rgb().or_else(|| parse_hex(&self.custom_accent)).unwrap_or(0xf0a64a)
    }

    /// The bar's layer-shell anchor: its edge, plus both sides (the surface always spans the
    /// screen; in `Fit` the bar is drawn as a centred panel on a transparent strip).
    pub fn bar_anchor(&self) -> iced_layershell::reexport::Anchor {
        use iced_layershell::reexport::Anchor;
        let edge = match self.bar_position {
            BarPosition::Top => Anchor::Top,
            BarPosition::Bottom => Anchor::Bottom,
        };
        edge | Anchor::Left | Anchor::Right
    }

    /// Every side panel card once, in the order set; missing ones go where they are by default.
    /// Whether the Settings card shows `s`.
    pub fn shows(&self, s: PanelSetting) -> bool {
        !self.panel_settings_hidden.contains(&s)
    }

    pub fn cards(&self) -> Vec<PanelCardCfg> {
        let mut out: Vec<PanelCardCfg> = Vec::new();
        for c in &self.panel_cards {
            if !out.iter().any(|o| o.card == c.card) {
                out.push(*c);
            }
        }
        for (i, card) in PanelCard::ALL.into_iter().enumerate() {
            if !out.iter().any(|o| o.card == card) {
                // after the card that comes before it by default
                let at = i.checked_sub(1).and_then(|p| out.iter().position(|o| o.card == PanelCard::ALL[p])).map_or(0, |p| p + 1);
                out.insert(at.min(out.len()), PanelCardCfg { card, show: true });
            }
        }
        out
    }

    /// Every bar item once, in the order set; new or missing ones go at the end.
    pub fn items(&self) -> Vec<BarItemCfg> {
        let mut out: Vec<BarItemCfg> = Vec::new();
        for i in &self.bar_items {
            if !out.iter().any(|o| o.item == i.item) {
                out.push(i.clone());
            }
        }
        for item in BarItem::ALL {
            if !out.iter().any(|o| o.item == item) {
                // missing items go at the end, except Bluetooth (added later), which goes after Wi-Fi
                let at = match item {
                    BarItem::Bluetooth => out.iter().position(|o| o.item == BarItem::Network).map_or(out.len(), |i| i + 1),
                    BarItem::KdeConnect => out.iter().position(|o| o.item == BarItem::Bluetooth).map_or(out.len(), |i| i + 1),
                    BarItem::Weather => out.iter().position(|o| o.item == BarItem::Clock).unwrap_or(out.len()),
                    BarItem::Notifications => out.iter().position(|o| o.item == BarItem::Clock).unwrap_or(out.len()),
                    // added later: just before the status icons
                    BarItem::Tray => out.iter().position(|o| o.item == BarItem::Search).map_or(out.len(), |i| i + 1),
                    BarItem::Screenshot => out.iter().position(|o| o.item == BarItem::Tray).map_or(out.len(), |i| i + 1),
                    BarItem::Clipboard => out.iter().position(|o| o.item == BarItem::Screenshot).map_or(out.len(), |i| i + 1),
                    BarItem::Drives => out.iter().position(|o| o.item == BarItem::Clipboard).map_or(out.len(), |i| i + 1),
                    BarItem::Keyboard => out.iter().position(|o| o.item == BarItem::Drives).map_or(out.len(), |i| i + 1),
                    _ => out.len(),
                };
                let show = match item {
                    BarItem::Workspaces => self.show_workspaces,
                    BarItem::Volume => self.show_volume,
                    BarItem::Network => self.show_network,
                    BarItem::Battery => self.show_battery,
                    // new: off until you turn it on
                    BarItem::Weather => false,
                    // on where there's a touchscreen to use it with
                    BarItem::Keyboard => tern_common::osk::has_touchscreen(),
                    _ => true,
                };
                // Wi-Fi was icon-only before its name could be shown; Bluetooth starts as an icon
                out.insert(at, BarItemCfg { item, show, text: !matches!(item, BarItem::Network | BarItem::Bluetooth) });
            }
        }
        out
    }

    #[cfg(test)]
    pub fn item(&self, item: BarItem) -> BarItemCfg {
        self.items().into_iter().find(|i| i.item == item).unwrap()
    }

    /// Text size for the bar and search box.
    pub fn bar_text_size(&self) -> f32 {
        if self.scale_with_bar { (self.bar_height as f32 * 13.0 / 30.0).round().clamp(10.0, 24.0) } else { self.text_size as f32 }
    }

    /// Icon size for the bar.
    pub fn bar_icon_size(&self) -> f32 {
        if self.scale_with_bar { (self.bar_height as f32 * 15.0 / 30.0).round().clamp(12.0, 32.0) } else { self.icon_size as f32 }
    }

    pub fn run_prefix(&self) -> char {
        self.run_prefix.chars().find(|c| !c.is_whitespace()).unwrap_or('>')
    }

    pub fn clock_format(&self) -> &'static str {
        match (self.show_date, self.clock_24h) {
            (true, true) => "%a %-d %b · %H:%M",
            (true, false) => "%a %-d %b · %-I:%M %p",
            (false, true) => "%H:%M",
            (false, false) => "%-I:%M %p",
        }
    }

    /// Just the time, for the calendar.
    pub fn time_format(&self) -> &'static str {
        if self.clock_24h { "%H:%M" } else { "%-I:%M %p" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_items_from_old_and_new_settings() {
        let old: Config = toml::from_str("show_volume = false").unwrap();
        let items = old.items();
        assert_eq!(items.iter().map(|i| i.item).collect::<Vec<_>>(), BarItem::ALL);
        assert!(!old.item(BarItem::Volume).show && old.item(BarItem::Battery).show);
        let new: Config = toml::from_str("[[bar_items]]\nitem = \"clock\"\ntext = false\n[[bar_items]]\nitem = \"search\"\n").unwrap();
        let order: Vec<BarItem> = new.items().iter().map(|i| i.item).collect();
        // Weather and notifications (newer than a saved order) go just before the clock, the
        // weather hidden until turned on
        assert_eq!(order[..4], [BarItem::Weather, BarItem::Notifications, BarItem::Clock, BarItem::Search]);
        assert_eq!(order.len(), 16);
        assert_eq!(order[15], BarItem::Power);
        // the tray, screenshots, clipboard, drives and keyboard (newer too) go just after the
        // search, before the status icons
        assert_eq!(order[4..9], [BarItem::Tray, BarItem::Screenshot, BarItem::Clipboard, BarItem::Drives, BarItem::Keyboard]);
        assert!(!new.item(BarItem::Weather).show && new.item(BarItem::Notifications).show);
        // Bluetooth, newer than a saved order, goes after Wi-Fi as an icon
        let saved: Config = toml::from_str("[[bar_items]]\nitem = \"clock\"\n[[bar_items]]\nitem = \"network\"\n[[bar_items]]\nitem = \"power\"\n").unwrap();
        let order: Vec<BarItem> = saved.items().iter().map(|i| i.item).collect();
        // and KDE Connect after that
        assert_eq!(order[..7], [BarItem::Weather, BarItem::Notifications, BarItem::Clock, BarItem::Network, BarItem::Bluetooth, BarItem::KdeConnect, BarItem::Power]);
        assert!(saved.item(BarItem::Bluetooth).show && !saved.item(BarItem::Bluetooth).text);
        assert!(!new.item(BarItem::Clock).text && new.item(BarItem::Clock).show);
        assert!(!toml::to_string(&new).unwrap().contains("show_volume"));
    }

    #[test]
    fn panel_cards_in_order() {
        let none: Config = toml::from_str("").unwrap();
        assert_eq!(none.cards().iter().map(|c| c.card).collect::<Vec<_>>(), PanelCard::ALL);
        let saved: Config = toml::from_str("[[panel_cards]]\ncard = \"system\"\n[[panel_cards]]\ncard = \"now_playing\"\nshow = false\n").unwrap();
        let cards = saved.cards();
        // cards missing from a saved order go back after the one before them by default
        assert_eq!(
            cards.iter().map(|c| c.card).collect::<Vec<_>>(),
            [PanelCard::Notifications, PanelCard::System, PanelCard::NowPlaying, PanelCard::Wallpaper, PanelCard::Weather, PanelCard::Battery, PanelCard::Settings]
        );
        assert!(!cards[2].show && cards[1].show);
    }

    #[test]
    fn hex_forms() {
        assert_eq!(parse_hex("#b48cf0"), Some(0xb48cf0));
        assert_eq!(parse_hex("B48CF0"), Some(0xb48cf0));
        assert_eq!(parse_hex("#f80"), Some(0xff8800));
        assert_eq!(parse_hex("#b48cf"), None);
        assert_eq!(parse_hex("#gggggg"), None);
        assert_eq!(parse_hex("+12345"), None);
        assert_eq!(hex(0x0a0b0c), "#0a0b0c");
    }

    #[test]
    fn old_and_custom_configs() {
        let old: Config = toml::from_str("accent = \"teal\"").unwrap();
        assert_eq!(old.accent_rgb(), 0x5cc8c2);
        let custom: Config = toml::from_str("accent = \"custom\"\ncustom_accent = \"#123456\"").unwrap();
        assert_eq!(custom.accent_rgb(), 0x123456);
        let bad: Config = toml::from_str("accent = \"custom\"\ncustom_accent = \"nope\"").unwrap();
        assert_eq!(bad.accent_rgb(), 0xf0a64a);
    }
}
