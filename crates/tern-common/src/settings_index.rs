//! What Tern Settings holds, for finding a setting by name: its pages, grouped, and the
//! settings on each. Tern Settings' home search and UniBar's search both read it, so a
//! setting added to a page belongs here too.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Hardware,
    Appearance,
    Admin,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Hardware, Group::Appearance, Group::Admin];
    pub fn name(self) -> &'static str {
        match self {
            Group::Hardware => "Hardware",
            Group::Appearance => "Appearance",
            Group::Admin => "Admin",
        }
    }
}

#[derive(Debug)]
pub struct Page {
    /// What `tern-settings <arg>` opens it with.
    pub arg: &'static str,
    pub name: &'static str,
    pub group: Group,
    pub blurb: &'static str,
    /// The blurb in at most 26 characters, to fit one line of Home's cards.
    pub short: &'static str,
    /// Other words someone might search for it by.
    pub keys: &'static str,
}

#[derive(Debug)]
pub struct Setting {
    /// The page's `arg`.
    pub page: &'static str,
    pub name: &'static str,
    /// The heading it sits under on the page.
    pub section: &'static str,
    pub keys: &'static str,
}

use Group::*;

pub const PAGES: &[Page] = &[
    Page { arg: "system", name: "This computer", group: Hardware, blurb: "Processor, memory, storage and battery at a glance", short: "This computer at a glance", keys: "system about hardware specs info cpu ram disk uptime" },
    Page { arg: "displays", name: "Displays", group: Hardware, blurb: "Arrangement, resolution, refresh rate, scale and night light", short: "Layout, scale, night light", keys: "monitors screens night light" },
    Page { arg: "sound", name: "Sound", group: Hardware, blurb: "Speakers, headphones and microphones, the equalizer, each app's volume, and system sounds", short: "Speakers, mics, app volume", keys: "audio volume speakers headphones microphone mic pipewire pulseaudio" },
    Page { arg: "network", name: "Network", group: Hardware, blurb: "Wi-Fi, wired, VPNs, sharing as a hotspot, and IP addresses and DNS", short: "Wi-Fi, wired, VPN, hotspot", keys: "internet wifi wi-fi wireless ethernet wired lan vpn wireguard openvpn hotspot tether ip dns networkmanager" },
    Page { arg: "input", name: "Keyboard & mouse", group: Hardware, blurb: "Keyboard layout and repeat, the mouse and the touchpad", short: "Keyboard, mouse, touchpad", keys: "input keyboard mouse touchpad trackpad pointer" },
    Page { arg: "gestures", name: "Touchscreen gestures", group: Hardware, blurb: "Swipes in from the screen's edges, and three- and four-finger swipes and taps", short: "Edge and finger swipes", keys: "touch touchscreen gestures swipe tap fingers tablet edge" },
    Page { arg: "power", name: "Power", group: Hardware, blurb: "Idle, sleep, battery and power profiles", short: "Idle, sleep and battery", keys: "battery sleep suspend idle" },
    Page { arg: "printers", name: "Printers", group: Hardware, blurb: "Your printers, the print queue and adding one", short: "Printers and the queue", keys: "printer printing print cups queue" },
    Page { arg: "theme", name: "Theme", group: Appearance, blurb: "Light or dark, accent colour, icons, fonts and the cursor, and saved themes", short: "Mode, accent, icons", keys: "colour color accent look icons fonts cursor dark light dim mode themes" },
    Page { arg: "wallpaper", name: "Wallpaper", group: Appearance, blurb: "The desktop and lock screen backgrounds", short: "Desktop and lock screen", keys: "background lock screen picture" },
    Page { arg: "unibar", name: "UniBar", group: Appearance, blurb: "The bar, its items, clock and search", short: "Bar items, clock, search", keys: "bar panel taskbar" },
    Page { arg: "windows", name: "Windows", group: Appearance, blurb: "Borders, gaps, shadows and app rules", short: "Borders, gaps, app rules", keys: "niri tiling" },
    Page { arg: "overview", name: "Overview", group: Appearance, blurb: "The Super+Tab window overview", short: "The Super+Tab overview", keys: "switcher alt tab super" },
    Page { arg: "notifications", name: "Notifications", group: Appearance, blurb: "Toasts, do not disturb, and the volume and brightness level", short: "Toasts, do not disturb", keys: "toasts dnd osd" },
    Page { arg: "users", name: "Users", group: Admin, blurb: "Your account, fingerprints and other users", short: "Accounts and fingerprints", keys: "accounts password fingerprint" },
    Page { arg: "privacy", name: "Privacy & firewall", group: Admin, blurb: "What apps may use, and the firewall", short: "App permissions, firewall", keys: "permissions firewall security" },
    Page { arg: "shortcuts", name: "Shortcuts", group: Admin, blurb: "Key bindings for the Tern session", short: "Key bindings for Tern", keys: "keybindings keys hotkeys binds" },
    Page { arg: "apps", name: "Default apps", group: Admin, blurb: "Which apps open your links and files", short: "Apps for links and files", keys: "default applications open with mime" },
    Page { arg: "time", name: "Time & weather", group: Admin, blurb: "Timezone, location and the weather", short: "Timezone and weather", keys: "clock timezone location weather" },
    Page { arg: "region", name: "Language & region", group: Admin, blurb: "Your language, and how dates, times, numbers and money look", short: "Language and formats", keys: "language region locale formats date number currency translation" },
    Page { arg: "kdeconnect", name: "KDE Connect", group: Admin, blurb: "Your phone and other devices: pairing them, and what they can do", short: "Your phone with Tern", keys: "phone android iphone mobile tablet pair kdeconnect sms texts" },
    Page { arg: "about", name: "About", group: Admin, blurb: "Tern and the work it's built on", short: "Tern and its credits", keys: "credits version licence" },
];

const fn s(page: &'static str, section: &'static str, name: &'static str, keys: &'static str) -> Setting {
    Setting { page, name, section, keys }
}

pub const SETTINGS: &[Setting] = &[
    // Network
    s("network", "Wi-Fi", "Wi-Fi", "wireless wlan on off"),
    s("network", "Saved Wi-Fi networks", "Saved Wi-Fi networks", "forget known remembered auto connect password"),
    s("network", "Wired", "Wired", "ethernet cable lan port"),
    s("network", "VPN", "VPN", "wireguard openvpn tailscale import tunnel"),
    s("network", "Hotspot", "Hotspot", "tether share internet access point"),
    s("network", "Saved Wi-Fi networks", "IP address and DNS", "static manual dhcp gateway dns ip address"),
    // Displays
    s("displays", "Arrangement", "Arrange displays", "layout position multi monitor"),
    s("displays", "Display", "Use this display", "enable disable turn off monitor"),
    s("displays", "Display", "Resolution", "mode size pixels"),
    s("displays", "Display", "Refresh rate", "hz fps"),
    s("displays", "Display", "Scale", "hidpi zoom dpi fractional"),
    s("displays", "Display", "Rotation", "rotate portrait orientation transform"),
    s("displays", "Display", "Mirror", "duplicate clone"),
    s("displays", "Display", "Variable refresh rate", "vrr freesync gsync adaptive sync"),
    s("displays", "Night light", "Night light", "night shift warm blue light sunset sunrise colour temperature evening manual on off"),
    // Sound
    s("sound", "Output", "Output device", "speakers headphones hdmi bluetooth headset default sink"),
    s("sound", "Output", "Connector", "port headphones speakers jack line out"),
    s("sound", "Output", "Output volume", "loudness level"),
    s("sound", "Output", "Mute", "silence quiet"),
    s("sound", "Output", "Balance", "left right stereo channels"),
    s("sound", "Output", "Test speakers", "left right channel check"),
    s("sound", "Output", "Allow louder than 100%", "over amplification boost 150 maximum volume"),
    s("sound", "Cast", "Cast to", "chromecast google tv nest sonos speaker cast all sound stream network visualizer"),
    s("sound", "Equalizer", "Equalizer", "eq bass treble presets rock pop jazz vocal loudness bands frequencies tone"),
    s("sound", "Equalizer", "Equalizer preset", "eq bass boost treble rock pop jazz classical electronic hip hop acoustic vocal spoken podcast late night small speakers"),
    s("sound", "Input", "Input device", "microphone mic headset webcam default source"),
    s("sound", "Input", "Input volume", "microphone mic gain sensitivity"),
    s("sound", "Input", "Input level", "microphone mic test meter"),
    s("sound", "Apps", "App volume", "per app mixer application streams output"),
    s("sound", "Apps", "Apps using the microphone", "recording privacy mic"),
    s("sound", "Volume keys", "Volume step", "keys increment amount"),
    s("sound", "Volume keys", "Click when the volume changes", "feedback sound beep pop"),
    s("sound", "Devices", "Sound card profile", "hdmi analog surround bluetooth a2dp hfp headset quality codec"),
    s("sound", "System sounds", "Event sounds", "alerts notifications beeps"),
    s("sound", "System sounds", "Input feedback sounds", "clicks button key"),
    s("sound", "System sounds", "Sound theme", "alert sounds"),
    // Keyboard & mouse
    s("input", "Keyboard", "Keyboard layout", "language xkb qwerty dvorak"),
    s("input", "Keyboard", "Caps Lock key", "capslock escape ctrl compose"),
    s("input", "Keyboard", "Repeat delay", "key repeat"),
    s("input", "Keyboard", "Repeat rate", "key repeat speed"),
    s("input", "Pointer", "Pointer jumps to the focused window", "warp mouse"),
    s("input", "Mouse", "Mouse speed", "acceleration sensitivity"),
    s("input", "Mouse", "Left-handed", "swap buttons"),
    s("input", "Mouse", "Natural scrolling", "reverse scroll direction"),
    s("input", "Touchpad", "Tap to click", "trackpad tap"),
    s("input", "Touchpad", "Tap and drag", "trackpad drag"),
    s("input", "Touchpad", "Touchpad scrolling", "two fingers edge"),
    s("input", "Touchpad", "Right-click", "secondary click corner"),
    s("input", "On-screen keyboard", "Opens by itself", "osk virtual touch keyboard touchscreen tablet onscreen"),
    s("input", "On-screen keyboard", "Key height", "osk virtual touch keyboard size bigger"),
    s("input", "On-screen keyboard", "Shortcut keys", "osk virtual touch keyboard custom buttons overview search command icon emoji"),
    s("input", "On-screen keyboard", "Windows", "osk virtual touch keyboard move up cover overlap resize room"),
    s("input", "On-screen keyboard", "Background opacity", "osk virtual touch keyboard transparent transparency see through"),
    // Touchscreen gestures
    s("gestures", "Swipe in from an edge", "Swipe up from the bottom", "osk on-screen keyboard open gesture touch bottom edge"),
    s("gestures", "Swipe in from an edge", "Swipe down from the top", "gesture touch top edge"),
    s("gestures", "Swipe in from an edge", "Swipe in from the left or right", "gesture touch side edge"),
    s("gestures", "Three fingers", "Three-finger swipe", "gesture touch workspace column switch"),
    s("gestures", "Three fingers", "Three-finger tap", "gesture touch"),
    s("gestures", "Four fingers", "Four-finger swipe", "gesture touch overview"),
    s("gestures", "Four fingers", "Four-finger tap", "gesture touch"),
    // Power
    s("power", "When idle", "Lock after", "idle timeout away"),
    s("power", "When idle", "Turn off displays after", "screen blank dpms"),
    s("power", "When idle", "Suspend after", "sleep idle"),
    s("power", "When idle", "Lock before suspend", "sleep"),
    s("power", "Battery", "Charge limit", "battery health threshold"),
    s("power", "Battery", "Low battery", "warning"),
    s("power", "Battery", "Power saver when low", "battery saver"),
    s("power", "Power profiles", "Power profile", "performance balanced power saver"),
    s("power", "Screen brightness", "Brightness on AC and on battery", "screen backlight dim plugged in unplugged default level"),
    s("printers", "Printers", "Default printer", "main printer"),
    s("printers", "Printers", "Print a test page", "test"),
    s("printers", "Print queue", "Cancel printing", "job queue stuck"),
    s("printers", "Add a printer", "Add a printer", "network wifi airprint ipp driverless usb"),
    // Theme
    s("theme", "Accent colour", "Accent colour", "color highlight theme"),
    s("theme", "Accent colour", "Custom colour", "hex accent"),
    s("theme", "Saved themes", "Saved themes", "save switch back preset theme"),
    s("theme", "Mode", "Light, dim or dark", "dark mode light mode night appearance"),
    s("theme", "Icons", "Icon set", "lucide tabler phosphor material fluent mdi iconoir"),
    s("theme", "Fonts", "Text font", "typeface allo"),
    s("theme", "Fonts", "Numbers font", "monospace mono typeface"),
    s("theme", "Cursor", "Cursor theme", "mouse pointer"),
    s("theme", "Cursor", "Cursor size", "mouse pointer big"),
    s("theme", "Cursor", "More cursor themes", "mouse pointer download bibata catppuccin phinger"),
    // Wallpaper
    s("wallpaper", "Desktop", "Desktop background", "wallpaper picture image"),
    s("wallpaper", "Desktop", "Slideshow folder", "shuffle change every rotate"),
    s("wallpaper", "Desktop", "Slideshow transition", "crossfade fade slide wipe blinds split animation effect"),
    s("wallpaper", "Effects", "Blur", "wallpaper"),
    s("wallpaper", "Effects", "Dim", "darken wallpaper"),
    s("wallpaper", "Lock screen", "Lock screen background", "wallpaper picture"),
    // UniBar
    s("unibar", "Bar", "Bar position", "top bottom edge"),
    s("unibar", "Bar", "Bar width", "full fit"),
    s("unibar", "Bar", "Bar on main monitor only", "multiple monitors displays screens all main primary show on"),
    s("unibar", "Bar", "Bar background opacity", "transparent"),
    s("unibar", "Bar", "Bar height", "size"),
    s("unibar", "Items", "Bar items", "workspaces wifi bluetooth kde connect phone volume battery weather clock notifications bell do not disturb reorder show hide"),
    s("unibar", "Clock", "24-hour time", "clock format"),
    s("unibar", "Clock", "Show date", "clock"),
    s("unibar", "Clock", "Week starts on", "calendar monday sunday"),
    s("unibar", "Clock", "Week numbers", "calendar iso"),
    s("unibar", "Sizes", "Bar text and icon size", "scale with bar"),
    s("unibar", "Search", "Search style", "theme look layout launcher slab grid rail shelf headline"),
    s("unibar", "Search", "Search position", "launcher middle"),
    s("unibar", "Search", "Search on which monitor", "launcher multiple monitors displays screens all main active show on"),
    s("unibar", "Search", "Software categories", "apps games internet office show hide"),
    s("unibar", "Search", "Search files", "home folder fd"),
    s("unibar", "Search", "Search Tern Settings", "settings launcher"),
    s("unibar", "Search", "Running apps listed", "windows"),
    s("unibar", "Search", "Run command prefix", "shell"),
    s("unibar", "Drives", "Mount drives when plugged in", "usb sd card automount removable"),
    // Windows
    s("windows", "Focus ring", "Focus ring", "outline active window colour"),
    s("windows", "Border", "Window border", "outline colour width"),
    s("windows", "Shadow", "Window shadow", "drop shadow softness"),
    s("windows", "Layout", "Gaps", "spacing padding"),
    s("windows", "Layout", "Rounded corners", "radius"),
    s("windows", "Layout", "Centre focused column", "center"),
    s("windows", "Animations", "Animations", "motion slide fade speed"),
    s("windows", "App rules", "App rules", "window rules opacity size float"),
    // Overview
    s("overview", "Super", "Tap Super for the overview", "meta windows key double tap twice"),
    s("overview", "Super+Tab", "Hold to switch", "alt tab switcher"),
    s("overview", "Super+Tab", "Carousel switcher", "alt tab switcher style ring circle perspective 3d cards deck flip cover flow"),
    s("overview", "Super+Tab", "Use this style for the overview too", "carousel 3d cards tap super hot corner gesture switcher style"),
    s("overview", "Window cards", "Hide workspace number with one workspace", "badge number cards single monitor"),
    s("overview", "Window cards", "Selected window colour", "highlight selection accent custom colour color opacity shading cards"),
    s("overview", "Background", "Wallpaper behind the overview", "blur"),
    s("overview", "Side panel", "Overview side panel", "gpu network graphs width opacity"),
    s("overview", "Background", "Side panel background", "picture image photo wallpaper custom colour color opacity transparency transparent"),
    s("overview", "Background", "Fade the side panel from the left", "gradient opacity transparency transparent"),
    s("overview", "Side panel", "Shrink the side panel to fit", "scale auto fit no scrolling smaller zoom height"),
    s("overview", "Side panel", "Wallpaper card", "background picture picker strip carousel"),
    s("overview", "Search", "Type to search in the overview", "launcher"),
    s("overview", "Picking a window", "Switch with Enter or Space", "spacebar space bar return select choose key"),
    s("overview", "Side panel", "System graphs: history or bars", "cpu memory ram gpu network usage meter chart line bar graph"),
    s("overview", "Side panel", "What's on the Settings card", "tiles quick settings toggles hide show wifi bluetooth night light mode screenshot clipboard wallpaper kde connect phone volume brightness cog"),
    s("overview", "Side panel", "Spectrum behind Now playing", "visualizer visualiser music audio bars equalizer animation media"),
    s("overview", "Mouse", "Hot corner", "mouse pointer corner top left open overview"),
    s("overview", "Monitors", "Overview on each monitor", "multiple monitors displays screens per monitor each active only side panel"),
    s("overview", "Closing windows", "Super+Q closes the selected window", "close kill"),
    // Notifications
    s("notifications", "Notifications", "Do not disturb", "dnd mute silence"),
    s("notifications", "Notifications", "Notification position", "toasts corner"),
    s("notifications", "Notifications", "Show notifications for", "timeout duration"),
    s("notifications", "Apps", "Notifications from apps", "per app"),
    s("notifications", "From Tern", "Wi-Fi, Bluetooth, drive and power notifications", "wifi toasts"),
    s("notifications", "Volume and brightness", "Show volume and brightness", "osd level"),
    // Users
    s("users", "Your account", "Password", "change password"),
    s("users", "Your account", "Full name", "name"),
    s("users", "Fingerprint", "Add a finger", "fingerprint reader enrol"),
    s("users", "Fingerprint", "Unlock with fingerprint", "lock screen sudo"),
    s("users", "Add a user", "Add a user", "new account"),
    s("users", "Other users", "Administrator", "sudo wheel admin"),
    // Privacy
    s("privacy", "Asking", "Ask with Tern", "permission prompts portal"),
    s("privacy", "Permissions", "Camera", "webcam"),
    s("privacy", "Permissions", "Microphone", "mic audio"),
    s("privacy", "Permissions", "Location", "gps geolocation"),
    s("privacy", "Permissions", "Screenshots", "screen capture"),
    s("privacy", "Firewall", "Firewall", "ufw firewalld block incoming ports"),
    // Shortcuts
    s("shortcuts", "Your shortcuts", "Your shortcuts", "custom keybinding add"),
    s("shortcuts", "Tern's shortcuts", "Tern's shortcuts", "keybindings"),
    // Default apps
    s("apps", "Open with", "Web browser", "default browser links"),
    s("apps", "Open with", "Email", "mail mailto"),
    s("apps", "Open with", "Terminal", "default terminal"),
    s("apps", "Open with", "Text editor", "default editor"),
    s("apps", "Open with", "Images", "photo viewer"),
    s("apps", "Open with", "Video", "player"),
    s("apps", "Open with", "Music", "audio player"),
    s("apps", "Open with", "PDF documents", "pdf viewer"),
    s("apps", "File dialogs", "File dialogs", "portal gtk kde file chooser"),
    // Time & weather
    s("region", "Yours", "Language", "language locale translation"),
    s("region", "Yours", "Formats", "date format number currency money measurement metric paper a4 letter"),
    s("region", "This computer", "Language for the login screen", "system locale localectl"),
    s("region", "Add a language", "Add a language", "locale-gen install language"),
    // KDE Connect
    s("kdeconnect", "KDE Connect", "Turn KDE Connect on", "phone enable start install set up"),
    s("kdeconnect", "KDE Connect", "This computer's name for devices", "rename device name"),
    s("kdeconnect", "Your devices", "Paired devices and their features", "phone ring find battery clipboard files sms messages notifications unpair permissions"),
    s("kdeconnect", "Add a device", "Pair a phone", "android iphone tablet pairing connect new address ip"),
    s("kdeconnect", "Add a device", "KDE Connect over Bluetooth", "phone link"),
    s("time", "Timezone", "Timezone", "time zone clock"),
    s("time", "Location", "Location", "city"),
    s("time", "Weather", "Show the weather", "forecast"),
    s("time", "Weather", "Temperature units", "celsius fahrenheit"),
    s("time", "Weather", "Wind speed units", "km/h mph"),
    s("time", "Weather", "Notify when the weather updates", "notification forecast alert"),
];

pub fn page(arg: &str) -> Option<&'static Page> {
    PAGES.iter().find(|p| p.arg == arg)
}

/// Higher is better; None is no match. `q` is lower case.
pub fn score(hay: &str, q: &str) -> Option<i32> {
    if hay.is_empty() || q.is_empty() {
        return None;
    }
    let h = hay.to_lowercase();
    if h == q {
        return Some(100);
    }
    if h.starts_with(q) {
        return Some(80);
    }
    let i = h.find(q)?;
    let prev = h[..i].chars().last();
    Some(if prev.is_some_and(|c| " -_./·&+".contains(c)) { 60 } else { 40 })
}

/// A setting (or a whole page, `setting` None) found by `search`.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub page: &'static Page,
    pub setting: Option<&'static Setting>,
    pub score: i32,
}

impl Hit {
    pub fn name(&self) -> &'static str {
        self.setting.map(|s| s.name).unwrap_or(self.page.name)
    }
    /// Where it is, like "Appearance › UniBar › Clock".
    pub fn place(&self) -> String {
        match self.setting {
            Some(s) if !s.section.eq_ignore_ascii_case(s.name) => format!("{} › {} › {}", self.page.group.name(), self.page.name, s.section),
            Some(_) => format!("{} › {}", self.page.group.name(), self.page.name),
            None => self.page.group.name().to_string(),
        }
    }
}

/// Pages and settings matching `query`, best first. Every word must match somewhere.
pub fn search(query: &str) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    // the whole query against the name scores best; each word must turn up somewhere
    let rank = |name: &str, rest: &[&str]| -> Option<i32> {
        let whole = score(name, &q).map(|s| s + 20);
        let each: Option<i32> = words.iter().map(|w| std::iter::once(name).chain(rest.iter().copied()).enumerate().filter_map(|(i, f)| score(f, w).map(|s| s - i as i32 * 10)).max()).sum();
        whole.into_iter().chain(each.map(|s| s / words.len() as i32)).max()
    };
    let mut hits: Vec<Hit> = PAGES.iter().filter_map(|p| rank(p.name, &[p.keys, p.blurb]).map(|score| Hit { page: p, setting: None, score: score + 5 })).collect();
    for st in SETTINGS {
        let Some(p) = page(st.page) else { continue };
        if let Some(score) = rank(st.name, &[st.keys, st.section, p.name]) {
            hits.push(Hit { page: p, setting: Some(st), score });
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name().len().cmp(&b.name().len())));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorts_fit_one_line() {
        for p in PAGES {
            assert!(p.short.chars().count() <= 26, "{} is too long", p.short);
        }
    }

    #[test]
    fn every_setting_names_a_page() {
        for s in SETTINGS {
            assert!(page(s.page).is_some(), "{} names no page {}", s.name, s.page);
        }
    }

    #[test]
    fn finds_by_name_keyword_and_page() {
        assert_eq!(search("gaps")[0].name(), "Gaps");
        assert_eq!(search("wifi notif")[0].page.arg, "notifications");
        assert_eq!(search("fahrenheit")[0].name(), "Temperature units");
        assert_eq!(search("displays")[0].setting.map(|s| s.name), None);
        assert!(search("zzzz").is_empty());
    }
}
