//! Credits for the About page: the projects Tern is built on or works with, and (generated at
//! build time) every Rust crate in it.

include!(concat!(env!("OUT_DIR"), "/crates.rs"));

/// One credited project.
pub struct Credit {
    pub name: &'static str,
    pub role: &'static str,
    pub licence: &'static str,
    pub link: &'static str,
}

const fn c(name: &'static str, role: &'static str, licence: &'static str, link: &'static str) -> Credit {
    Credit { name, role, licence, link }
}

/// Grouped: (heading, projects).
pub static GROUPS: &[(&str, &[Credit])] = &[
    (
        "BUILT ON",
        &[
            c("niri", "The compositor the Tern session runs today", "GPL-3.0-or-later", "https://github.com/YaLTeR/niri"),
            c("Smithay", "Wayland compositor library under tern-comp", "MIT", "https://github.com/Smithay/smithay"),
            c("smallvil", "Smithay's example compositor, tern-comp's starting point", "MIT", "https://github.com/Smithay/smithay/tree/master/smallvil"),
            c("iced", "The GUI toolkit for UniBar, the lock screen, the wallpaper and these settings", "MIT", "https://github.com/iced-rs/iced"),
            c("iced_layershell / iced_sessionlock", "iced on Wayland layer-shell and session-lock surfaces (waycrate)", "MIT", "https://github.com/waycrate/exwlshelleventloop"),
            c("Rust", "The language and its standard library", "MIT OR Apache-2.0", "https://www.rust-lang.org"),
        ],
    ),
    (
        "ICONS",
        &[
            c("Lucide", "Bar icon set", "ISC", "https://lucide.dev"),
            c("Tabler Icons", "Bar icon set", "MIT", "https://tabler.io/icons"),
            c("Phosphor Icons", "Bar icon set", "MIT", "https://phosphoricons.com"),
            c("Material Symbols", "Bar icon set, and the settings gear", "Apache-2.0", "https://fonts.google.com/icons"),
            c("Fluent UI System Icons", "Bar icon set", "MIT", "https://github.com/microsoft/fluentui-system-icons"),
            c("Material Design Icons", "Bar icon set", "Apache-2.0", "https://pictogrammers.com/library/mdi/"),
            c("Iconoir", "Bar icon set", "MIT", "https://iconoir.com"),
        ],
    ),
    (
        "FONTS",
        &[c("Allo", "A text font that comes with Tern, by Josh Puckett, from Inter", "OFL-1.1", "https://github.com/joshpuckett/allo")],
    ),
    (
        "WORKS WITH",
        &[
            c("COSMIC Files", "The files app, and with xdg-desktop-portal-cosmic, file dialogs (System76)", "GPL-3.0-only", "https://github.com/pop-os/cosmic-files"),
            c("xdg-desktop-portal", "File dialogs and other portals for apps", "LGPL-2.1-or-later", "https://github.com/flatpak/xdg-desktop-portal"),
            c("PipeWire / WirePlumber", "Sound: volume, devices and apps (wpctl, pactl)", "MIT", "https://pipewire.org"),
            c("NetworkManager", "Wi-Fi and networks (nmcli)", "GPL-2.0-or-later", "https://networkmanager.dev"),
            c("UPower", "Battery details", "GPL-2.0-or-later", "https://upower.freedesktop.org"),
            c("tuned-ppd / power-profiles-daemon", "Power profiles", "GPL-2.0-or-later / GPL-3.0-or-later", "https://github.com/redhat-performance/tuned"),
            c("systemd / logind", "The session, locking, suspend and power off", "LGPL-2.1-or-later", "https://systemd.io"),
            c("Linux-PAM", "Password checks for the lock screen", "BSD-3-Clause OR GPL-2.0-or-later", "https://github.com/linux-pam/linux-pam"),
            c("fontconfig", "The list of installed fonts", "MIT", "https://www.freedesktop.org/wiki/Software/fontconfig/"),
            c("fd", "Fast file search in UniBar", "MIT OR Apache-2.0", "https://github.com/sharkdp/fd"),
            c("playerctl", "Media controls", "LGPL-3.0-or-later", "https://github.com/altdesktop/playerctl"),
            c("Open-Meteo", "Weather forecasts and place search", "CC BY 4.0 (data)", "https://open-meteo.com"),
            c("KDE Connect", "Your phone: files, clipboard, notifications and messages (KDE)", "GPL-2.0-only OR GPL-3.0-only", "https://kdeconnect.kde.org"),
            c("BlueZ", "Bluetooth, through bluetoothctl", "GPL-2.0-or-later", "https://www.bluez.org"),
        ],
    ),
    (
        "WITH THANKS TO",
        &[
            c("DankMaterialShell", "Tern's key bindings and niri layout started from its setup", "MIT", "https://github.com/AvengeMedia/DankMaterialShell"),
            c("Quickshell", "The first UniBar prototype", "LGPL-3.0-only", "https://quickshell.org"),
        ],
    ),
];
