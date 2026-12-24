//! Bar status icons: one folder per set under icons/, each with its LICENSE
//! (Lucide ISC, Tabler MIT, Phosphor MIT, Material Symbols Apache-2.0, Fluent MIT,
//! Material Design Icons Apache-2.0, Iconoir MIT). Iconoir's weaker Wi-Fi levels and
//! Bluetooth states are its own glyphs with arcs taken out or marks added.
//! Shared with tern-settings, which previews the sets.
use crate::config::IconSet;

/// The bar's status glyphs in one set.
pub struct Glyphs {
    pub volume: [&'static [u8]; 3],
    pub volume_muted: &'static [u8],
    pub battery_low: &'static [u8],
    pub battery_medium: &'static [u8],
    pub battery_full: &'static [u8],
    pub battery_charging: &'static [u8],
    /// Wi-Fi from weakest to full signal, and off.
    pub wifi: [&'static [u8]; 4],
    pub wifi_off: &'static [u8],
    pub calendar: &'static [u8],
    pub power: &'static [u8],
    /// The power menu's actions.
    pub lock: &'static [u8],
    pub suspend: &'static [u8],
    pub hibernate: &'static [u8],
    pub logout: &'static [u8],
    pub restart: &'static [u8],
    /// Screen brightness (the overview's side panel).
    pub brightness: &'static [u8],
    /// The side panel's notifications and now-playing headings.
    pub bell: &'static [u8],
    pub music: &'static [u8],
    pub bluetooth: &'static [u8],
    pub bluetooth_connected: &'static [u8],
    pub bluetooth_off: &'static [u8],
    /// The side panel's settings heading.
    pub settings: &'static [u8],
    /// The side panel's CPU and memory heading.
    pub activity: &'static [u8],
    /// Screenshots and the clipboard history (bar items and side panel headings).
    pub camera: &'static [u8],
    pub clipboard: &'static [u8],
    pub keyboard: &'static [u8],
    /// For the on-screen keyboard's shortcut keys.
    pub search: &'static [u8],
    pub overview: &'static [u8],
    pub terminal: &'static [u8],
    /// Removable drives (bar item and its menu).
    pub drive: &'static [u8],
    /// KDE Connect's devices (bar item, its menu and the side panel's tile).
    pub phone: &'static [u8],
    /// Light, dim or dark (the side panel's Mode tile).
    pub contrast: &'static [u8],
}

macro_rules! glyphs {
    ($dir:literal) => {
        Glyphs {
            volume: [
                include_bytes!(concat!("../icons/", $dir, "/volume-0.svg")),
                include_bytes!(concat!("../icons/", $dir, "/volume-1.svg")),
                include_bytes!(concat!("../icons/", $dir, "/volume-2.svg")),
            ],
            volume_muted: include_bytes!(concat!("../icons/", $dir, "/volume-muted.svg")),
            battery_low: include_bytes!(concat!("../icons/", $dir, "/battery-low.svg")),
            battery_medium: include_bytes!(concat!("../icons/", $dir, "/battery-medium.svg")),
            battery_full: include_bytes!(concat!("../icons/", $dir, "/battery-full.svg")),
            battery_charging: include_bytes!(concat!("../icons/", $dir, "/battery-charging.svg")),
            wifi: [
                include_bytes!(concat!("../icons/", $dir, "/wifi-0.svg")),
                include_bytes!(concat!("../icons/", $dir, "/wifi-1.svg")),
                include_bytes!(concat!("../icons/", $dir, "/wifi-2.svg")),
                include_bytes!(concat!("../icons/", $dir, "/wifi-3.svg")),
            ],
            wifi_off: include_bytes!(concat!("../icons/", $dir, "/wifi-off.svg")),
            calendar: include_bytes!(concat!("../icons/", $dir, "/calendar.svg")),
            power: include_bytes!(concat!("../icons/", $dir, "/power.svg")),
            lock: include_bytes!(concat!("../icons/", $dir, "/lock.svg")),
            suspend: include_bytes!(concat!("../icons/", $dir, "/suspend.svg")),
            hibernate: include_bytes!(concat!("../icons/", $dir, "/hibernate.svg")),
            logout: include_bytes!(concat!("../icons/", $dir, "/logout.svg")),
            restart: include_bytes!(concat!("../icons/", $dir, "/restart.svg")),
            brightness: include_bytes!(concat!("../icons/", $dir, "/sun.svg")),
            bell: include_bytes!(concat!("../icons/", $dir, "/bell.svg")),
            music: include_bytes!(concat!("../icons/", $dir, "/music.svg")),
            bluetooth: include_bytes!(concat!("../icons/", $dir, "/bluetooth.svg")),
            bluetooth_connected: include_bytes!(concat!("../icons/", $dir, "/bluetooth-connected.svg")),
            bluetooth_off: include_bytes!(concat!("../icons/", $dir, "/bluetooth-off.svg")),
            settings: include_bytes!(concat!("../icons/", $dir, "/settings.svg")),
            activity: include_bytes!(concat!("../icons/", $dir, "/activity.svg")),
            camera: include_bytes!(concat!("../icons/", $dir, "/camera.svg")),
            clipboard: include_bytes!(concat!("../icons/", $dir, "/clipboard.svg")),
            keyboard: include_bytes!(concat!("../icons/", $dir, "/keyboard.svg")),
            search: include_bytes!(concat!("../icons/", $dir, "/search.svg")),
            overview: include_bytes!(concat!("../icons/", $dir, "/overview.svg")),
            terminal: include_bytes!(concat!("../icons/", $dir, "/terminal.svg")),
            drive: include_bytes!(concat!("../icons/", $dir, "/drive.svg")),
            phone: include_bytes!(concat!("../icons/", $dir, "/phone.svg")),
            contrast: include_bytes!(concat!("../icons/", $dir, "/contrast.svg")),
        }
    };
}

static LUCIDE: Glyphs = glyphs!("lucide");
static TABLER: Glyphs = glyphs!("tabler");
static PHOSPHOR: Glyphs = glyphs!("phosphor");
static MATERIAL: Glyphs = glyphs!("material");
static FLUENT: Glyphs = glyphs!("fluent");
static MDI: Glyphs = glyphs!("mdi");
static ICONOIR: Glyphs = glyphs!("iconoir");

pub fn of(set: IconSet) -> &'static Glyphs {
    match set {
        IconSet::Lucide => &LUCIDE,
        IconSet::Tabler => &TABLER,
        IconSet::Phosphor => &PHOSPHOR,
        IconSet::Material => &MATERIAL,
        IconSet::Fluent => &FLUENT,
        IconSet::Mdi => &MDI,
        IconSet::Iconoir => &ICONOIR,
    }
}

/// The icons that can be picked by name (the on-screen keyboard's shortcut keys).
pub const NAMED: [&str; 17] = [
    "search", "overview", "terminal", "keyboard", "clipboard", "camera", "settings", "power", "lock", "bell", "music",
    "calendar", "activity", "brightness", "contrast", "bluetooth", "drive",
];

impl Glyphs {
    /// An icon by its name in `NAMED`.
    pub fn named(&self, name: &str) -> Option<&'static [u8]> {
        Some(match name {
            "search" => self.search,
            "overview" => self.overview,
            "terminal" => self.terminal,
            "keyboard" => self.keyboard,
            "clipboard" => self.clipboard,
            "camera" => self.camera,
            "settings" => self.settings,
            "power" => self.power,
            "lock" => self.lock,
            "bell" => self.bell,
            "music" => self.music,
            "calendar" => self.calendar,
            "activity" => self.activity,
            "brightness" => self.brightness,
            "contrast" => self.contrast,
            "bluetooth" => self.bluetooth,
            "drive" => self.drive,
            _ => return None,
        })
    }

    pub fn volume(&self, v: u8, muted: bool) -> &'static [u8] {
        match (muted, v) {
            (true, _) => self.volume_muted,
            (false, 0) => self.volume[0],
            (false, 1..=33) => self.volume[1],
            (false, _) => self.volume[2],
        }
    }

    /// Wi-Fi by signal; `None` when not connected.
    pub fn wifi(&self, signal: Option<u8>, enabled: bool) -> &'static [u8] {
        match (enabled, signal) {
            (false, _) => self.wifi_off,
            (true, None) => self.wifi[0],
            (true, Some(0..=29)) => self.wifi[1],
            (true, Some(30..=59)) => self.wifi[2],
            (true, Some(_)) => self.wifi[3],
        }
    }

    pub fn bluetooth(&self, powered: bool, connected: bool) -> &'static [u8] {
        match (powered, connected) {
            (false, _) => self.bluetooth_off,
            (true, false) => self.bluetooth,
            (true, true) => self.bluetooth_connected,
        }
    }

    pub fn battery(&self, b: u8, plugged: bool) -> &'static [u8] {
        match (plugged, b) {
            (true, _) => self.battery_charging,
            (false, 0..=24) => self.battery_low,
            (false, 25..=69) => self.battery_medium,
            (false, _) => self.battery_full,
        }
    }
}
