//! tern-shell: the Tern bottom bar and Super search, as Wayland layer-shell surfaces.
//!
//!   tern-shell                       run the shell
//!   tern-shell msg search toggle     open or close the search
//!   tern-shell msg search query fire open the search with text

// shared with tern-settings and tern-lock, which use parts the bar does not
#[allow(dead_code)]
mod config;
mod nightlight;
mod cast;
mod equalizer;
mod visualizer;
mod audio;
mod bluetooth;
mod capture;
mod events;
mod notify;
mod toasts;
mod notegroups;
#[allow(dead_code)]
mod fonts;
mod hw;
#[allow(dead_code)]
mod icons;
mod idle;
mod locker;
mod network;
mod niri;
mod wall_tiles;
mod wall_strip;
mod fit;
mod reveal;
mod weather_anim;
mod power;
mod ipc;
// tern-settings uses the rest of it
#[allow(dead_code)]
mod kdeconnect;
mod pane;
mod phone;
mod panel_bg;
mod calc;
mod search;
mod status;
mod sysmon;
mod toplevels;
mod tray;
mod polkit;
mod access;
mod fingerprint;
mod clipboard;
mod drives;
mod record;
mod screenshot;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{Space, Text, button, checkbox, column, container, image, mouse_area, pick_list, responsive, row, sensor, scrollable, slider, stack, svg, text_input, toggler, tooltip};
use iced::{Alignment, Border, Color, Element, Event, Length, Point, Subscription, Task, keyboard, window};
use iced_layershell::build_pattern::daemon;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use search::{Action, App, Item};
use std::collections::HashMap;
use toplevels::{Toplevels, Window, Workspace};

mod theme {
    use iced::{Color, Font};
    const fn rgb(hex: u32) -> Color {
        Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }
    static MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    fn p() -> &'static tern_common::palette::Palette {
        mode().palette()
    }
    /// Light, dim or dark, from the settings.
    pub fn mode() -> crate::config::Mode {
        crate::config::Mode::from_u8(MODE.load(std::sync::atomic::Ordering::Relaxed))
    }
    pub fn panel() -> Color {
        Color { a: 0.95, ..rgb(p().panel) }
    }
    pub fn surface() -> Color {
        rgb(p().surface)
    }
    pub fn surface2() -> Color {
        rgb(p().surface2)
    }
    pub fn line() -> Color {
        rgb(p().line)
    }
    pub fn text() -> Color {
        rgb(p().text)
    }
    /// Labels and quieter text (light enough to read at small sizes on a card).
    pub fn dim() -> Color {
        rgb(p().dim)
    }
    /// Secondary text on the side panel's cards: between text and dim.
    pub fn soft() -> Color {
        rgb(p().soft)
    }
    /// The side panel's cards, a step above the panel, and their edge.
    pub fn card() -> Color {
        rgb(p().card)
    }
    pub fn card_line() -> Color {
        rgb(p().card_line)
    }
    pub fn error() -> Color {
        rgb(p().error)
    }
    pub fn warning() -> Color {
        rgb(p().warning)
    }
    /// Text and icons on the accent colour: dark in every mode, as the accents are all bright.
    pub fn on_accent() -> Color {
        rgb(tern_common::palette::DARK.panel)
    }
    /// A hovered accent button: light grey in the dark modes, a pale step in light.
    pub fn hover_strong() -> Color {
        if mode().is_light() { surface2() } else { text() }
    }
    pub fn scrim() -> Color {
        Color { a: 0.55, ..rgb(p().scrim) }
    }
    static ACCENT_RGB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xf0a64a);
    static BAR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(30);
    /// Accent colour from the settings.
    pub fn accent() -> Color {
        let v = ACCENT_RGB.load(std::sync::atomic::Ordering::Relaxed);
        Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    /// Bar height from the settings.
    pub fn bar_height() -> u32 {
        BAR.load(std::sync::atomic::Ordering::Relaxed)
    }
    static FONTS: std::sync::RwLock<(Font, Font)> = std::sync::RwLock::new((Font::DEFAULT, Font::MONOSPACE));
    static BAR_ALPHA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(95);
    /// The bar's background, at the opacity from the settings.
    pub fn bar_bg() -> Color {
        Color { a: BAR_ALPHA.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0, ..panel() }
    }
    static BAR_TEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(13);
    static BAR_ICON: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(15);
    /// Text font from the settings.
    pub fn font() -> Font {
        FONTS.read().unwrap().0
    }
    /// Font for numbers and labels from the settings.
    pub fn mono() -> Font {
        FONTS.read().unwrap().1
    }
    /// Text size in the bar and search box.
    pub fn bar_text() -> f32 {
        BAR_TEXT.load(std::sync::atomic::Ordering::Relaxed) as f32
    }
    /// Icon size in the bar.
    pub fn bar_icon() -> f32 {
        BAR_ICON.load(std::sync::atomic::Ordering::Relaxed) as f32
    }
    pub fn apply(cfg: &crate::config::Config) {
        use std::sync::atomic::Ordering::Relaxed;
        ACCENT_RGB.store(cfg.accent_rgb(), Relaxed);
        MODE.store(cfg.mode.to_u8(), Relaxed);
        BAR.store(cfg.bar_height, Relaxed);
        BAR_TEXT.store(cfg.bar_text_size() as u32, Relaxed);
        BAR_ALPHA.store(cfg.bar_opacity.min(100), Relaxed);
        BAR_ICON.store(cfg.bar_icon_size() as u32, Relaxed);
        *FONTS.write().unwrap() = (crate::fonts::font(&cfg.font, Font::DEFAULT), crate::fonts::font(&cfg.mono_font, Font::MONOSPACE));
    }
    pub const ACCENT2: Color = rgb(0x6cc3c9);
    /// The side panel's GPU graph.
    pub const ACCENT3: Color = rgb(0xb48ead);
    pub const SIZE: f32 = 13.0;
}

/// `iced::widget::text` in the font from the settings. Calls that set `.font(...)` override it.
fn text<'a>(fragment: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(fragment).font(theme::font())
}
/// The font list entry that means "the system default".
/// Width of the search box when it starts growing out of the bar's search hint.
const START_W: f32 = 260.0;
const INPUT_ID: &str = "tern-search-input";
const WIFI_PW_ID: &str = "tern-wifi-password";
const PK_INPUT_ID: &str = "tern-polkit-password";
/// How many of the latest screenshots are shown.
const SHOTS: usize = 3;
/// Space between bar items, between an item's icon and its text, and at the bar's ends.
const ITEM_GAP: f32 = 16.0;
const ICON_GAP: f32 = 6.0;
const BAR_PAD: f32 = 14.0;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("msg") => return ipc::send(&args[1..]),
        Some("brightness") => return brightness(args.get(1).map(String::as_str).unwrap_or("")),
        Some("-h" | "--help" | "help") => {
            println!("usage: tern-shell [msg search toggle|open|close|query TEXT] [msg power|volume|network|calendar|session toggle|open|close] [brightness +N|-N|N]");
            return std::process::ExitCode::SUCCESS;
        }
        _ => {}
    }
    // The bar and panels are see-through, so their surfaces need a real alpha channel. iced
    // takes the first plain (non-sRGB) format the driver lists, and Mesa lists a 10-bit one
    // first, whose alpha has only 2 bits: anything from about 83% shows as solid, anything
    // below as two-thirds, and text edges come out ragged. This Mesa option lists the usual
    // 8-bit format first instead (other drivers ignore it).
    if std::env::var_os("vk_wsi_force_bgra8_unorm_first").is_none() {
        // SAFETY: nothing else is running yet (no threads have been started).
        unsafe { std::env::set_var("vk_wsi_force_bgra8_unorm_first", "true") };
    }
    adopt_children();
    theme::apply(&config::Config::load());
    // UniBar on every monitor, or (set so) just on the main one
    let target = bar_target(&config::Config::load());
    let start_mode = match target.clone() {
        Some(name) => StartMode::TargetScreen(name),
        None => StartMode::AllScreens,
    };
    let _ = BAR_TARGET.set(target);
    let result = daemon(Shell::new, || "tern-shell".to_string(), Shell::update, Shell::view)
        .subscription(Shell::subscription)
        .style(Shell::style)
        .theme(Shell::theme)
        .settings(Settings {
            layer_settings: LayerShellSettings {
                size: Some((0, theme::bar_height())),
                exclusive_zone: theme::bar_height() as i32,
                anchor: config::Config::load().bar_anchor(),
                layer: Layer::Top,
                keyboard_interactivity: KeyboardInteractivity::None,
                start_mode,
                ..Default::default()
            },
            default_text_size: theme::SIZE.into(),
            ..Default::default()
        })
        .run();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tern-shell: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// The monitors' connectors; none if niri couldn't be asked, which keeps what there was.
fn screen_names() -> Vec<String> {
    niri::screens_now().into_iter().map(|(n, _)| n).collect()
}

/// The monitor UniBar was started on when it's on just the main one (`None`: on all of them).
static BAR_TARGET: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Where UniBar goes: `None` for every monitor, else the main one's connector. Without niri's
/// list, every monitor.
fn bar_target(cfg: &config::Config) -> Option<String> {
    if cfg.bar_monitors != config::BarMonitors::Main {
        return None;
    }
    config::main_monitor(&cfg.main_monitor, &niri::screens_now())
}

/// UniBar can't move between monitors once it's up, so it starts again in place (same process,
/// so systemd and the session don't notice) when where it belongs changes.
fn restart_in_place() {
    use std::os::unix::process::CommandExt;
    let mut args = std::env::args_os();
    let argv0 = args.next().map(PathBuf::from);
    // the path it was started by (an updated install replaces the file /proc/self/exe names)
    let exe = argv0.filter(|p| p.components().count() > 1 && p.exists()).or_else(|| std::env::current_exe().ok().filter(|p| p.exists()));
    if let Some(exe) = exe {
        let e = std::process::Command::new(exe).args(args).exec();
        eprintln!("tern-shell: couldn't restart: {e}");
    }
}

/// After `restart_in_place`, the children of the old image are still ours, but the threads that
/// waited on them are gone: wait on them again, so they don't stay as zombies when they exit (a
/// dead tern-lock left that way looks to pgrep like a lock screen that's up). The old image's
/// own event monitors are stopped too, since this one starts its own.
fn adopt_children() {
    const MONITORS: [&str; 4] = ["pactl", "udevadm", "nmcli", "dbus-monitor"];
    let me = std::process::id();
    let Ok(dir) = std::fs::read_dir("/proc") else { return };
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else { continue };
        // "pid (comm) state ppid ...": comm may hold spaces or parentheses, so split at the last ')'
        let Some((head, rest)) = stat.rsplit_once(')') else { continue };
        let comm = head.split_once('(').map(|(_, c)| c).unwrap_or("");
        if rest.split_whitespace().nth(1).and_then(|p| p.parse::<u32>().ok()) != Some(me) {
            continue;
        }
        if MONITORS.contains(&comm) {
            // SAFETY: plain syscall on a child of ours
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        std::thread::spawn(move || {
            let mut status = 0;
            // SAFETY: plain syscall on a child of ours; retried when a signal interrupts it
            while unsafe { libc::waitpid(pid, &mut status, 0) } == -1 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {}
        });
    }
}

#[derive(Default)]
struct Shell {
    /// wlsunset, run as the Displays page's night light says.
    night: nightlight::NightLight,
    /// The spectrum behind the side panel's Now playing card: what's playing, and its bars.
    panel_vis: tern_common::spectrum::Capture,
    panel_bars: tern_common::spectrum::Bars,
    /// The fullscreen visualizer: its surface, and its state while it's up.
    vis_win: Option<window::Id>,
    vis: Option<visualizer::Visualizer>,
    eq: equalizer::Equalizer,
    cast: cast::Cast,
    overlay: Option<window::Id>,
    /// The search on the other monitors when it opens on all of them (pointer only: the keys
    /// stay with `overlay`).
    search_extra: Vec<window::Id>,
    /// How much of the bottom the on-screen keyboard covers (tern-osk says): the search keeps
    /// above it, to be typed in with it.
    osk_height: u32,
    apps: Arc<Vec<App>>,
    toplevels: Option<Toplevels>,
    windows: Vec<Window>,
    workspaces: Vec<Workspace>,
    status: status::Status,
    // search state
    query: String,
    results: Vec<Item>,
    selected: usize,
    skip_window: Option<u32>,
    recent: Vec<PathBuf>,
    fd: (String, Vec<PathBuf>),
    pointer_from: Option<Point>,
    hover_armed: bool,
    /// When the search box started growing out of the bar's search hint.
    search_anim: Option<Instant>,
    /// Keep redrawing until then (a menu that has just opened).
    redraw_until: Option<Instant>,
    // Super+Tab switcher
    switcher: Option<window::Id>,
    sw_list: Vec<Window>,
    sw_sel: usize,
    sw_from: Option<u32>,
    sw_sticky: bool,
    /// Super is held (as far as the switcher has seen), since when, and whether Super+Tab was
    /// pressed again during this hold.
    sw_super_down: bool,
    sw_hold_start: Option<Instant>,
    sw_cycled: bool,
    /// A Super tap opens the sticky overview, so Super+Tab is a plain switcher.
    sw_super_tap: bool,
    /// How this opening shows the windows: the grid, or (opened by Super+Tab so set) the
    /// carousel ring or the deck of 3D cards.
    sw_style: config::SwitcherStyle,
    /// Where the ring or deck is turned to (a place in the list, eased toward the selected one).
    sw_car_pos: f32,
    sw_car_at: Option<Instant>,
    /// The wallpaper behind the overview, when it shows one.
    sw_bg: Option<SwitcherBg>,
    /// CPU and memory use over the last five minutes, for the side panel.
    sysmon: sysmon::SysMon,
    /// The side panel's Wallpaper card: the pictures to pick from and where its strip is.
    walls: wall_strip::WallStrip,
    /// Where niri has the overview's windows (by Tern's id), for zooming between there and the grid.
    sw_place: HashMap<u32, niri::Placed>,
    /// The output's workspaces and its size, for the previews down the overview's left edge.
    sw_spaces: Vec<niri::Workspace>,
    sw_output: Option<(f32, f32)>,
    /// The monitors in the order they sit, for grouping the workspaces.
    sw_screens: Vec<niri::Screen>,
    /// With an overview on each monitor: the one it opened on (keys and the side panel), and
    /// the surfaces on the others, by output.
    sw_main_output: Option<String>,
    sw_extra: Vec<(window::Id, String)>,
    /// The preview under the pointer, and how far each is slid out (0 half hidden, 1 out).
    sw_ws_hover: Option<u64>,
    sw_ws_slide: HashMap<u64, f32>,
    sw_slide_at: Option<Instant>,
    /// The pointer over the overview, and a window being dragged to a workspace.
    sw_cursor: iced::Point,
    sw_drag: Option<Drag>,
    /// The overview's opening: when it was asked for, whether its surface is up and the windows'
    /// places are known (it starts when both are), and when it started.
    sw_open_at: Option<Instant>,
    sw_opened: bool,
    sw_placed: bool,
    sw_anim_at: Option<Instant>,
    /// Closing: when it started, and the window to bring forward once it has.
    sw_leaving: Option<Instant>,
    sw_leave_activate: Option<u32>,
    /// The window picked to close the overview, which zooms to where niri brings it.
    sw_picked: Option<u32>,
    /// The wallpaper worked out ahead of time, for the next time the overview opens.
    sw_bg_ready: Option<BgReady>,
    /// It is being worked out again.
    sw_bg_loading: bool,
    /// The side panel's own picture (Overview settings), ready to draw, and whether it's being made.
    panel_bg: Option<panel_bg::Ready>,
    panel_bg_loading: bool,
    /// When the wallpaper's settings last changed, to work it out again when they do.
    wallpaper_modified: Option<std::time::SystemTime>,
    /// Windows closed from the overview that the compositor still lists (so they aren't re-added).
    sw_closing: std::collections::HashSet<u32>,
    /// Columns the switcher's grid has now (set while drawing it), for the up and down arrows.
    sw_cols: std::cell::Cell<usize>,
    /// Where the first window picture in the grid starts, down from the overview's top (set
    /// while laying the grid out), to line the workspace previews up with it.
    /// By the output the overview surface is on ("" for the one showing everything).
    sw_grid_top: std::cell::RefCell<HashMap<String, f32>>,
    /// The grid's area as last drawn, while it fits without scrolling (cards' places are worked
    /// out from it, to move the rest into the space a closed window leaves).
    sw_grid_size: std::cell::Cell<Option<iced::Size>>,
    /// Cards sliding into new places after a window was closed: when, and where each started.
    sw_reflow: Option<(Instant, HashMap<u32, iced::Rectangle>)>,
    /// Closed windows' cards fading out where they were.
    sw_fading: Vec<Fading>,
    /// Window pictures, when the compositor can capture windows.
    capture: Option<capture::Capture>,
    thumbs: std::collections::HashMap<u32, capture::Thumb>,
    /// Apps with still previews (or hidden from sharing), read as the overview opens.
    sw_still: std::collections::HashSet<String>,
    pane: pane::Pane,
    /// The list open under the side panel's Wi-Fi and Bluetooth tiles.
    pane_open: Option<PaneSection>,
    /// UniBar's menus: when each one's window opened (it slides out from the bar from then),
    /// and the ones sliding back in before their windows go.
    popup_opened: HashMap<window::Id, Instant>,
    popup_closing: Vec<ClosingMenu>,
    /// The window `view` is drawing, so a menu knows how far it's slid.
    drawing: std::cell::Cell<Option<window::Id>>,
    /// The open tile's options sliding open: since when, and how much showed then. And a tile's
    /// sliding shut, likewise.
    pane_open_at: Option<(Instant, f32)>,
    pane_closing: Option<(PaneSection, Instant, f32)>,
    bt: bluetooth::Bluetooth,
    bt_scanning: bool,
    bt_busy: Option<String>,
    bt_error: Option<String>,
    // settings
    config: config::Config,
    /// When unibar.toml last changed (Tern Settings edits it), to apply edits as they happen.
    config_modified: Option<std::time::SystemTime>,
    // battery menu
    power_menu: Option<window::Id>,
    power: power::Power,
    power_error: Option<String>,
    // power (session) menu
    session_menu: Option<window::Id>,
    /// The action waiting for a second click to confirm.
    session_confirm: Option<SessionAction>,
    can_hibernate: bool,
    // calendar
    calendar_menu: Option<window::Id>,
    /// First day of the month the calendar shows.
    cal_month: Option<chrono::NaiveDate>,
    // network menu
    network_menu: Option<window::Id>,
    bluetooth_menu: Option<window::Id>,
    /// The weather (Time & weather page): settings, the last forecast, and when it was asked for.
    weather_cfg: tern_common::weather::Settings,
    weather_cfg_modified: Option<std::time::SystemTime>,
    weather: Option<Result<tern_common::weather::Weather, String>>,
    /// By the wall clock, not `Instant`: that stops while the laptop sleeps, so a forecast
    /// asked for last night still looked fresh the next morning.
    weather_at: Option<std::time::SystemTime>,
    /// The last update failed (the last good forecast still shows): try again soon.
    weather_failed: bool,
    /// The side panel's forecast is showing.
    weather_open: bool,
    /// The forecast sliding open and shut under the heading.
    weather_slide: reveal::Slide,
    /// Don't notify about the next update: it's only the weather settings having changed.
    weather_quiet: bool,
    /// You, for the top of the search: name, user@host, and your photo (bytes, picture), read
    /// when the search opens.
    me: Option<(String, String, Option<(Vec<u8>, image::Handle)>)>,
    /// Dragging a pinned app: which one (its place in the shown list) and whether it has moved
    /// far enough to be a drag rather than a click; where the pointer is over the pins, and where
    /// it was pressed.
    pin_drag: Option<(usize, bool)>,
    /// The search's power button is showing lock, suspend… in place of the results.
    search_power: bool,
    pin_x: f32,
    pin_press_x: f32,
    /// Now Playing: when the media was read (to move the progress bar on), its cover art (url,
    /// picture) and the one being fetched, and a seek being dragged (seconds).
    media_at: Option<Instant>,
    art: Option<(String, image::Handle)>,
    art_loading: Option<String>,
    media_seek: Option<f32>,
    media_ticks: u32,
    /// Notifications: kept for the side panel (oldest first), showing as toasts, and the
    /// connection to tell apps what happened to them.
    notes: Vec<notify::Note>,
    /// The app whose notifications the side panel is showing (its group key), or `None` for the
    /// summary: latest notification and one row per app.
    notes_group: Option<String>,
    toasts: Vec<toasts::Toast>,
    toast_window: Option<window::Id>,
    toast_hover: Option<u32>,
    notify_bus: Option<notify::Bus>,
    /// Where the toast surface was opened.
    toast_pos: config::NotifyPosition,
    /// The volume or brightness level at the bottom of the screen.
    osd: Option<toasts::Osd>,
    osd_window: Option<window::Id>,
    brightness_seen: Option<u8>,
    /// A status has been read, so changes after it can be announced.
    status_seen: bool,
    /// Idle timers, and the Power page's settings they follow.
    idle: Option<idle::Idle>,
    power_cfg: tern_common::power::Power,
    power_cfg_modified: Option<std::time::SystemTime>,
    /// On battery power, as last seen (decides which timeouts and profile apply).
    on_battery: bool,
    /// The low-battery power saver has been switched on (until plugged in again).
    saver_on: bool,
    /// What the bar's Bluetooth item shows (`None`: no Bluetooth).
    bt_status: Option<bluetooth::Quick>,
    net: network::Details,
    net_scanning: bool,
    /// What the menu is doing, e.g. "Connecting to Home…".
    net_busy: Option<String>,
    net_error: Option<String>,
    /// The secured network the password field is open for, and what is typed in it.
    net_password_for: Option<String>,
    net_password: String,
    // volume menu
    volume_menu: Option<window::Id>,
    audio: audio::Audio,
    /// Width of the bar panel in Fit mode, to line the battery menu up with it.
    fit_panel_w: f32,
    bars: Vec<window::Id>,
    /// The hot corners, one per monitor, and the corner and monitors they were made for.
    hot_corners: Vec<window::Id>,
    hot_corner_made: (config::HotCorner, Vec<String>),
    /// When the overview last closed: a corner the pointer is still in doesn't open it again.
    sw_closed_at: Option<Instant>,
    /// The last Super tap that didn't open the overview, waiting for a second (double tap).
    super_tap_at: Option<Instant>,
    /// The tray: the connection to its items, the items (in the order they came), and the menu
    /// open for one (its key, menu path and entries, `None` while loading) with its open submenus.
    tray: Option<tray::Tray>,
    tray_items: Vec<tray::Item>,
    tray_menu: Option<window::Id>,
    tray_menu_data: Option<(String, String, Option<Vec<tray::MenuEntry>>)>,
    tray_menu_open: Vec<i32>,
    /// polkit: the agent, the requests waiting (the first one is showing), its dialog and state.
    pk_agent: Option<polkit::Agent>,
    pk_queue: Vec<polkit::Request>,
    pk_window: Option<window::Id>,
    pk: PkState,
    /// Permission prompts for sandboxed apps: the questions waiting (the first is showing) and
    /// their dialog.
    access: Option<access::Prompts>,
    access_queue: Vec<access::Ask>,
    access_window: Option<window::Id>,
    /// The fingerprint check for the question showing: its id, the check (to stop it), how it's going.
    access_finger: Option<(u64, iced::task::Handle)>,
    access_finger_step: Option<fingerprint::Step>,
    /// The clipboard history (newest first, in memory only) and the connection to set it.
    clipboard: Option<clipboard::Clipboard>,
    clips: Vec<clipboard::Clip>,
    clip_menu: Option<window::Id>,
    /// The bar's notifications menu.
    notes_menu: Option<window::Id>,
    /// The latest screenshots, and the bar's screenshot menu.
    shots: Vec<screenshot::Shot>,
    /// The screen recording under way, and whether one is starting.
    recording: Option<record::Recording>,
    record_starting: bool,
    /// The screenshot menu is on Record.
    record_mode: bool,
    shot_menu: Option<window::Id>,
    /// Removable drives plugged in now, and the bar's menu of them.
    drives: Vec<drives::Volume>,
    drives_menu: Option<window::Id>,
    /// The drive being mounted, unmounted or powered off, and the last thing that went wrong.
    drives_busy: Option<String>,
    drives_error: Option<String>,
    /// KDE Connect and its devices, its bar menu, whether something asked of it is under way,
    /// and what came of the last.
    kc: kdeconnect::State,
    kc_menu: Option<window::Id>,
    kc_busy: bool,
    kc_said: Option<Result<String, String>>,
}

/// The password dialog for the request showing.
#[derive(Default)]
struct PkState {
    /// Which of the request's users is authenticating.
    user: usize,
    /// The check under way, and which one it is (steps from an older one are ignored).
    session: Option<polkit::Session>,
    generation: u64,
    /// The helper's question waiting for an answer: (text, show what's typed).
    prompt: Option<(String, bool)>,
    info: Option<String>,
    error: Option<String>,
    input: String,
    /// An answer typed before the helper asked (it waits on the fingerprint reader first).
    queued: Option<String>,
    /// An answer was sent in this check (so a failure means it was wrong).
    answered: bool,
    busy: bool,
}

/// What the power menu can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionAction {
    Lock,
    Suspend,
    Hibernate,
    Logout,
    Reboot,
    Shutdown,
}

impl SessionAction {
    fn label(self) -> &'static str {
        match self {
            SessionAction::Lock => "Lock",
            SessionAction::Suspend => "Suspend",
            SessionAction::Hibernate => "Hibernate",
            SessionAction::Logout => "Log out",
            SessionAction::Reboot => "Restart",
            SessionAction::Shutdown => "Shut down",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            SessionAction::Lock => "Lock the screen",
            SessionAction::Suspend => "Sleep, keeping everything open",
            SessionAction::Hibernate => "Save to disk and power off",
            SessionAction::Logout => "End the session; unsaved work is lost",
            SessionAction::Reboot => "Restart the computer",
            SessionAction::Shutdown => "Turn the computer off",
        }
    }

    fn icon(self, g: &icons::Glyphs) -> &'static [u8] {
        match self {
            SessionAction::Lock => g.lock,
            SessionAction::Suspend => g.suspend,
            SessionAction::Hibernate => g.hibernate,
            SessionAction::Logout => g.logout,
            SessionAction::Reboot => g.restart,
            SessionAction::Shutdown => g.power,
        }
    }

    /// Ends the session or turns the computer off, so it asks twice.
    fn confirm(self) -> bool {
        matches!(self, SessionAction::Logout | SessionAction::Reboot | SessionAction::Shutdown)
    }

    fn command(self) -> String {
        match self {
            // tern-lock in the Tern session, logind (DMS's lock screen) elsewhere
            SessionAction::Lock => locker::MENU_LOCK.into(),
            // lock before sleeping, so the desktop isn't visible on waking
            SessionAction::Suspend => locker::lock_then("systemctl suspend"),
            SessionAction::Hibernate => locker::lock_then("systemctl hibernate"),
            // niri ends the session; without niri, end this user's graphical login session
            SessionAction::Logout => {
                "niri msg action quit --skip-confirmation || loginctl terminate-session \"$(loginctl show-user \"$(id -u)\" -p Display --value)\"".into()
            }
            SessionAction::Reboot => "systemctl reboot".into(),
            SessionAction::Shutdown => "systemctl poweroff".into(),
        }
    }
}

/// Gear icon (Material Design "settings" glyph, Apache-2.0).

const GEAR_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#ffffff" d="M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58a.49.49 0 0 0 .12-.61l-1.92-3.32a.488.488 0 0 0-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54a.484.484 0 0 0-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58a.49.49 0 0 0-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.01-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z"/></svg>"##;

/// Software update icon (Material Design "system_update_alt" glyph, Apache-2.0).
const UPDATE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#ffffff" d="M12 16.5l4-4h-3v-9h-2v9H8l4 4zm9-13h-6v1.99h6v14.03H3V5.49h6V3.5H3c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h18c1.1 0 2-.9 2-2v-14c0-1.1-.9-2-2-2z"/></svg>"##;

/// Space between the switcher's windows, and what each card adds around its picture
/// (padding, and the name and title under it).
const SW_GAP: f32 = 14.0;
/// The overview's top padding, the gap under its "N windows" heading, and a card's padding.
const SW_TOP: f32 = 28.0;
const SW_HEAD_GAP: f32 = 16.0;
/// The "N windows" pill: its padding top and bottom (plus its 1 px border).
const SW_PILL_Y: f32 = 4.0;
const SW_CARD_PAD: f32 = 10.0;
const SW_CARD_X: f32 = 20.0;
const SW_CARD_Y: f32 = 20.0 + 6.0 + 20.0 + 6.0 + 16.0;
/// Below this picture height the grid stops shrinking and scrolls instead.
const SW_MIN_PREVIEW_H: f32 = 90.0;

/// The switcher's grid for `n` windows in a `w` × `h` area: the number of columns that makes the
/// pictures (of shape `aspect`, width over height) as big as they can be, and the picture size.
/// One window fills the area, two share it, more make rows; past what fits, it scrolls.
/// A battery's state in words, and the time left or to full when known.
fn battery_state(b: &power::Battery) -> (&str, Option<String>) {
    match b.state.as_str() {
        "discharging" => ("On battery", b.time_to_empty.map(|t| format!("{} left", power::format_duration(t)))),
        "charging" => ("Charging", b.time_to_full.map(|t| format!("{} to full", power::format_duration(t)))),
        "fully-charged" => ("Fully charged", None),
        "pending-charge" => ("Plugged in, not charging", b.charge_limit.map(|l| format!("Held by the {l}% charge limit"))),
        "" => ("Unknown", None),
        other => (other, None),
    }
}

/// UniBar's menus, each in its own window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Power,
    Volume,
    Network,
    Bluetooth,
    Calendar,
    Session,
    Tray,
    Clip,
    Notes,
    Shot,
    Drives,
    KdeConnect,
}

/// A menu sliding back into the bar: its window, which menu, since when and how much showed
/// then. A tray menu keeps its entries to draw, as they're cleared at once.
#[derive(Debug, Clone)]
struct ClosingMenu {
    id: window::Id,
    menu: Menu,
    at: Instant,
    from: f32,
    tray: Option<(String, String, Option<Vec<tray::MenuEntry>>)>,
}

/// The lists that open under the side panel's tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneSection {
    Wifi,
    Bluetooth,
    NightLight,
    Mode,
    Screenshot,
    Clipboard,
    KdeConnect,
}

impl PaneSection {
    /// The Settings card item it's the tile of.
    fn item(self) -> config::PanelSetting {
        match self {
            PaneSection::Wifi => config::PanelSetting::Wifi,
            PaneSection::Bluetooth => config::PanelSetting::Bluetooth,
            PaneSection::NightLight => config::PanelSetting::NightLight,
            PaneSection::Mode => config::PanelSetting::Mode,
            PaneSection::Screenshot => config::PanelSetting::Screenshot,
            PaneSection::Clipboard => config::PanelSetting::Clipboard,
            PaneSection::KdeConnect => config::PanelSetting::KdeConnect,
        }
    }
}

/// How long a tile's options take to slide open or shut.
const PANE_SLIDE: Duration = reveal::SLIDE;

/// How far through its slide (0 to 1) something that started at `at` is.
fn pane_slide(at: Instant) -> f32 {
    (at.elapsed().as_secs_f32() / PANE_SLIDE.as_secs_f32()).min(1.0)
}

/// A tile in the side panel's settings: click it for its options; its pill (Wi-Fi and Bluetooth
/// have one: `Some((state, message))`) turns it on or off. A tile that's on is tinted.
fn tile(icon: &'static [u8], label: &'static str, sub: String, power: Option<(Option<bool>, Message)>, open: bool, section: PaneSection) -> Element<'static, Message> {
    let on = power.as_ref().is_some_and(|(on, _)| *on == Some(true));
    // one line, so tiles side by side stay the same height (less room beside a pill)
    let sub = truncate(&sub, if power.is_some() { 15 } else { 24 });
    let pill = power.map(|(on, power)| pill(on, power));
    let mut line: iced::widget::Row<'static, Message> = row![
        svg(svg::Handle::from_memory(icon)).width(16).height(16).style(move |_, _| svg::Style { color: Some(if on { theme::accent() } else { theme::dim() }) }),
        column![
            text(label).color(theme::text()).wrapping(iced::widget::text::Wrapping::None),
            text(sub).size(theme::SIZE - 2.0).color(if on { theme::soft() } else { theme::dim() }).wrapping(iced::widget::text::Wrapping::None)
        ]
        .spacing(2)
        .width(Length::Fill)
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(p) = pill {
        line = line.push(p);
    }
    line = line.push(text(if open { "▴" } else { "▾" }).color(if open { theme::accent() } else { theme::dim() }));
    tile_button(line.into(), on, open, section)
}

/// A tile that does one thing when clicked rather than opening options (the Wallpaper tile: on
/// to the next picture), with a ↻ where the others have their ▾.
fn action_tile(icon: &'static [u8], label: &'static str, sub: String, press: Message) -> Element<'static, Message> {
    let line = row![
        svg(svg::Handle::from_memory(icon)).width(16).height(16).style(|_, _| svg::Style { color: Some(theme::dim()) }),
        column![
            text(label).color(theme::text()).wrapping(iced::widget::text::Wrapping::None),
            text(truncate(&sub, 24)).size(theme::SIZE - 2.0).color(theme::dim()).wrapping(iced::widget::text::Wrapping::None)
        ]
        .spacing(2)
        .width(Length::Fill),
        text("↻").color(theme::dim()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    button(line)
        .padding([10, 12])
        .width(Length::FillPortion(1))
        .on_press(press)
        .style(|_, s| button::Style {
            background: Some(if matches!(s, button::Status::Hovered | button::Status::Pressed) { theme::surface2() } else { theme::surface() }.into()),
            text_color: theme::text(),
            border: Border { color: theme::line(), width: 1.0, radius: 10.0.into() },
            ..Default::default()
        })
        .into()
}

/// At or under this percent, on battery, the battery is critical (red); under the low threshold
/// it's low (yellow).
const BATTERY_CRITICAL: f32 = 5.0;

/// The battery's colour at `percent`: the accent while charging or fine, yellow when low, red
/// when critical.
fn battery_colour(percent: f32, b: &power::Battery, low_threshold: u8) -> Color {
    match percent {
        _ if b.state != "discharging" => theme::accent(),
        p if p <= BATTERY_CRITICAL => theme::error(),
        p if p < low_threshold as f32 => theme::warning(),
        _ => theme::accent(),
    }
}

/// A level as a bar of `n` segments, the last one in part filled to the percent (the battery,
/// the System card's bars).
fn segments<'a>(percent: f32, colour: Color, girth: f32, n: usize) -> Element<'a, Message> {
    let step = 100.0 / n as f32;
    let radius = (girth / 2.0).min(2.0);
    let seg = move |c: Color| container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(c.into()), ..Default::default() });
    row((0..n).map(|i| {
        // this segment's share of the charge, in thousandths
        let full = (((percent - i as f32 * step) / step).clamp(0.0, 1.0) * 1000.0).round() as u16;
        let mut r = row![].width(Length::Fill).height(girth);
        if full > 0 {
            r = r.push(container(seg(colour)).width(Length::FillPortion(full)));
        }
        if full < 1000 {
            r = r.push(container(seg(theme::line())).width(Length::FillPortion(1000 - full)));
        }
        container(r).width(Length::Fill).clip(true).style(move |_| container::Style { border: Border { radius: radius.into(), ..Default::default() }, ..Default::default() }).into()
    }))
    .spacing(if n > 12 { 2 } else { 3 })
    .width(Length::Fill)
    .into()
}

/// One of a few, as a strip of buttons: the battery card's power-mode look.
fn segmented(options: Vec<(&'static str, bool, Message)>) -> Element<'static, Message> {
    let small = theme::SIZE - 2.0;
    let mut buttons = row![].spacing(4);
    for (label, chosen, msg) in options {
        buttons = buttons.push(
            button(text(label).size(small + 1.0).color(if chosen { theme::text() } else { theme::soft() }).wrapping(iced::widget::text::Wrapping::None).center().width(Length::Fill))
                .width(Length::Fill)
                .padding([6, 2])
                .on_press(msg)
                .style(move |_, st| button::Style {
                    background: (chosen || matches!(st, button::Status::Hovered)).then(|| if chosen { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                }),
        );
    }
    container(buttons)
        .padding(3)
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(theme::panel().into()), border: Border { color: theme::card_line(), width: 1.0, radius: 9.0.into() }, ..Default::default() })
        .into()
}

/// A forecast day's name: "Today", then "Wed" and so on. `date` is `YYYY-MM-DD`.
fn day_name(i: usize, date: &str) -> String {
    use chrono::Datelike;
    if i == 0 {
        return "Today".into();
    }
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|x| x.weekday().to_string()).unwrap_or_default()
}

/// One day or hour of the side panel's forecast, a share of its row: a name, the weather drawn
/// moving, the temperature and the chance of rain when there's much of one. `i` is its place in
/// the forecast, so neighbours with the same weather don't move in step.
fn forecast_cell<'a>(name: String, code: u8, is_day: bool, i: usize, temps: Element<'a, Message>, chance: Option<u8>) -> Element<'a, Message> {
    let small = theme::SIZE - 1.0;
    let mut col = column![
        text(name).size(small).color(theme::dim()).wrapping(iced::widget::text::Wrapping::None),
        iced::widget::canvas(weather_anim::Icon { scene: weather_anim::Scene::of(code, is_day), t: anim_clock() + i as f32 * 0.77 }).width(34).height(30),
        temps,
    ]
    .spacing(6)
    .align_x(Alignment::Center);
    if let Some(p) = chance.filter(|p| *p >= 20) {
        col = col.push(text(format!("☂ {p}%")).size(small - 1.0).color(theme::dim()).wrapping(iced::widget::text::Wrapping::None));
    }
    container(col).width(Length::FillPortion(1)).center_x(Length::Fill).into()
}

/// A quiet link to a Tern Settings page, at the foot of a tile's options.
fn settings_link(label: &'static str, page: &'static str) -> Element<'static, Message> {
    row![
        Space::new().width(Length::Fill),
        button(text(label).size(theme::SIZE - 1.0).color(theme::dim())).padding([2, 4]).on_press(Message::OpenSettingsPage(page)).style(|_, st| button::Style {
            background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        }),
    ]
    .into()
}

/// A tile's on/off pill.
fn pill(on: Option<bool>, power: Message) -> Element<'static, Message> {
    let on_ = on.unwrap_or(false);
    button(text(match on {
        Some(true) => "on",
        Some(false) => "off",
        None => "–",
    })
    .font(theme::mono())
    .size(theme::SIZE - 1.0)
    .color(if on_ { theme::on_accent() } else { theme::dim() }))
    .padding([3, 10])
    .on_press_maybe(on.is_some().then_some(power))
    .style(move |_, st| button::Style {
        background: Some(
            if on_ {
                theme::accent()
            } else if matches!(st, button::Status::Hovered) {
                theme::surface2()
            } else {
                theme::panel()
            }
            .into(),
        ),
        border: Border { color: if on_ { theme::accent() } else { theme::line() }, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    })
    .into()
}

fn tile_button(content: Element<'static, Message>, on: bool, open: bool, section: PaneSection) -> Element<'static, Message> {
    button(content)
    .padding([10, 12])
    .width(Length::FillPortion(1))
    .on_press(Message::PaneExpand(if open { None } else { Some(section) }))
    .style(move |_, s| button::Style {
        background: Some(
            if on || open {
                Color { a: 0.12, ..theme::accent() }
            } else if matches!(s, button::Status::Hovered) {
                theme::surface2()
            } else {
                theme::surface()
            }
            .into(),
        ),
        text_color: theme::text(),
        border: Border {
            color: if open { theme::accent() } else if on { Color { a: 0.55, ..theme::accent() } } else { theme::line() },
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    })
    .into()
}

/// One of the side panel's cards: notifications, now playing, settings, battery, system.
fn panel_card<'a>(body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(body)
        .padding([14, 16])
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(theme::card().into()), border: Border { color: theme::card_line(), width: 1.0, radius: 14.0.into() }, ..Default::default() })
        .into()
}

/// A side panel card's heading: its icon and name in small capitals.
fn section_head(icon: &'static [u8], label: &'static str) -> Element<'static, Message> {
    row![
        svg(svg::Handle::from_memory(icon)).width(14).height(14).style(|_, _| svg::Style { color: Some(theme::dim()) }),
        text(label).size(theme::SIZE - 1.0).font(iced::Font { weight: iced::font::Weight::Semibold, ..theme::font() }).color(theme::dim()),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Do not disturb, as a switch in the notifications card's heading.
fn dnd_switch(on: bool) -> Element<'static, Message> {
    let knob = container(Space::new().width(10).height(10))
        .style(move |_| container::Style { background: Some(if on { theme::panel() } else { theme::dim() }.into()), border: Border { radius: 5.0.into(), ..Default::default() }, ..Default::default() });
    let track = container(if on { row![Space::new().width(12), knob] } else { row![knob, Space::new().width(12)] })
        .padding(2)
        .style(move |_| container::Style { background: Some(if on { theme::accent() } else { theme::line() }.into()), border: Border { radius: 7.0.into(), ..Default::default() }, ..Default::default() });
    let fg = if on { theme::text() } else { theme::soft() };
    button(
        row![
            svg(svg::Handle::from_memory(MOON.as_bytes())).width(13).height(13).style(move |_, _| svg::Style { color: Some(fg) }),
            text("Do not disturb").size(theme::SIZE - 1.0).color(fg),
            track,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .on_press(Message::ToggleDnd)
    .style(move |_, st| button::Style {
        background: Some(
            if on {
                Color { a: 0.12, ..theme::accent() }
            } else if matches!(st, button::Status::Hovered) {
                theme::surface2()
            } else {
                Color::TRANSPARENT
            }
            .into(),
        ),
        border: Border { color: if on { theme::accent() } else { theme::line() }, width: 1.0, radius: 14.0.into() },
        ..Default::default()
    })
    .into()
}

/// A side panel card.
fn pane_card(_: &iced::Theme) -> container::Style {
    container::Style { background: Some(theme::surface().into()), border: Border { color: theme::line(), width: 1.0, radius: 8.0.into() }, ..Default::default() }
}

/// A small button in the side panel's lists.
fn pane_btn(t: &'static str, on: Option<Message>) -> Element<'static, Message> {
    button(text(t).size(theme::SIZE - 1.0).color(if on.is_some() { theme::text() } else { theme::dim() }))
        .padding([5, 10])
        .on_press_maybe(on)
        .style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::panel() }.into()),
            border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
            ..Default::default()
        })
        .into()
}

/// Is a program on PATH?
fn which(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// The desktop wallpaper, for behind the overview.
#[derive(Debug, Clone)]
pub enum SwitcherBg {
    /// The picture laid out for each screen (see wall_tiles), the colour around it and the
    /// desktop's dim.
    Image { screens: std::sync::Arc<Vec<wall_tiles::ScreenPicture>>, colour: Color, dim: f32 },
    Colour(Color),
    Gradient(iced::Gradient),
}

/// Lucide's "audio-lines", for the Now playing card's visualizer button.
const VIS_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 10v3"/><path d="M6 6v11"/><path d="M10 3v18"/><path d="M14 8v7"/><path d="M18 5v13"/><path d="M22 10v3"/></svg>"#;

/// The spectrum behind the Now playing card: soft bars in the accent rising from its foot,
/// clearest at their tops and fading down into the card.
struct SoftSpectrum {
    bars: Vec<f32>,
}

impl iced::widget::canvas::Program<Message> for SoftSpectrum {
    type State = ();

    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, bounds: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path, gradient};
        let mut f = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let n = self.bars.len().max(1);
        // clear of the rounded corners at the sides
        let pad = 10.0;
        let slot = (w - 2.0 * pad) / n as f32;
        let bw = (slot * 0.6).max(1.5);
        let accent = theme::accent();
        for (i, l) in self.bars.iter().enumerate() {
            if *l < 0.01 {
                continue;
            }
            let bh = l * h * 0.9;
            let (x, y) = (pad + i as f32 * slot + (slot - bw) / 2.0, h - bh);
            let fill = gradient::Linear::new(iced::Point::new(0.0, y), iced::Point::new(0.0, h))
                .add_stop(0.0, Color { a: 0.10 + 0.22 * l, ..accent })
                .add_stop(1.0, Color { a: 0.02, ..accent });
            f.fill(&Path::rounded_rectangle(iced::Point::new(x, y), iced::Size::new(bw, bh), (bw / 2.0).min(3.0).into()), fill);
        }
        vec![f.into_geometry()]
    }
}

/// An app's icon at `px`, or a plain box when it has none.
fn app_icon<'a>(apps: &[App], app_id: &str, px: f32) -> Element<'a, Message> {
    match search::window_icon(apps, app_id) {
        Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(px).height(px).into(),
        Some(p) => image(p).width(px).height(px).into(),
        None => text("▣").size(px * 0.75).color(theme::ACCENT2).into(),
    }
}

/// How soon after one Super tap a second makes a double tap (letting go to letting go).
const SUPER_DOUBLE_TAP: Duration = Duration::from_millis(400);

/// How long a closed window's card fades and the rest slide into its space.
const SW_REFLOW: Duration = Duration::from_millis(260);

/// A closed window's card fading out in the overview: when it started, where it was (in the
/// grid's area), and its picture.
struct Fading {
    at: Instant,
    rect: iced::Rectangle,
    thumb: Option<iced::widget::image::Handle>,
}

/// Where each of `n` cards sits in a grid area of `size` (rows centred both ways), or `None`
/// when they don't fit and the grid scrolls.
fn switcher_rects(n: usize, size: iced::Size, aspect: f32) -> Option<Vec<iced::Rectangle>> {
    if n == 0 {
        return Some(Vec::new());
    }
    let (cols, pw, ph) = switcher_layout(n, size.width, size.height, aspect);
    let (cw, ch) = (pw + SW_CARD_X, ph + SW_CARD_Y);
    let rows = n.div_ceil(cols);
    let used = rows as f32 * ch + (rows as f32 - 1.0) * SW_GAP;
    if used > size.height + 1.0 {
        return None;
    }
    let top = (size.height - used) / 2.0;
    Some(
        (0..n)
            .map(|i| {
                let (r, c) = (i / cols, i % cols);
                let k = (n - r * cols).min(cols) as f32;
                let left = (size.width - (k * cw + (k - 1.0) * SW_GAP)) / 2.0;
                iced::Rectangle { x: left + c as f32 * (cw + SW_GAP), y: top + r as f32 * (ch + SW_GAP), width: cw, height: ch }
            })
            .collect(),
    )
}

/// Seconds since the shell started, for drawings that move.
fn anim_clock() -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    // starting again each hour keeps the seconds precise as a float (days of them would make the
    // motion jerky); the cost is one small jump an hour
    (START.get_or_init(Instant::now).elapsed().as_secs_f64() % 3600.0) as f32
}

/// Ease out (cubic), for `t` from 0 to 1.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// A place in the overview's column of workspaces.
#[derive(Debug, Clone)]
enum Slot {
    Ws(niri::Workspace),
    /// Standing in for a workspace when niri lists none on the output.
    Blank(usize, String),
    /// Add one after the first `n` on the output (or drop a window on it to put it on a new one).
    Plus(usize, String),
}

impl Slot {
    /// An id for hover and sliding: the workspace's, else one no workspace has (one per output).
    fn key(&self) -> u64 {
        // a small number per output name
        let tag = |o: &str| o.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64)) % 10_000 * 100;
        match self {
            Slot::Ws(w) => w.id,
            Slot::Blank(i, o) => u64::MAX - tag(o) - 1 - *i as u64,
            Slot::Plus(_, o) => u64::MAX - tag(o),
        }
    }
}

/// The monitor `output` has only one workspace, not counting niri's spare empty one at the end.
fn lone_workspace(spaces: &[niri::Workspace], output: &str) -> bool {
    let mine = niri::on(spaces, output);
    let spare = niri::spare(&mine).map(|s| s.id);
    mine.iter().filter(|w| Some(w.id) != spare).count() <= 1
}

/// Space between one monitor's workspaces and the next's in the overview, and its name's height.
const GROUP_GAP: f32 = 22.0;
const GROUP_LABEL: f32 = 20.0;

/// The "+" is this much the height of a workspace preview.
const PLUS_H: f32 = 0.45;

/// A window card pressed in the overview: a click picks it, a drag takes it to a workspace.
#[derive(Debug, Clone, Copy)]
struct Drag {
    idx: usize,
    win: u32,
    from: iced::Point,
    /// Moved far enough to be a drag.
    moved: bool,
}

/// How far the pointer moves before a press on a card is a drag.
const DRAG_START: f32 = 8.0;
/// Workspace previews: their width, and how long they take to slide out.
const WS_W: f32 = 252.0;
const WS_SLIDE: Duration = Duration::from_millis(160);

/// Pair niri's windows with the overview's by app and title (each used once), as both see the
/// same windows.
/// The workspaces the bar shows as dots: all but niri's spare, the empty unnamed one it keeps
/// last, unless you're on it. So one workspace shows one dot until a second has something on
/// it (or Tern keeps one you added, which it names).
fn bar_workspaces(all: &[toplevels::Workspace]) -> Vec<&toplevels::Workspace> {
    let spare = all.last().filter(|w| !w.active && !w.name.starts_with(niri::NAME_PREFIX) && all.len() > 1);
    all.iter().filter(|w| !spare.is_some_and(|s| std::ptr::eq(*w, s))).collect()
}

fn match_placed(list: &[Window], placed: Vec<niri::Placed>) -> HashMap<u32, niri::Placed> {
    let mut left: Vec<Option<niri::Placed>> = placed.into_iter().map(Some).collect();
    let mut out = HashMap::new();
    for w in list {
        let found = left.iter().position(|p| p.as_ref().is_some_and(|p| p.app_id == w.app_id && p.title == w.title));
        // a title that changed in between: the only other window of that app
        let found = found.or_else(|| {
            let same: Vec<usize> = left.iter().enumerate().filter(|(_, p)| p.as_ref().is_some_and(|p| p.app_id == w.app_id)).map(|(i, _)| i).collect();
            (same.len() == 1 && list.iter().filter(|o| o.app_id == w.app_id).count() == 1).then(|| same[0])
        });
        if let Some(p) = found.and_then(|i| left[i].take()) {
            out.insert(w.id, p);
        }
    }
    out
}

/// What the overview's wallpaper pictures were made from: the file (and when it last changed),
/// how it's fitted and on what colour, and the screens, so an unchanged wallpaper keeps them.
#[derive(Debug, Clone, PartialEq)]
pub struct BgKey {
    path: std::path::PathBuf,
    modified: Option<std::time::SystemTime>,
    fit: tern_common::wallpaper::Fit,
    colour: String,
    /// Each screen's logical size and scale.
    screens: Vec<((f32, f32), f32)>,
}

/// The overview's wallpaper, worked out ahead of time so the overview shows it on its first frame.
#[derive(Debug, Clone)]
pub struct BgReady {
    bg: Option<SwitcherBg>,
    key: Option<BgKey>,
    /// When a slideshow next changes picture, to work it out again then.
    due: Option<std::time::SystemTime>,
}

/// Work out the desktop's wallpaper as the desktop draws it (blurred if it is), laid out for
/// each screen so it draws at once (wall_tiles). Slow when the picture or the screens change
/// (a blur made, the file decoded and scaled), so run off the UI thread. `prev` is the last
/// result: kept when nothing it was made from has changed.
fn switcher_bg(prev: Option<(BgKey, SwitcherBg)>) -> BgReady {
    use tern_common::wallpaper::{self, Source};
    let d = wallpaper::Wallpaper::load().desktop;
    let due = (d.source == Source::Slideshow).then(|| wallpaper::next_change(&d, std::time::SystemTime::now()));
    let mut key = None;
    let bg = (|| {
        let colour = |s: &str| {
            let v = tern_common::parse_hex(s).unwrap_or(0x0d1117);
            Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
        };
        Some(match d.source {
            Source::Colour => SwitcherBg::Colour(colour(&d.colour)),
            Source::Gradient => SwitcherBg::Gradient(
                iced::gradient::Linear::new(iced::Radians::from(iced::Degrees(d.gradient_angle as f32)))
                    .add_stop(0.0, colour(&d.gradient_from))
                    .add_stop(1.0, colour(&d.gradient_to))
                    .into(),
            ),
            Source::Image | Source::Slideshow => {
                let p = wallpaper::desktop_image(&d)?;
                let p = wallpaper::blurred(&p, d.blur).unwrap_or(p);
                let screens = wallpaper::screen_sizes();
                let k = BgKey { modified: std::fs::metadata(&p).and_then(|m| m.modified()).ok(), path: p, fit: d.fit, colour: d.colour.clone(), screens };
                if let Some((pk, bg)) = prev.filter(|(pk, _)| *pk == k) {
                    key = Some(pk);
                    return Some(bg);
                }
                let src = wallpaper::decode(&k.path)?;
                let c = colour(&d.colour).into_rgba8();
                let pictures = k.screens.iter().map(|(size, scale)| wall_tiles::ScreenPicture::from(wallpaper::screen_tiles(&src, d.fit, [c[0], c[1], c[2]], *size, *scale))).collect();
                key = Some(k);
                let dim = d.dim.min(90) as f32 / 100.0;
                SwitcherBg::Image { screens: std::sync::Arc::new(pictures), colour: colour(&d.colour), dim }
            }
        })
    })();
    BgReady { bg, key, due }
}

/// Lucide's "x", drawn in the close button's colour.
const CLOSE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"#;

/// The Overview setting's colour: the accent, or the custom one when it's a colour.
fn overview_colour(choice: config::OverviewColour, custom: &str) -> Color {
    match (choice, config::parse_hex(custom)) {
        (config::OverviewColour::Custom, Some(v)) => Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8),
        _ => theme::accent(),
    }
}

/// Where a card is drawn in a 3D style, as seen from the front: its picture's middle (from the
/// area's middle), its size against the front card's, how much of its width shows as it turns
/// (1 face on), how opaque it is, and its depth (drawn nearest last).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Card3 {
    x: f32,
    y: f32,
    scale: f32,
    squash: f32,
    alpha: f32,
    z: f32,
}

/// The carousel's ring: `n` cards evenly round a circle of radius `r` (at least five places,
/// so a few windows don't sit back to back), card `d` places round from the front, seen a
/// little from above. `ph`: the front picture's height, for the tilt.
fn ring_place(d: f32, n: usize, r: f32, ph: f32) -> Card3 {
    let step = std::f32::consts::TAU / n.max(5) as f32;
    let a = d * step;
    let (sin, cos) = a.sin_cos();
    // the viewer stands `f` in front of the ring's front
    let f = 2.5 * r;
    let scale = f / (f + r * (1.0 - cos));
    Card3 {
        x: r * sin * scale,
        // the far side rises a little, as seen from above
        y: -(1.0 - cos) / 2.0 * ph * 0.5 * scale,
        scale,
        // facing out from the middle: edge on at the sides, back on behind
        squash: cos.abs().max(0.06),
        alpha: 0.3 + 0.7 * (1.0 + cos) / 2.0,
        z: cos,
    }
}

/// The deck of 3D cards: the front card `d` = 0, the ones to come stacked behind it (smaller,
/// higher, fading), and the ones gone by flipping away to the left as `d` goes from 0 to -1.
/// `pw`, `ph`: the front picture's size.
fn deck_place(d: f32, pw: f32, ph: f32) -> Card3 {
    if d < 0.0 {
        let t = (-d).min(1.0);
        let turn = t * std::f32::consts::FRAC_PI_2;
        return Card3 {
            x: -t * pw * 0.6,
            y: t * ph * 0.04,
            // toward the viewer as it turns away
            scale: 1.0 + 0.1 * t,
            squash: turn.cos().max(0.0),
            alpha: 1.0 - t,
            z: 1.0 + t,
        };
    }
    let scale = 0.88f32.powf(d);
    Card3 {
        x: d * pw * 0.05,
        y: -d * ph * 0.11,
        scale,
        squash: 1.0,
        // four behind can be seen; the fifth fades in
        alpha: (1.0 - d * 0.15).max(0.0) * (5.0 - d).clamp(0.0, 1.0),
        z: -d,
    }
}

fn switcher_layout(n: usize, w: f32, h: f32, aspect: f32) -> (usize, f32, f32) {
    let n = n.max(1);
    let mut best = (1, 0.0_f32, 0.0_f32);
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let tile_w = (w - SW_GAP * (cols as f32 - 1.0)) / cols as f32;
        let room_h = (h - SW_GAP * (rows as f32 - 1.0)) / rows as f32 - SW_CARD_Y;
        let ph = ((tile_w - SW_CARD_X) / aspect).min(room_h);
        if ph > best.2 {
            best = (cols, ph * aspect, ph);
        }
    }
    if best.2 < SW_MIN_PREVIEW_H {
        // too many to fit: fixed-size pictures, as many columns as fit, scrolling
        let pw = SW_MIN_PREVIEW_H * aspect;
        let cols = (((w + SW_GAP) / (pw + SW_CARD_X + SW_GAP)).floor() as usize).clamp(1, n);
        return (cols, pw, SW_MIN_PREVIEW_H);
    }
    best
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    AppsLoaded(Arc<Vec<App>>),
    Toplevel(toplevels::Event),
    Capture(capture::Event),
    FocusWorkspace(u32),
    Ipc(ipc::Command),
    Tick,
    AnimFrame,
    Status(status::Status),
    OpenSearch(String),
    CloseSearch,
    Query(String),
    FilesFound((String, Vec<PathBuf>)),
    Move(i32),
    Hover(usize),
    Pointer(Point),
    Activate(usize),
    Submit,
    WindowClosed(window::Id),
    /// The pointer reached a hot corner.
    HotCorner,
    WindowOpened(window::Id),
    TypeAhead(window::Id, String),
    Key(window::Id, keyboard::key::Named, bool),
    Modifiers(window::Id, bool),
    SwitcherStep(i32),
    SwitcherPick(usize),
    SwitcherHover(usize),
    SwitcherCommit,
    SwitcherClose,
    /// Close the window of this card in the overview.
    SwitcherCloseWindow(usize),
    /// What to draw behind the overview, once worked out.
    SwitcherBg(BgReady),
    /// The side panel's picture is ready.
    PanelBg(panel_bg::Ready),
    /// Where niri has the windows and its workspaces, for the overview's zoom and previews.
    SwitcherPlaced(niri::Snapshot),
    /// A card pressed (a click or the start of a drag), the pointer moved, the button let go.
    SwDragStart(usize),
    SwPointer(iced::Point),
    SwRelease,
    /// The pointer on and off a workspace preview, and a click on one.
    SwWsEnter(u64),
    SwWsExit(u64),
    SwWsClick(u64),
    /// The − on an extra empty workspace.
    SwWsRemove(u64),
    /// A card's cog: that app's window rules in Tern Settings.
    SwitcherRules(usize),
    /// Time for a CPU and memory reading.
    SysSample,
    Pane(pane::Pane),
    ArtLoaded(String, Option<Vec<u8>>),
    /// Pin or unpin an app at the top of the search (desktop id).
    TogglePin(String),
    LaunchPin(String),
    /// Pinned apps: pressed (start a drag or a click), the pointer moved over them, released,
    /// or the pointer left them.
    PinPress(usize),
    PinMove(f32),
    PinRelease,
    PinLeave,
    /// The search's power, settings and software update buttons.
    SearchPower,
    SearchSettings,
    SearchUpdates,
    /// Every second while Now Playing is on screen: move the progress bar.
    MediaTick,
    MediaSeek(f32),
    MediaSeekDone,
    MediaCmd(&'static str),
    SetVolume(f32),
    SetBrightness(f32),
    /// Open (or close, with `None`) the Wi-Fi or Bluetooth list in the overview's side panel.
    PaneExpand(Option<PaneSection>),
    BtRead(bluetooth::Bluetooth),
    BtScanned(bluetooth::Bluetooth),
    BtScan,
    BtCmd(bluetooth::Cmd),
    BtDone(Result<(), String>),
    BtSettings,
    BtStatus(Option<bluetooth::Quick>),
    ToggleBluetoothMenu,
    CloseBluetoothMenu,
    /// Open Tern Settings on its UniBar page.
    OpenSettings,
    /// See whether unibar.toml changed, and apply it.
    ConfigCheck,
    TogglePower,
    ClosePower,
    PowerRead(power::Power),
    /// Show or hide the on-screen keyboard (tern-osk), and how that went.
    ToggleKeyboard,
    KeyboardToggled(Result<bool, String>),
    SetProfile(String),
    ProfileSet(Result<(), String>),
    FitPanelWidth(f32),
    /// logind wants the screen locked (asked, or before sleep).
    LockSession(locker::Reason),
    Idle(idle::Event),
    WeatherRead(Result<tern_common::weather::Weather, String>),
    /// Sound, power or the network just changed.
    Changed(events::Event),
    Notify(notify::Event),
    Tray(tray::Event),
    TrayClick(String),
    TrayActivated(String, bool),
    TrayMenu(String),
    TraySecondary(String),
    TrayScroll(String, i32, bool),
    TrayMenuRead(String, Option<Vec<tray::MenuEntry>>),
    TrayMenuPick(i32),
    TraySubmenu(i32),
    CloseTrayMenu,
    Polkit(polkit::Event),
    PkStep(u64, polkit::Step),
    PkInput(String),
    PkSubmit,
    PkCancel,
    PkUser,
    Access(access::Event),
    /// Allow (true) or don't allow the question showing.
    AccessAnswer(bool),
    /// A checkbox or option in it: (which, its new value).
    AccessChoice(usize, String),
    /// The fingerprint check for question (id).
    AccessFinger(u64, fingerprint::Step),
    Clipboard(clipboard::Event),
    ClipCopy(u64),
    ClipRemove(u64),
    ClipClear,
    ToggleClipMenu,
    CloseClipMenu,
    /// The bar's notifications menu: the side panel's list, do not disturb and Clear all.
    ToggleNotesMenu,
    CloseNotesMenu,
    Drives(drives::Event),
    ToggleDrivesMenu,
    CloseDrivesMenu,
    /// KDE Connect's devices now.
    Kc(kdeconnect::State),
    ToggleKcMenu,
    CloseKcMenu,
    KcRun(kdeconnect::Cmd),
    KcDone(Result<String, String>),
    /// Pick files to send to this device.
    KcFiles(String),
    /// Open a mounted drive's folder.
    DriveOpen(String),
    DriveMount(String),
    /// Unmount everything on a drive and power it off (by the drive's path).
    DriveRemove(String),
    DriveUnmount(String),
    /// A mount, unmount or removal finished: what it was done to, and how it went.
    DriveDone(String, Result<(), String>),
    Screenshot(screenshot::Kind),
    Record(screenshot::Kind),
    RecordStarted(Result<record::Recording, String>),
    RecordStop,
    RecordEnded(std::path::PathBuf, Result<(), String>),
    RecordSound(bool),
    RecordsFolder,
    RecordTick,
    ShotMode(bool),
    ShotsRead(Vec<screenshot::Shot>),
    ShotOpen(std::path::PathBuf),
    ShotsFolder,
    ToggleShotMenu,
    CloseShotMenu,
    /// Click a toast (its default action) or one in the panel.
    ToastClick(u32),
    ToastAction(u32, String),
    ToastClose(u32),
    ToastHover(Option<u32>),
    ToastTick,
    NoteRemove(u32),
    NotesClear,
    /// Show one app's notifications in the side panel, or `None` for the summary.
    NotesOpenGroup(Option<String>),
    /// Clear one app's notifications (by group key).
    NotesClearGroup(String),
    ToggleDnd,
    /// The side panel's Night light and Mode tiles.
    NightToggle,
    NightSchedule(config::NightSchedule),
    /// The warmth slider moved; saved on release.
    NightWarmth(f32),
    NightSave,
    SetMode(config::Mode),
    /// Open Tern Settings on a page ("displays", "theme").
    OpenSettingsPage(&'static str),
    /// The side panel's Wallpaper card: the folder listed, a thumbnail made, the strip moved
    /// on, the pointer over a segment (or off one), and a picture picked as the wallpaper.
    WallsRead(wall_strip::Listing),
    WallThumb(PathBuf, Option<PathBuf>),
    WallStep(i32),
    WallHover(Option<usize>),
    WallUnhover(usize),
    WallPick(PathBuf),
    /// A UniBar menu has slid back in: its window can go.
    PopupGone(window::Id),
    /// The side panel's Wallpaper tile: on to the next picture in the folder.
    WallCycle,
    /// The volume, read alone straight after a sound event.
    VolumeNow(Option<(u8, bool)>),
    /// Show or hide the forecast in the side panel.
    WeatherExpand(bool),
    /// The side panel's forecast by the hour, or the week's.
    WeatherHourly(bool),
    /// The UniBar part of the settings check.
    ConfigCheckBar,
    ToggleSession,
    CloseSession,
    CanHibernate(bool),
    Session(SessionAction),
    ToggleCalendar,
    CloseCalendar,
    /// Move the calendar by months; 0 goes back to this month.
    CalShift(i32),
    ToggleNetwork,
    CloseNetwork,
    NetRead(network::Details),
    NetScanned(network::Details),
    NetScan,
    NetPick(network::Network),
    NetPassword(String),
    NetCancel,
    NetCmd(network::Cmd),
    NetDone(Result<(), String>),
    NetSettings,
    ToggleVolume,
    CloseVolume,
    AudioRead(audio::Audio),
    /// A change from the volume menu; `true` re-reads afterwards (not while a slider is dragged).
    Audio(audio::Cmd, bool),
    AudioDone(bool),
    AudioSettled,
    /// A frame of the spectrum behind the Now playing card.
    PanelVisFrame,
    /// A frame of the side panel's moving weather.
    WeatherFrame,
    /// The fullscreen visualizer: open (from the Now playing card), close, a frame, a style
    /// that many on, and what's playing shown or hidden.
    VisOpen,
    VisClose,
    VisFrame,
    VisStyle(i32),
    VisInfo,
    /// Auto (C): on to the next style every minute, crossfading.
    VisCycle,
    /// The next style (Space, a click): the one after, or a random one.
    VisNext,
    /// Random (R) on or off.
    VisRandom,
    Noop,
}

/// When unibar.toml last changed.
fn config_modified() -> Option<std::time::SystemTime> {
    std::fs::metadata(config::path()).and_then(|m| m.modified()).ok()
}

impl Shell {
    fn new() -> (Self, Task<Message>) {
        let apps = Task::perform(async { tokio::task::spawn_blocking(search::load_apps).await.unwrap_or_default() }, Message::AppsLoaded);
        let config = config::Config::load();
        let mut night = nightlight::NightLight::default();
        night.apply(&config);
        let mut eq = equalizer::Equalizer::default();
        eq.apply(&config);
        let mut cast = cast::Cast::default();
        cast.apply(&config);
        let shell = Shell {
            night,
            eq,
            cast,
            config,
            config_modified: config_modified(),
            power_cfg: tern_common::power::Power::load(),
            power_cfg_modified: tern_common::power::Power::modified(),
            on_battery: tern_common::power::on_battery(),
            weather_cfg: tern_common::weather::Settings::load(),
            weather_cfg_modified: tern_common::weather::Settings::modified(),
            wallpaper_modified: tern_common::wallpaper::Wallpaper::modified(),
            ..Self::default()
        };
        let mut shell = shell;
        shell.apply_source_brightness();
        let bg = shell.refresh_switcher_bg();
        let shots = Task::perform(screenshot::recent(SHOTS), Message::ShotsRead);
        let walls = Shell::read_walls();
        let corners = shell.sync_hot_corners(Some(screen_names()));
        (shell, Task::batch([apps, bg, shots, walls, corners, Task::perform(status::read(), Message::Status), Task::perform(bluetooth::quick(), Message::BtStatus)]))
    }

    fn style(&self, _: &iced::Theme) -> iced::theme::Style {
        iced::theme::Style { background_color: Color::TRANSPARENT, text_color: theme::text() }
    }

    fn theme(&self, _: window::Id) -> iced::Theme {
        if theme::mode().is_light() { iced::Theme::Light } else { iced::Theme::Dark }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(toplevels::stream).map(Message::Toplevel),
            Subscription::run(capture::stream).map(Message::Capture),
            Subscription::run(ipc::listen).map(Message::Ipc),
            Subscription::run(locker::watch).map(Message::LockSession),
            Subscription::run(idle::stream).map(Message::Idle),
            Subscription::run(events::stream).map(Message::Changed),
            Subscription::run(notify::stream).map(Message::Notify),
            Subscription::run(tray::stream).map(Message::Tray),
            Subscription::run(polkit::stream).map(Message::Polkit),
            Subscription::run(access::stream).map(Message::Access),
            Subscription::run(clipboard::stream).map(Message::Clipboard),
            Subscription::run(drives::stream).map(Message::Drives),
            Subscription::run(kdeconnect::stream).map(Message::Kc),
            if self.vis_win.is_some() {
                iced::time::every(Duration::from_millis(16)).map(|_| Message::VisFrame)
            } else {
                Subscription::none()
            },
            if (self.switcher.is_some() || self.vis_win.is_some()) && self.pane.media.is_some() {
                iced::time::every(Duration::from_secs(1)).map(|_| Message::MediaTick)
            } else {
                Subscription::none()
            },
            if !self.toasts.is_empty() || self.osd.is_some() {
                iced::time::every(Duration::from_millis(200)).map(|_| Message::ToastTick)
            } else {
                Subscription::none()
            },
            iced::time::every(Duration::from_secs(5)).map(|_| Message::Tick),
            iced::time::every(Duration::from_secs(1)).map(|_| Message::ConfigCheck),
            if self.recording.is_some() { iced::time::every(Duration::from_secs(1)).map(|_| Message::RecordTick) } else { Subscription::none() },
            iced::time::every(sysmon::EVERY).map(|_| Message::SysSample),
            if self.panel_vis.running() || self.panel_bars.moving() {
                iced::time::every(Duration::from_millis(33)).map(|_| Message::PanelVisFrame)
            } else {
                Subscription::none()
            },
            // the forecast's symbols move too, while it's open
            if self.weather_scene().is_some_and(|s| s.moves() || self.weather_slide.visible()) {
                iced::time::every(Duration::from_millis(33)).map(|_| Message::WeatherFrame)
            } else {
                Subscription::none()
            },
            if self.search_anim.is_some() || self.redraw_until.is_some() || self.sw_animating() || (self.switcher.is_some() && (self.walls.moving() || self.pane_sliding() || self.weather_slide.moving())) || self.popup_sliding() {
                iced::time::every(Duration::from_millis(8)).map(|_| Message::AnimFrame)
            } else {
                Subscription::none()
            },
            window::close_events().map(Message::WindowClosed),
            iced::event::listen_with(|event, status, id| match event {
                // Focus the search field once its window really exists (a focus task sent
                // together with the open request runs too early and is lost).
                Event::Window(window::Event::Opened { .. }) => Some(Message::WindowOpened(id)),
                // Typing that no widget took (field not focused yet): feed it to the search.
                Event::Keyboard(keyboard::Event::KeyPressed { text: Some(t), modifiers, .. })
                    if status == iced::event::Status::Ignored
                        && !modifiers.control()
                        && !modifiers.alt()
                        && !modifiers.logo()
                        && t.chars().all(|c| !c.is_control()) =>
                {
                    Some(Message::TypeAhead(id, t.to_string()))
                }
                Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(named), modifiers, .. }) => {
                    Some(Message::Key(id, named, modifiers.shift()))
                }
                // Super+Tab: letting go of Super picks the selected window.
                Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Modifiers(id, m.logo())),
                Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Character(c), modifiers, .. }) if modifiers.control() => {
                    match c.as_str() {
                        "n" => Some(Message::Move(1)),
                        "p" => Some(Message::Move(-1)),
                        _ => None,
                    }
                }
                Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Message::Pointer(position)),
                _ => None,
            }),
        ])
    }

    fn refresh(&mut self) -> Task<Message> {
        let src = search::Sources {
            apps: &self.apps,
            windows: &self.windows,
            skip_window: self.skip_window,
            recent: &self.recent,
            fd: if self.config.search_files && self.fd.0.eq_ignore_ascii_case(self.query.trim()) { &self.fd.1 } else { &[] },
            running_limit: self.config.running_limit as usize,
            run_prefix: self.config.run_prefix(),
            settings: self.config.search_settings,
        };
        self.results = search::query(&self.query, &src);
        self.selected = self.selected.min(self.results.len().saturating_sub(1));
        let q = self.query.trim().to_string();
        if self.config.search_files && q.chars().count() >= 3 && !q.starts_with(self.config.run_prefix()) && q != self.fd.0 {
            Task::perform(
                async move {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    search::find_files(q).await
                },
                Message::FilesFound,
            )
        } else {
            Task::none()
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AppsLoaded(apps) => {
                self.apps = apps;
                if self.overlay.is_some() {
                    return self.refresh();
                }
            }
            Message::Toplevel(toplevels::Event::Ready(t)) => self.toplevels = Some(t),
            Message::Toplevel(toplevels::Event::Windows(w)) => {
                self.windows = w;
                self.thumbs.retain(|id, _| self.windows.iter().any(|w| w.id == *id));
                if self.switcher.is_some() {
                    self.sync_switcher();
                }
                if self.overlay.is_some() {
                    return self.refresh();
                }
            }
            Message::Toplevel(toplevels::Event::Workspaces(w)) => self.workspaces = w,
            Message::Capture(capture::Event::Ready(c)) => self.capture = Some(c),
            Message::Capture(capture::Event::Thumb(id, t)) => {
                if self.switcher.is_some() {
                    self.thumbs.insert(id, t);
                }
            }
            Message::Capture(capture::Event::Unavailable(e)) => eprintln!("tern-shell: no window pictures: {e}"),
            Message::FocusWorkspace(key) => {
                if let Some(t) = &self.toplevels {
                    t.activate_workspace(key);
                }
            }
            Message::Toplevel(toplevels::Event::Unavailable(e)) => eprintln!("tern-shell: window list unavailable: {e}"),
            Message::Ipc(ipc::Command::SearchToggle) => {
                return if self.overlay.is_some() { self.update(Message::CloseSearch) } else { self.update(Message::OpenSearch(String::new())) };
            }
            Message::Ipc(ipc::Command::Osk(h)) => {
                self.osk_height = h;
                if let Some(id) = self.overlay {
                    return Task::done(Message::MarginChange { id, margin: (0, 0, h as i32, 0) });
                }
            }
            Message::Ipc(ipc::Command::SearchOpen(q)) => return self.update(Message::OpenSearch(q)),
            Message::Ipc(ipc::Command::SearchClose) => return self.update(Message::CloseSearch),
            Message::AnimFrame => {
                if self.pane_open_at.is_some_and(|(t, _)| t.elapsed() >= PANE_SLIDE) {
                    self.pane_open_at = None;
                }
                if self.pane_closing.is_some_and(|(_, t, _)| t.elapsed() >= PANE_SLIDE) {
                    self.pane_closing = None;
                }
                if self.search_anim.is_some_and(|t| t.elapsed() >= self.search_anim_len()) {
                    self.search_anim = None;
                }
                if self.redraw_until.is_some_and(|t| Instant::now() >= t) {
                    self.redraw_until = None;
                }
                // no word from niri in time: open without the windows' places
                if self.sw_anim_at.is_none() && self.sw_opened && self.sw_open_at.is_some_and(|t| t.elapsed() > Duration::from_millis(200)) {
                    self.sw_placed = true;
                    self.sw_start_anim();
                }
                if self.sw_anim_at.is_some_and(|t| t.elapsed() >= self.sw_anim_len()) {
                    self.sw_anim_at = None;
                    self.sw_open_at = None;
                }
                if self.sw_leaving.is_some_and(|t| t.elapsed() >= self.sw_anim_len()) {
                    return self.sw_finish_close();
                }
                if self.sw_reflow.as_ref().is_some_and(|(t, _)| t.elapsed() >= SW_REFLOW) {
                    self.sw_reflow = None;
                }
                self.sw_fading.retain(|f| f.at.elapsed() < SW_REFLOW);
                if self.walls.moving() {
                    self.walls.frame();
                }
                // the workspace previews slide toward where they're going
                let now = Instant::now();
                let dt = self.sw_slide_at.map_or(0.016, |t| (now - t).as_secs_f32()).min(0.05);
                self.sw_slide_at = Some(now);
                let step = dt / WS_SLIDE.as_secs_f32();
                let targets: Vec<(u64, f32)> = self.sw_slots().iter().map(|s| (s.key(), self.sw_slide_target(s.key()))).collect();
                for (id, to) in targets {
                    let v = self.sw_ws_slide.entry(id).or_insert(0.0);
                    *v = if *v < to { (*v + step).min(to) } else { (*v - step).max(to) };
                }
                if !self.sw_sliding() {
                    // still: the next slide starts its clock afresh
                    self.sw_slide_at = None;
                }
                // the carousel glides to the selected window
                if self.sw_car_moving() {
                    let dt = self.sw_car_at.map_or(0.016, |t| (now - t).as_secs_f32()).min(0.05);
                    self.sw_car_at = Some(now);
                    let diff = self.sw_car_diff();
                    let k = (dt * 14.0).min(1.0);
                    self.sw_car_pos = if diff.abs() < 0.002 { self.sw_sel as f32 } else { self.sw_car_pos + diff * k };
                    if self.sw_style == config::SwitcherStyle::Carousel {
                        // round the ring: the place stays in 0..n
                        self.sw_car_pos = self.sw_car_pos.rem_euclid(self.sw_list.len().max(1) as f32);
                    }
                } else {
                    self.sw_car_at = None;
                }
            }
            Message::Tick => {
                // monitors plugged in or out: the hot corners follow
                let mut status = self.sync_hot_corners(Some(screen_names()));
                status = Task::batch([status, Task::perform(status::read(), Message::Status)]);
                if self.config.items().iter().any(|i| i.item == config::BarItem::Bluetooth && i.show) {
                    status = Task::batch([status, Task::perform(bluetooth::quick(), Message::BtStatus)]);
                }
                if self.switcher.is_some() {
                    status = Task::batch([status, Task::perform(power::read(), Message::PowerRead)]);
                }
                status = Task::batch([status, self.weather_due()]);
                if self.power_menu.is_some() {
                    return Task::batch([status, Task::perform(power::read(), Message::PowerRead)]);
                }
                if self.volume_menu.is_some() {
                    return Task::batch([status, Task::perform(audio::read(), Message::AudioRead)]);
                }
                let bt_open = self.bluetooth_menu.is_some() || (self.switcher.is_some() && self.pane_open == Some(PaneSection::Bluetooth));
                if bt_open && self.bt_busy.is_none() && !self.bt_scanning {
                    return Task::batch([status, Task::perform(bluetooth::read(), Message::BtRead)]);
                }
                let wifi_open = self.network_menu.is_some() || (self.switcher.is_some() && self.pane_open == Some(PaneSection::Wifi));
                if wifi_open && self.net_busy.is_none() && self.net_password_for.is_none() {
                    return Task::batch([status, Task::perform(network::details(false), Message::NetRead)]);
                }
                return status;
            }
            Message::TogglePower => {
                if self.power_menu.is_some() {
                    return self.update(Message::ClosePower);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-power");
                self.power_menu = Some(id);
                self.power_error = None;
                return Task::batch([close, open, Task::perform(power::read(), Message::PowerRead)]);
            }
            Message::ClosePower => {
                if let Some(id) = self.power_menu.take() {
                    return self.close_popup(id, Menu::Power);
                }
            }
            Message::PowerRead(p) => self.power = p,
            Message::ToggleKeyboard => {
                return Task::perform(
                    async { tokio::task::spawn_blocking(|| tern_common::osk::send_starting("toggle")).await.unwrap_or_else(|e| Err(e.to_string())) },
                    Message::KeyboardToggled,
                );
            }
            Message::KeyboardToggled(r) => {
                if let Err(e) = r {
                    eprintln!("tern-shell: the on-screen keyboard: {e}");
                }
            }
            Message::SetProfile(name) => {
                // show the choice straight away; the read afterwards corrects it if it failed
                if let Some(p) = &mut self.power.profiles {
                    p.active = name.clone();
                }
                self.power_error = None;
                return Task::perform(power::set_profile(name), Message::ProfileSet);
            }
            Message::ProfileSet(r) => {
                self.power_error = r.err().map(|e| if e.is_empty() { "Could not change the power profile".into() } else { e });
                return Task::perform(power::read(), Message::PowerRead);
            }
            Message::FitPanelWidth(w) => self.fit_panel_w = w,
            Message::ToggleSession => {
                if self.session_menu.is_some() {
                    return self.update(Message::CloseSession);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-session");
                self.session_menu = Some(id);
                self.session_confirm = None;
                let check = Task::perform(
                    async {
                        tokio::process::Command::new("busctl")
                            .args(["call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "CanHibernate"])
                            .output()
                            .await
                            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("\"yes\""))
                    },
                    Message::CanHibernate,
                );
                return Task::batch([close, open, check]);
            }
            Message::CloseSession => {
                self.session_confirm = None;
                if let Some(id) = self.session_menu.take() {
                    return self.close_popup(id, Menu::Session);
                }
            }
            Message::CanHibernate(b) => self.can_hibernate = b,
            Message::LockSession(locker::Reason::Requested) => self.lock_now(),
            // the watcher has already locked (and waited for the lock screen) before sleep
            Message::LockSession(locker::Reason::Sleep) => {
                if self.power_cfg.lock_before_suspend {
                    self.time_after_lock();
                }
            }
            Message::Idle(idle::Event::Ready(h)) => {
                self.idle = Some(h);
                self.apply_idle();
            }
            Message::Idle(idle::Event::Idled(kind)) => {
                let tern_session = std::process::Command::new("systemctl").args(["--user", "-q", "is-active", "tern.service"]).status().is_ok_and(|s| s.success());
                if !tern_session {
                    return Task::none();
                }
                match kind {
                    idle::Kind::Lock => self.lock_now(),
                    idle::Kind::MonitorsOff => spawn(&["niri", "msg", "action", "power-off-monitors"]),
                    // only while the lock screen is up
                    idle::Kind::AfterLock => spawn(&["sh", "-c", r#"pgrep -u "$(id -u)" -r D,R,S,T -x tern-lock >/dev/null && niri msg action power-off-monitors"#]),
                    idle::Kind::Suspend => {
                        let verb = self.power_cfg.idle(self.on_battery).suspend_behavior.verb();
                        spawn(&["systemctl", verb]);
                    }
                }
            }
            Message::Idle(idle::Event::Unavailable(e)) => eprintln!("tern-shell: idle timers unavailable: {e}"),
            Message::Session(a) => {
                // ending the session or turning off takes a second click
                if a.confirm() && self.session_confirm != Some(a) {
                    self.session_confirm = Some(a);
                    return Task::none();
                }
                let close = Task::batch([self.update(Message::CloseSession), self.update(Message::CloseSearch)]);
                spawn(&["sh", "-c", &a.command()]);
                return close;
            }
            Message::ToggleCalendar => {
                if self.calendar_menu.is_some() {
                    return self.update(Message::CloseCalendar);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-calendar");
                self.calendar_menu = Some(id);
                self.cal_month = None;
                return Task::batch([close, open]);
            }
            Message::CloseCalendar => {
                if let Some(id) = self.calendar_menu.take() {
                    return self.close_popup(id, Menu::Calendar);
                }
            }
            Message::CalShift(n) => {
                use chrono::Datelike;
                let today = chrono::Local::now().date_naive();
                self.cal_month = if n == 0 {
                    None
                } else {
                    let first = self.cal_month.unwrap_or_else(|| today.with_day(1).unwrap());
                    let months = first.year() * 12 + first.month0() as i32 + n;
                    chrono::NaiveDate::from_ymd_opt(months.div_euclid(12), months.rem_euclid(12) as u32 + 1, 1)
                };
            }
            Message::ToggleNetwork => {
                if self.network_menu.is_some() {
                    return self.update(Message::CloseNetwork);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-network");
                self.network_menu = Some(id);
                self.net_error = None;
                self.net_busy = None;
                self.net_password_for = None;
                self.net_password.clear();
                self.net_scanning = true;
                // what NetworkManager already knows now, then a fresh scan
                return Task::batch([
                    close,
                    open,
                    Task::perform(network::details(false), Message::NetRead),
                    Task::perform(network::details(true), Message::NetScanned),
                ]);
            }
            Message::CloseNetwork => {
                if let Some(id) = self.network_menu.take() {
                    return self.close_popup(id, Menu::Network);
                }
            }
            Message::NetRead(d) => {
                self.status.wifi = d.wifi.clone();
                self.net = d;
            }
            Message::NetScanned(d) => {
                self.net_scanning = false;
                return self.update(Message::NetRead(d));
            }
            Message::NetScan => {
                self.net_scanning = true;
                return Task::perform(network::details(true), Message::NetScanned);
            }
            Message::NetPick(n) => {
                if n.in_use {
                    return Task::none();
                }
                if n.secure && !n.saved {
                    self.net_password_for = Some(n.ssid);
                    self.net_password.clear();
                    self.net_error = None;
                    return iced_runtime::widget::operation::focus(WIFI_PW_ID);
                }
                return self.update(Message::NetCmd(network::Cmd::Connect { ssid: n.ssid, password: None }));
            }
            Message::NetPassword(p) => self.net_password = p,
            Message::NetCancel => {
                self.net_password_for = None;
                self.net_password.clear();
            }
            Message::NetCmd(cmd) => {
                self.net_error = None;
                self.net_busy = Some(match &cmd {
                    network::Cmd::Radio(true) => "Turning Wi-Fi on…".into(),
                    network::Cmd::Radio(false) => "Turning Wi-Fi off…".into(),
                    network::Cmd::Connect { ssid, .. } => format!("Connecting to {ssid}…"),
                    network::Cmd::Disconnect(_) => "Disconnecting…".into(),
                });
                if let network::Cmd::Radio(on) = cmd {
                    self.net.wifi.enabled = on;
                }
                self.net_password_for = None;
                self.net_password.clear();
                return Task::perform(network::run(cmd), Message::NetDone);
            }
            Message::NetDone(r) => {
                self.net_busy = None;
                self.net_error = r.err();
                return Task::perform(network::details(false), Message::NetRead);
            }
            Message::NetSettings => {
                spawn(&["tern-settings", "network"]);
                let close = self.update(Message::SwitcherClose);
                return Task::batch([close, self.update(Message::CloseNetwork)]);
            }
            Message::Tray(e) => match e {
                tray::Event::Ready(t) => self.tray = Some(t),
                tray::Event::Update(it) => match self.tray_items.iter_mut().find(|x| x.key == it.key) {
                    Some(x) => *x = it,
                    None => self.tray_items.push(it),
                },
                tray::Event::Remove(key) => {
                    self.tray_items.retain(|x| x.key != key);
                    if self.tray_menu_data.as_ref().is_some_and(|d| d.0 == key) {
                        return self.update(Message::CloseTrayMenu);
                    }
                }
                tray::Event::Unavailable(e) => eprintln!("tern-shell: no tray: {e}"),
            },
            Message::TrayClick(key) => {
                let Some(it) = self.tray_items.iter().find(|x| x.key == key) else { return Task::none() };
                if it.is_menu && it.menu.is_some() {
                    return self.update(Message::TrayMenu(key));
                }
                let Some(t) = self.tray.clone() else { return Task::none() };
                return Task::perform(t.activate(key.clone()), move |ok| Message::TrayActivated(key.clone(), ok));
            }
            // apps that can't be activated (many only have a menu): show the menu
            Message::TrayActivated(key, false) => return self.update(Message::TrayMenu(key)),
            Message::TrayActivated(..) => {}
            Message::TrayMenu(key) => {
                if self.tray_menu_data.as_ref().is_some_and(|d| d.0 == key) {
                    return self.update(Message::CloseTrayMenu);
                }
                let (Some(t), Some(it)) = (self.tray.clone(), self.tray_items.iter().find(|x| x.key == key)) else { return Task::none() };
                let Some(menu) = it.menu.clone() else {
                    // no menu Tern can draw: ask the app to show its own
                    return Task::perform(t.context_menu(key), |_| Message::Noop);
                };
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-tray");
                self.tray_menu = Some(id);
                self.tray_menu_data = Some((key.clone(), menu.clone(), None));
                self.tray_menu_open.clear();
                let read = Task::perform(t.menu(key.clone(), menu, 0), move |m| Message::TrayMenuRead(key.clone(), m));
                return Task::batch([close, open, read]);
            }
            Message::TrayMenuRead(key, entries) => {
                if let Some(d) = self.tray_menu_data.as_mut().filter(|d| d.0 == key) {
                    d.2 = Some(entries.unwrap_or_default());
                    self.redraw_until = Some(Instant::now() + Duration::from_millis(200));
                }
            }
            Message::TraySubmenu(id) => {
                if let Some(i) = self.tray_menu_open.iter().position(|x| *x == id) {
                    self.tray_menu_open.remove(i);
                    return Task::none();
                }
                self.tray_menu_open.push(id);
                // let the app fill the submenu, then read the menu again
                if let (Some(t), Some((key, menu, _))) = (self.tray.clone(), self.tray_menu_data.clone()) {
                    return Task::perform(t.menu(key.clone(), menu, id), move |m| Message::TrayMenuRead(key.clone(), m));
                }
            }
            Message::TrayMenuPick(id) => {
                let picked = match (self.tray.clone(), self.tray_menu_data.clone()) {
                    (Some(t), Some((key, menu, _))) => Task::perform(t.menu_clicked(key, menu, id), |_| Message::Noop),
                    _ => Task::none(),
                };
                return Task::batch([picked, self.update(Message::CloseTrayMenu)]);
            }
            Message::CloseTrayMenu => {
                let task = match self.tray_menu.take() {
                    Some(id) => self.close_popup(id, Menu::Tray),
                    None => Task::none(),
                };
                self.tray_menu_data = None;
                return task;
            }
            Message::PopupGone(id) => {
                self.popup_closing.retain(|c| c.id != id);
                return Task::done(Message::RemoveWindow(id));
            }
            Message::TraySecondary(key) => {
                if let Some(t) = self.tray.clone() {
                    return Task::perform(t.secondary(key), |_| Message::Noop);
                }
            }
            Message::TrayScroll(key, delta, vertical) => {
                if let Some(t) = self.tray.clone() {
                    return Task::perform(t.scroll(key, delta, vertical), |_| Message::Noop);
                }
            }
            Message::Polkit(e) => match e {
                polkit::Event::Ready(a) => self.pk_agent = Some(a),
                polkit::Event::Unavailable(e) => eprintln!("tern-shell: no password prompts for apps: {e}"),
                polkit::Event::Begin(r) => {
                    self.pk_queue.push(r);
                    if self.pk_queue.len() == 1 {
                        self.pk = PkState::default();
                        return self.pk_start();
                    }
                }
                polkit::Event::Cancel(cookie) => {
                    let showing = self.pk_queue.first().is_some_and(|r| r.cookie == cookie);
                    self.pk_queue.retain(|r| r.cookie != cookie);
                    if showing {
                        self.pk = PkState::default();
                        return self.pk_start();
                    }
                }
            },
            Message::PkStep(generation, step) if generation == self.pk.generation => match step {
                polkit::Step::Prompt { text, echo } => {
                    self.pk.busy = false;
                    match self.pk.queued.take() {
                        Some(answer) => self.pk_answer(answer),
                        None => self.pk.prompt = Some((text, echo)),
                    }
                    return iced_runtime::widget::operation::focus(PK_INPUT_ID);
                }
                polkit::Step::Info(t) => self.pk.info = Some(t),
                polkit::Step::Error(t) => self.pk.error = Some(t),
                polkit::Step::Done(true) => {
                    if let (Some(a), Some(r)) = (&self.pk_agent, self.pk_queue.first()) {
                        a.finish(&r.cookie, true);
                    }
                    if !self.pk_queue.is_empty() {
                        self.pk_queue.remove(0);
                    }
                    self.pk = PkState::default();
                    return self.pk_start();
                }
                polkit::Step::Done(false) => {
                    self.pk.session = None;
                    self.pk.prompt = None;
                    self.pk.busy = false;
                    if self.pk.answered {
                        // a wrong password: ask again
                        let user = self.pk.user;
                        self.pk = PkState { user, error: Some("That didn't work. Try again.".into()), ..PkState::default() };
                        return self.pk_start();
                    }
                    if self.pk.error.is_none() {
                        self.pk.error = Some("Couldn't check the password. Try again.".into());
                    }
                }
            },
            Message::PkStep(..) => {}
            Message::PkInput(t) => self.pk.input = t,
            Message::PkSubmit => {
                if self.pk.busy || self.pk.input.is_empty() {
                    return Task::none();
                }
                let answer = std::mem::take(&mut self.pk.input);
                if self.pk.session.is_none() {
                    // the last check ended without asking: start again, with this answer ready
                    self.pk.queued = Some(answer);
                    return self.pk_start();
                }
                if self.pk.prompt.is_some() {
                    self.pk_answer(answer);
                } else {
                    self.pk.queued = Some(answer);
                    self.pk.busy = true;
                }
            }
            Message::PkCancel => {
                if let (Some(a), Some(r)) = (&self.pk_agent, self.pk_queue.first()) {
                    a.finish(&r.cookie, false);
                }
                if !self.pk_queue.is_empty() {
                    self.pk_queue.remove(0);
                }
                self.pk = PkState::default();
                return self.pk_start();
            }
            Message::Access(e) => match e {
                access::Event::Ready(p) => self.access = Some(p),
                access::Event::Unavailable(e) => eprintln!("tern-shell: no permission prompts: {e}"),
                access::Event::Ask(a) => {
                    self.access_queue.push(a);
                    return self.access_show();
                }
                access::Event::Close(id) => {
                    self.access_queue.retain(|a| a.id != id);
                    return self.access_show();
                }
            },
            Message::AccessAnswer(yes) => {
                if !self.access_queue.is_empty() {
                    let a = self.access_queue.remove(0);
                    if let Some(p) = &self.access {
                        p.answer(a.id, if yes { access::GRANTED } else { access::DENIED }, &a.choices);
                    }
                }
                return self.access_show();
            }
            Message::AccessFinger(id, step) => {
                let showing = self.access_queue.first().is_some_and(|a| a.id == id);
                if showing && step == fingerprint::Step::Matched {
                    return self.update(Message::AccessAnswer(true));
                }
                if showing {
                    self.access_finger_step = Some(step);
                }
            }
            Message::AccessChoice(i, v) => {
                if let Some(c) = self.access_queue.first_mut().and_then(|a| a.choices.get_mut(i)) {
                    c.value = v;
                }
            }
            Message::PkUser => {
                let n = self.pk_queue.first().map_or(1, |r| r.users.len().max(1));
                let user = (self.pk.user + 1) % n;
                self.pk = PkState { user, ..PkState::default() };
                return self.pk_start();
            }
            Message::Clipboard(e) => match e {
                clipboard::Event::Ready(c) => self.clipboard = Some(c),
                clipboard::Event::Copied(clip) => {
                    // niri copies the screenshots it takes: show the new one
                    let image = matches!(clip.content, clipboard::Content::Image { .. });
                    clipboard::remember(&mut self.clips, clip);
                    if image {
                        return Task::perform(screenshot::recent(SHOTS), Message::ShotsRead);
                    }
                }
                clipboard::Event::Unavailable(e) => eprintln!("tern-shell: no clipboard history: {e}"),
            },
            Message::ClipCopy(id) => {
                if let (Some(c), Some(clip)) = (&self.clipboard, self.clips.iter().find(|c| c.id == id)) {
                    c.set(&clip.content);
                }
                let close = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                return Task::batch([close, self.update(Message::CloseClipMenu)]);
            }
            Message::ClipRemove(id) => self.clips.retain(|c| c.id != id),
            Message::ClipClear => {
                self.clips.clear();
                if let Some(c) = &self.clipboard {
                    c.clear();
                }
            }
            Message::ToggleClipMenu => {
                if self.clip_menu.is_some() {
                    return self.update(Message::CloseClipMenu);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-clipboard");
                self.clip_menu = Some(id);
                return Task::batch([close, open]);
            }
            Message::CloseClipMenu => {
                if let Some(id) = self.clip_menu.take() {
                    return self.close_popup(id, Menu::Clip);
                }
            }
            Message::ToggleNotesMenu => {
                if self.notes_menu.is_some() {
                    return self.update(Message::CloseNotesMenu);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-notifications");
                self.notes_menu = Some(id);
                return Task::batch([close, open]);
            }
            Message::CloseNotesMenu => {
                if let Some(id) = self.notes_menu.take() {
                    return self.close_popup(id, Menu::Notes);
                }
            }
            Message::ToggleShotMenu => {
                if self.shot_menu.is_some() {
                    return self.update(Message::CloseShotMenu);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-screenshot");
                self.shot_menu = Some(id);
                return Task::batch([close, open, Task::perform(screenshot::recent(SHOTS), Message::ShotsRead)]);
            }
            Message::CloseShotMenu => {
                if let Some(id) = self.shot_menu.take() {
                    return self.close_popup(id, Menu::Shot);
                }
            }
            Message::Drives(e) => return self.on_drives(e),
            Message::Kc(s) => return self.on_kc(s),
            Message::ToggleKcMenu | Message::Ipc(ipc::Command::KdeConnectToggle) => return self.toggle_kc_menu(),
            Message::CloseKcMenu => return self.close_kc_menu(),
            Message::KcRun(cmd) => return self.kc_run(cmd),
            Message::KcFiles(id) => return self.kc_files(&id),
            Message::KcDone(r) => {
                self.kc_busy = false;
                self.kc_said = Some(r);
            }
            Message::ToggleDrivesMenu => {
                if self.drives_menu.is_some() {
                    return self.update(Message::CloseDrivesMenu);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-drives");
                self.drives_menu = Some(id);
                self.drives_error = None;
                return Task::batch([close, open]);
            }
            Message::CloseDrivesMenu => {
                if let Some(id) = self.drives_menu.take() {
                    return self.close_popup(id, Menu::Drives);
                }
            }
            Message::DriveOpen(at) => {
                spawn(&["xdg-open", &at]);
                return self.update(Message::CloseDrivesMenu);
            }
            Message::DriveMount(path) => {
                self.drives_busy = Some(path.clone());
                self.drives_error = None;
                let p = path.clone();
                return Task::perform(async move { drives::mount(p).await.map(|_| ()) }, move |r| Message::DriveDone(path.clone(), r));
            }
            Message::DriveUnmount(path) => {
                self.drives_busy = Some(path.clone());
                self.drives_error = None;
                return Task::perform(drives::unmount(path.clone()), move |r| Message::DriveDone(path.clone(), r));
            }
            Message::DriveRemove(drive) => {
                self.drives_busy = Some(drive.clone());
                self.drives_error = None;
                return Task::perform(drives::remove(drive.clone()), move |r| Message::DriveDone(drive.clone(), r));
            }
            Message::DriveDone(what, r) => {
                self.drives_busy = None;
                match r {
                    Ok(()) => {
                        // a drive taken away: say it's safe to pull out
                        let gone = self.drives.iter().find(|v| v.drive == what).cloned();
                        if let Some(v) = gone.filter(|v| v.power_off || v.eject) {
                            if self.config.notify_drives {
                                let g = icons::of(self.config.icons);
                                return self.tern_toast(format!("{} can be removed", v.name), "It's safe to unplug it now".to_string(), g.drive);
                            }
                        }
                    }
                    Err(e) => self.drives_error = Some(e),
                }
            }
            Message::Screenshot(kind) => {
                // the overview and menus get out of the way first
                let delay = if self.switcher.is_some() { self.config.switcher_anim_ms as u64 + 150 } else { 200 };
                let close_overview = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                let close = self.close_menus();
                return Task::batch([close, close_overview, Task::perform(screenshot::take(kind, Duration::from_millis(delay)), |_| Message::Noop)]);
            }
            Message::ShotsRead(shots) => self.shots = shots,
            Message::WallsRead(l) => {
                self.walls.set(l);
                return self.wall_thumbs();
            }
            Message::WallThumb(src, thumb) => self.walls.thumb(src, thumb),
            Message::WallStep(d) => {
                self.walls.step(d);
                return self.wall_thumbs();
            }
            Message::WallHover(i) => self.walls.hover(i),
            Message::WallUnhover(i) => self.walls.unhover(i),
            Message::WallCycle => {
                if let Some(p) = self.walls.cycle() {
                    let thumbs = self.wall_thumbs();
                    return Task::batch([self.update(Message::WallPick(p)), thumbs]);
                }
            }
            Message::WallPick(p) => {
                use tern_common::wallpaper::{Source, Wallpaper};
                let mut w = Wallpaper::load();
                w.desktop.source = Source::Image;
                w.desktop.image = p.to_string_lossy().into_owned();
                match w.save() {
                    // tern-wallpaper and the overview's background notice the file change
                    Ok(()) => self.walls.picked(p),
                    Err(e) => eprintln!("tern: couldn't save the wallpaper: {e}"),
                }
            }
            Message::Record(kind) => {
                if self.recording.is_some() {
                    return self.update(Message::RecordStop);
                }
                if self.record_starting {
                    return Task::none();
                }
                self.record_starting = true;
                // the overview and menus get out of the way first, as for a screenshot
                let delay = if self.switcher.is_some() { self.config.switcher_anim_ms as u64 + 150 } else { 250 };
                let close_overview = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                let close = self.close_menus();
                let sound = self.config.record_sound;
                return Task::batch([close, close_overview, Task::perform(record::start(kind, sound, Duration::from_millis(delay)), Message::RecordStarted)]);
            }
            Message::RecordStarted(r) => {
                self.record_starting = false;
                match r {
                    Ok(r) => {
                        self.recording = Some(r.clone());
                        return Task::perform(record::ended(r), |(file, result)| Message::RecordEnded(file, result));
                    }
                    Err(e) if e.is_empty() => {}
                    Err(e) => return self.tern_toast("Couldn't record the screen", e, icons::of(self.config.icons).camera),
                }
            }
            Message::RecordStop => {
                if let Some(r) = &self.recording {
                    record::stop(r);
                }
                return self.close_menus();
            }
            Message::RecordEnded(file, result) => {
                if self.recording.as_ref().is_some_and(|r| r.file == file) {
                    self.recording = None;
                }
                let glyph = icons::of(self.config.icons).camera;
                return match result {
                    Ok(()) => {
                        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let mut n = notify::Note::tern("Screen recording saved", name, glyph);
                        let dir = file.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
                        n.actions = vec![(format!("{}{}", toasts::OPEN, file.to_string_lossy()), "Play".into()), (format!("{}{dir}", toasts::OPEN), "Show in folder".into())];
                        self.push_note(n)
                    }
                    Err(e) => self.tern_toast("The screen recording stopped", e, glyph),
                };
            }
            Message::RecordSound(on) => {
                self.config.record_sound = on;
                self.config.save();
            }
            Message::RecordsFolder => {
                let dir = record::folder();
                let _ = std::fs::create_dir_all(&dir);
                spawn(&["xdg-open", &dir.to_string_lossy()]);
                let close_overview = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                return Task::batch([close_overview, self.close_menus()]);
            }
            Message::RecordTick => {}
            Message::ShotMode(record) => self.record_mode = record,
            Message::ShotOpen(path) => {
                spawn(&["xdg-open", &path.to_string_lossy()]);
                let close_overview = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                return Task::batch([close_overview, self.close_menus()]);
            }
            Message::ShotsFolder => {
                spawn(&["xdg-open", &screenshot::folder().to_string_lossy()]);
                let close_overview = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                return Task::batch([close_overview, self.close_menus()]);
            }
            Message::ToggleVolume => {
                if self.volume_menu.is_some() {
                    return self.update(Message::CloseVolume);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-volume");
                self.volume_menu = Some(id);
                return Task::batch([close, open, Task::perform(audio::read(), Message::AudioRead)]);
            }
            Message::CloseVolume => {
                if let Some(id) = self.volume_menu.take() {
                    return self.close_popup(id, Menu::Volume);
                }
            }
            Message::AudioRead(a) => self.audio = a,
            Message::Audio(cmd, reread) => {
                self.audio.apply(&cmd);
                return Task::perform(audio::run(cmd), move |_| Message::AudioDone(reread));
            }
            Message::AudioDone(reread) => {
                if reread {
                    return self.update(Message::AudioSettled);
                }
            }
            Message::AudioSettled => {
                return Task::batch([Task::perform(audio::read(), Message::AudioRead), Task::perform(status::read(), Message::Status)]);
            }
            Message::Status(s) => {
                let mut tasks = Vec::new();
                if self.status_seen {
                    tasks = self.announce(&s);
                }
                self.status_seen = true;
                self.status = s;
                return Task::batch(tasks);
            }
            Message::OpenSearch(q) => {
                self.refresh_me();
                self.query = q;
                self.selected = 0;
                self.skip_window = self.windows.iter().find(|w| w.activated).map(|w| w.id);
                self.recent = search::recent_files();
                self.pointer_from = None;
                self.hover_armed = false;
                let refresh = self.refresh();
                if self.overlay.is_some() {
                    return Task::batch([refresh, iced_runtime::widget::operation::focus(INPUT_ID)]);
                }
                let (on, others) = self.search_outputs();
                let surface = |output_option, keys| NewLayerShellSettings {
                    size: Some((0, 0)),
                    layer: Layer::Overlay,
                    anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                    exclusive_zone: Some(-1),
                    margin: Some((0, 0, self.osk_height as i32, 0)),
                    keyboard_interactivity: keys,
                    output_option,
                    events_transparent: false,
                    namespace: Some("tern-search".into()),
                };
                let (id, open) = Message::layershell_open(surface(on.map_or(OutputOption::Active, OutputOption::OutputName), KeyboardInteractivity::Exclusive));
                self.overlay = Some(id);
                let mut tasks = vec![open.chain(iced_runtime::widget::operation::focus(INPUT_ID)), refresh];
                for name in others {
                    let (id, open) = Message::layershell_open(surface(OutputOption::OutputName(name), KeyboardInteractivity::None));
                    self.search_extra.push(id);
                    tasks.push(open);
                }
                return Task::batch(tasks);
            }
            Message::CloseSearch => {
                self.search_power = false;
                let extra = std::mem::take(&mut self.search_extra).into_iter().map(|id| Task::done(Message::RemoveWindow(id)));
                if let Some(id) = self.overlay.take() {
                    self.query.clear();
                    return Task::batch(extra.chain([Task::done(Message::RemoveWindow(id))]));
                }
                return Task::batch(extra);
            }
            Message::WindowOpened(id) => {
                let menu = [self.power_menu, self.volume_menu, self.network_menu, self.bluetooth_menu, self.calendar_menu, self.session_menu, self.tray_menu, self.clip_menu, self.notes_menu, self.shot_menu, self.drives_menu, self.kc_menu].contains(&Some(id));
                if menu {
                    // it slides out from the bar from now, when it's really there
                    self.popup_opened.insert(id, Instant::now());
                    // iced_layershell can skip a new surface's first frame when the data it shows
                    // arrived before the surface was configured; keep redrawing briefly so it appears
                    self.redraw_until = Some(Instant::now() + Duration::from_millis(400));
                }
                if self.pk_window == Some(id) {
                    self.redraw_until = Some(Instant::now() + Duration::from_millis(400));
                    return iced_runtime::widget::operation::focus(PK_INPUT_ID);
                }
                if self.access_window == Some(id) {
                    self.redraw_until = Some(Instant::now() + Duration::from_millis(400));
                    return Task::none();
                }
                let extra = self.sw_extra.iter().any(|(e, _)| *e == id) || self.hot_corners.contains(&id) || self.search_extra.contains(&id);
                if self.overlay != Some(id) && self.switcher != Some(id) && !extra && !menu && !self.bars.contains(&id) {
                    self.bars.push(id);
                }
                if self.switcher == Some(id) && self.sw_open_at.is_some() {
                    // as with the search: animate only once the surface exists
                    self.sw_opened = true;
                    self.sw_start_anim();
                }
                if self.overlay == Some(id) {
                    // start growing only once the surface exists: frame ticks sent before it
                    // is configured stop iced_layershell from ever drawing it
                    self.search_anim = (self.config.search_box && self.config.search_anim_ms > 0).then(Instant::now);
                    return Task::batch([
                        iced_runtime::widget::operation::focus(INPUT_ID),
                        iced_runtime::widget::operation::move_cursor_to_end(INPUT_ID),
                    ]);
                }
            }
            Message::TypeAhead(id, t) if Some(id) == self.vis_win => {
                // the visualizer's keys: Space for the next style, T for what's playing
                match t.as_str() {
                    " " => return self.update(Message::VisNext),
                    "t" | "T" => return self.update(Message::VisInfo),
                    "c" | "C" => return self.update(Message::VisCycle),
                    "r" | "R" => return self.update(Message::VisRandom),
                    _ => {}
                }
            }
            Message::TypeAhead(id, t)
                if t == " " && self.switcher == Some(id) && self.config.overview_pick_key.space() && self.net_password_for.is_none() && self.sw_leaving.is_none() =>
            {
                // Space switches to the selected window, when the Overview page says so
                return self.update(Message::SwitcherCommit);
            }
            Message::TypeAhead(id, t) => {
                // typing in the overview: it closes and the search opens with what was typed
                // (keys that reach the overview while it closes join the query)
                if self.switcher == Some(id) && self.config.overview_type_to_search && self.net_password_for.is_none() {
                    if let Some(search) = self.overlay {
                        return self.update(Message::TypeAhead(search, t));
                    }
                    if self.sw_leaving.is_some() || t.trim().is_empty() {
                        return Task::none();
                    }
                    let close = self.update(Message::SwitcherClose);
                    let open = self.update(Message::OpenSearch(t));
                    return Task::batch([close, open]);
                }
                if self.overlay == Some(id) {
                    self.query.push_str(&t);
                    self.selected = 0;
                    let refresh = self.refresh();
                    return Task::batch([
                        refresh,
                        iced_runtime::widget::operation::focus(INPUT_ID),
                        iced_runtime::widget::operation::move_cursor_to_end(INPUT_ID),
                    ]);
                }
            }
            Message::WindowClosed(id) => {
                self.hot_corners.retain(|h| *h != id);
                if self.vis_win == Some(id) {
                    self.vis_win = None;
                    self.vis = None;
                }
                if self.toast_window == Some(id) {
                    self.toast_window = None;
                }
                if self.osd_window == Some(id) {
                    self.osd_window = None;
                }
                self.search_extra.retain(|e| *e != id);
                let search_closed = self.overlay == Some(id);
                if search_closed {
                    self.overlay = None;
                }
                if self.switcher == Some(id) {
                    self.switcher = None;
                }
                if self.power_menu == Some(id) {
                    self.power_menu = None;
                }
                if self.volume_menu == Some(id) {
                    self.volume_menu = None;
                }
                if self.network_menu == Some(id) {
                    self.network_menu = None;
                }
                if self.bluetooth_menu == Some(id) {
                    self.bluetooth_menu = None;
                }
                if self.calendar_menu == Some(id) {
                    self.calendar_menu = None;
                }
                if self.session_menu == Some(id) {
                    self.session_menu = None;
                    self.session_confirm = None;
                }
                if self.tray_menu == Some(id) {
                    self.tray_menu = None;
                    self.tray_menu_data = None;
                }
                if self.pk_window == Some(id) {
                    self.pk_window = None;
                }
                if self.access_window == Some(id) {
                    self.access_window = None;
                }
                if self.clip_menu == Some(id) {
                    self.clip_menu = None;
                }
                if self.notes_menu == Some(id) {
                    self.notes_menu = None;
                }
                if self.shot_menu == Some(id) {
                    self.shot_menu = None;
                }
                if self.drives_menu == Some(id) {
                    self.drives_menu = None;
                }
                if self.kc_menu == Some(id) {
                    self.kc_menu = None;
                }
                self.bars.retain(|b| *b != id);
                self.sw_extra.retain(|(e, _)| *e != id);
                if search_closed {
                    // the search on the other monitors goes with it
                    return Task::batch(std::mem::take(&mut self.search_extra).into_iter().map(|e| Task::done(Message::RemoveWindow(e))));
                }
            }
            Message::Query(q) => {
                // typing goes back to the results
                self.search_power = false;
                self.session_confirm = None;
                self.query = q;
                self.selected = 0;
                return self.refresh();
            }
            Message::FilesFound((q, files)) => {
                if q.eq_ignore_ascii_case(self.query.trim()) {
                    let keep = self.results.get(self.selected).map(|r| r.name.clone());
                    self.fd = (q, files);
                    let _ = self.refresh();
                    if let Some(name) = keep {
                        self.selected = self.results.iter().position(|r| r.name == name).unwrap_or(0);
                    }
                }
            }
            Message::Move(d) => {
                let n = self.results.len() as i32;
                if n > 0 {
                    self.selected = ((self.selected as i32 + d).rem_euclid(n)) as usize;
                }
            }
            Message::Pointer(p) => match self.pointer_from {
                None => self.pointer_from = Some(p),
                Some(from) if !self.hover_armed => self.hover_armed = (p.x - from.x).abs() + (p.y - from.y).abs() > 4.0,
                _ => {}
            },
            Message::Hover(i) => {
                if self.hover_armed {
                    self.selected = i;
                }
            }
            Message::Submit => return self.update(Message::Activate(self.selected)),
            Message::Activate(i) => {
                if let Some(item) = self.results.get(i).cloned() {
                    let close = self.update(Message::CloseSearch);
                    self.run(&item.action);
                    return close;
                }
            }
            Message::Key(id, named, shift) => {
                use keyboard::key::Named;
                if Some(id) == self.vis_win {
                    return match named {
                        Named::Escape => self.update(Message::VisClose),
                        Named::Space => self.update(Message::VisNext),
                        Named::ArrowRight => self.update(Message::VisStyle(1)),
                        Named::ArrowLeft => self.update(Message::VisStyle(-1)),
                        _ => Task::none(),
                    };
                }
                if Some(id) == self.power_menu && named == Named::Escape {
                    return self.update(Message::ClosePower);
                }
                if Some(id) == self.tray_menu && named == Named::Escape {
                    return self.update(Message::CloseTrayMenu);
                }
                if Some(id) == self.clip_menu && named == Named::Escape {
                    return self.update(Message::CloseClipMenu);
                }
                if Some(id) == self.notes_menu && named == Named::Escape {
                    return self.update(Message::CloseNotesMenu);
                }
                if Some(id) == self.shot_menu && named == Named::Escape {
                    return self.update(Message::CloseShotMenu);
                }
                if Some(id) == self.drives_menu && named == Named::Escape {
                    return self.update(Message::CloseDrivesMenu);
                }
                if Some(id) == self.kc_menu && named == Named::Escape {
                    return self.update(Message::CloseKcMenu);
                }
                if Some(id) == self.pk_window && named == Named::Escape {
                    return self.update(Message::PkCancel);
                }
                if Some(id) == self.access_window && named == Named::Escape {
                    return self.update(Message::AccessAnswer(false));
                }
                if Some(id) == self.volume_menu && named == Named::Escape {
                    return self.update(Message::CloseVolume);
                }
                if Some(id) == self.session_menu && named == Named::Escape {
                    // Esc first cancels a pending confirmation, then closes
                    if self.session_confirm.take().is_none() {
                        return self.update(Message::CloseSession);
                    }
                    return Task::none();
                }
                if Some(id) == self.calendar_menu {
                    return match named {
                        Named::Escape => self.update(Message::CloseCalendar),
                        Named::ArrowLeft | Named::PageUp => self.update(Message::CalShift(-1)),
                        Named::ArrowRight | Named::PageDown => self.update(Message::CalShift(1)),
                        Named::Home => self.update(Message::CalShift(0)),
                        _ => Task::none(),
                    };
                }
                if Some(id) == self.bluetooth_menu && named == Named::Escape {
                    return self.update(Message::CloseBluetoothMenu);
                }
                if Some(id) == self.network_menu && named == Named::Escape {
                    return self.update(if self.net_password_for.is_some() { Message::NetCancel } else { Message::CloseNetwork });
                }
                if Some(id) == self.overlay {
                    return match named {
                        Named::Escape => self.update(Message::CloseSearch),
                        Named::ArrowDown => self.update(Message::Move(1)),
                        Named::ArrowUp => self.update(Message::Move(-1)),
                        Named::Tab => self.update(Message::Move(if shift { -1 } else { 1 })),
                        _ => Task::none(),
                    };
                }
                if Some(id) == self.switcher && self.net_password_for.is_some() {
                    // typing a Wi-Fi password in the side panel: the field has the keys
                    return if named == Named::Escape { self.update(Message::NetCancel) } else { Task::none() };
                }
                if Some(id) == self.switcher && self.sw_leaving.is_some() {
                    return Task::none();
                }
                if Some(id) == self.switcher {
                    // the carousel is one row: up and down move along it too
                    let cols = if self.sw_flow() { 1 } else { self.sw_cols.get().max(1) as i32 };
                    return match named {
                        Named::Escape => self.update(Message::SwitcherClose),
                                // Enter, unless the Overview page has Space alone switch (Space comes as
                        // typing: TypeAhead)
                        Named::Enter if self.config.overview_pick_key.enter() => self.update(Message::SwitcherCommit),
                        Named::Tab => self.update(Message::SwitcherStep(if shift { -1 } else { 1 })),
                        Named::ArrowRight => self.update(Message::SwitcherStep(1)),
                        Named::ArrowLeft => self.update(Message::SwitcherStep(-1)),
                        Named::ArrowDown => self.update(Message::SwitcherStep(cols)),
                        Named::ArrowUp => self.update(Message::SwitcherStep(-cols)),
                        _ => Task::none(),
                    };
                }
            }
            Message::Modifiers(id, held) => {
                if Some(id) != self.switcher || held == self.sw_super_down {
                    return Task::none();
                }
                self.sw_super_down = held;
                if held {
                    // Super pressed again with the overview open: a new hold, timed from its Tab
                    self.sw_hold_start = None;
                    self.sw_cycled = false;
                    return Task::none();
                }
                let held_for = self.sw_hold_start.take().map_or(Duration::ZERO, |t| t.elapsed());
                let hold_ms = self.config.switcher_hold_ms;
                let long = hold_ms > 0 && held_for >= Duration::from_millis(hold_ms as u64);
                let cycled = std::mem::take(&mut self.sw_cycled) && self.config.switcher_cycle_switches;
                // a quick press stays open (sticky); a long hold or cycling switches on release
                let sticky = self.config.switcher_sticky && !self.sw_super_tap;
                if !self.sw_sticky && (!sticky || long || cycled) {
                    return self.update(Message::SwitcherCommit);
                }
            }
            Message::HotCorner => {
                // not straight after the overview closed with the pointer still in the corner
                let settled = self.sw_closed_at.is_none_or(|t| t.elapsed() > Duration::from_millis(700));
                if self.switcher.is_none() && self.overlay.is_none() && settled {
                    return self.update(Message::Ipc(ipc::Command::SwitcherShow));
                }
            }
            Message::Ipc(ipc::Command::SwitcherShow) => {
                let t = self.switcher_open_or_step(1);
                self.sw_sticky = true;
                return t;
            }
            Message::Ipc(ipc::Command::SwitcherSuperTap) => {
                // two taps in a row; a third starts again
                let now = Instant::now();
                if self.super_tap_at.take().is_some_and(|t| now - t <= SUPER_DOUBLE_TAP) {
                    return self.update(Message::Ipc(ipc::Command::SwitcherShow));
                }
                self.super_tap_at = Some(now);
            }
            Message::Ipc(ipc::Command::SwitcherEscape) => {
                // Super+Escape: niri has the key while Super is held (Super+Tab), so it comes here
                if self.switcher.is_some() {
                    return self.update(Message::SwitcherClose);
                }
                return Task::future(niri::toggle_shortcuts_inhibit()).discard();
            }
            Message::Ipc(ipc::Command::SwitcherNext) => return self.switcher_press(1),
            Message::Ipc(ipc::Command::SwitcherPrev) => return self.switcher_press(-1),
            Message::Ipc(ipc::Command::SwitcherClose) => return self.update(Message::SwitcherClose),
            Message::Ipc(ipc::Command::WindowClose) => {
                if self.switcher.is_some() {
                    return self.update(Message::SwitcherCloseWindow(self.sw_sel));
                }
                if let (Some(w), Some(t)) = (self.windows.iter().find(|w| w.activated), &self.toplevels) {
                    t.close(w.id);
                }
            }
            Message::PanelBg(ready) => {
                self.panel_bg_loading = false;
                self.panel_bg = Some(ready);
            }
            Message::SwitcherBg(ready) => {
                self.sw_bg_loading = false;
                if self.switcher.is_some() && self.config.switcher_wallpaper {
                    self.sw_bg = ready.bg.clone();
                }
                self.sw_bg_ready = Some(ready);
            }
            Message::SwitcherCloseWindow(i) => {
                if i < self.sw_list.len() {
                    // where the cards are now (part way through a slide, if one is going)
                    let before = if self.sw_flow() { None } else { self.sw_card_rects_now() };
                    let w = self.sw_list.remove(i);
                    if let Some(before) = before.filter(|_| self.sw_anim_on() && self.sw_leaving.is_none()) {
                        let now = Instant::now();
                        if let Some(&rect) = before.get(&w.id) {
                            self.sw_fading.push(Fading { at: now, rect, thumb: self.thumbs.get(&w.id).map(|t| t.handle.clone()) });
                        }
                        self.sw_reflow = Some((now, before));
                    }
                    self.sw_closing.insert(w.id);
                    if let Some(t) = &self.toplevels {
                        t.close(w.id);
                    }
                    self.thumbs.remove(&w.id);
                    if self.sw_from == Some(w.id) {
                        self.sw_from = None;
                    }
                    if self.sw_sel > i || self.sw_sel >= self.sw_list.len() {
                        self.sw_sel = self.sw_sel.saturating_sub(1);
                    }
                    // the pointer is over another card now: don't let that pick it
                    self.hover_armed = false;
                    self.pointer_from = None;
                }
            }
            Message::SwitcherStep(_) if self.sw_leaving.is_some() => {}
            Message::SwitcherStep(d) => {
                let n = self.sw_list.len() as i32;
                if n > 0 {
                    // arrows clamp at the edges, Tab wraps
                    let next = self.sw_sel as i32 + d;
                    self.sw_sel = if d.abs() == 1 { next.rem_euclid(n) } else { next.clamp(0, n - 1) } as usize;
                }
            }
            Message::SwitcherHover(i) => {
                if self.hover_armed {
                    self.sw_sel = i;
                }
            }
            Message::SwitcherPick(i) => {
                if self.sw_leaving.is_some() {
                    return Task::none();
                }
                self.sw_sel = i;
                return self.update(Message::SwitcherCommit);
            }
            Message::SwitcherCommit => {
                if self.sw_leaving.is_some() {
                    return Task::none();
                }
                if let Some(w) = self.sw_list.get(self.sw_sel) {
                    self.sw_picked = Some(w.id);
                    let in_view = self.sw_place.get(&w.id).is_some_and(|p| p.pos.is_some());
                    if self.sw_anim_on() && in_view && !self.sw_flow() {
                        // it zooms back to where it is now: bring it forward once it's there, so
                        // niri doesn't move it from under the zoom
                        self.sw_leave_activate = Some(w.id);
                    } else if let Some(t) = &self.toplevels {
                        // out of view: niri brings it in while the overview zooms out
                        t.activate(w.id);
                    }
                }
                return self.update(Message::SwitcherClose);
            }
            Message::SwitcherClose => {
                if self.sw_leaving.is_some() {
                    return Task::none();
                }
                if self.switcher.is_some() && self.sw_anim_on() && self.sw_opened {
                    // from where the opening got to, if it hadn't finished
                    let p = self.sw_progress();
                    let len = self.sw_anim_len().as_secs_f32();
                    self.sw_leaving = Some(Instant::now() - Duration::from_secs_f32(len * (1.0 - p)).min(Duration::from_secs_f32(len)));
                    self.sw_anim_at = None;
                    self.sw_open_at = None;
                    return Task::none();
                }
                return self.sw_finish_close();
            }
            Message::SysSample => self.sysmon.sample(&self.config.panel_gpu, &self.config.panel_net),
            Message::SwitcherPlaced(snap) => {
                if self.switcher.is_some() {
                    self.sw_place = match_placed(&self.sw_list, snap.windows);
                    self.sw_spaces = snap.workspaces;
                    self.sw_output = snap.output;
                    self.sw_screens = snap.screens;
                    // a screen the wallpaper isn't laid out for yet: ready for next time
                    let missing = match self.sw_bg_ready.as_ref().and_then(|r| r.bg.as_ref()) {
                        Some(SwitcherBg::Image { screens, .. }) => self.sw_screens.iter().any(|sc| !screens.iter().any(|p| p.is_for(sc.size, sc.scale))),
                        _ => false,
                    };
                    let refresh = if missing && self.config.switcher_wallpaper { self.refresh_switcher_bg() } else { Task::none() };
                    if self.sw_main_output.is_none() {
                        self.sw_main_output = snap.focused;
                        self.sw_keep_active_only();
                    }
                    if self.sw_open_at.is_some() {
                        self.sw_placed = true;
                        self.sw_start_anim();
                    }
                    // and the side panel's picture, likewise
                    let width = self.panel_width();
                    let missing = self.panel_bg.as_ref().is_some_and(|b| self.sw_screens.iter().any(|sc| !b.has(sc.size, sc.scale, width)));
                    let panel = self.panel_bg_due(missing);
                    return Task::batch([self.sw_open_extra(), refresh, panel]);
                }
            }
            Message::SwDragStart(i) => {
                if self.sw_leaving.is_none() {
                    if let Some(w) = self.sw_list.get(i) {
                        self.sw_drag = Some(Drag { idx: i, win: w.id, from: self.sw_cursor, moved: false });
                    }
                }
            }
            Message::SwPointer(p) => {
                self.sw_cursor = p;
                if let Some(d) = &mut self.sw_drag {
                    if !d.moved && ((p.x - d.from.x).powi(2) + (p.y - d.from.y).powi(2)).sqrt() > DRAG_START {
                        d.moved = true;
                    }
                }
            }
            Message::SwRelease => {
                let Some(d) = self.sw_drag.take() else { return Task::none() };
                if !d.moved {
                    // a click
                    return self.update(Message::SwitcherPick(d.idx));
                }
                let Some(key) = self.sw_ws_hover else { return Task::none() };
                let Some(slot) = self.sw_slots().into_iter().find(|s| s.key() == key) else { return Task::none() };
                let ws = match slot {
                    Slot::Ws(w) => w.id,
                    // a new workspace after the ones before it
                    Slot::Blank(n, output) | Slot::Plus(n, output) => {
                        let Some(id) = self.sw_place.get(&d.win).map(|pl| pl.id) else { return Task::none() };
                        return Task::perform(
                            async move {
                                niri::move_to_new_workspace(id, &output, n).await;
                                tokio::time::sleep(Duration::from_millis(150)).await;
                                niri::snapshot().await
                            },
                            Message::SwitcherPlaced,
                        );
                    }
                };
                if let Some(w) = self.sw_spaces.iter_mut().find(|w| w.id == ws) {
                    w.empty = false;
                }
                let last_col = self.sw_place.values().filter(|p| p.workspace == Some(ws)).filter_map(|p| p.cell.map(|c| c.0)).max().unwrap_or(0);
                if let Some(pl) = self.sw_place.get_mut(&d.win).filter(|pl| pl.workspace != Some(ws)) {
                    // show it there now (niri puts it in a new column at the end), then ask again
                    let id = pl.id;
                    pl.workspace = Some(ws);
                    pl.pos = None;
                    pl.cell = Some((last_col + 1, 1));
                    return Task::perform(
                        async move {
                            niri::move_to_workspace(id, ws).await;
                            tokio::time::sleep(Duration::from_millis(150)).await;
                            niri::snapshot().await
                        },
                        Message::SwitcherPlaced,
                    );
                }
            }
            Message::SwWsEnter(id) => self.sw_ws_hover = Some(id),
            Message::SwitcherRules(i) => {
                if let Some(w) = self.sw_list.get(i).filter(|w| !w.app_id.is_empty()) {
                    // tern-settings opens on the rule (or turns the open one to it)
                    spawn(&["tern-settings", "windows", "--rule", &w.app_id.clone()]);
                    return self.update(Message::SwitcherClose);
                }
            }
            Message::SwWsRemove(id) => {
                let slots = self.sw_slots();
                let Some(i) = slots.iter().position(|s| s.key() == id) else { return Task::none() };
                let Slot::Ws(ws) = slots[i].clone() else { return Task::none() };
                if !self.sw_slot_removable(&slots[i]) {
                    return Task::none();
                }
                // if it's showing, go to the one before (niri takes it away once it isn't)
                let before = i.checked_sub(1).and_then(|j| match &slots[j] {
                    Slot::Ws(w) => Some(w.id),
                    _ => None,
                });
                self.sw_ws_hover = None;
                return Task::perform(
                    async move {
                        niri::remove_workspace(ws, before).await;
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        niri::snapshot().await
                    },
                    Message::SwitcherPlaced,
                );
            }
            Message::SwWsExit(id) => {
                if self.sw_ws_hover == Some(id) {
                    self.sw_ws_hover = None;
                }
            }
            Message::SwWsClick(key) => {
                let slot = self.sw_slots().into_iter().find(|s| s.key() == key);
                if let Some(Slot::Blank(n, output) | Slot::Plus(n, output)) = slot.clone() {
                    // one more workspace on that monitor; the overview stays open
                    return Task::perform(
                        async move {
                            niri::ensure_workspaces(&output, n + 1).await;
                            niri::snapshot().await
                        },
                        Message::SwitcherPlaced,
                    );
                }
                let id = key;
                if slot.is_some() && self.sw_leaving.is_none() {
                    // straight there: the windows' places on this workspace don't apply
                    self.sw_leave_activate = None;
                    let close = self.sw_finish_close();
                    return Task::batch([Task::future(niri::focus_workspace(id)).discard(), close]);
                }
            }
            Message::VisOpen => {
                if self.vis_win.is_some() {
                    return Task::none();
                }
                let close = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                let (id, open) = Message::layershell_open(NewLayerShellSettings {
                    size: Some((0, 0)),
                    layer: Layer::Overlay,
                    anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                    // over UniBar too
                    exclusive_zone: Some(-1),
                    margin: None,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    output_option: OutputOption::Active,
                    events_transparent: false,
                    namespace: Some("tern-visualizer".into()),
                });
                self.vis_win = Some(id);
                let mut vis = visualizer::Visualizer::new(visualizer::Mode::from_index(self.config.visualizer_style), self.config.visualizer_cycle);
                vis.random = self.config.visualizer_random;
                self.vis = Some(vis);
                return Task::batch([close, open, Task::perform(pane::read(), Message::Pane)]);
            }
            Message::VisClose => {
                self.vis = None;
                if let Some(id) = self.vis_win.take() {
                    return Task::done(Message::RemoveWindow(id));
                }
            }
            Message::VisFrame => {
                if let Some(v) = &mut self.vis {
                    v.step();
                }
            }
            Message::VisStyle(n) => {
                if let Some(v) = &mut self.vis {
                    let m = v.mode.step(n);
                    v.set_mode(m);
                    self.config.visualizer_style = m.index() as u32;
                    self.config.save();
                    self.config_modified = config_modified();
                }
            }
            Message::VisNext => {
                if let Some(v) = &mut self.vis {
                    let m = v.next();
                    v.set_mode(m);
                    self.config.visualizer_style = m.index() as u32;
                    self.config.save();
                    self.config_modified = config_modified();
                }
            }
            Message::VisRandom => {
                self.config.visualizer_random = !self.config.visualizer_random;
                if let Some(v) = &mut self.vis {
                    v.random = self.config.visualizer_random;
                    v.changed = std::time::Instant::now();
                }
                self.config.save();
                self.config_modified = config_modified();
            }
            Message::VisCycle => {
                self.config.visualizer_cycle = !self.config.visualizer_cycle;
                if let Some(v) = &mut self.vis {
                    v.set_cycle(self.config.visualizer_cycle);
                    // the tag shows, as when the style changes
                    v.changed = std::time::Instant::now();
                }
                self.config.save();
                self.config_modified = config_modified();
            }
            Message::VisInfo => {
                self.config.visualizer_info = !self.config.visualizer_info;
                self.config.save();
                self.config_modified = config_modified();
            }
            Message::WeatherFrame => {}
            Message::PanelVisFrame => {
                let b = self.panel_vis.bands();
                self.panel_bars.step(&b);
            }
            Message::Pane(p) => {
                self.pane = p;
                self.media_at = Some(Instant::now());
                self.sync_panel_vis();
                let url = self.pane.media.as_ref().map(|m| m.art_url.clone()).unwrap_or_default();
                if url.is_empty() {
                    self.art = None;
                } else if self.art.as_ref().is_none_or(|(u, _)| *u != url) && self.art_loading.as_deref() != Some(&url) {
                    self.art_loading = Some(url.clone());
                    return Task::perform(pane::art(url.clone()), move |b| Message::ArtLoaded(url.clone(), b));
                }
            }
            Message::ArtLoaded(url, bytes) => {
                self.art_loading = None;
                // made once per picture: a new handle each frame would flicker
                self.art = bytes.map(|b| (url, image::Handle::from_bytes(b)));
            }
            Message::MediaTick => {
                self.media_ticks = self.media_ticks.wrapping_add(1);
                self.sync_panel_vis();
                // the track may have changed: ask again every few seconds (the bar moves between)
                if self.media_ticks % 3 == 0 && self.media_seek.is_none() {
                    return Task::perform(pane::read(), Message::Pane);
                }
            }
            Message::MediaSeek(s) => self.media_seek = Some(s),
            Message::MediaSeekDone => {
                if let (Some(s), Some(m)) = (self.media_seek.take(), self.pane.media.as_mut()) {
                    m.position_us = Some((s as f64 * 1e6) as u64);
                    self.media_at = Some(Instant::now());
                    spawn(&["playerctl", "-p", &m.player.clone(), "position", &format!("{s:.0}")]);
                }
            }
            Message::MediaCmd(cmd) => {
                // the player the panel shows, not whichever playerctl would pick
                match self.pane.media.as_ref().map(|m| m.player.clone()) {
                    Some(p) => spawn(&["playerctl", "-p", &p, cmd]),
                    None => spawn(&["playerctl", cmd]),
                }
                return Task::perform(
                    async {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        pane::read().await
                    },
                    Message::Pane,
                );
            }
            Message::SetVolume(v) => {
                let v = v.round() as u8;
                self.status.volume = Some((v, false));
                spawn(&["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{v}%")]);
                if v > 0 {
                    spawn(&["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "0"]);
                }
            }
            Message::SetBrightness(v) => {
                let v = (v.round() as u8).max(1);
                self.pane.brightness = Some(v);
                spawn(&["tern-shell", "brightness", &v.to_string()]);
            }
            Message::PaneExpand(section) => {
                let now = Instant::now();
                let was = std::mem::replace(&mut self.pane_open, section);
                match (was, section) {
                    // another tile in the same row: its options take the place straight away
                    (Some(a), Some(b)) if self.pane_row(a) == self.pane_row(b) => {}
                    _ => {
                        // each slide starts from however much showed, so a quick second click
                        // doesn't jump
                        let open_shown = self.pane_open_shown();
                        let closing_shown = self.pane_closing.filter(|c| Some(c.0) == section).map_or(0.0, |_| self.pane_closing_shown());
                        self.pane_closing = was.map(|w| (w, now, open_shown));
                        self.pane_open_at = section.map(|_| (now, closing_shown));
                    }
                }
                self.net_password_for = None;
                self.net_password.clear();
                match section {
                    Some(PaneSection::Wifi) => {
                        self.net_error = None;
                        self.net_scanning = true;
                        return Task::batch([Task::perform(network::details(false), Message::NetRead), Task::perform(network::details(true), Message::NetScanned)]);
                    }
                    Some(PaneSection::Screenshot) => return Task::perform(screenshot::recent(SHOTS), Message::ShotsRead),
                    Some(PaneSection::KdeConnect) => self.kc_said = None,
                    Some(PaneSection::Clipboard | PaneSection::NightLight | PaneSection::Mode) => {}
                    Some(PaneSection::Bluetooth) => {
                        self.bt_error = None;
                        if self.bt.powered {
                            self.bt_scanning = true;
                            return Task::batch([Task::perform(bluetooth::read(), Message::BtRead), Task::perform(bluetooth::scan(), Message::BtScanned)]);
                        }
                        return Task::perform(bluetooth::read(), Message::BtRead);
                    }
                    None => {}
                }
            }
            Message::BtStatus(q) => {
                let was = self.bt_status.as_ref().map(|b| b.connected.clone());
                let now = q.as_ref().map(|b| b.connected.clone());
                let g = icons::of(self.config.icons);
                let task = match (was, now) {
                    (Some(a), Some(b)) if a != b && self.config.notify_bluetooth => match (a, b) {
                        (_, Some(dev)) => self.tern_toast("Bluetooth", format!("Connected to {dev}"), g.bluetooth_connected),
                        (Some(dev), None) => self.tern_toast("Bluetooth", format!("{dev} disconnected"), g.bluetooth),
                        _ => Task::none(),
                    },
                    _ => Task::none(),
                };
                self.bt_status = q;
                return task;
            }
            Message::WeatherExpand(b) => {
                self.weather_open = b;
                self.weather_slide.set(b);
            }
            Message::WeatherHourly(b) => {
                self.config.weather_hourly = b;
                self.config.save();
                self.config_modified = config_modified();
            }
            Message::Notify(e) => return toasts::on_event(self, e),
            // from the bar's menu: it closes, then the click goes on as usual
            Message::ToastClick(id) if self.notes_menu.is_some() => return Task::batch([self.update(Message::CloseNotesMenu), self.update(Message::ToastClick(id))]),
            Message::ToastAction(id, key) if self.notes_menu.is_some() => return Task::batch([self.update(Message::CloseNotesMenu), self.update(Message::ToastAction(id, key))]),
            Message::ToastClick(id) => {
                let default = self.notes.iter().chain(self.toasts.iter().map(|t| &t.note)).any(|n| n.id == id && n.actions.iter().any(|(k, _)| k == "default"));
                if default {
                    return self.invoke(id, "default".into());
                }
                // no action to send: bring the app's window forward instead, if it has one
                let note = self.notes.iter().chain(self.toasts.iter().map(|t| &t.note)).find(|n| n.id == id);
                if let (Some(w), Some(t)) = (note.and_then(|n| notegroups::window_for(n, &self.windows)), &self.toplevels) {
                    t.activate(w);
                    self.notes.retain(|n| n.id != id);
                    self.fix_notes_group();
                    let close = if self.switcher.is_some() { self.update(Message::SwitcherClose) } else { Task::none() };
                    return Task::batch([close, self.drop_toast(id, Some(notify::Reason::Dismissed))]);
                }
                return self.drop_toast(id, Some(notify::Reason::Dismissed));
            }
            Message::ToastAction(id, key) => return self.invoke(id, key),
            Message::ToastClose(id) => {
                self.toast_hover = None;
                return self.drop_toast(id, Some(notify::Reason::Dismissed));
            }
            Message::ToastHover(h) => self.toast_hover = h,
            Message::ToastTick => return self.toast_tick(),
            Message::NoteRemove(id) => {
                self.notes.retain(|n| n.id != id);
                self.fix_notes_group();
                return self.drop_toast(id, Some(notify::Reason::Dismissed));
            }
            Message::NotesClear => {
                let ids: Vec<u32> = self.notes.drain(..).map(|n| n.id).collect();
                self.notes_group = None;
                return Task::batch(ids.into_iter().map(|id| self.drop_toast(id, Some(notify::Reason::Dismissed))).collect::<Vec<_>>());
            }
            Message::NotesOpenGroup(g) => self.notes_group = g,
            Message::NotesClearGroup(key) => return self.clear_note_group(&key),
            Message::ToggleDnd => {
                self.config.notify_dnd = !self.config.notify_dnd;
                self.config.save();
            }
            Message::NightToggle => {
                self.config.night_light = !self.config.night_light;
                self.save_look();
            }
            Message::NightSchedule(v) => {
                self.config.night_light_schedule = v;
                self.save_look();
            }
            Message::NightWarmth(v) => self.config.night_light_warmth = ((v / 100.0).round() * 100.0) as u32,
            Message::NightSave => self.save_look(),
            Message::SetMode(v) => {
                if v != self.config.mode {
                    v.tell_apps();
                }
                self.config.mode = v;
                self.save_look();
            }
            Message::OpenSettingsPage(page) => {
                let close = self.update(Message::CloseSearch);
                // tern-settings focuses its window instead if it is already open
                spawn(&["tern-settings", page]);
                return Task::batch([close, self.update(Message::CloseKcMenu)]);
            }
            Message::VolumeNow(v) => {
                if self.status_seen && v != self.status.volume && self.volume_menu.is_none() && self.switcher.is_none() {
                    if let Some((level, muted)) = v {
                        self.status.volume = v;
                        return self.show_osd(toasts::OsdKind::Volume, level, muted);
                    }
                }
                self.status.volume = v;
            }
            Message::Changed(events::Event::Brightness(v)) => {
                let before = self.brightness_seen.replace(v);
                if before.is_some_and(|b| b != v) && self.switcher.is_none() {
                    return self.show_osd(toasts::OsdKind::Brightness, v, false);
                }
            }
            Message::Changed(e) => {
                let mut tasks = vec![Task::perform(status::read(), Message::Status)];
                match e {
                    events::Event::Audio => {
                        tasks.insert(0, Task::perform(status::volume(), Message::VolumeNow));
                        if self.volume_menu.is_some() {
                            tasks.push(Task::perform(audio::read(), Message::AudioRead));
                        }
                    }
                    events::Event::Power => {
                        if self.power_menu.is_some() || self.switcher.is_some() {
                            tasks.push(Task::perform(power::read(), Message::PowerRead));
                        }
                        // the per-source timeouts and power profile follow straight away too
                        tasks.push(self.update(Message::ConfigCheck));
                    }
                    events::Event::Network => {
                        let wifi_open = self.network_menu.is_some() || (self.switcher.is_some() && self.pane_open == Some(PaneSection::Wifi));
                        if wifi_open && self.net_busy.is_none() && self.net_password_for.is_none() {
                            tasks.push(Task::perform(network::details(false), Message::NetRead));
                        }
                    }
                    _ => {}
                }
                return Task::batch(tasks);
            }
            Message::WeatherRead(r) => {
                // keep the last good forecast through a failed update, and try again soon
                self.weather_failed = r.is_err();
                if r.is_ok() || !matches!(self.weather, Some(Ok(_))) {
                    self.weather = Some(r);
                }
                if !self.weather_failed {
                    let quiet = std::mem::take(&mut self.weather_quiet);
                    if let (Some(Ok(w)), true) = (&self.weather, self.weather_cfg.notify && !quiet) {
                        let (title, body) = w.summary(&self.weather_cfg);
                        return self.tern_toast(title, body, include_bytes!("../icons/weather.svg"));
                    }
                }
            }
            Message::ToggleBluetoothMenu => {
                if self.bluetooth_menu.is_some() {
                    return self.update(Message::CloseBluetoothMenu);
                }
                let close = self.close_menus();
                let (id, open) = Self::open_popup("tern-bluetooth");
                self.bluetooth_menu = Some(id);
                self.bt_busy = None;
                self.bt_error = None;
                let powered = self.bt_status.as_ref().is_some_and(|q| q.powered);
                self.bt_scanning = powered;
                let mut tasks = vec![close, open, Task::perform(bluetooth::read(), Message::BtRead)];
                if powered {
                    tasks.push(Task::perform(bluetooth::scan(), Message::BtScanned));
                }
                return Task::batch(tasks);
            }
            Message::CloseBluetoothMenu => {
                if let Some(id) = self.bluetooth_menu.take() {
                    return self.close_popup(id, Menu::Bluetooth);
                }
            }
            Message::Ipc(ipc::Command::BluetoothToggle) => return self.update(Message::ToggleBluetoothMenu),
            Message::Ipc(ipc::Command::BluetoothOpen) if self.bluetooth_menu.is_none() => return self.update(Message::ToggleBluetoothMenu),
            Message::Ipc(ipc::Command::BluetoothClose) => return self.update(Message::CloseBluetoothMenu),
            Message::BtRead(b) => {
                self.pane.bluetooth = b.available.then_some(b.powered);
                self.bt_status = b.quick();
                self.bt = b;
            }
            Message::BtSettings => {
                spawn(&["blueman-manager"]);
                let close = self.update(Message::SwitcherClose);
                return Task::batch([close, self.update(Message::CloseBluetoothMenu)]);
            }
            Message::BtScanned(b) => {
                self.bt_scanning = false;
                self.bt_status = b.quick();
                self.bt = b;
            }
            Message::BtScan => {
                self.bt_scanning = true;
                self.bt_error = None;
                return Task::perform(bluetooth::scan(), Message::BtScanned);
            }
            Message::BtCmd(cmd) => {
                let mac = match &cmd {
                    bluetooth::Cmd::Connect(m) | bluetooth::Cmd::Disconnect(m) | bluetooth::Cmd::Pair(m) | bluetooth::Cmd::Forget(m) => m.as_str(),
                    bluetooth::Cmd::Power(_) => "",
                };
                let name = self.bt.devices.iter().find(|d| d.mac == mac).map_or_else(String::new, |d| d.name.clone());
                self.bt_busy = Some(cmd.busy_text(&name));
                self.bt_error = None;
                if let bluetooth::Cmd::Power(on) = cmd {
                    self.bt.powered = on;
                    if let Some(q) = &mut self.bt_status {
                        q.powered = on;
                    }
                    self.pane.bluetooth = Some(on);
                }
                return Task::perform(bluetooth::run(cmd), Message::BtDone);
            }
            Message::BtDone(r) => {
                self.bt_busy = None;
                self.bt_error = r.err();
                let read = Task::perform(bluetooth::read(), Message::BtRead);
                // just turned on with the list open: look for devices too
                let bt_open = self.bluetooth_menu.is_some() || (self.switcher.is_some() && self.pane_open == Some(PaneSection::Bluetooth));
                if self.bt_error.is_none() && bt_open && self.bt.powered && self.bt.devices.iter().all(|d| d.paired) && !self.bt_scanning {
                    self.bt_scanning = true;
                    return Task::batch([read, Task::perform(bluetooth::scan(), Message::BtScanned)]);
                }
                return read;
            }
            Message::Ipc(ipc::Command::SettingsOpen) => return self.update(Message::OpenSettings),
            Message::Ipc(ipc::Command::PowerToggle) => return self.update(Message::TogglePower),
            Message::Ipc(ipc::Command::PowerOpen) if self.power_menu.is_none() => return self.update(Message::TogglePower),
            Message::Ipc(ipc::Command::PowerClose) => return self.update(Message::ClosePower),
            Message::Ipc(ipc::Command::VolumeToggle) => return self.update(Message::ToggleVolume),
            Message::Ipc(ipc::Command::VolumeOpen) if self.volume_menu.is_none() => return self.update(Message::ToggleVolume),
            Message::Ipc(ipc::Command::VolumeClose) => return self.update(Message::CloseVolume),
            Message::Ipc(ipc::Command::NetworkToggle) => return self.update(Message::ToggleNetwork),
            Message::Ipc(ipc::Command::NetworkOpen) if self.network_menu.is_none() => return self.update(Message::ToggleNetwork),
            Message::Ipc(ipc::Command::NetworkClose) => return self.update(Message::CloseNetwork),
            Message::Ipc(ipc::Command::CalendarToggle) => return self.update(Message::ToggleCalendar),
            Message::Ipc(ipc::Command::ClipboardToggle) => return self.update(Message::ToggleClipMenu),
            Message::Ipc(ipc::Command::NotificationsToggle) => return self.update(Message::ToggleNotesMenu),
            Message::Ipc(ipc::Command::ScreenshotToggle) => return self.update(Message::ToggleShotMenu),
            Message::Ipc(ipc::Command::Record(kind)) => return self.update(Message::Record(kind)),
            Message::Ipc(ipc::Command::RecordStop) => return self.update(Message::RecordStop),
            Message::Ipc(ipc::Command::CalendarOpen) if self.calendar_menu.is_none() => return self.update(Message::ToggleCalendar),
            Message::Ipc(ipc::Command::CalendarClose) => return self.update(Message::CloseCalendar),
            Message::Ipc(ipc::Command::SessionToggle) => return self.update(Message::ToggleSession),
            Message::Ipc(ipc::Command::SessionOpen) if self.session_menu.is_none() => return self.update(Message::ToggleSession),
            Message::Ipc(ipc::Command::SessionClose) => return self.update(Message::CloseSession),
            Message::TogglePin(id) => {
                let pins = &mut self.config.search_pins;
                match pins.iter().position(|p| *p == id) {
                    Some(i) => {
                        pins.remove(i);
                    }
                    None => pins.push(id),
                }
                self.config.save();
            }
            Message::PinPress(i) => {
                self.pin_drag = Some((i, false));
                self.pin_press_x = self.pin_x;
            }
            Message::PinMove(x) => {
                self.pin_x = x;
                if let Some((_, moved)) = &mut self.pin_drag {
                    *moved |= (x - self.pin_press_x).abs() > 6.0;
                }
            }
            Message::PinLeave => self.pin_drag = None,
            Message::PinRelease => {
                let Some((from, moved)) = self.pin_drag.take() else { return Task::none() };
                let mut shown = self.shown_pins();
                if from >= shown.len() {
                    return Task::none();
                }
                if !moved {
                    return self.update(Message::LaunchPin(shown[from].clone()));
                }
                let to = self.pin_slot(shown.len());
                let id = shown.remove(from);
                shown.insert(to, id);
                // pins of apps no longer installed stay, after the rest
                let rest: Vec<String> = self.config.search_pins.iter().filter(|p| !shown.contains(p)).cloned().collect();
                self.config.search_pins = shown.into_iter().chain(rest).collect();
                self.config.save();
            }
            Message::LaunchPin(id) => {
                if let Some(a) = self.apps.iter().find(|a| a.id == id).cloned() {
                    let close = self.update(Message::CloseSearch);
                    self.run(&Action::Launch { cmd: a.cmd, terminal: a.terminal });
                    return close;
                }
            }
            Message::SearchPower => {
                self.search_power = !self.search_power;
                self.session_confirm = None;
            }
            Message::SearchSettings => {
                let close = self.update(Message::CloseSearch);
                spawn(&["tern-settings"]);
                return close;
            }
            Message::SearchUpdates => {
                let close = self.update(Message::CloseSearch);
                spawn(&["tern-update"]);
                return close;
            }
            Message::OpenSettings => {
                let close = self.update(Message::CloseSearch);
                // tern-settings focuses its window instead if it is already open
                spawn(&["tern-settings", "unibar"]);
                return close;
            }
            Message::ConfigCheck => {
                // the overview's wallpaper: ready again before the overview next opens
                let lm = tern_common::wallpaper::Wallpaper::modified();
                let due = self.sw_bg_ready.as_ref().and_then(|r| r.due).is_some_and(|t| std::time::SystemTime::now() >= t);
                let mut wall = Task::none();
                if lm != self.wallpaper_modified || due || (self.sw_bg_ready.is_none() && !self.sw_bg_loading) {
                    self.wallpaper_modified = lm;
                    wall = Task::batch([self.refresh_switcher_bg(), Shell::read_walls()]);
                }
                let wm = tern_common::weather::Settings::modified();
                let mut weather = Task::none();
                if wm != self.weather_cfg_modified {
                    self.weather_cfg_modified = wm;
                    let notified = self.weather_cfg.notify;
                    self.weather_cfg = tern_common::weather::Settings::load();
                    // changing the units and so on isn't news; turning notifications on shows one
                    self.weather_quiet = notified || !self.weather_cfg.notify;
                    self.weather = None;
                    self.weather_at = None;
                    weather = self.weather_due();
                }
                let pm = tern_common::power::Power::modified();
                if pm != self.power_cfg_modified {
                    self.power_cfg_modified = pm;
                    let before = self.power_cfg.brightness(self.on_battery);
                    self.power_cfg = tern_common::power::Power::load();
                    self.apply_idle();
                    // set on the Power page for the source in use: show it now
                    if self.power_cfg.brightness(self.on_battery) != before {
                        self.apply_source_brightness();
                    }
                }
                let on_battery = tern_common::power::on_battery();
                let mut tasks = vec![];
                if on_battery != self.on_battery {
                    self.on_battery = on_battery;
                    self.saver_on = false;
                    self.apply_idle();
                    self.apply_source_brightness();
                    let p = if on_battery { &self.power_cfg.battery_profile } else { &self.power_cfg.ac_profile };
                    if !p.is_empty() {
                        tasks.push(Task::perform(power::set_profile(p.clone()), Message::ProfileSet));
                    }
                }
                // low battery: the power saver, once
                if self.on_battery && self.power_cfg.auto_power_saver && !self.saver_on {
                    if self.status.battery.is_some_and(|(raw, _)| raw <= self.power_cfg.low_threshold) {
                        self.saver_on = true;
                        tasks.push(Task::perform(power::set_profile("power-saver".into()), Message::ProfileSet));
                    }
                }
                tasks.push(weather);
                tasks.push(wall);
                tasks.push(self.update(Message::ConfigCheckBar));
                tasks.push(self.panel_bg_due(false));
                // on just the main monitor: start again on it when that changes (set, or plugged
                // in or out); and on all of them again when set back
                let now = BAR_TARGET.get().cloned().flatten();
                if self.config.bar_monitors == config::BarMonitors::Main || now.is_some() {
                    let want = bar_target(&self.config);
                    let known = self.config.bar_monitors != config::BarMonitors::Main || want.is_some();
                    if known && want != now && self.switcher.is_none() && self.overlay.is_none() {
                        restart_in_place();
                    }
                }
                return Task::batch(tasks);
            }
            Message::ConfigCheckBar => {
                let m = config_modified();
                if m == self.config_modified {
                    // the place for sunset may have changed, or wlsunset stopped
                    self.night.apply(&self.config);
                    self.eq.apply(&self.config);
                    self.apply_cast();
                    return Task::none();
                }
                self.config_modified = m;
                let before = (self.config.bar_height, self.config.bar_position);
                self.config = config::Config::load();
                theme::apply(&self.config);
                self.night.apply(&self.config);
                self.eq.apply(&self.config);
                self.apply_cast();
                let mut tasks = vec![self.sync_hot_corners(None)];
                if self.config.bar_position != before.1 {
                    let anchor = self.config.bar_anchor();
                    tasks.extend(self.bars.iter().map(|&id| Task::done(Message::AnchorChange { id, anchor })));
                }
                if self.config.bar_height != before.0 {
                    let h = self.config.bar_height;
                    tasks.extend(self.bars.iter().flat_map(|&id| {
                        [Task::done(Message::SizeChange { id, size: (0, h) }), Task::done(Message::ExclusiveZoneChange { id, zone_size: h as i32 })]
                    }));
                }
                return Task::batch(tasks);
            }
            Message::Noop => {}
            _ => {}
        }
        Task::none()
    }

    /// Save a change made from the side panel and put it in use now, not at the next check.
    fn save_look(&mut self) {
        self.config.save();
        self.config_modified = config_modified();
        theme::apply(&self.config);
        self.night.apply(&self.config);
    }

    /// Read who you are for the top of the search (cheap; the photo's handle is kept unless the
    /// picture changed, so it doesn't flicker).
    fn refresh_me(&mut self) {
        let Some(me) = tern_common::account::me() else { return };
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").map(|h| h.trim().to_string()).unwrap_or_default();
        let bytes = me.avatar().and_then(|p| std::fs::read(p).ok());
        let photo = match (bytes, self.me.take().and_then(|m| m.2)) {
            (Some(b), Some(old)) if old.0 == b => Some(old),
            (Some(b), _) => Some((b.clone(), image::Handle::from_bytes(b))),
            (None, _) => None,
        };
        self.me = Some((me.display().to_string(), format!("{}@{host}", me.name), photo));
    }

    /// Pinned apps that are installed, in order (the ones the search shows).
    fn shown_pins(&self) -> Vec<String> {
        self.config.search_pins.iter().filter(|id| self.apps.iter().any(|a| a.id == **id)).cloned().collect()
    }

    /// Where a dragged pin would land, from the pointer's place over the pins.
    fn pin_slot(&self, n: usize) -> usize {
        ((self.pin_x / PIN_SLOT).floor().max(0.0) as usize).min(n.saturating_sub(1))
    }

    /// The top of the search: you on the left, pinned apps in the middle, power and settings on
    /// the right.
    fn search_header(&self) -> Element<'_, Message> {
        const SIDE: f32 = 210.0;
        let (name, login, photo) = match &self.me {
            Some((n, l, p)) => (n.clone(), l.clone(), p.as_ref().map(|p| p.1.clone())),
            None => (std::env::var("USER").unwrap_or_default(), String::new(), None),
        };
        // no photo: Tern's logo stands in
        let avatar = image(photo.unwrap_or_else(|| TERN_LOGO.clone())).width(38).height(38).border_radius(19.0).content_fit(iced::ContentFit::Cover);
        let me = row![
            avatar,
            column![text(truncate(&name, 22)).color(theme::text()), text(truncate(&login, 26)).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim())].spacing(1),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(SIDE);

        // pinned apps; while one is dragged, the row shows where it would land
        let mut order: Vec<String> = self.shown_pins();
        let any = !order.is_empty();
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
            let icon: Element<'_, Message> = match &app.icon {
                Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(26).height(26).into(),
                Some(p) => image(p).width(26).height(26).into(),
                None => container(text(app.name.chars().next().unwrap_or('?').to_string()).color(theme::accent())).center(26).into(),
            };
            let lifted = dragging == Some(orig);
            let tile = container(icon).padding(6).style(move |_| container::Style {
                background: lifted.then(|| Color { a: 0.18, ..theme::accent() }.into()),
                border: Border { color: if lifted { theme::accent() } else { Color::TRANSPARENT }, width: 1.0, radius: 8.0.into() },
                ..Default::default()
            });
            let tile = mouse_area(tile)
                .on_press(Message::PinPress(orig))
                .on_right_press(Message::TogglePin(id.clone()))
                .interaction(if dragging.is_some() { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Pointer });
            let tip = container(text(format!("{}  ·  drag to move, right-click to unpin", app.name)).size(theme::SIZE - 1.0).color(theme::text())).padding([4, 8]).style(|_| container::Style {
                background: Some(theme::surface2().into()),
                border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
            pins = pins.push(tooltip(tile, tip, if dragging.is_some() { tooltip::Position::FollowCursor } else { tooltip::Position::Bottom }).gap(4));
        }
        // the pointer's place over the pins (for dragging), and letting go anywhere on them
        let pins = mouse_area(pins).on_move(|p| Message::PinMove(p.x)).on_release(Message::PinRelease).on_exit(Message::PinLeave);
        let middle: Element<'_, Message> = if any {
            scrollable(pins).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(0).scroller_width(0))).into()
        } else {
            text("Press + on a running app below to pin it here").size(theme::SIZE - 1.0).color(theme::dim()).into()
        };

        let icon_btn = |icon: &'static [u8], m: Message, on: bool| {
            button(svg(svg::Handle::from_memory(icon)).width(17).height(17).style(move |_, st| svg::Style {
                color: Some(if on || matches!(st, svg::Status::Hovered) { theme::accent() } else { theme::dim() }),
            }))
            .padding(8)
            .on_press(m)
            .style(move |_, st| button::Style {
                background: Some(
                    if on {
                        Color { a: 0.16, ..theme::accent() }
                    } else if matches!(st, button::Status::Hovered) {
                        theme::surface2()
                    } else {
                        theme::surface()
                    }
                    .into(),
                ),
                border: Border { color: if on { theme::accent() } else { theme::line() }, width: 1.0, radius: 8.0.into() },
                ..Default::default()
            })
        };
        let glyphs = icons::of(self.config.icons);
        let right = row![Space::new().width(Length::Fill), icon_btn(UPDATE_SVG, Message::SearchUpdates, false), icon_btn(GEAR_SVG, Message::SearchSettings, false), icon_btn(glyphs.power, Message::SearchPower, self.search_power)]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(SIDE);

        row![me, container(middle).center_x(Length::Fill), right].spacing(10).align_y(Alignment::Center).padding([4, 6]).into()
    }

    /// The battery's charge, the one figure every display shows: the kernel's (as the bar and
    /// the toasts read it), else UPower's rounded the same way.
    fn battery_percent(&self, b: &power::Battery) -> f32 {
        self.status.battery.map_or(b.percent.round(), |(p, _)| p as f32)
    }

    /// Set the screen to the brightness the Power page gives the power source in use (if any).
    fn apply_source_brightness(&mut self) {
        if let Some(b) = self.power_cfg.brightness(self.on_battery) {
            self.pane.brightness = Some(b);
            spawn(&["tern-shell", "brightness", &b.to_string()]);
        }
    }

    /// The side panel's now playing card: the cover, the track, where it's at and the controls
    /// under it.
    fn media_card(&self) -> Element<'_, Message> {
        let glyphs = icons::of(self.config.icons);
        let Some(m) = &self.pane.media else {
            return panel_card(
                row![
                    container(svg(svg::Handle::from_memory(glyphs.music)).width(20).height(20).style(|_, _| svg::Style { color: Some(theme::dim()) }))
                        .center_x(44)
                        .center_y(44)
                        .style(|_| container::Style { background: Some(theme::surface().into()), border: Border { radius: 10.0.into(), ..Default::default() }, ..Default::default() }),
                    column![text("Nothing playing").color(theme::text()), text("Music and videos show up here").size(theme::SIZE - 2.0).color(theme::dim())].spacing(2),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        };
        const ART: f32 = 76.0;
        let art: Element<'_, Message> = match &self.art {
            Some((url, h)) if *url == m.art_url => image(h.clone()).width(ART).height(ART).border_radius(12.0).content_fit(iced::ContentFit::Cover).into(),
            // no cover: the app playing it, else a note
            _ => container(match search::window_icon(&self.apps, m.app_id()) {
                Some(p) if p.extension().is_some_and(|e| e == "svg") => Element::from(svg(p).width(44).height(44)),
                Some(p) => image(p).width(44).height(44).into(),
                None => svg(svg::Handle::from_memory(glyphs.music)).width(30).height(30).style(|_, _| svg::Style { color: Some(theme::accent()) }).into(),
            })
                .center_x(ART)
                .center_y(ART)
                .style(|_| container::Style { background: Some(Color { a: 0.14, ..theme::accent() }.into()), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() })
                .into(),
        };
        let artist = if m.artist.is_empty() { "Unknown artist" } else { &m.artist };
        let info = column![
            text(truncate(&m.title, 60)).size(theme::SIZE + 2.0).font(iced::Font { weight: iced::font::Weight::Semibold, ..theme::font() }).color(theme::text()),
            text(truncate(&format!("{artist} · {}", m.source()), 60)).color(theme::soft()),
        ]
        .spacing(2);
        let mut body = column![info].spacing(8).width(Length::Fill);

        // progress: where the player said it was, moved on by the time since (while playing)
        let mut times = String::new();
        if let Some(len) = m.length_us {
            let at = m.position_us.unwrap_or(0) + if m.playing { self.media_at.map_or(0, |t| t.elapsed().as_micros() as u64) } else { 0 };
            let pos = self.media_seek.map_or(at.min(len), |s| (s as f64 * 1e6) as u64);
            body = body.push(slider(0.0..=(len as f64 / 1e6) as f32, (pos as f64 / 1e6) as f32, Message::MediaSeek).step(1.0_f32).on_release(Message::MediaSeekDone).style(|_, _| slider::Style {
                rail: slider::Rail { backgrounds: (theme::accent().into(), theme::line().into()), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
                handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 6.0 }, background: theme::accent().into(), border_width: 2.0, border_color: theme::card() },
            }));
            times = format!("{} / {}", pane::clock(pos), pane::clock(len));
        }

        // the times, then a big play/pause between smaller skip buttons
        let round = |icon: &'static str, size: f32, main: bool, cmd: &'static str| {
            button(
                container(svg(svg::Handle::from_memory(icon.as_bytes())).width(size * 0.45).height(size * 0.45).style(move |_, _| svg::Style {
                    color: Some(if main { theme::on_accent() } else { theme::text() }),
                }))
                .center_x(size)
                .center_y(size),
            )
            .padding(0)
            .on_press(Message::MediaCmd(cmd))
            .style(move |_, st| {
                let hover = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(
                        if main {
                            if hover { Color { a: 0.85, ..theme::accent() } } else { theme::accent() }
                        } else if hover {
                            theme::surface2()
                        } else {
                            Color::TRANSPARENT
                        }
                        .into(),
                    ),
                    border: Border { radius: (size / 2.0).into(), ..Default::default() },
                    ..Default::default()
                }
            })
        };
        body = body.push(
            row![
                text(times).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()).width(Length::Fill),
                round(MEDIA_PREV, 30.0, false, "previous"),
                round(if m.playing { MEDIA_PAUSE } else { MEDIA_PLAY }, 34.0, true, "play-pause"),
                round(MEDIA_NEXT, 30.0, false, "next"),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        let content: Element<'_, Message> = container(row![art, body].spacing(14).align_y(Alignment::Center)).padding(16).width(Length::Fill).into();
        // the spectrum, soft, under the card's content (sized by it)
        let mut layers = iced::widget::Stack::with_children([content]);
        if self.config.panel_spectrum && self.panel_bars.moving() {
            layers = layers.push_under(iced::widget::canvas(SoftSpectrum { bars: self.panel_bars.level.clone() }).width(Length::Fill).height(Length::Fill));
        }
        // top right: the fullscreen visualizer
        let open = button(svg(svg::Handle::from_memory(VIS_SVG)).width(15).height(15).style(|_, st| svg::Style {
            color: Some(if matches!(st, svg::Status::Hovered) { theme::text() } else { theme::dim() }),
        }))
        .padding(5)
        .on_press(Message::VisOpen)
        .style(|_, st| button::Style {
            background: matches!(st, button::Status::Hovered | button::Status::Pressed).then(|| theme::surface2().into()),
            border: Border { radius: 7.0.into(), ..Default::default() },
            ..Default::default()
        });
        let layers = layers.push(container(tooltip(open, container(text("Visualizer").size(theme::SIZE - 2.0)).padding([3, 8]).style(|_| container::Style { background: Some(theme::panel().into()), border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() }, ..Default::default() }), tooltip::Position::Left)).align_top(Length::Fill).align_right(Length::Fill).padding(6));
        let content: Element<'_, Message> = layers.into();
        container(content)
            .width(Length::Fill)
            .clip(true)
            .style(|_| container::Style { background: Some(theme::card().into()), border: Border { color: theme::card_line(), width: 1.0, radius: 14.0.into() }, ..Default::default() })
            .into()
    }

    /// Toasts and the volume level for what changed between two status reads.
    fn announce(&mut self, s: &status::Status) -> Vec<Task<Message>> {
        let g = icons::of(self.config.icons);
        let mut tasks = Vec::new();
        // (volume: its level shows from the sound event, see VolumeNow)
        // Wi-Fi
        let was = self.status.wifi.connected.as_ref().map(|c| c.0.clone());
        let now = s.wifi.connected.as_ref().map(|c| c.0.clone());
        if was != now && self.config.notify_wifi {
            match (&was, &now) {
                (_, Some(n)) => tasks.push(self.tern_toast("Wi-Fi", format!("Connected to {n}"), g.wifi[3])),
                (Some(o), None) => tasks.push(self.tern_toast("Wi-Fi", format!("Disconnected from {o}"), g.wifi_off)),
                _ => {}
            }
        }
        // power
        if let (Some((before, was_plugged)), Some((pct, plugged))) = (self.status.battery, s.battery) {
            if was_plugged != plugged && self.config.notify_power {
                let t = if plugged { self.tern_toast("Charging", format!("Battery at {pct}%"), g.battery_charging) } else { self.tern_toast("On battery", format!("{pct}% left"), g.battery(pct, false)) };
                tasks.push(t);
            } else if !plugged && pct <= self.power_cfg.low_threshold && before > self.power_cfg.low_threshold {
                let mut n = notify::Note::tern("Battery low", format!("{pct}% left: plug in soon"), g.battery_low);
                n.urgency = 2;
                tasks.push(self.push_note(n));
            }
        }
        tasks
    }

    /// Ask Open-Meteo for the weather when it's time to (and there is a place to ask about).
    fn weather_due(&mut self) -> Task<Message> {
        let c = &self.weather_cfg;
        if !c.enabled || c.place.is_none() {
            return Task::none();
        }
        let every = Duration::from_secs(c.refresh_min.max(5) as u64 * 60);
        // after a failure (often just woken, before the network is back), try again sooner
        let every = if self.weather_failed { every.min(Duration::from_secs(60)) } else { every };
        // a clock set back counts as due
        if self.weather_at.is_some_and(|t| t.elapsed().is_ok_and(|e| e < every)) {
            return Task::none();
        }
        self.weather_at = Some(std::time::SystemTime::now());
        let c = c.clone();
        Task::perform(async move { tokio::task::spawn_blocking(move || tern_common::weather::fetch(&c)).await.unwrap_or_else(|e| Err(e.to_string())) }, Message::WeatherRead)
    }

    /// The week, each day as a short column: day, weather (drawn moving), high over low, and
    /// the chance of rain. For the side panel.
    fn forecast_week(&self) -> Element<'_, Message> {
        let Some(Ok(w)) = &self.weather else { return Space::new().into() };
        let mut r = row![].spacing(4);
        for (i, d) in w.days.iter().take(7).enumerate() {
            let temps = column![
                text(format!("{:.0}°", d.max)).font(theme::mono()).color(theme::text()),
                text(format!("{:.0}°", d.min)).font(theme::mono()).color(theme::dim()),
            ]
            .align_x(Alignment::Center);
            r = r.push(forecast_cell(day_name(i, &d.date), d.code, true, i, temps.into(), d.precip_chance));
        }
        r.width(Length::Fill).into()
    }

    /// The next twelve hours, in two rows of six: hour, weather (drawn moving), temperature and
    /// the chance of rain. In the place's own time.
    fn forecast_hours(&self) -> Element<'_, Message> {
        let Some(Ok(w)) = &self.weather else { return Space::new().into() };
        let now = (chrono::Utc::now().naive_utc() + chrono::Duration::seconds(w.utc_offset as i64)).format("%Y-%m-%dT%H:%M").to_string();
        let hours: Vec<_> = w.hours_from(&now).take(12).collect();
        if hours.is_empty() {
            return text("No hourly forecast yet").size(theme::SIZE - 1.0).color(theme::dim()).into();
        }
        let mut rows = column![].spacing(12);
        for (j, six) in hours.chunks(6).enumerate() {
            let mut r = row![].spacing(4);
            for (i, h) in six.iter().enumerate() {
                let name = if h.time.get(..13) == now.get(..13) {
                    "Now".to_string()
                } else {
                    let f = if self.config.clock_24h { "%H:%M" } else { "%-I %p" };
                    chrono::NaiveDateTime::parse_from_str(&h.time, "%Y-%m-%dT%H:%M").map(|t| t.format(f).to_string()).unwrap_or_default()
                };
                let temp = text(format!("{:.0}°", h.temperature)).font(theme::mono()).color(theme::text());
                r = r.push(forecast_cell(name, h.code, h.is_day, j * 6 + i, temp.into(), h.precip_chance));
            }
            // a short last row keeps to the same columns
            for _ in six.len()..6 {
                r = r.push(Space::new().width(Length::FillPortion(1)));
            }
            rows = rows.push(r.width(Length::Fill));
        }
        rows.into()
    }

    /// The next `n` days for the calendar menu, each as a short column: day, symbol, high and low.
    fn forecast_row(&self, n: usize) -> Element<'_, Message> {
        let Some(Ok(w)) = &self.weather else { return Space::new().into() };
        let small = theme::SIZE - 2.0;
        let mut r = row![].spacing(6);
        for (i, d) in w.days.iter().take(n).enumerate() {
            let mut col = column![
                text(day_name(i, &d.date)).size(small).color(theme::dim()),
                text(tern_common::weather::symbol(d.code, true)).size(18).color(theme::accent()),
                text(format!("{:.0}° {:.0}°", d.max, d.min)).font(theme::mono()).size(small).color(theme::text()),
            ]
            .spacing(3)
            .align_x(Alignment::Center);
            if let Some(p) = d.precip_chance.filter(|p| *p >= 20) {
                col = col.push(text(format!("☂ {p}%")).size(small - 1.0).color(theme::dim()));
            }
            r = r.push(container(col).width(Length::FillPortion(1)).center_x(Length::Fill));
        }
        r.width(Length::Fill).into()
    }

    /// Lock now (the lock screen starts unless it is up), and time turning the displays off after it.
    fn lock_now(&self) {
        spawn(&["sh", "-c", locker::LOCK]);
        self.time_after_lock();
    }

    /// Time turning the displays off after the lock screen starts.
    fn time_after_lock(&self) {
        if let Some(h) = &self.idle {
            h.rearm(idle::Kind::AfterLock, self.power_cfg.idle(self.on_battery).monitors_off_after_lock);
        }
    }

    /// Set the idle timers for the power source in use.
    fn apply_idle(&self) {
        let Some(h) = &self.idle else { return };
        let i = self.power_cfg.idle(self.on_battery);
        h.set(vec![(idle::Kind::Lock, i.lock), (idle::Kind::MonitorsOff, i.monitors_off), (idle::Kind::Suspend, i.suspend)]);
    }

    /// The window list changed with the overview open: add windows that opened (first, and
    /// selected), drop ones that closed, and keep titles current.
    fn sync_switcher(&mut self) {
        self.sw_closing.retain(|id| self.windows.iter().any(|w| w.id == *id));
        let selected = self.sw_list.get(self.sw_sel).map(|w| w.id);
        let before: Vec<u32> = self.sw_list.iter().map(|w| w.id).collect();
        // closed elsewhere
        self.sw_list.retain(|w| self.windows.iter().any(|n| n.id == w.id));
        // titles and app ids change as apps start up
        for w in self.sw_list.iter_mut() {
            if let Some(n) = self.windows.iter().find(|n| n.id == w.id) {
                w.title = n.title.clone();
                w.app_id = n.app_id.clone();
            }
        }
        let new: Vec<Window> =
            self.windows.iter().filter(|n| !before.contains(&n.id) && !self.sw_closing.contains(&n.id) && !self.config.switcher_hidden_apps.contains(&n.app_id)).cloned().collect();
        let opened = !new.is_empty();
        for w in new.into_iter().rev() {
            self.sw_list.insert(0, w);
        }
        self.sw_sel = if opened {
            0
        } else {
            selected.and_then(|id| self.sw_list.iter().position(|w| w.id == id)).unwrap_or(self.sw_sel.min(self.sw_list.len().saturating_sub(1)))
        };
        if self.sw_from.is_some_and(|id| !self.sw_list.iter().any(|w| w.id == id)) {
            self.sw_from = None;
        }
        if let Some(c) = &self.capture {
            c.watch(self.sw_wants());
        }
    }

    /// The overview's windows, for their pictures: live, or one for apps with still previews.
    fn sw_wants(&self) -> Vec<capture::Want> {
        self.sw_list.iter().map(|w| capture::Want { id: w.id, app_id: w.app_id.clone(), title: w.title.clone(), still: self.sw_still.contains(&w.app_id) }).collect()
    }

    /// Super+Tab (or Super+Shift+Tab) pressed: open, or step and note that this hold cycled.
    fn switcher_press(&mut self, d: i32) -> Task<Message> {
        if self.switcher.is_some() {
            self.sw_cycled = true;
            // (Super may have been let go and pressed again without the overview seeing it)
            self.sw_super_down = true;
            self.sw_hold_start.get_or_insert_with(Instant::now);
            return self.switcher_open_or_step(d);
        }
        let style = self.config.switcher_style;
        let t = self.switcher_open_or_step(d);
        if style != config::SwitcherStyle::Grid && self.switcher.is_some() {
            self.sw_style = style;
            self.sw_car_pos = self.sw_sel as f32;
            // nothing zooms from the windows' places: start as soon as the surface is up
            self.sw_placed = true;
        }
        t
    }

    /// Super+Tab: open the grid on the previous window, or move the selection if it is open.
    fn switcher_open_or_step(&mut self, d: i32) -> Task<Message> {
        // pressed again while it zooms out: finish that, and open afresh
        let mut leave = Task::none();
        if self.sw_leaving.is_some() {
            leave = self.sw_finish_close();
        }
        if self.switcher.is_some() {
            return self.update(Message::SwitcherStep(d));
        }
        if self.overlay.is_some() {
            let _ = self.update(Message::CloseSearch);
        }
        self.sw_sticky = false;
        self.sw_style = config::SwitcherStyle::Grid;
        self.sw_car_at = None;
        self.sw_super_down = true;
        self.sw_hold_start = Some(Instant::now());
        self.sw_cycled = false;
        self.sw_super_tap = self.config.overview_on_super && config::super_tap_bound();
        self.sw_closing.clear();
        self.sw_reflow = None;
        self.sw_fading.clear();
        self.sw_list = self.windows.iter().filter(|w| !self.config.switcher_hidden_apps.contains(&w.app_id)).cloned().collect();
        self.sw_from = self.windows.iter().find(|w| w.activated).map(|w| w.id);
        let n = self.sw_list.len();
        self.sw_sel = match n {
            0 | 1 => 0,
            _ if d < 0 => n - 1,
            _ => 1,
        };
        self.pointer_from = None;
        self.hover_armed = false;
        let (id, open) = Message::layershell_open(NewLayerShellSettings {
            size: Some((0, 0)),
            layer: Layer::Overlay,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            exclusive_zone: Some(0),
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            output_option: OutputOption::Active,
            events_transparent: false,
            namespace: Some("tern-switcher".into()),
        });
        self.switcher = Some(id);
        self.sw_main_output = None;
        self.sw_place.clear();
        self.sw_opened = false;
        self.sw_placed = false;
        self.sw_anim_at = None;
        self.sw_leaving = None;
        self.sw_leave_activate = None;
        self.sw_picked = None;
        self.sw_open_at = self.sw_anim_on().then(Instant::now);
        self.sw_spaces.clear();
        self.sw_ws_hover = None;
        self.sw_ws_slide.clear();
        self.sw_drag = None;
        self.sw_still = capture::still_apps();
        let placed = Task::perform(niri::snapshot(), Message::SwitcherPlaced);
        let bg = if self.config.switcher_wallpaper {
            match &self.sw_bg_ready {
                Some(r) => {
                    self.sw_bg = r.bg.clone();
                    // a slideshow that has moved on since: catch up (rare, as it's also
                    // worked out again when it changes)
                    if r.due.is_some_and(|t| std::time::SystemTime::now() >= t) { self.refresh_switcher_bg() } else { Task::none() }
                }
                // not worked out yet (just after start): an opaque panel until it is, so the
                // windows don't flash through
                None => {
                    self.sw_bg = Some(SwitcherBg::Colour(Color { a: 1.0, ..theme::panel() }));
                    self.refresh_switcher_bg()
                }
            }
        } else {
            self.sw_bg = None;
            Task::none()
        };
        if let Some(c) = &self.capture {
            c.watch(self.sw_wants());
        }
        self.pane_open = None;
        self.pane_open_at = None;
        self.pane_closing = None;
        self.bt_busy = None;
        self.bt_error = None;
        self.net_password_for = None;
        self.net_password.clear();
        Task::batch([leave, open, placed, bg, Task::perform(pane::read(), Message::Pane), Task::perform(status::read(), Message::Status), Task::perform(bluetooth::read(), Message::BtRead), Task::perform(power::read(), Message::PowerRead)])
    }

    /// Opened in one of the 3D styles rather than the grid.
    fn sw_flow(&self) -> bool {
        self.sw_style != config::SwitcherStyle::Grid
    }

    /// How far the ring or deck has to turn to the selected window: round the ring the
    /// shorter way.
    fn sw_car_diff(&self) -> f32 {
        let diff = self.sw_sel as f32 - self.sw_car_pos;
        let n = self.sw_list.len().max(1) as f32;
        if self.sw_style == config::SwitcherStyle::Carousel { (diff + n / 2.0).rem_euclid(n) - n / 2.0 } else { diff }
    }

    /// The ring or deck is still turning to the selected window.
    fn sw_car_moving(&self) -> bool {
        self.sw_flow() && self.sw_car_diff().abs() > 0.001
    }

    /// The selected card's colour, and the others', from the Overview settings.
    fn sw_select_colour(&self) -> Color {
        overview_colour(self.config.switcher_select_colour, &self.config.switcher_select_custom)
    }

    fn sw_card_colour(&self) -> Color {
        overview_colour(self.config.switcher_card_colour, &self.config.switcher_card_custom)
    }

    /// Cast to the device the Sound page picked, or stop; when casting stopped by itself, the
    /// setting goes off so it isn't started again.
    fn apply_cast(&mut self) {
        if self.cast.apply(&self.config) {
            self.config.cast_device.clear();
            self.config.save();
            self.config_modified = config_modified();
        }
    }

    /// Listen to what's playing while the side panel shows it playing in the Now playing card,
    /// with its spectrum turned on; stop otherwise.
    fn sync_panel_vis(&mut self) {
        let shown = self.config.panel_spectrum && self.config.cards().iter().any(|c| c.card == config::PanelCard::NowPlaying && c.show);
        let playing = self.pane.media.as_ref().is_some_and(|m| m.playing);
        if self.switcher.is_some() && self.sw_leaving.is_none() && shown && playing {
            self.panel_vis.start("@DEFAULT_MONITOR@", "Tern overview spectrum");
        } else {
            self.panel_vis.end();
        }
    }

    fn sw_anim_on(&self) -> bool {
        self.config.switcher_anim_ms > 0
    }

    fn sw_anim_len(&self) -> Duration {
        Duration::from_millis(self.config.switcher_anim_ms.max(1) as u64)
    }

    /// The overview is opening or closing (or waiting to open), so frames are needed.
    /// Slide a UniBar menu back into the bar, its window going once it has.
    fn close_popup(&mut self, id: window::Id, menu: Menu) -> Task<Message> {
        let from = self.popup_shown(id);
        self.popup_opened.remove(&id);
        if from < 0.01 {
            return Task::done(Message::RemoveWindow(id));
        }
        let tray = (menu == Menu::Tray).then(|| self.tray_menu_data.clone()).flatten();
        self.popup_closing.push(ClosingMenu { id, menu, at: Instant::now(), from, tray });
        Task::perform(tokio::time::sleep(reveal::SLIDE), move |_| Message::PopupGone(id))
    }

    /// How much of the menu in window `id` shows: sliding out once its window has opened,
    /// sliding back in when it's closing.
    fn popup_shown(&self, id: window::Id) -> f32 {
        let slide = |t: Instant| reveal::ease_out(t.elapsed().as_secs_f32() / reveal::SLIDE.as_secs_f32());
        if let Some(c) = self.popup_closing.iter().find(|c| c.id == id) {
            return c.from * (1.0 - slide(c.at));
        }
        self.popup_opened.get(&id).map_or(0.0, |t| slide(*t))
    }

    /// A UniBar menu sliding out or in.
    fn popup_sliding(&self) -> bool {
        !self.popup_closing.is_empty() || self.popup_opened.values().any(|t| t.elapsed() < reveal::SLIDE)
    }

    /// A closing menu, drawn as it was while it slides in.
    fn view_menu<'a>(&'a self, c: &'a ClosingMenu) -> Element<'a, Message> {
        match c.menu {
            Menu::Power => self.view_power(),
            Menu::Volume => self.view_volume(),
            Menu::Network => self.view_network(),
            Menu::Bluetooth => self.view_bluetooth(),
            Menu::Calendar => self.view_calendar(),
            Menu::Session => self.view_session(),
            Menu::Tray => self.view_tray_entries(c.tray.as_ref()),
            Menu::Clip => self.view_clip_menu(),
            Menu::Notes => self.view_notes_menu(),
            Menu::Shot => self.view_shot_menu(),
            Menu::Drives => self.view_drives_menu(),
            Menu::KdeConnect => self.view_kc_menu(),
        }
    }

    /// Whether the Settings card has item `i` now: chosen, and for KDE Connect, working.
    fn pane_shows(&self, i: config::PanelSetting) -> bool {
        self.config.shows(i) && (i != config::PanelSetting::KdeConnect || self.kc.working())
    }

    /// Which row of the Settings card's tiles `s` is in (two to a row, of those showing), if
    /// it shows.
    fn pane_row(&self, s: PaneSection) -> Option<u8> {
        let shown = config::PanelSetting::ALL.into_iter().filter(|i| i.is_tile() && self.pane_shows(*i));
        shown.into_iter().position(|i| i == s.item()).map(|p| (p / 2) as u8)
    }

    /// A tile's options sliding open or shut.
    fn pane_sliding(&self) -> bool {
        self.pane_open_at.is_some() || self.pane_closing.is_some()
    }

    /// How much of the open tile's options shows (1 once they've slid open).
    fn pane_open_shown(&self) -> f32 {
        self.pane_open_at.map_or(1.0, |(t, from)| from + (1.0 - from) * ease_out(pane_slide(t)))
    }

    /// How much of the closing tile's options still shows.
    fn pane_closing_shown(&self) -> f32 {
        self.pane_closing.map_or(0.0, |(_, t, from)| from * (1.0 - ease_out(pane_slide(t))))
    }

    /// The options to show under row `r` of tiles, and how much of them: the open tile's (sliding
    /// open), else a tile's sliding shut.
    fn pane_under(&self, r: u8) -> Option<(PaneSection, f32)> {
        if let Some(s) = self.pane_open.filter(|s| self.pane_row(*s) == Some(r)) {
            return Some((s, self.pane_open_shown()));
        }
        let (s, _, _) = self.pane_closing.filter(|(s, t, _)| self.pane_row(*s) == Some(r) && t.elapsed() < PANE_SLIDE)?;
        Some((s, self.pane_closing_shown()))
    }

    fn sw_animating(&self) -> bool {
        self.switcher.is_some()
            && (self.sw_anim_at.is_some()
                || self.sw_leaving.is_some()
                || (self.sw_opened && self.sw_open_at.is_some())
                || self.sw_sliding()
                || self.sw_reflow.is_some()
                || !self.sw_fading.is_empty()
                || self.sw_car_moving())
    }

    /// The cards' shape: the windows' own when there are pictures of them, else a typical one.
    fn sw_aspect(&self) -> f32 {
        let shapes: Vec<f32> = self.sw_list.iter().filter_map(|w| self.thumbs.get(&w.id)).map(|t| t.width as f32 / t.height.max(1) as f32).collect();
        if shapes.is_empty() { 16.0 / 10.0 } else { (shapes.iter().sum::<f32>() / shapes.len() as f32).clamp(1.0, 2.4) }
    }

    /// Where each card is drawn just now, by window: in its place, or part way into it.
    fn sw_card_rects_now(&self) -> Option<HashMap<u32, iced::Rectangle>> {
        let size = self.sw_grid_size.get()?;
        let rects = switcher_rects(self.sw_list.len(), size, self.sw_aspect())?;
        Some(self.sw_list.iter().zip(rects).map(|(w, to)| (w.id, self.sw_reflow_rect(w.id, to).unwrap_or(to))).collect())
    }

    /// Where a card sliding into `to` is now, while the cards move after a close.
    fn sw_reflow_rect(&self, id: u32, to: iced::Rectangle) -> Option<iced::Rectangle> {
        let (at, from) = self.sw_reflow.as_ref()?;
        let f = from.get(&id)?;
        let e = ease_out(at.elapsed().as_secs_f32() / SW_REFLOW.as_secs_f32());
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        Some(iced::Rectangle { x: lerp(f.x, to.x), y: lerp(f.y, to.y), width: lerp(f.width, to.width), height: lerp(f.height, to.height) })
    }

    /// Where a workspace preview is going: out under the pointer, and all of them during a drag.
    fn sw_slide_target(&self, ws: u64) -> f32 {
        if self.sw_drag.is_some_and(|d| d.moved) || self.sw_ws_hover == Some(ws) { 1.0 } else { 0.0 }
    }

    fn sw_sliding(&self) -> bool {
        self.sw_slots().iter().any(|s| (self.sw_ws_slide.get(&s.key()).copied().unwrap_or(0.0) - self.sw_slide_target(s.key())).abs() > 0.001)
    }

    /// Start opening once the surface is up and the windows' places are known.
    fn sw_start_anim(&mut self) {
        if self.sw_opened && self.sw_placed && self.sw_anim_at.is_none() && self.sw_open_at.is_some() && self.sw_leaving.is_none() {
            self.sw_anim_at = Some(Instant::now());
        }
    }

    /// How open the overview is, eased: 0 shows the windows where they are on the screen, 1
    /// the grid.
    fn sw_progress(&self) -> f32 {
        let len = self.sw_anim_len().as_secs_f32();
        if let Some(t) = self.sw_leaving {
            // ease in and out on the way back
            let t = 1.0 - (t.elapsed().as_secs_f32() / len).min(1.0);
            return if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
        }
        match self.sw_anim_at {
            Some(t) => {
                let t = (t.elapsed().as_secs_f32() / len).min(1.0);
                1.0 - (1.0 - t).powi(3)
            }
            // waiting to start
            None if self.sw_open_at.is_some() => 0.0,
            None => 1.0,
        }
    }

    /// A hot corner on each monitor (set so), made again when the corner or the monitors change.
    /// On the top layer, which niri puts under fullscreen windows: no overview from a corner in
    /// the middle of a game or a video.
    fn sync_hot_corners(&mut self, screens: Option<Vec<String>>) -> Task<Message> {
        let corner = self.config.hot_corner;
        let names = match corner {
            config::HotCorner::Off => vec![],
            _ => match screens {
                Some(s) if !s.is_empty() => s,
                _ => self.hot_corner_made.1.clone(),
            },
        };
        if (corner, names.clone()) == self.hot_corner_made && self.hot_corners.len() == names.len() {
            return Task::none();
        }
        self.hot_corner_made = (corner, names.clone());
        let mut tasks: Vec<Task<Message>> = std::mem::take(&mut self.hot_corners).into_iter().map(|id| Task::done(Message::RemoveWindow(id))).collect();
        let anchor = match corner {
            config::HotCorner::Off => return Task::batch(tasks),
            config::HotCorner::TopLeft => Anchor::Top | Anchor::Left,
            config::HotCorner::TopRight => Anchor::Top | Anchor::Right,
            config::HotCorner::BottomLeft => Anchor::Bottom | Anchor::Left,
            config::HotCorner::BottomRight => Anchor::Bottom | Anchor::Right,
        };
        for name in names {
            let (id, open) = Message::layershell_open(NewLayerShellSettings {
                size: Some((1, 1)),
                layer: Layer::Top,
                anchor,
                // -1: the very corner, over UniBar's space rather than beside it
                exclusive_zone: Some(-1),
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::OutputName(name),
                events_transparent: false,
                namespace: Some("tern-hot-corner".into()),
            });
            self.hot_corners.push(id);
            tasks.push(open);
        }
        Task::batch(tasks)
    }

    /// Take the overview away (after it has zoomed out), bringing the picked window forward.
    fn sw_finish_close(&mut self) -> Task<Message> {
        if let (Some(w), Some(t)) = (self.sw_leave_activate.take(), &self.toplevels) {
            t.activate(w);
        }
        self.sw_leaving = None;
        self.sw_anim_at = None;
        self.sw_open_at = None;
        self.sw_opened = false;
        self.notes_group = None;
        if let Some(c) = &self.capture {
            c.stop();
        }
        self.sw_closed_at = Some(Instant::now());
        // the side panel is going: stop listening
        self.panel_vis.end();
        let extra = std::mem::take(&mut self.sw_extra).into_iter().map(|(id, _)| Task::done(Message::RemoveWindow(id)));
        let main = self.switcher.take().map(|id| Task::done(Message::RemoveWindow(id)));
        Task::batch(main.into_iter().chain(extra))
    }

    /// An overview on each monitor: once niri has said which monitors there are and which one
    /// it opened on, one on each of the others (pointer only: the keys stay with the first).
    fn sw_open_extra(&mut self) -> Task<Message> {
        if !self.sw_per_monitor() || !self.sw_extra.is_empty() || self.sw_leaving.is_some() {
            return Task::none();
        }
        let Some(main) = self.sw_main_output.clone() else { return Task::none() };
        let names: Vec<String> = self.sw_screens.iter().map(|s| s.name.clone()).filter(|n| *n != main).collect();
        let mut tasks = Vec::new();
        for name in names {
            let (id, open) = Message::layershell_open(NewLayerShellSettings {
                size: Some((0, 0)),
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(0),
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::OutputName(name.clone()),
                events_transparent: false,
                namespace: Some("tern-switcher".into()),
            });
            self.sw_extra.push((id, name));
            tasks.push(open);
        }
        Task::batch(tasks)
    }

    /// Set to show just the monitor you're using: once niri has said where the windows are,
    /// drop the ones on other monitors (keeping the one selected, if it stays).
    fn sw_keep_active_only(&mut self) {
        if self.config.overview_monitors != config::OverviewMonitors::Active || self.sw_screens.len() < 2 || self.sw_main_output.is_none() {
            return;
        }
        let sel = self.sw_list.get(self.sw_sel).map(|w| w.id);
        let main = self.sw_main_output.clone();
        let keep: Vec<bool> = self.sw_list.iter().map(|w| self.sw_output_of(w).is_none_or(|o| Some(o) == main.as_deref())).collect();
        let mut keep = keep.into_iter();
        self.sw_list.retain(|_| keep.next().unwrap_or(true));
        let n = self.sw_list.len();
        self.sw_sel = match sel.and_then(|id| self.sw_list.iter().position(|w| w.id == id)) {
            Some(i) => i,
            // the one before this (the first is the window you're in)
            None => usize::from(n > 1),
        };
    }

    /// The workspaces the first overview shows: just its monitor's unless it shows everything.
    fn sw_main_workspaces(&self) -> Option<String> {
        if self.config.overview_monitors == config::OverviewMonitors::All || self.sw_screens.len() < 2 { None } else { self.sw_main_output.clone() }
    }

    /// Each monitor shows its own windows (set, and more than one monitor).
    fn sw_per_monitor(&self) -> bool {
        self.config.overview_monitors == config::OverviewMonitors::Each && self.sw_screens.len() > 1 && !self.sw_flow()
    }

    /// The output a window is on, as niri last said.
    fn sw_output_of(&self, w: &Window) -> Option<&str> {
        let ws = self.sw_place.get(&w.id)?.workspace?;
        self.sw_spaces.iter().find(|s| s.id == ws).map(|s| s.output.as_str())
    }

    /// The overview surface that shows a window: its own monitor's with an overview on each
    /// monitor, else (and for windows niri hasn't placed) the first one, as `None`.
    fn sw_surface_of(&self, w: &Window) -> Option<&str> {
        let o = self.sw_output_of(w)?;
        self.sw_extra.iter().any(|(_, e)| e == o).then_some(o)
    }

    /// The windows (as places in the list) shown on the surface for `on` (`None`: the first).
    fn sw_shown(&self, on: Option<&str>) -> Vec<usize> {
        (0..self.sw_list.len()).filter(|&i| self.sw_surface_of(&self.sw_list[i]) == on).collect()
    }

    /// Work out the overview's wallpaper again, in the background, keeping the decoded picture
    /// if it hasn't changed.
    /// List the wallpaper's folder for the side panel's Wallpaper card.
    fn read_walls() -> Task<Message> {
        Task::perform(async { tokio::task::spawn_blocking(wall_strip::list).await.unwrap_or_default() }, Message::WallsRead)
    }

    /// Make the thumbnails the Wallpaper card's strip shows next (cached once made).
    fn wall_thumbs(&mut self) -> Task<Message> {
        Task::batch(self.walls.wanted().into_iter().map(|p| {
            Task::perform(
                async move {
                    let src = p.clone();
                    let t = tokio::task::spawn_blocking(move || tern_common::wallpaper::thumbnail(&src)).await.ok().flatten();
                    (p, t)
                },
                |(p, t)| Message::WallThumb(p, t),
            )
        }))
    }

    /// Make the side panel's picture again when what it's made from has changed (or `again`).
    fn panel_bg_due(&mut self, again: bool) -> Task<Message> {
        let Some(want) = panel_bg::Key::of(&self.config, self.panel_width()) else {
            self.panel_bg = None;
            return Task::none();
        };
        if self.panel_bg_loading || (!again && self.panel_bg.as_ref().is_some_and(|b| b.key == want)) {
            return Task::none();
        }
        self.panel_bg_loading = true;
        let failed = panel_bg::Ready { key: want.clone(), pictures: None };
        Task::perform(async move { tokio::task::spawn_blocking(move || panel_bg::make(want)).await.unwrap_or(failed) }, Message::PanelBg)
    }

    fn refresh_switcher_bg(&mut self) -> Task<Message> {
        if self.sw_bg_loading || !self.config.switcher_wallpaper {
            return Task::none();
        }
        self.sw_bg_loading = true;
        let prev = self.sw_bg_ready.as_ref().and_then(|r| match (&r.key, &r.bg) {
            (Some(k), Some(bg @ SwitcherBg::Image { .. })) => Some((k.clone(), bg.clone())),
            _ => None,
        });
        Task::perform(async move { tokio::task::spawn_blocking(move || switcher_bg(prev)).await.unwrap_or(BgReady { bg: None, key: None, due: None }) }, Message::SwitcherBg)
    }

    fn run(&self, action: &Action) {
        match action {
            Action::Launch { cmd, terminal } => {
                if *terminal {
                    let term = std::env::var("TERMINAL").unwrap_or_else(|_| "alacritty".into());
                    spawn(&[term.as_str(), "-e", "sh", "-c", cmd]);
                } else {
                    spawn(&["sh", "-c", cmd]);
                }
            }
            Action::Focus(id) => {
                if let Some(t) = &self.toplevels {
                    t.activate(*id);
                }
            }
            Action::Open(p) => spawn(&["xdg-open", &p.to_string_lossy()]),
            Action::Spawn(argv) => spawn(&argv.iter().map(String::as_str).collect::<Vec<_>>()),
            Action::Copy(t) => {
                if let Some(c) = &self.clipboard {
                    c.set(&clipboard::Content::Text(t.clone()));
                }
            }
        }
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        self.drawing.set(Some(id));
        if let Some(v) = self.toast_view(id) {
            v
        } else if Some(id) == self.overlay || self.search_extra.contains(&id) {
            self.view_search()
        } else if Some(id) == self.switcher {
            self.view_switcher(None)
        } else if Some(id) == self.vis_win {
            self.view_visualizer()
        } else if self.hot_corners.contains(&id) {
            // invisible; the pointer arriving is all it's for
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_enter(Message::HotCorner).into()
        } else if let Some((_, o)) = self.sw_extra.iter().find(|(e, _)| *e == id) {
            self.view_switcher(Some(o.clone()))
        } else if Some(id) == self.power_menu {
            self.view_power()
        } else if Some(id) == self.volume_menu {
            self.view_volume()
        } else if Some(id) == self.network_menu {
            self.view_network()
        } else if Some(id) == self.bluetooth_menu {
            self.view_bluetooth()
        } else if Some(id) == self.calendar_menu {
            self.view_calendar()
        } else if Some(id) == self.session_menu {
            self.view_session()
        } else if Some(id) == self.tray_menu {
            self.view_tray_menu()
        } else if Some(id) == self.clip_menu {
            self.view_clip_menu()
        } else if Some(id) == self.notes_menu {
            self.view_notes_menu()
        } else if Some(id) == self.shot_menu {
            self.view_shot_menu()
        } else if Some(id) == self.drives_menu {
            self.view_drives_menu()
        } else if Some(id) == self.kc_menu {
            self.view_kc_menu()
        } else if let Some(c) = self.popup_closing.iter().find(|c| c.id == id) {
            self.view_menu(c)
        } else if Some(id) == self.pk_window {
            self.view_polkit()
        } else if Some(id) == self.access_window {
            self.view_access()
        } else {
            self.view_bar()
        }
    }

    fn view_bar(&self) -> Element<'_, Message> {
        use config::BarItem;
        let ts = theme::bar_text();
        let is = theme::bar_icon();
        let dim = |s: String| text(s).font(theme::mono()).size(ts).color(theme::dim());
        let icon = |bytes: &'static [u8], color: Color| -> Element<'static, Message> {
            svg(svg::Handle::from_memory(bytes)).width(is).height(is).style(move |_, _| svg::Style { color: Some(color) }).into()
        };
        // every status item: an icon, then (if its text is on) a dimmed value, ICON_GAP apart
        let status = |glyph: Element<'static, Message>, label: Option<Text<'static>>, on: Message| -> Element<'static, Message> {
            let mut r = row![glyph].spacing(ICON_GAP).align_y(Alignment::Center);
            if let Some(l) = label {
                r = r.push(l);
            }
            mouse_area(r).on_press(on).interaction(iced::mouse::Interaction::Pointer).into()
        };
        let glyphs = icons::of(self.config.icons);
        let items = self.config.items();
        let fit = self.config.bar_width == config::BarWidth::Fit;

        let mut bar = row![].spacing(ITEM_GAP).align_y(Alignment::Center).height(Length::Fill);
        for it in &items {
            let element: Option<Element<'_, Message>> = match it.item {
                BarItem::Workspaces if it.show && !self.workspaces.is_empty() => {
                    let mut dots = row![].spacing(6).align_y(Alignment::Center);
                    for ws in bar_workspaces(&self.workspaces) {
                        let (w, color) = if ws.active { (18.0, theme::accent()) } else if ws.urgent { (8.0, theme::ACCENT2) } else { (8.0, theme::line()) };
                        dots = dots.push(
                            mouse_area(container(Space::new()).width(w).height(8).style(move |_| container::Style {
                                background: Some(color.into()),
                                border: Border { radius: 4.0.into(), ..Default::default() },
                                ..Default::default()
                            }))
                            .on_press(Message::FocusWorkspace(ws.key)),
                        );
                    }
                    Some(dots.into())
                }
                BarItem::Search => {
                    let hint: Element<'_, Message> = if it.show {
                        let mut r = row![text("⌕").color(theme::accent()).size(ts + 2.0)].spacing(ICON_GAP).align_y(Alignment::Center);
                        if it.text {
                            r = r.push(text("Search apps, windows, files").size(ts).color(theme::dim()));
                        }
                        // an accent outline, so it reads as a search field
                        let field = container(r).padding([1.0, if it.text { 10.0 } else { 6.0 }]).style(|_| container::Style {
                            border: Border { color: theme::accent(), width: 1.0, radius: 6.0.into() },
                            ..Default::default()
                        });
                        mouse_area(field).on_press(Message::OpenSearch(String::new())).interaction(iced::mouse::Interaction::Text).into()
                    } else {
                        Space::new().into()
                    };
                    // in a full-width bar the search fills the middle: items before it sit left, after it right
                    Some(if fit { hint } else { container(hint).width(Length::Fill).into() })
                }
                BarItem::Network if it.show => {
                    let w = &self.status.wifi;
                    let connected = w.connected.as_ref();
                    let label = if w.wired && connected.is_none() {
                        Some("LAN".to_string())
                    } else if it.text {
                        Some(match connected {
                            Some((ssid, _)) => truncate(ssid, 18),
                            None if w.enabled => "Disconnected".into(),
                            None => "Off".into(),
                        })
                    } else {
                        None
                    };
                    let glyph = icon(glyphs.wifi(connected.map(|c| c.1), w.enabled), if connected.is_some() { theme::accent() } else { theme::dim() });
                    Some(status(glyph, label.map(dim), Message::ToggleNetwork))
                }
                BarItem::Bluetooth if it.show => self.bt_status.as_ref().map(|q| {
                    let connected = q.connected.as_ref();
                    let glyph = icon(glyphs.bluetooth(q.powered, connected.is_some()), if connected.is_some() { theme::accent() } else { theme::dim() });
                    let label = it.text.then(|| match connected {
                        Some(name) => truncate(name, 18),
                        None if q.powered => "On".into(),
                        None => "Off".into(),
                    });
                    status(glyph, label.map(dim), Message::ToggleBluetoothMenu)
                }),
                // only once it's set up; the battery of the device that's connected
                BarItem::KdeConnect if it.show && self.kc.working() => {
                    let d = self.kc.connected();
                    let glyph = icon(glyphs.phone, if d.is_some() { theme::accent() } else { theme::dim() });
                    let label = d.and_then(|d| d.battery).filter(|_| it.text).map(|(p, _)| dim(format!("{p}%")));
                    Some(status(glyph, label, Message::ToggleKcMenu))
                }
                BarItem::Weather if it.show && self.weather_cfg.enabled => match &self.weather {
                    Some(Ok(w)) => {
                        let glyph: Element<'static, Message> = text(tern_common::weather::symbol(w.code, w.is_day)).size(ts + 2.0).color(theme::accent()).into();
                        Some(status(glyph, it.text.then(|| dim(format!("{:.0}°", w.temperature))), Message::ToggleCalendar))
                    }
                    _ => None,
                },
                BarItem::Volume if it.show => self.status.volume.map(|(v, muted)| {
                    let glyph = icon(glyphs.volume(v, muted), if muted { theme::dim() } else { theme::accent() });
                    status(glyph, (it.text && !muted).then(|| dim(v.to_string())), Message::ToggleVolume)
                }),
                BarItem::Battery if it.show => self.status.battery.map(|(b, plugged)| {
                    let low = !plugged && b < self.power_cfg.low_threshold;
                    let color = if low { theme::error() } else { theme::dim() };
                    let glyph = icon(glyphs.battery(b, plugged), if low { theme::error() } else { theme::accent() });
                    status(glyph, it.text.then(|| text(format!("{b}%")).font(theme::mono()).size(ts).color(color)), Message::TogglePower)
                }),
                BarItem::Power if it.show => Some(status(icon(glyphs.power, theme::accent()), None, Message::ToggleSession)),
                BarItem::Tray if it.show => self.tray_icons(is),
                BarItem::Screenshot if it.show || self.recording.is_some() => Some(match &self.recording {
                    // recording: a red dot and the time, click to stop
                    Some(r) => status(recording_dot(), Some(text(record::elapsed(r.started)).font(theme::mono()).size(ts).color(theme::error())), Message::RecordStop),
                    None => status(icon(glyphs.camera, theme::accent()), None, Message::ToggleShotMenu),
                }),
                BarItem::Clipboard if it.show => Some(status(icon(glyphs.clipboard, theme::accent()), None, Message::ToggleClipMenu)),
                // a bell (in the accent with some waiting), or a moon with do not disturb on; how many
                BarItem::Notifications if it.show => {
                    let n = self.notes.len();
                    let glyph = if self.config.notify_dnd { icon(MOON.as_bytes(), theme::dim()) } else { icon(glyphs.bell, if n > 0 { theme::accent() } else { theme::dim() }) };
                    Some(status(glyph, (it.text && n > 0).then(|| dim(n.to_string())), Message::ToggleNotesMenu))
                }
                BarItem::Keyboard if it.show => Some(status(icon(glyphs.keyboard, theme::accent()), None, Message::ToggleKeyboard)),
                // only while a drive is plugged in
                BarItem::Drives if it.show && !self.drives.is_empty() => {
                    let drives = self.drives.iter().map(|v| &v.drive).collect::<std::collections::HashSet<_>>().len();
                    let label = it.text.then(|| if drives == 1 { truncate(&self.drives[0].name, 18) } else { format!("{drives} drives") });
                    Some(status(icon(glyphs.drive, theme::accent()), label.map(dim), Message::ToggleDrivesMenu))
                }
                BarItem::Clock if it.show => {
                    let now = chrono::Local::now().format(self.config.clock_format()).to_string();
                    Some(status(icon(glyphs.calendar, theme::accent()), it.text.then(|| dim(now)), Message::ToggleCalendar))
                }
                _ => None,
            };
            if let Some(e) = element {
                bar = bar.push(e);
            }
        }

        let top = self.config.bar_position == config::BarPosition::Top;
        if fit {
            // a centred panel, as wide as its content, with the corners away from the edge rounded
            let r = 10.0;
            let radius = if top { iced::border::Radius::default().bottom(r) } else { iced::border::Radius::default().top(r) };
            let panel = container(bar.padding([0.0, BAR_PAD])).height(Length::Fill).style(move |_| container::Style {
                background: Some(theme::bar_bg().into()),
                border: Border { color: theme::line(), width: 1.0, radius },
                ..Default::default()
            });
            return container(sensor(panel).on_show(|s| Message::FitPanelWidth(s.width)).on_resize(|s| Message::FitPanelWidth(s.width)))
                .center_x(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let line = container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line()));
        let body = container(bar.padding([0.0, BAR_PAD])).width(Length::Fill).height(Length::Fill).style(|_| container::background(theme::bar_bg()));
        if top { column![body, line].into() } else { column![line, body].into() }
    }

    /// Where the search hint starts in a full-width bar, from the left edge, matching `view_bar`'s
    /// layout. `None` when that can't be worked out (other items before it), to grow from the middle.
    fn search_hint_x(&self) -> Option<f32> {
        use config::BarItem;
        let mut x = BAR_PAD;
        for it in self.config.items() {
            match it.item {
                BarItem::Search => return Some(x),
                BarItem::Workspaces if it.show && !self.workspaces.is_empty() => {
                    let shown = bar_workspaces(&self.workspaces);
                    let n = shown.len() as f32;
                    x += shown.iter().map(|ws| if ws.active { 18.0 } else { 8.0 }).sum::<f32>() + 6.0 * (n - 1.0) + ITEM_GAP;
                }
                BarItem::Workspaces => {}
                _ if !it.show => {}
                _ => return None,
            }
        }
        None
    }

    /// Close whichever bar menu is open.
    fn close_menus(&mut self) -> Task<Message> {
        Task::batch([
            self.update(Message::ClosePower),
            self.update(Message::CloseVolume),
            self.update(Message::CloseNetwork),
            self.update(Message::CloseBluetoothMenu),
            self.update(Message::CloseCalendar),
            self.update(Message::CloseSession),
            self.update(Message::CloseTrayMenu),
            self.update(Message::CloseClipMenu),
            self.update(Message::CloseNotesMenu),
            self.update(Message::CloseShotMenu),
            self.update(Message::CloseDrivesMenu),
            self.update(Message::CloseKcMenu),
        ])
    }

    /// Open a full-screen, transparent layer for a menu.
    fn open_popup(namespace: &str) -> (window::Id, Task<Message>) {
        Message::layershell_open(NewLayerShellSettings {
            size: Some((0, 0)),
            layer: Layer::Overlay,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            exclusive_zone: Some(-1),
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            output_option: OutputOption::Active,
            events_transparent: false,
            namespace: Some(namespace.into()),
        })
    }

    /// Where the search opens: the monitor for its keys (`None`: the one in use), and the
    /// others it shows on too.
    fn search_outputs(&self) -> (Option<String>, Vec<String>) {
        match self.config.search_monitors {
            config::SearchMonitors::Active => (None, Vec::new()),
            config::SearchMonitors::Main => (config::main_monitor(&self.config.main_monitor, &niri::screens_now()), Vec::new()),
            config::SearchMonitors::All => {
                // without knowing which is in use, just that one
                let Some(now) = niri::focused_output_now() else { return (None, Vec::new()) };
                let others = screen_names().into_iter().filter(|n| *n != now).collect();
                (Some(now), others)
            }
        }
    }

    fn search_anim_len(&self) -> Duration {
        Duration::from_millis(self.config.search_anim_ms.max(1) as u64)
    }

    fn view_search(&self) -> Element<'_, Message> {
        let scrim = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::background(theme::scrim())))
            .on_press(Message::CloseSearch);
        if self.config.search_position == config::SearchPosition::Middle {
            return stack![scrim, self.search_middle()].into();
        }
        let card = self.search_card();
        self.search_at_bar(scrim, card)
    }

    /// The search's results: its header, then the results in their groups (or the power tiles).
    fn search_card(&self) -> Element<'_, Message> {
        let first = if self.search_power { "POWER" } else { self.results.first().map(|r| r.group.label()).unwrap_or("NOTHING HERE YET") };
        let mut list = column![
            self.search_header(),
            container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line())),
            container(text(first).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim())).padding(iced::Padding { top: 8.0, bottom: 2.0, left: 10.0, right: 0.0 }),
        ]
        .spacing(2);
        let mut last_group = self.results.first().map(|r| r.group);
        if self.search_power {
            list = list.push(self.search_power_tiles());
        }
        for (i, item) in self.results.iter().enumerate().filter(|_| !self.search_power) {
            if last_group != Some(item.group) {
                last_group = Some(item.group);
                list = list.push(
                    container(text(item.group.label()).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()))
                        .padding(iced::Padding { top: if i == 0 { 2.0 } else { 10.0 }, bottom: 4.0, left: 10.0, right: 0.0 }),
                );
            }
            let pinned = item.app_id.as_ref().is_some_and(|id| self.config.search_pins.contains(id));
            list = list.push(result_row(i, item, i == self.selected, pinned));
        }
        mouse_area(
            container(list)
                .padding(8)
                .width(Length::Fill)
                .max_width(720.0)
                .style(|_| container::Style {
                    background: Some(theme::panel().into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 10.0.into() },
                    ..Default::default()
                }),
        )
        .on_press(Message::Noop)
        .into()
    }

    /// The search field's glyph (⌕, or the run prefix when the query starts with it) and input.
    fn search_input(&self, size: f32) -> Element<'_, Message> {
        let prefix = self.config.run_prefix();
        let placeholder = format!("Search apps, windows, files, actions and settings.   {prefix} runs a command");
        let glyph = if self.query.trim_start().starts_with(prefix) { prefix.to_string() } else { "⌕".to_string() };
        let input = text_input(&placeholder, &self.query)
            .id(INPUT_ID)
            .on_input(Message::Query)
            .on_submit(Message::Submit)
            .font(theme::font())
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
        row![text(glyph).color(theme::accent()).size(size + 1.0), input].spacing(10).align_y(Alignment::Center).into()
    }

    /// The search in the middle of the screen: an accent-bordered field with the results under
    /// it. The field stays put as the results change (it sits where the tallest list would be
    /// centred); on opening it widens out a little, easing out.
    fn search_middle(&self) -> Element<'_, Message> {
        const W: f32 = 720.0;
        const FIELD_H: f32 = 48.0;
        const GAP: f32 = 8.0;
        let t = self.search_anim.map_or(1.0, |at| (at.elapsed().as_secs_f32() / self.search_anim_len().as_secs_f32()).min(1.0));
        let ease = 1.0 - (1.0 - t).powi(3);
        responsive(move |size| {
            let list_h = (size.height * 0.5).clamp(240.0, 560.0).min((size.height - FIELD_H - GAP - 16.0).max(0.0));
            let top = ((size.height - (FIELD_H + GAP + list_h)) / 2.0).max(8.0);
            let w = W.min(size.width - 16.0).max(0.0);
            let field = mouse_area(
                container(self.search_input(theme::bar_text() + 3.0))
                    .padding([0, 16])
                    .center_y(Length::Fixed(FIELD_H))
                    .width(w * (0.85 + 0.15 * ease))
                    .style(|_| container::Style {
                        background: Some(theme::panel().into()),
                        border: Border { color: theme::accent(), width: 1.5, radius: 12.0.into() },
                        shadow: iced::Shadow { color: Color { a: 0.4, ..Color::BLACK }, offset: iced::Vector::new(0.0, 8.0), blur_radius: 24.0 },
                        ..Default::default()
                    }),
            )
            .on_press(Message::Noop);
            let list = container(self.search_card()).width(w).max_height(list_h).clip(true);
            column![Space::new().height(top), field, list].spacing(0).width(Length::Fill).align_x(Alignment::Center).into()
        })
        .into()
    }

    /// The search over the bar, with the results under (or over) it on the left.
    fn search_at_bar<'a>(&'a self, scrim: iced::widget::MouseArea<'a, Message>, card: Element<'a, Message>) -> Element<'a, Message> {
        // A rounded, accent-bordered box over the bar. On opening it grows out of the bar's
        // search hint to the full width, easing out.
        let t = self.search_anim.map_or(1.0, |at| (at.elapsed().as_secs_f32() / self.search_anim_len().as_secs_f32()).min(1.0));
        let ease = 1.0 - (1.0 - t).powi(3);
        let bar_h = theme::bar_height() as f32;
        let box_h = (bar_h - 8.0).max(20.0);
        let fit = self.config.bar_width == config::BarWidth::Fit;
        let top = self.config.bar_position == config::BarPosition::Top;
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
            let field_box = container(self.search_input(theme::bar_text() + 1.0))
                .padding([0, if boxed { 12 } else { 14 }])
                .center_y(Length::Fixed(h))
                .width(w)
                .style(move |_| container::Style {
                    background: Some(theme::panel().into()),
                    border: if boxed {
                        Border { color: theme::accent(), width: 1.5, radius: (box_h / 2.0).min(10.0).into() }
                    } else {
                        Border::default()
                    },
                    ..Default::default()
                });
            if !boxed {
                let line = container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::accent()));
                return if top { column![field_box, line].into() } else { column![line, field_box].into() };
            }
            row![Space::new().width(x.max(0.0)), field_box].height(Length::Fill).align_y(Alignment::Center).into()
        });
        let field = mouse_area(
            container(strip)
                .width(Length::Fill)
                .height(Length::Fixed(bar_h))
                .style(|_| container::background(theme::panel())),
        )
        .on_press(Message::Noop);

        let content = if top {
            column![field, container(card).padding(iced::Padding { left: 14.0, bottom: 0.0, top: 8.0, right: 0.0 }), Space::new().height(Length::Fill)]
        } else {
            column![Space::new().height(Length::Fill), container(card).padding(iced::Padding { left: 14.0, bottom: 8.0, top: 0.0, right: 0.0 }), field]
        };
        stack![scrim, content].into()
    }
}

impl Shell {
    /// The overview: on the monitor it opened on (`on` is `None`), or with an overview on each
    /// monitor, on another (just its windows and workspaces, without the side panel).
    fn view_switcher(&self, on: Option<String>) -> Element<'_, Message> {
        let main = on.is_none();
        let shown = self.sw_shown(on.as_deref());
        // the workspaces: every monitor's, or with one on each, this one's
        let output = if main { self.sw_main_workspaces() } else { on.clone() };
        // waiting to zoom out of the windows: show nothing yet, so the first frame is them
        if self.sw_open_at.is_some() && self.sw_anim_at.is_none() && self.sw_leaving.is_none() {
            return Space::new().width(Length::Fill).height(Length::Fill).into();
        }
        // how open it is: the background fades in as the windows zoom into the grid
        let p = self.sw_progress();
        let fade = |c: Color| Color { a: c.a * p, ..c };
        // over the wallpaper only a light dim is needed to read the cards
        let dim = fade(if self.sw_bg.is_some() { Color { a: 0.3, ..theme::scrim() } } else { theme::scrim() });
        let scrim = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(dim)))
            .on_press(Message::SwitcherClose);
        let scrim: Element<'_, Message> = match &self.sw_bg {
            None => scrim.into(),
            Some(SwitcherBg::Image { screens, colour, dim }) => {
                let (screens, colour, dim) = (screens.clone(), *colour, *dim);
                let top = self.config.bar_position == config::BarPosition::Top;
                // a screen it wasn't laid out for (just plugged in): the colour, until it is
                let pic = responsive(move |area| wall_tiles::under_bar(&screens, area, theme::bar_height() as f32, top, p).unwrap_or_else(|| Space::new().into()));
                let fill = |c: Color| container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(c));
                stack![fill(fade(colour)), pic, fill(Color { a: dim * p, ..Color::BLACK }), scrim].into()
            }
            Some(SwitcherBg::Colour(c)) => {
                let c = fade(*c);
                stack![container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(c)), scrim].into()
            }
            Some(SwitcherBg::Gradient(g)) => {
                let g = match *g {
                    iced::Gradient::Linear(mut l) => {
                        for s in l.stops.iter_mut().flatten() {
                            s.color = fade(s.color);
                        }
                        iced::Gradient::Linear(l)
                    }
                };
                stack![container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::background(g)), scrim].into()
            }
        };

        // Left: the windows, as big as the space allows; the side panel has the rest
        let key = on.clone().unwrap_or_default();
        let ids = shown.clone();
        let grid = if self.sw_flow() {
            responsive(move |size| self.flow_view(size, p, &key))
        } else {
            responsive(move |size| self.switcher_grid(size, &ids, &key, main))
        };
        let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        let windows = match shown.len() {
            0 => "No Open Windows".to_string(),
            n => plural(n, "Window", "Windows"),
        };
        // the workspaces numbered down the left edge (not the + for a new one)
        let spaces = self.sw_groups(output.as_deref()).iter().flat_map(|(_, sl)| sl).filter(|s| !matches!(s, Slot::Plus(..))).count();
        let label = |t: String, c: Color| text(t).font(theme::mono()).size(theme::SIZE - 1.0).color(fade(c));
        let mut counts = row![].spacing(10).align_y(Alignment::Center);
        if spaces > 0 {
            counts = counts.push(label(plural(spaces, "Workspace", "Workspaces"), theme::panel())).push(label("|".into(), Color { a: 0.55, ..theme::panel() }));
        }
        counts = counts.push(label(windows, theme::panel()));
        // an accent pill with dark text, so it reads on any wallpaper
        let pill_bg = fade(Color { a: 0.92, ..theme::accent() });
        let pill_line = fade(Color { a: 0.4, ..theme::panel() });
        let heading = container(counts)
            .padding([SW_PILL_Y, 12.0])
            .style(move |_| container::Style {
                background: Some(pill_bg.into()),
                border: Border { color: pill_line, width: 1.0, radius: 999.0.into() },
                ..Default::default()
            });
        let left = container(column![heading, grid].spacing(SW_HEAD_GAP))
            // room on the left for the half of each workspace preview that shows
            .padding(iced::Padding { top: SW_TOP, left: if self.sw_spaces.is_empty() { 40.0 } else { WS_W / 2.0 + 28.0 }, right: if main { 28.0 } else { 40.0 }, bottom: 24.0 })
            .width(if main { Length::FillPortion(100 - self.panel_width()) } else { Length::Fill })
            .height(Length::Fill);

        // the side panel slides in from the right (just on the first monitor)
        let body: Element<'_, Message> = if main {
            let panel = iced::widget::float(self.pane_view()).translate(move |b, _| iced::Vector::new(b.width * (1.0 - p), 0.0));
            row![left, panel].into()
        } else {
            left.into()
        };
        let key = on.clone().unwrap_or_default();
        let strip = responsive(move |size| self.ws_strip(size, p, output.as_deref(), &key));
        // the dragged card follows the pointer on the monitor it came from
        let ghost = match self.sw_drag {
            Some(d) if shown.contains(&d.idx) => self.drag_ghost(),
            _ => Space::new().into(),
        };
        mouse_area(stack![scrim, body, strip, ghost]).on_move(Message::SwPointer).on_release(Message::SwRelease).into()
    }

    /// The workspace previews down the left edge, in order: niri's workspaces (at least two,
    /// with niri's spare or a blank standing in), then a "+" to add one.
    /// Each monitor (left to right) with its workspaces and its "+": just the first workspace
    /// until you add or fill another; niri's spare hides behind the + unless you're on it.
    /// Without niri's list of monitors, one group of every workspace.
    /// `only`: just that output's.
    fn sw_groups(&self, only: Option<&str>) -> Vec<(Option<niri::Screen>, Vec<Slot>)> {
        if self.sw_spaces.is_empty() {
            return Vec::new();
        }
        let screens: Vec<Option<niri::Screen>> = if self.sw_screens.is_empty() {
            vec![None]
        } else {
            self.sw_screens.iter().filter(|s| only.is_none_or(|o| s.name == o)).cloned().map(Some).collect()
        };
        screens
            .into_iter()
            .filter_map(|screen| {
                let spaces: Vec<niri::Workspace> = match &screen {
                    Some(sc) => niri::on(&self.sw_spaces, &sc.name),
                    None => self.sw_spaces.clone(),
                };
                let output = screen.as_ref().map(|sc| sc.name.clone()).or_else(|| spaces.first().map(|w| w.output.clone()))?;
                let spare = niri::spare(&spaces).filter(|w| !w.active).map(|w| w.id);
                let mut out: Vec<Slot> = spaces.iter().filter(|w| Some(w.id) != spare).cloned().map(Slot::Ws).collect();
                if out.is_empty() {
                    out.push(match niri::spare(&spaces) {
                        Some(w) => Slot::Ws(w.clone()),
                        None => Slot::Blank(0, output.clone()),
                    });
                }
                out.push(Slot::Plus(out.len(), output));
                Some((screen, out))
            })
            .collect()
    }

    /// Every monitor's slots, one after another.
    fn sw_slots(&self) -> Vec<Slot> {
        self.sw_groups(None).into_iter().flat_map(|(_, slots)| slots).collect()
    }

    /// The workspaces down the left edge, half hidden; one slides out under the pointer, and all
    /// do while a window is dragged, to drop it on one.
    fn ws_strip(&self, size: iced::Size, p: f32, only: Option<&str>, key: &str) -> Element<'_, Message> {
        let groups = self.sw_groups(only);
        if groups.is_empty() {
            return Space::new().into();
        }
        // several monitors: each group under its monitor's name, a gap between
        let named = self.sw_screens.len() > 1;
        const GAP: f32 = 12.0;
        let shape = |screen: &Option<niri::Screen>| -> (f32, f32) {
            screen.as_ref().map(|s| s.size).filter(|(w, h)| *w > 0.0 && *h > 0.0).or(self.sw_output.filter(|(w, h)| *w > 0.0 && *h > 0.0)).unwrap_or((size.width, size.height))
        };
        // the screen's shape (the "+" shorter), all smaller if they wouldn't fit top to bottom
        let mut w = WS_W;
        // level with the tops of the window pictures in the grid (laid out just before this)
        let top = self.sw_grid_top.borrow().get(key).copied().unwrap_or(0.0).max(SW_TOP);
        let room = size.height - top - 24.0;
        let fixed: f32 = groups.iter().map(|(_, sl)| (sl.len() - 1) as f32 * GAP + if named { GROUP_LABEL } else { 0.0 }).sum::<f32>() + GROUP_GAP * (groups.len() - 1) as f32;
        let scaled: f32 = groups
            .iter()
            .map(|(sc, sl)| {
                let (ow, oh) = shape(sc);
                ((sl.len() - 1) as f32 + PLUS_H) * w * oh / ow
            })
            .sum();
        if fixed + scaled > room && room > fixed {
            w *= ((room - fixed) / scaled).max(0.3);
        }
        let dragging = self.sw_drag.is_some_and(|d| d.moved);
        let mut layers = iced::widget::Stack::new().width(Length::Fill).height(Length::Fill);
        let mut y = top;
        for (gi, (screen, slots)) in groups.iter().enumerate() {
            if gi > 0 {
                y += GROUP_GAP;
            }
            let (ow, oh) = shape(screen);
            let h = w * oh / ow;
            if named {
                let sc = screen.clone().unwrap_or_default();
                // the monitor's name at the group's top left, sliding in with the overview
                let label = row![
                    text(sc.label).size(theme::SIZE - 1.0).color(Color { a: p, ..theme::text() }),
                    text(sc.name).font(theme::mono()).size(theme::SIZE - 3.0).color(Color { a: p, ..theme::dim() }),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                let label = container(label).padding([2, 8]).style(move |_| container::Style {
                    background: Some(Color { a: 0.85 * p, ..theme::panel() }.into()),
                    border: Border { color: Color { a: p, ..theme::line() }, width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                });
                layers = layers.push(iced::widget::pin(label).x(12.0 - 40.0 * (1.0 - p)).y(y - 2.0));
                y += GROUP_LABEL;
            }
            for slot in slots {
                let key = slot.key();
                let s = self.sw_ws_slide.get(&key).copied().unwrap_or(0.0);
                let s = s * s * (3.0 - 2.0 * s);
                // half hidden past the edge; slid out, a little in from it; and in from off the
                // screen as the overview opens
                let x = -w / 2.0 + (w / 2.0 + 16.0) * s - (w / 2.0 + 20.0) * (1.0 - p);
                let drop = dragging && self.sw_ws_hover == Some(key);
                let sh = if matches!(slot, Slot::Plus(..)) { h * PLUS_H } else { h };
                // its hover area reaches back past the screen's edge whether it's in or out, so a
                // pointer pressed against the edge doesn't slide it out from under itself and back
                let lead = w / 2.0 + 20.0;
                layers = layers.push(iced::widget::pin(self.ws_preview(slot, w, sh, lead, drop, p, (ow, oh))).x(x - lead).y(y));
                y += sh + GAP;
            }
            y -= GAP;
        }
        layers.into()
    }

    /// One workspace in miniature: its columns of windows as niri lays them out, scaled to fit;
    /// or the "+" for a new one.
    #[allow(clippy::too_many_arguments)]
    fn ws_preview(&self, slot: &Slot, w: f32, h: f32, lead: f32, drop: bool, p: f32, screen: (f32, f32)) -> Element<'_, Message> {
        let key = slot.key();
        let ws = match slot {
            Slot::Ws(ws) => Some(ws),
            _ => None,
        };
        let ws_id = ws.map(|w| w.id);
        let active = ws.is_some_and(|w| w.active);
        let plus = matches!(slot, Slot::Plus(..));
        let tiles: Element<'_, Message> = if plus {
            // in the half that shows while it's tucked away
            row![
                Space::new().width(Length::FillPortion(1)),
                container(text("+").size((h * 0.55).clamp(16.0, 30.0)).color(if drop { theme::accent() } else { theme::dim() })).center_x(Length::FillPortion(1)).center_y(Length::Fill),
            ]
            .into()
        } else {
            self.ws_tiles(ws_id, w, h, screen)
        };
        // its number (or name) where it shows while half hidden: the top right; and a − to take
        // away an extra empty one
        let mut corner = row![].spacing(4).align_y(Alignment::Center);
        if let Slot::Ws(ws) = slot {
            if self.sw_slot_removable(slot) {
                let minus = button(text("−").size(theme::SIZE).color(theme::text()).center().width(Length::Fill))
                    .width(20)
                    .padding(0)
                    .on_press(Message::SwWsRemove(ws.id))
                    .style(|_, st| button::Style {
                        background: Some(if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::error() } else { Color { a: 0.85, ..theme::panel() } }.into()),
                        border: Border { color: theme::line(), width: 1.0, radius: 5.0.into() },
                        ..Default::default()
                    });
                corner = corner.push(minus);
            }
        }
        if !plus {
            let label = match slot {
                Slot::Ws(ws) => ws.label(),
                Slot::Blank(i, _) | Slot::Plus(i, _) => (i + 1).to_string(),
            };
            corner = corner.push(container(text(label).font(theme::mono()).size(theme::SIZE - 2.0).color(if active { theme::on_accent() } else { theme::text() })).padding([1, 6]).style(move |_| container::Style {
                background: Some(if active { theme::accent() } else { Color { a: 0.85, ..theme::panel() } }.into()),
                border: Border { radius: 5.0.into(), ..Default::default() },
                ..Default::default()
            }));
        }
        let card = container(stack![tiles, container(corner).align_top(Length::Fill).align_right(Length::Fill).padding(5)])
            .width(w)
            .height(h)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(if drop { Color { a: 0.22, ..theme::accent() } } else if plus { Color { a: 0.55 * p, ..theme::surface() } } else { Color { a: 0.92 * p, ..theme::surface() } }.into()),
                border: Border {
                    color: if drop || active { theme::accent() } else { theme::line() },
                    width: if drop { 2.0 } else { 1.0 },
                    radius: 8.0.into(),
                },
                shadow: iced::Shadow { color: Color { a: if plus { 0.0 } else { 0.35 * p }, ..Color::BLACK }, offset: iced::Vector::new(0.0, 2.0), blur_radius: 10.0 },
                ..Default::default()
            });
        mouse_area(row![Space::new().width(lead).height(h), card])
            .interaction(iced::mouse::Interaction::Pointer)
            .on_enter(Message::SwWsEnter(key))
            .on_exit(Message::SwWsExit(key))
            .on_press(Message::SwWsClick(key))
            .into()
    }

    /// A workspace's windows in miniature, by column as niri lays them out.
    fn ws_tiles(&self, ws_id: Option<u64>, w: f32, h: f32, screen: (f32, f32)) -> Element<'_, Message> {
        let (ow, oh) = screen;
        // its windows by column, top to bottom (untiled ones after)
        let mut wins: Vec<(u32, &niri::Placed)> = self.sw_list.iter().filter_map(|t| self.sw_place.get(&t.id).filter(|pl| ws_id.is_some() && pl.workspace == ws_id).map(|pl| (t.id, pl))).collect();
        wins.sort_by_key(|(_, pl)| pl.cell.unwrap_or((usize::MAX, 0)));
        let mut cols: Vec<Vec<(u32, &niri::Placed)>> = Vec::new();
        let mut last = None;
        for (id, pl) in wins {
            let c = pl.cell.map(|c| c.0);
            if c.is_none() || c != last {
                cols.push(Vec::new());
            }
            last = c;
            cols.last_mut().unwrap().push((id, pl));
        }
        const PAD: f32 = 6.0;
        const COL_GAP: f32 = 16.0;
        let (iw, ih) = (w - 2.0 * PAD, h - 2.0 * PAD);
        let col_w = |c: &Vec<(u32, &niri::Placed)>| c.iter().map(|(_, pl)| pl.tile.0).fold(0.0, f32::max);
        let strip_w: f32 = cols.iter().map(col_w).sum::<f32>() + COL_GAP * cols.len().saturating_sub(1) as f32;
        let k = (ih / oh).min(if strip_w > 0.0 { iw / strip_w } else { f32::MAX }).min(iw / ow);
        let mut tiles = iced::widget::Stack::new().width(Length::Fill).height(Length::Fill);
        let mut x = PAD + (iw - strip_w * k).max(0.0) / 2.0;
        for c in &cols {
            let cw = col_w(c);
            let ch: f32 = c.iter().map(|(_, pl)| pl.tile.1).sum::<f32>() + COL_GAP * (c.len() - 1) as f32;
            let mut y = PAD + (ih - ch * k).max(0.0) / 2.0;
            for (id, pl) in c {
                let (tw, th) = ((pl.tile.0 * k).max(4.0), (pl.tile.1 * k).max(4.0));
                let inner: Element<'_, Message> = match self.thumbs.get(id) {
                    Some(t) => image(t.handle.clone()).content_fit(iced::ContentFit::Cover).width(Length::Fill).height(Length::Fill).into(),
                    None => {
                        let px = (tw.min(th) * 0.55).clamp(8.0, 28.0);
                        let app = self.sw_list.iter().find(|w| w.id == *id).map(|w| w.app_id.as_str()).unwrap_or("");
                        container(app_icon(&self.apps, app, px)).center(Length::Fill).into()
                    }
                };
                let tile = container(inner).width(tw).height(th).clip(true).style(|_| container::Style {
                    background: Some(theme::surface2().into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 3.0.into() },
                    ..Default::default()
                });
                tiles = tiles.push(iced::widget::pin(tile).x(x).y(y));
                y += th + COL_GAP * k;
            }
            x += cw * k + COL_GAP * k;
        }
        if cols.is_empty() {
            tiles = tiles.push(container(text("Empty").size(theme::SIZE - 2.0).color(theme::dim())).center(Length::Fill));
        }
        tiles.into()
    }

    /// An extra workspace that is empty can be taken away (each monitor's first always stays).
    fn sw_slot_removable(&self, slot: &Slot) -> bool {
        let Slot::Ws(ws) = slot else { return false };
        let mine = niri::on(&self.sw_spaces, &ws.output);
        ws.empty && Some(ws.id) != niri::spare(&mine).map(|s| s.id) && mine.first().is_some_and(|f| f.id != ws.id)
    }

    /// The window being dragged, small, under the pointer.
    fn drag_ghost(&self) -> Element<'_, Message> {
        let Some(d) = self.sw_drag.filter(|d| d.moved) else { return Space::new().into() };
        let Some(w) = self.sw_list.iter().find(|w| w.id == d.win) else { return Space::new().into() };
        let (gw, gh) = (180.0, 112.0);
        let inner: Element<'_, Message> = match self.thumbs.get(&w.id) {
            Some(t) => image(t.handle.clone()).content_fit(iced::ContentFit::Cover).width(Length::Fill).height(Length::Fill).into(),
            None => container(app_icon(&self.apps, &w.app_id, 40.0)).center(Length::Fill).into(),
        };
        let ghost = container(inner).width(gw).height(gh).clip(true).style(|_| container::Style {
            background: Some(theme::surface2().into()),
            border: Border { color: theme::accent(), width: 1.5, radius: 8.0.into() },
            shadow: iced::Shadow { color: Color { a: 0.5, ..Color::BLACK }, offset: iced::Vector::new(0.0, 6.0), blur_radius: 18.0 },
            ..Default::default()
        });
        iced::widget::pin(ghost).x(self.sw_cursor.x - gw / 2.0).y(self.sw_cursor.y - gh / 2.0).into()
    }

    /// The cards of the windows at `ids` in the list; `main`: the surface with the keys.
    fn switcher_grid(&self, size: iced::Size, ids: &[usize], key: &str, main: bool) -> Element<'_, Message> {
        let n = ids.len();
        let aspect = self.sw_aspect();
        let rects = switcher_rects(n, size, aspect);
        // only the first surface's grid when it shows every window: the slide after a close
        // works out the cards' places from it
        if main {
            self.sw_grid_size.set((rects.is_some() && n == self.sw_list.len()).then_some(size));
        }
        if n == 0 {
            let empty = Space::new().width(Length::Fill).height(Length::Fill).into();
            return if main { self.sw_with_fading(empty) } else { empty };
        }
        let (cols, pw, ph) = switcher_layout(n, size.width, size.height, aspect);
        // pictures at the cards' size (a little over, to stay sharp on scaled screens)
        if let Some(c) = &self.capture {
            c.fit(pw * 1.5, ph * 1.5);
        }
        let p = self.sw_progress();
        if main {
            self.sw_cols.set(cols);
        }
        let mut grid = column![].spacing(SW_GAP).align_x(Alignment::Center).width(Length::Fill);
        for (r, chunk) in ids.chunks(cols).enumerate() {
            let mut line = row![].spacing(SW_GAP);
            for (c, &i) in chunk.iter().enumerate() {
                let w = &self.sw_list[i];
                let card = self.window_card(i, w, pw, ph, p);
                // sliding into its place after a window was closed (not while zooming)
                let now = rects.as_ref().and_then(|rs| rs.get(r * cols + c)).filter(|_| p >= 1.0).and_then(|&to| Some((to, self.sw_reflow_rect(w.id, to)?)));
                line = line.push(match now {
                    Some((to, at)) => {
                        let shift = iced::Vector::new(at.center_x() - to.center_x(), at.center_y() - to.center_y());
                        iced::widget::float(card).scale(at.width / to.width).translate(move |_, _| shift).into()
                    }
                    None => card,
                });
            }
            grid = grid.push(line);
        }
        let rows = n.div_ceil(cols) as f32;
        let used = rows * (ph + SW_CARD_Y) + (rows - 1.0) * SW_GAP;
        // the grid's area starts under the top padding and the heading (its line, then the
        // gap); then the centring, then the card's own padding
        let area_top = SW_TOP + (theme::SIZE - 1.0) * 1.3 + 2.0 * (SW_PILL_Y + 1.0) + SW_HEAD_GAP;
        self.sw_grid_top.borrow_mut().insert(key.to_string(), area_top + ((size.height - used) / 2.0).max(0.0) + SW_CARD_PAD);
        if used > size.height + 1.0 {
            scrollable(grid).height(Length::Fill).into()
        } else {
            // centred in the space, top to bottom
            let grid = container(grid).center_y(Length::Fill).width(Length::Fill).into();
            if main { self.sw_with_fading(grid) } else { grid }
        }
    }

    /// The grid with the cards of windows just closed fading (and shrinking a little) on top.
    fn sw_with_fading<'a>(&'a self, grid: Element<'a, Message>) -> Element<'a, Message> {
        if self.sw_fading.is_empty() {
            return grid;
        }
        let mut layers = stack![grid].width(Length::Fill).height(Length::Fill);
        for f in &self.sw_fading {
            let e = ease_out(f.at.elapsed().as_secs_f32() / SW_REFLOW.as_secs_f32());
            let a = 1.0 - e;
            let s = 1.0 - 0.1 * e;
            // the picture's part of the card, scaled about its middle
            let (pw, ph) = (f.rect.width - SW_CARD_X, f.rect.height - SW_CARD_Y);
            let (cx, cy) = (f.rect.x + SW_CARD_PAD + pw / 2.0, f.rect.y + SW_CARD_PAD + ph / 2.0);
            let (w, h) = (pw * s, ph * s);
            let inner: Element<'_, Message> = match &f.thumb {
                Some(t) => image(t.clone()).content_fit(iced::ContentFit::Contain).opacity(a).width(Length::Fill).height(Length::Fill).into(),
                None => Space::new().into(),
            };
            let ghost = container(inner).width(w).height(h).clip(true).style(move |_| container::Style {
                background: Some(Color { a: theme::surface().a * a, ..theme::surface() }.into()),
                border: Border { color: Color { a: theme::line().a * a, ..theme::line() }, width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
            layers = layers.push(iced::widget::pin(ghost).x(cx - w / 2.0).y(cy - h / 2.0));
        }
        layers.into()
    }

    /// A window's picture in the grid, moved and scaled toward where the window is on the screen
    /// as `p` goes from 1 (in the grid) to 0. Windows out of view grow in where they are; the
    /// picked one, if niri is bringing it into view, zooms to the middle at its size.
    fn card_zoom<'a>(&self, w: &Window, preview: Element<'a, Message>, pw: f32, ph: f32, p: f32) -> Element<'a, Message> {
        if p >= 1.0 {
            return preview;
        }
        let place = self.sw_place.get(&w.id);
        // the screen's layer starts under UniBar when the bar is at the top
        let off = if self.config.bar_position == config::BarPosition::Top { theme::bar_height() as f32 } else { 0.0 };
        let picked = self.sw_leaving.is_some() && self.sw_picked == Some(w.id);
        // niri gives places on each monitor: zoom from one only on the monitor it's drawn on
        let here = match self.sw_surface_of(w) {
            Some(o) => Some(o),
            None => self.sw_main_output.as_deref(),
        };
        let local = self.sw_output_of(w).is_none_or(|o| Some(o) == here);
        let target = match place {
            Some(pl) if pl.pos.is_some() && local => pl.pos.map(|(x, y)| (Some((x, y - off)), pl.size)),
            Some(pl) if picked => Some((None, pl.size)),
            _ => None,
        };
        let Some((pos, (tw, th))) = target.filter(|(_, (tw, th))| *tw > 0.0 && *th > 0.0) else {
            // not on the screen: grow in from a little smaller, rising into place
            let s = 0.88 + 0.12 * p;
            return iced::widget::float(preview).scale(s).translate(move |_, _| iced::Vector::new(0.0, 24.0 * (1.0 - p))).into();
        };
        // the picture inside the card keeps its shape: scale that to the window's width
        let a = self.thumbs.get(&w.id).map(|t| t.width as f32 / t.height.max(1) as f32).unwrap_or(tw / th);
        let shown_w = pw.min(ph * a).max(1.0);
        let s0 = tw / shown_w;
        let s = s0 + (1.0 - s0) * p;
        iced::widget::float(preview)
            .scale(s)
            .translate(move |b, vp| {
                let (cx, cy) = match pos {
                    Some((x, y)) => (x + tw / 2.0, y + th / 2.0),
                    None => (vp.x + vp.width / 2.0, vp.y + vp.height / 2.0),
                };
                let c = b.center();
                iced::Vector::new((cx - c.x) * (1.0 - p), (cy - c.y) * (1.0 - p))
            })
            .into()
    }

    fn window_card(&self, i: usize, w: &Window, pw: f32, ph: f32, p: f32) -> Element<'_, Message> {
        let selected = i == self.sw_sel;
        let focused = Some(w.id) == self.sw_from && self.sw_list.len() > 1;
        let icon_path = search::window_icon(&self.apps, &w.app_id);
        let icon = |px: f32| -> Element<'_, Message> {
            match &icon_path {
                Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(px).height(px).into(),
                Some(p) => image(p).width(px).height(px).into(),
                None => text("▣").size(px * 0.75).color(theme::ACCENT2).into(),
            }
        };
        let preview: Element<'_, Message> = match self.thumbs.get(&w.id) {
            // the window itself, with its app's icon in the corner
            Some(t) => stack![
                container(image(t.handle.clone()).content_fit(iced::ContentFit::Contain).width(Length::Fill).height(Length::Fill)).center(Length::Fill),
                container(container(icon(24.0)).padding(4).style(|_| container::Style {
                    background: Some(Color { a: 0.85, ..theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                }))
                .align_bottom(Length::Fill)
                .align_left(Length::Fill)
                .padding(6),
            ]
            .into(),
            None => container(icon((ph * 0.4).clamp(32.0, 96.0))).center(Length::Fill).into(),
        };
        // a box behind the icon when there's no picture; none behind a picture, so where the
        // window is a different shape from the card it's see-through rather than grey
        let boxed = !self.thumbs.contains_key(&w.id);
        let preview = container(preview).width(pw).height(ph).clip(true).style(move |_| container::Style {
            background: boxed.then(|| theme::surface().into()),
            border: Border { color: if boxed { theme::line() } else { Color::TRANSPARENT }, width: 1.0, radius: 6.0.into() },
            ..Default::default()
        });
        // close button: an X in an accented box, top right
        let x = svg(svg::Handle::from_memory(CLOSE_SVG)).width(14).height(14).style(|_, _| svg::Style { color: Some(theme::on_accent()) });
        let close = button(container(x).center(Length::Fixed(24.0))).padding(0).on_press(Message::SwitcherCloseWindow(i)).style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::hover_strong() } else { theme::accent() }.into()),
            border: Border { color: Color { a: 0.4, ..theme::panel() }, width: 1.0, radius: 6.0.into() },
            shadow: iced::Shadow { color: Color { a: 0.35, ..Color::BLACK }, offset: iced::Vector::new(0.0, 1.0), blur_radius: 4.0 },
            ..Default::default()
        });
        // beside it, a cog: this app's window rules in Tern Settings
        let cog = svg(svg::Handle::from_memory(icons::of(self.config.icons).settings)).width(14).height(14).style(|_, st| svg::Style {
            color: Some(if matches!(st, svg::Status::Hovered) { theme::on_accent() } else { theme::text() }),
        });
        let rules = button(container(cog).center(Length::Fixed(24.0))).padding(0).on_press(Message::SwitcherRules(i)).style(|_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::accent() } else { Color { a: 0.9, ..theme::panel() } }.into()),
            border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
            shadow: iced::Shadow { color: Color { a: 0.35, ..Color::BLACK }, offset: iced::Vector::new(0.0, 1.0), blur_radius: 4.0 },
            ..Default::default()
        });
        let mut preview = stack![preview, container(row![rules, close].spacing(6)).align_top(ph).align_right(pw).padding(6)];
        // the workspace it's on: its number in an accent circle, top left
        // (left off, as the settings say, when its monitor has just the one workspace)
        let ws_num = self
            .sw_place
            .get(&w.id)
            .and_then(|pl| pl.workspace)
            .and_then(|id| self.sw_spaces.iter().find(|s| s.id == id))
            .filter(|s| !(self.config.switcher_hide_lone_ws && lone_workspace(&self.sw_spaces, &s.output)))
            .map(|s| s.idx);
        if let Some(n) = ws_num {
            const D: f32 = 22.0;
            let badge = container(text(n.to_string()).font(theme::mono()).size(theme::SIZE - 1.0).color(theme::on_accent()).center()).center(Length::Fixed(D)).style(|_| container::Style {
                background: Some(theme::accent().into()),
                border: Border { color: Color { a: 0.4, ..theme::panel() }, width: 1.0, radius: (D / 2.0).into() },
                shadow: iced::Shadow { color: Color { a: 0.35, ..Color::BLACK }, offset: iced::Vector::new(0.0, 1.0), blur_radius: 4.0 },
                ..Default::default()
            });
            preview = preview.push(container(badge).align_top(ph).align_left(pw).padding(7));
        }
        let preview = self.card_zoom(w, preview.into(), pw, ph, p);
        let fade = move |c: Color| Color { a: c.a * p, ..c };
        let name = if w.app_id.is_empty() { w.title.clone() } else { search::app_name(&self.apps, &w.app_id) };
        // about 7 px a character at these sizes
        let chars = ((pw / 7.5) as usize).max(12);
        let card = column![
            preview,
            text(truncate(&name, chars)).size(theme::SIZE + 1.0).color(fade(if theme::mode().is_light() { theme::text() } else { Color::WHITE })),
            text(truncate(&w.title, chars + chars / 3)).font(theme::mono()).size(theme::SIZE - 2.0).color(fade(theme::text())),
        ]
        .spacing(6);
        // the whole card shaded in the accent (as strongly as the Overview settings say); the
        // selected one more, and the window you came from a little more than the rest
        let (box_colour, line) = self.sw_card_style(selected, focused, p);
        mouse_area(container(card).padding(SW_CARD_PAD).width(pw + SW_CARD_X).style(move |_| container::Style {
            background: Some(box_colour.into()),
            border: Border { color: line, width: 1.5, radius: 10.0.into() },
            ..Default::default()
        }))
        .on_press(Message::SwDragStart(i))
        .on_enter(Message::SwitcherHover(i))
        .into()
    }

    /// A card's shading and outline, as the Overview settings say: the selected one in its
    /// colour, the rest in theirs (the window you came from a little stronger), faded by `p`.
    fn sw_card_style(&self, selected: bool, focused: bool, p: f32) -> (Color, Color) {
        let pc = |v: u32| v.min(100) as f32 / 100.0;
        if selected {
            let c = self.sw_select_colour();
            (Color { a: pc(self.config.switcher_select_opacity) * p, ..c }, Color { a: p, ..c })
        } else {
            let shade = (pc(self.config.switcher_card_opacity) + if focused { 0.06 } else { 0.0 }).min(1.0);
            (Color { a: shade * p, ..self.sw_card_colour() }, Color::TRANSPARENT)
        }
    }

    /// Super+Tab in a 3D style, in the overview's window area: the carousel's ring turning to
    /// the selected window, or the deck flipping through them one by one.
    fn flow_view(&self, size: iced::Size, p: f32, key: &str) -> Element<'_, Message> {
        // the workspace previews line up with the top of the area
        let area_top = SW_TOP + (theme::SIZE - 1.0) * 1.3 + 2.0 * (SW_PILL_Y + 1.0) + SW_HEAD_GAP;
        self.sw_grid_top.borrow_mut().insert(key.to_string(), area_top);
        let n = self.sw_list.len();
        if n == 0 {
            return Space::new().width(Length::Fill).height(Length::Fill).into();
        }
        let aspect = self.sw_aspect();
        let ring = self.sw_style == config::SwitcherStyle::Carousel;
        // the front picture's size, and the ring's radius
        let (mut pw, mut ph, mut r) = if ring {
            let ph = (size.height * 0.4).clamp(100.0, 360.0).min(size.width * 0.38 / aspect);
            (ph * aspect, ph, 0.0)
        } else {
            // room above for the cards behind, and to the left for the one flipping away
            let ph = (size.height * 0.58).min(size.width * 0.5 / aspect);
            (ph * aspect, ph, 0.0)
        };
        if ring {
            // as wide as fits (the sides are seen at 1/1.4 of their size), then cards small
            // enough that neighbours at the front don't cover each other much
            let fit = |pw: f32| ((size.width / 2.0 - pw * 0.35) * 1.4).max(pw * 0.6);
            r = fit(pw);
            let step = std::f32::consts::TAU / n.max(5) as f32;
            let most = r * step / 0.85;
            if pw > most {
                pw = most.max(60.0);
                ph = pw / aspect;
                r = fit(pw);
            }
        }
        if let Some(c) = &self.capture {
            c.fit(pw * 1.5, ph * 1.5);
        }
        // opening and closing: everything fades in and grows a little
        let grow = 0.92 + 0.08 * p;
        let (cx, cy) = (size.width / 2.0, size.height / 2.0 + if ring { ph * 0.15 } else { ph * 0.18 });
        let mut cards: Vec<(usize, Card3)> = (0..n)
            .map(|i| {
                let d = i as f32 - self.sw_car_pos;
                (i, if ring { ring_place(d, n, r, ph) } else { deck_place(d, pw, ph) })
            })
            .filter(|(_, c)| c.alpha > 0.01 && c.squash > 0.01)
            .collect();
        cards.sort_by(|a, b| a.1.z.total_cmp(&b.1.z));
        let mut layers = iced::widget::Stack::new().width(Length::Fill).height(Length::Fill);
        for (i, c) in cards {
            let k = c.scale * grow;
            let (w, h) = (pw * k * c.squash, ph * k);
            let pad = SW_CARD_PAD * k;
            let x = cx + c.x * grow - w / 2.0 - pad;
            let y = cy + c.y * grow - h / 2.0 - pad;
            let card = self.flow_card(i, &self.sw_list[i], w, h, pad, c.squash > 0.55 && c.z > -0.5, c.alpha * p);
            layers = layers.push(iced::widget::pin(card).x(x).y(y));
        }
        container(layers).clip(true).width(Length::Fill).height(Length::Fill).into()
    }

    /// One window in a 3D style: its picture (squashed as the card turns) and, while it faces
    /// you, its name and title; shaded as the Overview settings say. A click picks it.
    #[allow(clippy::too_many_arguments)]
    fn flow_card(&self, i: usize, w: &Window, pw: f32, ph: f32, pad: f32, words: bool, a: f32) -> Element<'_, Message> {
        let selected = i == self.sw_sel;
        let focused = Some(w.id) == self.sw_from && self.sw_list.len() > 1;
        let fade = move |c: Color| Color { a: c.a * a, ..c };
        let icon = (pw.min(ph) * 0.4).clamp(16.0, 96.0);
        let preview: Element<'_, Message> = match self.thumbs.get(&w.id) {
            // filling the card, so it narrows with it as it turns
            Some(t) => image(t.handle.clone()).content_fit(iced::ContentFit::Fill).opacity(a).width(Length::Fill).height(Length::Fill).into(),
            None => container(app_icon(&self.apps, &w.app_id, icon)).center(Length::Fill).into(),
        };
        let preview = container(preview).width(pw).height(ph).clip(true).style(move |_| container::Style {
            background: Some(fade(theme::surface()).into()),
            border: Border { color: fade(theme::line()), width: 1.0, radius: 6.0.into() },
            ..Default::default()
        });
        let mut card = column![preview].spacing(6).align_x(Alignment::Center);
        if words {
            let name = if w.app_id.is_empty() { w.title.clone() } else { search::app_name(&self.apps, &w.app_id) };
            let chars = ((pw / 7.5) as usize).max(8);
            card = card
                .push(text(truncate(&name, chars)).size(theme::SIZE + 1.0).color(fade(if theme::mode().is_light() { theme::text() } else { Color::WHITE })))
                .push(text(truncate(&w.title, chars + chars / 3)).font(theme::mono()).size(theme::SIZE - 2.0).color(fade(theme::text())));
        }
        let (bg, line) = self.sw_card_style(selected, focused, 1.0);
        let (bg, line) = (fade(bg), fade(line));
        mouse_area(container(card).padding(pad).width(pw + 2.0 * pad).style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border { color: line, width: 2.0, radius: 12.0.into() },
            shadow: iced::Shadow { color: Color { a: 0.4 * a, ..Color::BLACK }, offset: iced::Vector::new(0.0, 6.0), blur_radius: 22.0 },
            ..Default::default()
        }))
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(Message::SwitcherPick(i))
        .into()
    }

    /// The Wi-Fi list under the side panel's tile.
    fn pane_wifi(&self) -> Element<'_, Message> {
        let mut col = column![].spacing(8);
        if !self.status.wifi.enabled && !self.net.wifi.enabled {
            col = col.push(text("Wi-Fi is off. Turn it on with the switch above.").size(theme::SIZE - 1.0).color(theme::dim()));
        } else {
            if let Some((ssid, signal)) = &self.net.wifi.connected {
                let mut info = format!("{signal}%");
                if let Some(ip) = &self.net.ip {
                    info.push_str(&format!(" · {ip}"));
                }
                col = col.push(
                    row![
                        column![text(truncate(ssid, 28)).color(theme::accent()), text(format!("Connected · {info}")).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim())]
                            .spacing(2)
                            .width(Length::Fill),
                        pane_btn("Disconnect", self.net.device.clone().map(|dev| Message::NetCmd(network::Cmd::Disconnect(dev)))),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(self.wifi_networks());
        }
        if let Some(b) = &self.net_busy {
            col = col.push(text(b.clone()).size(theme::SIZE - 1.0).color(theme::accent()));
        }
        if let Some(e) = &self.net_error {
            col = col.push(text(e.clone()).size(theme::SIZE - 1.0).color(theme::error()));
        }
        col = col.push(row![Space::new().width(Length::Fill), pane_btn("Network settings", Some(Message::NetSettings))]);
        col.into()
    }

    /// The Bluetooth devices under the side panel's tile.
    fn pane_bluetooth(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let b = &self.bt;
        let mut col = column![].spacing(8);
        if !b.available {
            col = col.push(text("No Bluetooth adapter found (or bluetoothctl isn't installed).").size(theme::SIZE - 1.0).color(theme::dim()));
            return col.into();
        }
        if !b.powered {
            col = col.push(text("Bluetooth is off. Turn it on with the switch above.").size(theme::SIZE - 1.0).color(theme::dim()));
        }
        let busy = self.bt_busy.is_some();
        let device = |d: &bluetooth::Device| -> Element<'_, Message> {
            let mut note = if d.connected { "Connected".to_string() } else if d.paired { "Paired".to_string() } else { "Not paired".to_string() };
            if !d.icon.is_empty() {
                note = format!("{} · {note}", d.kind());
            }
            if let Some(p) = d.battery {
                note.push_str(&format!(" · {p}%"));
            }
            let mac = d.mac.clone();
            let mut buttons = row![].spacing(6);
            if b.powered {
                buttons = buttons.push(if d.connected {
                    pane_btn("Disconnect", (!busy).then(|| Message::BtCmd(bluetooth::Cmd::Disconnect(mac.clone()))))
                } else if d.paired {
                    pane_btn("Connect", (!busy).then(|| Message::BtCmd(bluetooth::Cmd::Connect(mac.clone()))))
                } else {
                    pane_btn("Pair", (!busy).then(|| Message::BtCmd(bluetooth::Cmd::Pair(mac.clone()))))
                });
            }
            if d.paired {
                buttons = buttons.push(pane_btn("Forget", (!busy).then(|| Message::BtCmd(bluetooth::Cmd::Forget(mac.clone())))));
            }
            row![
                column![
                    text(truncate(&d.name, 26)).color(if d.connected { theme::accent() } else { theme::text() }),
                    text(note).font(theme::mono()).size(small).color(theme::dim()),
                ]
                .spacing(2)
                .width(Length::Fill),
                buttons,
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        };
        let paired: Vec<&bluetooth::Device> = b.devices.iter().filter(|d| d.paired).collect();
        let nearby: Vec<&bluetooth::Device> = b.devices.iter().filter(|d| !d.paired).take(10).collect();
        let label = |s: &'static str| text(s).font(theme::mono()).size(small).color(theme::dim());
        if !paired.is_empty() {
            col = col.push(label("MY DEVICES"));
            for d in paired {
                col = col.push(device(d));
            }
        }
        if b.powered {
            col = col.push(
                row![label("NEARBY").width(Length::Fill), pane_btn(if self.bt_scanning { "Scanning…" } else { "Scan" }, (!self.bt_scanning).then_some(Message::BtScan))]
                    .align_y(Alignment::Center),
            );
            if nearby.is_empty() {
                col = col.push(
                    text(if self.bt_scanning { "Looking for devices… put yours in pairing mode" } else { "Nothing new found. Put the device in pairing mode and scan" })
                        .size(theme::SIZE - 1.0)
                        .color(theme::dim()),
                );
            }
            for d in nearby {
                col = col.push(device(d));
            }
        }
        if let Some(t) = &self.bt_busy {
            col = col.push(text(t.clone()).size(theme::SIZE - 1.0).color(theme::accent()));
        }
        if let Some(e) = &self.bt_error {
            col = col.push(text(e.clone()).size(theme::SIZE - 1.0).color(theme::error()));
        }
        if which("blueman-manager") {
            col = col.push(row![Space::new().width(Length::Fill), pane_btn("Bluetooth settings", Some(Message::BtSettings))]);
        }
        col.into()
    }

    /// The fullscreen visualizer: the style drawn on a canvas, with its name for a moment, a
    /// close button, the keys at first, and (T) what's playing.
    fn view_visualizer(&self) -> Element<'_, Message> {
        let Some(v) = &self.vis else { return Space::new().into() };
        let scene = iced::widget::canvas(v.scene(theme::accent())).width(Length::Fill).height(Length::Fill);
        let white = |a: f32| Color { a, ..Color::WHITE };
        let pill = |body: Element<'static, Message>, a: f32| {
            container(body).padding([5, 12]).style(move |_| container::Style {
                background: Some(Color { a: 0.45 * a, ..Color::BLACK }.into()),
                border: Border { color: white(0.18 * a), width: 1.0, radius: 999.0.into() },
                ..Default::default()
            })
        };
        // the style's name, clear for a moment after it changes
        let since = v.changed.elapsed().as_secs_f32();
        let name_a = if since < 2.0 { 1.0 } else { (1.0 - (since - 2.0)).max(0.35) };
        let n = visualizer::Mode::ALL.len();
        let name = pill(
            row![
                text(v.mode.name().to_uppercase()).font(theme::mono()).size(theme::SIZE).color(white(name_a)),
                text(format!("{}/{n}", v.mode.index() + 1)).font(theme::mono()).size(theme::SIZE - 2.0).color(white(0.6 * name_a)),
                text(if v.cycle { "AUTO" } else { "" }).font(theme::mono()).size(theme::SIZE - 3.0).color(Color { a: name_a, ..theme::accent() }),
                text(if v.random { "RANDOM" } else { "" }).font(theme::mono()).size(theme::SIZE - 3.0).color(Color { a: name_a, ..theme::accent() }),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
            name_a,
        );
        let x = svg(svg::Handle::from_memory(CLOSE_SVG)).width(14).height(14).style(|_, st| svg::Style { color: Some(if matches!(st, svg::Status::Hovered) { Color::WHITE } else { Color { a: 0.7, ..Color::WHITE } }) });
        let close = button(container(x).center(Length::Fixed(30.0))).padding(0).on_press(Message::VisClose).style(|_, st| button::Style {
            background: Some(Color { a: if matches!(st, button::Status::Hovered) { 0.7 } else { 0.45 }, ..Color::BLACK }.into()),
            border: Border { color: Color { a: 0.18, ..Color::WHITE }, width: 1.0, radius: 999.0.into() },
            ..Default::default()
        });
        let top = container(row![name, close].spacing(10).align_y(Alignment::Center)).align_top(Length::Fill).align_right(Length::Fill).padding(24);
        let mut layers = stack![scene, top];
        // the album art in the middle of the radial ring
        if v.mode == visualizer::Mode::Radial
            && let (Some((_, h)), Some(_)) = (&self.art, &self.pane.media)
        {
            let art = responsive(move |size| {
                let d = visualizer::radial_radius(size.width.min(size.height)) * 1.7;
                container(image(h.clone()).width(d).height(d).border_radius(d / 2.0).content_fit(iced::ContentFit::Cover)).center(Length::Fill).into()
            });
            layers = layers.push(art);
        }
        // the keys, for the first few seconds
        let open_for = v.opened.elapsed().as_secs_f32();
        if open_for < 6.0 {
            let a = (6.0 - open_for).min(1.0);
            let hint = pill(text("Space next style  ·  ← → step  ·  C auto  ·  R random  ·  T now playing  ·  Esc close").font(theme::mono()).size(theme::SIZE - 1.0).color(white(0.85 * a)).into(), a);
            layers = layers.push(container(hint).align_bottom(Length::Fill).center_x(Length::Fill).padding(28));
        }
        // what's playing, big, bottom left
        if self.config.visualizer_info {
            let info: Element<'_, Message> = match &self.pane.media {
                Some(m) => {
                    let art: Element<'_, Message> = match &self.art {
                        Some((url, h)) if *url == m.art_url => image(h.clone()).width(96).height(96).border_radius(10.0).content_fit(iced::ContentFit::Cover).into(),
                        _ => Space::new().into(),
                    };
                    let artist = if m.artist.is_empty() { "Unknown artist".to_string() } else { m.artist.clone() };
                    // previous, play/pause and next, white on the dark
                    let round = |icon: &'static str, size: f32, main: bool, cmd: &'static str| {
                        button(
                            container(svg(svg::Handle::from_memory(icon.as_bytes())).width(size * 0.42).height(size * 0.42).style(move |_, _| svg::Style {
                                color: Some(if main { Color::BLACK } else { Color::WHITE }),
                            }))
                            .center_x(size)
                            .center_y(size),
                        )
                        .padding(0)
                        .on_press(Message::MediaCmd(cmd))
                        .style(move |_, st| {
                            let hover = matches!(st, button::Status::Hovered | button::Status::Pressed);
                            let bg = match (main, hover) {
                                (true, false) => Color { a: 0.9, ..Color::WHITE },
                                (true, true) => Color::WHITE,
                                (false, false) => Color { a: 0.1, ..Color::WHITE },
                                (false, true) => Color { a: 0.22, ..Color::WHITE },
                            };
                            button::Style { background: Some(bg.into()), border: Border { radius: (size / 2.0).into(), ..Default::default() }, ..Default::default() }
                        })
                    };
                    let transport = row![
                        round(MEDIA_PREV, 36.0, false, "previous"),
                        round(if m.playing { MEDIA_PAUSE } else { MEDIA_PLAY }, 44.0, true, "play-pause"),
                        round(MEDIA_NEXT, 36.0, false, "next"),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);
                    row![
                        art,
                        column![
                            text(truncate(&m.title, 60)).size(theme::SIZE + 14.0).font(iced::Font { weight: iced::font::Weight::Bold, ..theme::font() }).color(Color::WHITE),
                            text(truncate(&artist, 60)).size(theme::SIZE + 4.0).color(white(0.8)),
                            text(m.source().to_uppercase()).font(theme::mono()).size(theme::SIZE - 2.0).color(white(0.5)),
                        ]
                        .spacing(4),
                        container(transport).padding(iced::Padding { left: 14.0, ..iced::Padding::ZERO }),
                    ]
                    .spacing(18)
                    .align_y(Alignment::Center)
                    .into()
                }
                None => text("Nothing playing").size(theme::SIZE + 8.0).color(white(0.7)).into(),
            };
            let info = container(info).padding([14, 18]).style(|_| container::Style {
                background: Some(Color { a: 0.4, ..Color::BLACK }.into()),
                border: Border { radius: 14.0.into(), ..Default::default() },
                ..Default::default()
            });
            layers = layers.push(container(info).align_bottom(Length::Fill).align_left(Length::Fill).padding(32));
        }
        mouse_area(layers).on_press(Message::VisNext).into()
    }

    /// The side panel's share of the overview's width, in percent.
    fn panel_width(&self) -> u16 {
        self.config.switcher_panel_width.clamp(20, 50) as u16
    }

    fn pane_view(&self) -> Element<'_, Message> {
        let glyphs = icons::of(self.config.icons);
        let link = |t: &'static str, m: Message| {
            button(text(t).size(theme::SIZE - 1.0).color(theme::dim())).padding([2, 4]).on_press(m).style(|_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                border: Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            })
        };

        // Notifications: do not disturb in the heading, Clear all at the bottom of the summary
        let dnd = self.config.notify_dnd;
        let mut notes = column![row![section_head(glyphs.bell, "NOTIFICATIONS"), Space::new().width(Length::Fill), dnd_switch(dnd)].spacing(8).align_y(Alignment::Center)].spacing(12);
        if dnd {
            notes = notes.push(
                container(text("Pop-ups are off. Notifications still collect here; urgent ones still show.").size(theme::SIZE - 1.0).color(theme::text()))
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(|_| container::Style { background: Some(Color { a: 0.12, ..theme::accent() }.into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() }),
            );
        }
        notes = notes.push(self.notes_panel());
        if self.notes.len() > 1 && self.notes_group.is_none() {
            notes = notes.push(row![Space::new().width(Length::Fill), link("Clear all", Message::NotesClear)]);
        }

        // Settings: the four tiles (a tile's options open under its row), then volume and brightness
        let slider_row = |icon: &'static [u8], value: Option<u8>, msg: fn(f32) -> Message| {
            let v = value.unwrap_or(0) as f32;
            row![
                svg(svg::Handle::from_memory(icon)).width(16).height(16).style(|_, _| svg::Style { color: Some(theme::dim()) }),
                slider(0.0..=100.0, v, msg).step(1.0_f32).style(|_, _| slider::Style {
                    rail: slider::Rail { backgrounds: (theme::accent().into(), theme::line().into()), width: 6.0, border: Border { radius: 3.0.into(), ..Default::default() } },
                    handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: theme::accent().into(), border_width: 2.0, border_color: theme::card() },
                }),
                text(value.map(|v| format!("{v}%")).unwrap_or_else(|| "–".into())).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()).align_x(iced::alignment::Horizontal::Right).width(36),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
        };
        let (v, muted) = self.status.volume.unwrap_or((0, false));
        let vol = slider_row(glyphs.volume(v, muted), self.status.volume.map(|(v, m)| if m { 0 } else { v }), Message::SetVolume);
        let bri = slider_row(glyphs.brightness, self.pane.brightness, Message::SetBrightness);
        let w = &self.status.wifi;
        let wifi_on = w.enabled;
        let wifi_sub = match (&w.connected, wifi_on) {
            (Some((ssid, _)), _) => truncate(ssid, 22),
            (None, true) => "Not connected".into(),
            (None, false) => "Off".into(),
        };
        let bt_on = if self.bt.available { Some(self.bt.powered) } else { self.pane.bluetooth };
        let bt_sub = match (self.bt.devices.iter().find(|d| d.connected), bt_on) {
            (Some(d), _) => truncate(&d.name, 22),
            (None, Some(true)) => "No device connected".into(),
            (None, Some(false)) => "Off".into(),
            (None, None) => "Not available".into(),
        };
        let open = self.pane_open;
        let wifi_icon = if wifi_on { glyphs.wifi[3] } else { glyphs.wifi_off };
        let bt_icon = match bt_on {
            Some(true) if self.bt.devices.iter().any(|d| d.connected) => glyphs.bluetooth_connected,
            Some(true) => glyphs.bluetooth,
            _ => glyphs.bluetooth_off,
        };
        let wifi_tile = tile(wifi_icon, "Wi-Fi", wifi_sub, Some((Some(wifi_on), Message::NetCmd(network::Cmd::Radio(!wifi_on)))), open == Some(PaneSection::Wifi), PaneSection::Wifi);
        let bt_tile = tile(bt_icon, "Bluetooth", bt_sub, Some((bt_on, Message::BtCmd(bluetooth::Cmd::Power(!bt_on.unwrap_or(false))))), open == Some(PaneSection::Bluetooth), PaneSection::Bluetooth);
        let c = &self.config;
        let hhmm = |s: &str| config::Config::parse_hhmm(s).map_or_else(|| s.to_string(), |v| format!("{:02}:{:02}", v / 60, v % 60));
        let times = format!("{}–{}", hhmm(&c.night_light_from), hhmm(&c.night_light_to));
        let place = self.weather_cfg.place.as_ref().map(|p| p.name.clone());
        let night_sub = match (c.night_light, c.night_light_schedule, &place) {
            (false, _, _) => "Off".to_string(),
            (true, config::NightSchedule::Manual, _) => "On".to_string(),
            (true, config::NightSchedule::Sun, Some(_)) => "Sunset–sunrise".to_string(),
            (true, _, _) => times.clone(),
        };
        let night_tile = tile(glyphs.suspend, "Night light", night_sub, Some((Some(c.night_light), Message::NightToggle)), open == Some(PaneSection::NightLight), PaneSection::NightLight);
        let mode_tile = tile(glyphs.contrast, "Mode", c.mode.name().to_string(), None, open == Some(PaneSection::Mode), PaneSection::Mode);
        let clip_sub = match self.clips.len() {
            0 => "Empty".to_string(),
            1 => "1 item".to_string(),
            n => format!("{n} items"),
        };
        let shot_tile = tile(glyphs.camera, "Screenshot", "Pictures and recordings".into(), None, open == Some(PaneSection::Screenshot), PaneSection::Screenshot);
        let clip_tile = tile(glyphs.clipboard, "Clipboard", clip_sub, None, open == Some(PaneSection::Clipboard), PaneSection::Clipboard);
        let wall_sub = self.walls.current_name().unwrap_or_else(|| "Next picture".into());
        let wall_tile = action_tile(wall_strip::IMAGE_SVG, "Wallpaper", wall_sub, Message::WallCycle);
        let kc_tile = tile(glyphs.phone, "KDE Connect", self.kc_sub(), None, open == Some(PaneSection::KdeConnect), PaneSection::KdeConnect);
        // the tiles showing, in their order, two to a row
        let mut shown_tiles: Vec<Element<'static, Message>> = Vec::new();
        for (it, t) in [
            (config::PanelSetting::Wifi, wifi_tile),
            (config::PanelSetting::Bluetooth, bt_tile),
            (config::PanelSetting::NightLight, night_tile),
            (config::PanelSetting::Mode, mode_tile),
            (config::PanelSetting::Screenshot, shot_tile),
            (config::PanelSetting::Clipboard, clip_tile),
            (config::PanelSetting::Wallpaper, wall_tile),
            (config::PanelSetting::KdeConnect, kc_tile),
        ] {
            if self.pane_shows(it) {
                shown_tiles.push(t);
            }
        }
        let section_for = |s: PaneSection| -> Element<'_, Message> {
            let body: Element<'_, Message> = match s {
            PaneSection::Wifi => self.pane_wifi(),
            PaneSection::Bluetooth => self.pane_bluetooth(),
            PaneSection::KdeConnect => self.pane_kdeconnect(),
            PaneSection::NightLight => {
                let schedule = c.night_light_schedule;
                let when = match (schedule, &place) {
                    (config::NightSchedule::Manual, _) => "Warmer while it's on, until you turn it off".to_string(),
                    (config::NightSchedule::Sun, Some(p)) => format!("Warmer from sunset to sunrise in {p}"),
                    (config::NightSchedule::Sun, None) => format!("No location yet, so {times}"),
                    (config::NightSchedule::Times, _) => format!("Warmer from {times}"),
                };
                let warmth = row![
                    svg(svg::Handle::from_memory(glyphs.suspend)).width(16).height(16).style(|_, _| svg::Style { color: Some(theme::dim()) }),
                    slider(2500.0..=5500.0, c.night_light_warmth as f32, Message::NightWarmth).step(1.0_f32).on_release(Message::NightSave).style(|_, _| slider::Style {
                        rail: slider::Rail { backgrounds: (theme::text().into(), theme::line().into()), width: 6.0, border: Border { radius: 3.0.into(), ..Default::default() } },
                        handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: theme::text().into(), border_width: 2.0, border_color: theme::surface() },
                    }),
                    text(format!("{} K", c.night_light_warmth)).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()).align_x(iced::alignment::Horizontal::Right).width(52),
                ]
                .spacing(12)
                .align_y(Alignment::Center);
                column![
                        segmented(vec![
                            ("Manual", schedule == config::NightSchedule::Manual, Message::NightSchedule(config::NightSchedule::Manual)),
                            ("Sunset–sunrise", schedule == config::NightSchedule::Sun, Message::NightSchedule(config::NightSchedule::Sun)),
                            ("Set times", schedule == config::NightSchedule::Times, Message::NightSchedule(config::NightSchedule::Times)),
                        ]),
                        text(when).size(theme::SIZE - 2.0).color(theme::soft()),
                        warmth,
                        settings_link("Times and more in Settings", "displays"),
                    ]
                    .spacing(10)
                    .into()
            }
            PaneSection::Mode => column![
                    segmented(config::Mode::ALL.iter().map(|&v| (v.name(), c.mode == v, Message::SetMode(v))).collect()),
                    text("UniBar, its panels and Tern Settings, and apps that follow light or dark").size(theme::SIZE - 2.0).color(theme::soft()),
                    settings_link("Saved themes in Settings", "theme"),
                ]
                .spacing(10)
                .into(),
            PaneSection::Screenshot => self.shot_panel(true),
            PaneSection::Clipboard => {
                let mut c = column![self.clip_list(6)].spacing(6);
                if !self.clips.is_empty() {
                    c = c.push(row![Space::new().width(Length::Fill), link("Clear all", Message::ClipClear)]);
                }
                c.into()
            }
            };
            container(body).padding([12, 14]).width(Length::Fill).style(pane_card).into()
        };
        // the open tile's options go under its row, sliding open (and a closing one shut); the
        // gap above each goes with it so nothing jumps
        let under = |r: u8| -> Option<Element<'_, Message>> {
            let (s, shown) = self.pane_under(r)?;
            Some(reveal::reveal(container(section_for(s)).padding(iced::padding::top(8)), shown).into())
        };
        let mut tiles = column![];
        let mut it = shown_tiles.into_iter();
        let mut r: u8 = 0;
        while let Some(first) = it.next() {
            let pair = row![first].extend(it.next()).spacing(8);
            tiles = tiles.push(if r == 0 { Element::from(pair) } else { container(pair).padding(iced::padding::top(8)).into() }).extend(under(r));
            r += 1;
        }
        let mut items = column![].spacing(14);
        if r > 0 {
            items = items.push(tiles);
        }
        if c.shows(config::PanelSetting::Volume) {
            items = items.push(vol);
        }
        if c.shows(config::PanelSetting::Brightness) {
            items = items.push(bri);
        }
        let any = r > 0 || c.shows(config::PanelSetting::Volume) || c.shows(config::PanelSetting::Brightness);

        // each card, then the cards in the order chosen (Overview settings); the weather is in
        // the heading, beside the clock
        let mut cards: HashMap<config::PanelCard, Element<'_, Message>> = HashMap::new();
        cards.insert(config::PanelCard::Notifications, panel_card(notes));
        cards.insert(config::PanelCard::NowPlaying, self.media_card());
        if let Some(b) = &self.power.battery {
            let plugged = b.state != "discharging";
            let shown = self.battery_percent(b);
            let colour = battery_colour(shown, b, self.power_cfg.low_threshold);
            let alarm = !plugged && shown < self.power_cfg.low_threshold as f32;
            let (state, when) = battery_state(b);
            let card = column![
                row![
                    section_head(glyphs.battery(shown.round() as u8, plugged), "BATTERY"),
                    Space::new().width(Length::Fill),
                    text(format!("{shown:.0}%")).size(20).color(if alarm { colour } else { theme::text() }),
                    text(when.unwrap_or_else(|| state.to_string())).color(theme::soft()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                segments(shown, colour, 6.0, 10),
                self.profile_buttons(),
            ]
            .spacing(12);
            cards.insert(config::PanelCard::Battery, panel_card(card));
        }
        // with everything on it hidden (Overview settings), the card is left out
        if any {
            cards.insert(config::PanelCard::Settings, panel_card(items));
        }
        cards.insert(
            config::PanelCard::System,
            panel_card(column![row![section_head(glyphs.activity, "SYSTEM"), Space::new().width(Length::Fill), text("last 5 min").size(theme::SIZE - 1.0).color(theme::dim())].align_y(Alignment::Center), self.sys_cards()].spacing(12)),
        );

        cards.insert(
            config::PanelCard::Wallpaper,
            panel_card(
                column![
                    row![section_head(wall_strip::IMAGE_SVG, "WALLPAPER"), settings_link("More in Settings", "wallpaper")].align_y(Alignment::Center),
                    self.walls.view(Message::WallPick, Message::WallStep, Message::WallHover, Message::WallUnhover),
                ]
                .spacing(12),
            ),
        );

        let show_weather = self.config.cards().iter().any(|c| c.card == config::PanelCard::Weather && c.show);
        // the forecast slides open under the heading, the gap above it with it
        let header = self.panel_header(show_weather);
        // on its own card over a picture, a colour or a fade, which its text might not read on
        let header = if self.panel_plain() { header } else { panel_card(header) };
        let mut head = column![header];
        if show_weather && self.weather_slide.visible() {
            head = head.extend(self.weather_more().map(|w| -> Element<'_, Message> { reveal::reveal(container(w).padding(iced::padding::top(12)), self.weather_slide.shown()).into() }));
        }
        let mut content = column![head].spacing(12);
        for c in self.config.cards().into_iter().filter(|c| c.show) {
            content = content.extend(cards.remove(&c.card));
        }
        // shrunk to fit the panel's height (Overview settings), or scrolling
        let body: Element<'_, Message> = if self.config.switcher_panel_fit {
            fit::shrink_to_fit(container(content).padding(iced::Padding { right: 10.0, ..Default::default() })).into()
        } else {
            // the scrollbar beside the content, not over it, and thin
            scrollable(content)
                .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(8)))
                .style(|t, st| {
                    let mut s = scrollable::default(t, st);
                    s.vertical_rail.background = None;
                    s.vertical_rail.border = Border::default();
                    s.vertical_rail.scroller.border = Border { radius: 2.0.into(), ..Default::default() };
                    s.vertical_rail.scroller.background = theme::line().into();
                    s
                })
                .into()
        };
        mouse_area(
            container(self.panel_backed(container(body).clip(true).padding(iced::Padding { top: 28.0, left: 24.0, right: 14.0, bottom: 24.0 }).width(Length::Fill).height(Length::Fill)))
                .width(Length::FillPortion(self.panel_width()))
                .height(Length::Fill),
        )
        .on_press(Message::Noop)
        .into()
    }

    /// The weather the side panel is showing now, drawn moving (None while it isn't showing).
    fn weather_scene(&self) -> Option<weather_anim::Scene> {
        let c = &self.weather_cfg;
        let shown = self.switcher.is_some() && c.enabled && c.place.is_some() && self.config.cards().iter().any(|c| c.card == config::PanelCard::Weather && c.show);
        match &self.weather {
            Some(Ok(w)) if shown => Some(weather_anim::Scene::of(w.code, w.is_day)),
            _ => None,
        }
    }

    /// The top of the side panel: the date and a big clock, and the weather beside them (click it
    /// for the forecast).
    fn panel_header(&self, weather: bool) -> Element<'_, Message> {
        use tern_common::weather::describe;
        let now = chrono::Local::now();
        let clock = column![
            text(now.format("%A %-d %B").to_string()).color(theme::dim()),
            text(now.format(self.config.time_format()).to_string()).font(theme::mono()).size(48).color(theme::text()),
        ]
        .spacing(2)
        .width(Length::Fill);
        let mut r = row![clock].spacing(16).align_y(Alignment::End);
        let c = &self.weather_cfg;
        if weather && c.enabled && c.place.is_some() {
            let w: Element<'_, Message> = match &self.weather {
                Some(Ok(w)) => {
                    let mut sub = describe(w.code).to_string();
                    if let Some(d) = w.days.get(1) {
                        sub.push_str(&format!(" · {:.0}° tomorrow", d.max));
                    }
                    let open = self.weather_open;
                    button(
                        column![
                            row![
                                // drawn moving, on one clock so it carries on smoothly from frame to frame
                                iced::widget::canvas(weather_anim::Icon { scene: weather_anim::Scene::of(w.code, w.is_day), t: anim_clock() }).width(42).height(36),
                                text(format!("{:.0}{}", w.temperature, c.temp_symbol())).size(26).color(theme::text()),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(sub).size(theme::SIZE - 1.0).color(if open { theme::accent() } else { theme::dim() }),
                        ]
                        .spacing(2)
                        .align_x(Alignment::End),
                    )
                    .padding([4, 8])
                    .on_press(Message::WeatherExpand(!open))
                    .style(move |_, st| button::Style {
                        background: (open || matches!(st, button::Status::Hovered)).then(|| theme::card().into()),
                        border: Border { radius: 10.0.into(), ..Default::default() },
                        ..Default::default()
                    })
                    .into()
                }
                Some(Err(_)) => text("No weather").size(theme::SIZE - 1.0).color(theme::dim()).into(),
                None => text("Getting the weather…").size(theme::SIZE - 1.0).color(theme::dim()).into(),
            };
            r = r.push(container(w).padding(iced::Padding { bottom: 6.0, ..Default::default() }));
        }
        container(r).padding(iced::Padding { left: 4.0, right: 2.0, bottom: 6.0, top: 0.0 }).into()
    }

    /// The weather in more detail, under the side panel's heading: feels like, wind, humidity
    /// and the week or the next hours, as chosen there (or why there's no weather).
    fn weather_more(&self) -> Option<Element<'_, Message>> {
        let c = &self.weather_cfg;
        if !c.enabled || c.place.is_none() {
            return None;
        }
        let body: Element<'_, Message> = match &self.weather {
            Some(Ok(w)) => {
                let mut info = format!("Feels like {:.0}° · wind {:.0} {}", w.feels_like, w.wind, c.wind.label());
                if let Some(h) = w.humidity {
                    info.push_str(&format!(" · humidity {h}%"));
                }
                let place = c.place.as_ref().map(|p| p.name.clone()).unwrap_or_default();
                let hourly = self.config.weather_hourly;
                column![
                    text(place).color(theme::text()),
                    text(info).size(theme::SIZE - 1.0).color(theme::dim()),
                    segmented(vec![("Week", !hourly, Message::WeatherHourly(false)), ("Hourly", hourly, Message::WeatherHourly(true))]),
                    if hourly { self.forecast_hours() } else { self.forecast_week() },
                ]
                .spacing(10)
                .into()
            }
            Some(Err(e)) => text(format!("No weather: {e}")).size(theme::SIZE - 1.0).color(theme::dim()).into(),
            None => return None,
        };
        Some(panel_card(body))
    }
}

impl Shell {
    /// CPU, memory, GPU and network, two by two: a swatch of its colour, the name and the use
    /// now, over a graph of the last five minutes or a bar of the use now (as the settings say).
    /// The GPU or network can be left out in the settings.
    fn sys_cards<'a>(&'a self) -> Element<'a, Message> {
        let m = &self.sysmon;
        let bars = self.config.panel_graphs == config::SysGraphs::Bars;
        let swatch = |c: Color| container(Space::new()).width(8).height(8).style(move |_| container::Style { background: Some(c.into()), border: Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() });
        let head = |label: &'static str, colour: Color, now: Element<'a, Message>| {
            row![swatch(colour), text(label).size(theme::SIZE - 1.0).color(theme::soft()).width(Length::Fill), now].spacing(7).align_y(Alignment::Center)
        };
        // the graph in a tile tinted with its colour
        let tile = |colour: Color, graph: sysmon::Graph<'a>| {
            container(iced::widget::canvas(graph).width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(48)
                .padding(iced::Padding { top: 0.0, right: 2.0, bottom: 0.0, left: 2.0 })
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(Color { a: 0.06, ..colour }.into()),
                    border: Border { color: Color { a: 0.14, ..colour }, width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                })
        };
        let value = |s: String| -> Element<'a, Message> { text(s).font(theme::mono()).size(theme::SIZE + 1.0).color(theme::text()).wrapping(iced::widget::text::Wrapping::None).into() };
        let pct = |v: Option<&f32>| v.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "–".into());
        let gib = |kib: u64| kib as f64 / 1024.0 / 1024.0;
        let mem = if m.mem_total > 0 { format!("{:.1} / {:.0} GB", gib(m.mem_used), gib(m.mem_total).round()) } else { pct(m.mem.back()) };
        let guide = Color { a: 0.6, ..theme::line() };
        let one = |label: &'static str, now: String, data: &'a std::collections::VecDeque<f32>, cache: &'a iced::widget::canvas::Cache, colour: Color| -> Element<'a, Message> {
            let shown: Element<'a, Message> = if bars {
                segments(data.back().copied().unwrap_or(0.0), colour, 10.0, 16)
            } else {
                tile(colour, sysmon::Graph { data, color: colour, second: None, max: None, guide, cache }).into()
            };
            column![head(label, colour, value(now)), shown].spacing(if bars { 8 } else { 6 }).width(Length::Fill).into()
        };
        let mut cells = vec![one("CPU", pct(m.cpu.back()), &m.cpu, &m.cpu_cache, theme::accent()), one("Memory", mem, &m.mem, &m.mem_cache, theme::ACCENT2)];
        if m.gpu_name.is_some() {
            cells.push(one("GPU", pct(m.gpu.back()), &m.gpu, &m.gpu_cache, theme::ACCENT3));
        }
        if m.net_iface.is_some() {
            let (down, up) = (theme::accent(), theme::ACCENT2);
            let scale = sysmon::rate_scale(&m.rx, &m.tx);
            let rate = |arrow: &str, v: Option<&f32>, color: Color| text(format!("{arrow} {}", v.map_or("–".into(), |b| sysmon::rate(*b)))).font(theme::mono()).size(theme::SIZE - 1.0).color(color).wrapping(iced::widget::text::Wrapping::None);
            let now: Element<'a, Message> = row![rate("↓", m.rx.back(), down), rate("↑", m.tx.back(), up)].spacing(8).into();
            let shown: Element<'a, Message> = if bars {
                // in and out, each a thinner bar on the same scale
                let level = |v: Option<&f32>| v.map_or(0.0, |b| b / scale * 100.0);
                column![segments(level(m.rx.back()), down, 4.0, 16), segments(level(m.tx.back()), up, 4.0, 16)].spacing(2).into()
            } else {
                tile(down, sysmon::Graph { data: &m.rx, color: down, second: Some((&m.tx, up)), max: Some(scale), guide, cache: &m.net_cache }).into()
            };
            cells.push(column![head("Network", down, now), shown].spacing(if bars { 8 } else { 6 }).width(Length::Fill).into());
        }
        let mut grid = column![].spacing(if bars { 16 } else { 14 });
        let mut cells = cells.into_iter();
        while let Some(a) = cells.next() {
            let b: Element<'a, Message> = cells.next().unwrap_or_else(|| Space::new().width(Length::Fill).into());
            grid = grid.push(row![a, b].spacing(18));
        }
        grid.into()
    }

    /// The power profiles as a segmented switch, the active one raised (battery menu and side
    /// panel).
    fn profile_buttons(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let Some(p) = &self.power.profiles else {
            return text("No power profile service (power-profiles-daemon or tuned-ppd)").size(small).color(theme::dim()).into();
        };
        let mut buttons = row![].spacing(4);
        for name in &p.available {
            let chosen = *name == p.active;
            buttons = buttons.push(
                button(text(power::profile_label(name)).size(small + 1.0).color(if chosen { theme::text() } else { theme::soft() }).wrapping(iced::widget::text::Wrapping::None).center().width(Length::Fill))
                    .width(Length::Fill)
                    .padding([6, 2])
                    .on_press(Message::SetProfile(name.clone()))
                    .style(move |_, st| button::Style {
                        background: (chosen || matches!(st, button::Status::Hovered)).then(|| if chosen { theme::surface2() } else { theme::surface() }.into()),
                        border: Border { radius: 6.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
            );
        }
        container(buttons)
            .padding(3)
            .width(Length::Fill)
            .style(|_| container::Style { background: Some(theme::panel().into()), border: Border { color: theme::card_line(), width: 1.0, radius: 9.0.into() }, ..Default::default() })
            .into()
    }

    /// The battery menu: a card next to the battery in the bar, over a click-anywhere-to-close layer.
    fn view_power(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let label = |s: &'static str| text(s).font(theme::mono()).size(small).color(theme::dim());
        let detail = |name: &'static str, value: String| -> Element<'static, Message> {
            row![text(name).color(theme::dim()).width(Length::Fill), text(value).font(theme::mono()).color(theme::text())].align_y(Alignment::Center).into()
        };

        let mut body = column![].spacing(12);
        match &self.power.battery {
            None => body = body.push(text("No battery found").color(theme::dim())),
            Some(b) => {
                let shown = self.battery_percent(b);
                let colour = battery_colour(shown, b, self.power_cfg.low_threshold);
                let (state, when) = battery_state(b);
                body = body.push(
                    row![
                        text(format!("{shown:.0}%")).font(theme::mono()).size(30).color(colour),
                        column![
                            text(state).color(theme::text()),
                            text(when.unwrap_or_else(|| if b.state == "discharging" { "Working out time left…".into() } else { String::new() }))
                                .size(small)
                                .color(theme::dim()),
                        ]
                        .spacing(2),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                );
                body = body.push(segments(shown, colour, 8.0, 10));

                let mut details = column![].spacing(7);
                details = details.push(detail(
                    "Charge",
                    match b.charge_limit {
                        Some(l) => format!("{shown:.0}% · limit {l}%"),
                        None => format!("{shown:.0}%"),
                    },
                ));
                if let Some(r) = b.rate.filter(|r| *r > 0.05) {
                    details = details.push(detail(if b.state == "charging" { "Charging at" } else { "Power draw" }, format!("{r:.1} W")));
                }
                if let Some(h) = b.health {
                    details = details.push(detail("Health", format!("{h:.0}%")));
                }
                match (b.energy, b.energy_full, b.energy_full_design) {
                    (_, Some(full), Some(design)) => details = details.push(detail("Capacity", format!("{full:.1} of {design:.1} Wh"))),
                    (_, Some(full), None) => details = details.push(detail("Capacity", format!("{full:.1} Wh"))),
                    _ => {}
                }
                if let Some(t) = b.temperature {
                    details = details.push(detail("Temperature", format!("{t:.1} °C")));
                }
                body = body.push(details);
            }
        }

        body = body.push(container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line())));
        body = body.push(label("POWER PROFILE"));
        body = body.push(self.profile_buttons());
        if let Some(e) = &self.power_error {
            body = body.push(text(e.clone()).size(small).color(theme::error()));
        }

        self.popup(body.into(), 380.0, Message::ClosePower)
    }

    /// The power menu: lock, suspend, hibernate, log out, restart, shut down.
    /// Lock, suspend, (hibernate,) log out, restart, shut down.
    fn session_actions(&self) -> Vec<SessionAction> {
        let mut actions = vec![SessionAction::Lock, SessionAction::Suspend];
        if self.can_hibernate {
            actions.push(SessionAction::Hibernate);
        }
        actions.extend([SessionAction::Logout, SessionAction::Reboot, SessionAction::Shutdown]);
        actions
    }

    /// The session actions as a row of tiles inside the search (its power button).
    fn search_power_tiles(&self) -> Element<'_, Message> {
        let glyphs = icons::of(self.config.icons);
        let mut tiles = row![].spacing(8);
        for a in self.session_actions() {
            let asking = self.session_confirm == Some(a);
            let colour = if asking { theme::error() } else { theme::text() };
            tiles = tiles.push(
                button(
                    column![
                        svg(svg::Handle::from_memory(a.icon(glyphs))).width(24).height(24).style(move |_, _| svg::Style { color: Some(colour) }),
                        text(if asking { format!("{}?", a.label()) } else { a.label().to_string() }).color(colour).center(),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::FillPortion(1))
                .padding([14, 6])
                .on_press(Message::Session(a))
                .style(move |_, st| button::Style {
                    background: Some(
                        if asking {
                            Color { a: 0.12, ..theme::error() }
                        } else if matches!(st, button::Status::Hovered) {
                            theme::surface2()
                        } else {
                            theme::surface()
                        }
                        .into(),
                    ),
                    border: Border { color: if asking { theme::error() } else { theme::line() }, width: 1.0, radius: 10.0.into() },
                    ..Default::default()
                }),
            );
        }
        let hint = if self.session_confirm.is_some() { "Click again to confirm · type to go back" } else { "Log out, restart and shut down ask you to click twice · type to go back" };
        column![tiles, text(hint).size(theme::SIZE - 2.0).color(theme::dim())].spacing(8).padding([6, 4]).into()
    }

    fn view_session(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let actions = self.session_actions();
        let glyphs = icons::of(self.config.icons);
        let mut body = column![].spacing(2);
        for (i, a) in actions.into_iter().enumerate() {
            if i > 0 && a == SessionAction::Logout {
                body = body.push(container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line())));
            }
            let asking = self.session_confirm == Some(a);
            let (title, sub) = if asking { (format!("{}?", a.label()), "Click again to confirm, Esc to cancel") } else { (a.label().to_string(), a.hint()) };
            body = body.push(
                button(
                    row![
                        svg(svg::Handle::from_memory(a.icon(glyphs)))
                            .width(18)
                            .height(18)
                            .style(move |_, _| svg::Style { color: Some(if asking { theme::error() } else { theme::text() }) }),
                        column![
                            text(title).color(if asking { theme::error() } else { theme::text() }),
                            text(sub).size(small).color(theme::dim()),
                        ]
                        .spacing(2),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .on_press(Message::Session(a))
                .style(move |_, st| button::Style {
                    background: Some(
                        if asking {
                            Color { a: 0.12, ..theme::error() }
                        } else if matches!(st, button::Status::Hovered) {
                            theme::surface2()
                        } else {
                            Color::TRANSPARENT
                        }
                        .into(),
                    ),
                    border: Border { color: if asking { theme::error() } else { Color::TRANSPARENT }, width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                }),
            );
        }
        self.popup(body.into(), 300.0, Message::CloseSession)
    }

    /// The calendar: the time and date, and a month grid (weeks from Monday) to page through.
    fn view_calendar(&self) -> Element<'_, Message> {
        use chrono::Datelike;
        let small = theme::SIZE - 2.0;
        let now = chrono::Local::now();
        let today = now.date_naive();
        let first = self.cal_month.unwrap_or_else(|| today.with_day(1).unwrap());
        let this_month = first.year() == today.year() && first.month() == today.month();

        let nav = |t: &'static str, m: Message| -> Element<'static, Message> {
            button(text(t).size(theme::SIZE + 2.0).color(theme::text()).center().width(Length::Fill))
                .width(30)
                .padding([2, 0])
                .on_press(m)
                .style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                })
                .into()
        };
        let mut header = row![text(first.format("%B %Y").to_string()).color(theme::text()).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
        if !this_month {
            header = header.push(
                button(text("Today").size(small + 1.0).color(theme::text())).padding([3, 10]).on_press(Message::CalShift(0)).style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                }),
            );
        }
        header = header.push(nav("‹", Message::CalShift(-1))).push(nav("›", Message::CalShift(1)));

        const CELL: f32 = 38.0;
        const WEEK_COL: f32 = 30.0;
        let week_start = self.config.week_start.weekday();
        let weeks = self.config.week_numbers;
        let mut head = row![];
        if weeks {
            head = head.push(text("Wk").font(theme::mono()).size(small - 1.0).color(Color { a: 0.6, ..theme::dim() }).center().width(WEEK_COL));
        }
        for i in 0..7 {
            let wd = (0..i).fold(week_start, |d, _| d.succ());
            let name = &wd.to_string()[..2];
            head = head.push(text(name.to_string()).font(theme::mono()).size(small).color(theme::dim()).center().width(CELL));
        }
        let mut grid = column![head].spacing(2);
        let back = (first.weekday().num_days_from_monday() as i64 - week_start.num_days_from_monday() as i64).rem_euclid(7);
        let start = first - chrono::Duration::days(back);
        for week in 0..6 {
            let mut r = row![];
            if weeks {
                // ISO weeks run Monday to Sunday; the row's middle day decides its number
                let n = (start + chrono::Duration::days(week * 7 + 3)).iso_week().week();
                r = r.push(
                    container(text(n.to_string()).font(theme::mono()).size(small - 1.0).color(Color { a: 0.6, ..theme::dim() }))
                        .center_x(WEEK_COL)
                        .center_y(32),
                );
            }
            for d in 0..7 {
                let day = start + chrono::Duration::days(week * 7 + d);
                let in_month = day.month() == first.month();
                let is_today = day == today;
                let weekend = matches!(day.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun);
                let color = if is_today {
                    theme::panel()
                } else if !in_month {
                    Color { a: 0.35, ..theme::dim() }
                } else if weekend {
                    theme::dim()
                } else {
                    theme::text()
                };
                r = r.push(
                    container(text(day.day().to_string()).font(theme::mono()).size(small + 1.0).color(color))
                        .center(CELL)
                        .height(32)
                        .style(move |_| container::Style {
                            background: is_today.then(|| theme::accent().into()),
                            border: Border { radius: 16.0.into(), ..Default::default() },
                            ..Default::default()
                        }),
                );
            }
            grid = grid.push(r);
        }

        let body = column![
            column![
                text(now.format(self.config.time_format()).to_string()).font(theme::mono()).size(30).color(theme::accent()),
                text(now.format("%A %-d %B %Y").to_string()).color(theme::dim()),
            ]
            .spacing(2),
            container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line())),
            header,
            grid,
        ]
        .spacing(12);
        let body = match (&self.weather, self.weather_cfg.enabled) {
            (Some(Ok(_)), true) => body.push(container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line()))).push(self.forecast_row(5)),
            _ => body,
        };
        self.popup(body.into(), CELL * 7.0 + if weeks { WEEK_COL } else { 0.0 } + 32.0, Message::CloseCalendar)
    }

    /// The network menu: Wi-Fi on or off, the network in use, and the others nearby to join.
    /// The Wi-Fi networks to pick from, with a password field for the one being joined
    /// (the bar's network menu and the overview's side panel).
    fn wifi_networks(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let label = |s: &'static str| text(s).font(theme::mono()).size(small).color(theme::dim());
        let glyphs = icons::of(self.config.icons);
        let glyph = move |bytes: &'static [u8], color: Color| -> Element<'static, Message> {
            svg(svg::Handle::from_memory(bytes)).width(16).height(16).style(move |_, _| svg::Style { color: Some(color) }).into()
        };
        let small_btn = |t: &'static str, on: Option<Message>| -> Element<'static, Message> {
            let b = button(text(t).size(small + 1.0).color(theme::text())).padding([5, 10]).style(|_, st| button::Style {
                background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
            match on {
                Some(m) => b.on_press(m).into(),
                None => b.into(),
            }
        };
        let d = &self.net;
        let mut body = column![].spacing(10);
        body = body.push(
            row![
                label("NETWORKS").width(Length::Fill),
                small_btn(if self.net_scanning { "Scanning…" } else { "Scan" }, (!self.net_scanning).then_some(Message::NetScan)),
            ]
            .align_y(Alignment::Center),
        );
        let others: Vec<&network::Network> = d.networks.iter().filter(|n| !n.in_use).take(8).collect();
        if others.is_empty() {
            body = body.push(text(if self.net_scanning { "Looking for networks…" } else { "No other networks found" }).size(small + 1.0).color(theme::dim()));
        }
        let mut list = column![].spacing(2);
        for n in others {
            let note = if n.saved {
                "Saved"
            } else if n.secure {
                "Secured"
            } else {
                "Open"
            };
            list = list.push(
                button(
                    row![
                        glyph(glyphs.wifi(Some(n.signal), true), theme::dim()),
                        text(truncate(&n.ssid, 30)).color(theme::text()).width(Length::Fill),
                        text(note).size(small).color(theme::dim()),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 8])
                .on_press(Message::NetPick(n.clone()))
                .style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                    border: Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                }),
            );
            if self.net_password_for.as_deref() == Some(n.ssid.as_str()) {
                let ssid = n.ssid.clone();
                let pw = self.net_password.clone();
                let connect = (!pw.is_empty()).then(|| Message::NetCmd(network::Cmd::Connect { ssid: ssid.clone(), password: Some(pw.clone()) }));
                let mut input = text_input("Password", &self.net_password)
                    .id(WIFI_PW_ID)
                    .secure(true)
                    .on_input(Message::NetPassword)
                    .font(theme::font())
                    .padding([6, 8])
                    .style(|_, st| text_input::Style {
                        background: theme::surface().into(),
                        border: Border {
                            color: if matches!(st, text_input::Status::Focused { .. }) { theme::accent() } else { theme::line() },
                            width: 1.0,
                            radius: 6.0.into(),
                        },
                        icon: theme::dim(),
                        placeholder: theme::dim(),
                        value: theme::text(),
                        selection: Color { a: 0.4, ..theme::accent() },
                    });
                if let Some(m) = connect.clone() {
                    input = input.on_submit(m);
                }
                list = list.push(
                    row![input, small_btn("Connect", connect), small_btn("Cancel", Some(Message::NetCancel))]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .padding(iced::Padding { left: 34.0, right: 0.0, top: 2.0, bottom: 6.0 }),
                );
            }
        }
        body = body.push(list);
        body.into()
    }

    fn view_network(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let glyphs = icons::of(self.config.icons);
        let glyph = move |bytes: &'static [u8], color: Color| -> Element<'static, Message> {
            svg(svg::Handle::from_memory(bytes)).width(16).height(16).style(move |_, _| svg::Style { color: Some(color) }).into()
        };
        let small_btn = |t: &'static str, on: Option<Message>| -> Element<'static, Message> {
            let b = button(text(t).size(small + 1.0).color(theme::text())).padding([5, 10]).style(|_, st| button::Style {
                background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                ..Default::default()
            });
            match on {
                Some(m) => b.on_press(m).into(),
                None => b.into(),
            }
        };
        let divider = || container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line()));
        let d = &self.net;
        let on = d.wifi.enabled;

        let mut body = column![
            row![
                text("Wi-Fi").size(theme::SIZE + 2.0).color(theme::text()).width(Length::Fill),
                toggler(on).on_toggle(|b| Message::NetCmd(network::Cmd::Radio(b))).size(20.0).style(|_, st| {
                    let on = matches!(st, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
                    toggler::Style {
                        background: if on { theme::accent() } else { theme::line() }.into(),
                        background_border_width: 0.0,
                        background_border_color: Color::TRANSPARENT,
                        foreground: if on { theme::panel() } else { theme::dim() }.into(),
                        foreground_border_width: 0.0,
                        foreground_border_color: Color::TRANSPARENT,
                        text_color: None,
                        border_radius: None,
                        padding_ratio: 0.1,
                    }
                }),
            ]
            .align_y(Alignment::Center)
        ]
        .spacing(10);

        if d.wifi.wired {
            body = body.push(text("Ethernet connected").size(small + 1.0).color(theme::dim()));
        }
        if let Some((ssid, signal)) = &d.wifi.connected {
            let mut info = format!("Connected · {signal}%");
            if let Some(ip) = &d.ip {
                info.push_str(&format!(" · {ip}"));
            }
            body = body.push(
                row![
                    glyph(glyphs.wifi(Some(*signal), true), theme::accent()),
                    column![text(truncate(ssid, 30)).color(theme::text()), text(info).font(theme::mono()).size(small).color(theme::dim())]
                        .spacing(2)
                        .width(Length::Fill),
                    small_btn("Disconnect", d.device.clone().map(|dev| Message::NetCmd(network::Cmd::Disconnect(dev)))),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        } else if on {
            body = body.push(text("Not connected").size(small + 1.0).color(theme::dim()));
        }

        if on {
            body = body.push(divider());
            body = body.push(self.wifi_networks());
        }
        if let Some(b) = &self.net_busy {
            body = body.push(text(b.clone()).size(small + 1.0).color(theme::accent()));
        }
        if let Some(e) = &self.net_error {
            body = body.push(text(e.clone()).size(small + 1.0).color(theme::error()));
        }
        body = body.push(divider());
        body = body.push(row![Space::new().width(Length::Fill), small_btn("Network settings", Some(Message::NetSettings))]);
        self.popup(body.into(), 380.0, Message::CloseNetwork)
    }

    /// The Bluetooth menu: on and off, then the same device list as the overview's side panel.
    fn view_bluetooth(&self) -> Element<'_, Message> {
        let on = self.bt.powered;
        let header = row![
            text("Bluetooth").size(theme::SIZE + 2.0).color(theme::text()).width(Length::Fill),
            toggler(on).on_toggle(|b| Message::BtCmd(bluetooth::Cmd::Power(b))).size(20.0).style(|_, st| {
                let on = matches!(st, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
                toggler::Style {
                    background: if on { theme::accent() } else { theme::line() }.into(),
                    background_border_width: 0.0,
                    background_border_color: Color::TRANSPARENT,
                    foreground: if on { theme::panel() } else { theme::dim() }.into(),
                    foreground_border_width: 0.0,
                    foreground_border_color: Color::TRANSPARENT,
                    text_color: None,
                    border_radius: None,
                    padding_ratio: 0.1,
                }
            }),
        ]
        .align_y(Alignment::Center);
        let list = scrollable(self.pane_bluetooth()).height(Length::Shrink);
        self.popup(column![header, list].spacing(12).into(), 380.0, Message::CloseBluetoothMenu)
    }

    /// The volume menu: output and input device, volume and mute, and each app's volume.
    fn view_volume(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let label = |s: &'static str| text(s).font(theme::mono()).size(small).color(theme::dim());
        let glyphs = icons::of(self.config.icons);
        // as loud as the Sound page allows
        let top = self.config.volume_max.clamp(100, 150) as f32;
        let vol_slider = move |v: u8, muted: bool, f: Box<dyn Fn(u8) -> audio::Cmd>| -> Element<'static, Message> {
            row![
                slider(0.0..=top, v as f32, move |x| Message::Audio(f(x.round() as u8), false))
                    .step(1.0_f32)
                    .on_release(Message::AudioSettled)
                    .width(Length::Fill)
                    .style(move |_, _| slider::Style {
                        rail: slider::Rail {
                            backgrounds: (if muted { theme::dim() } else { theme::accent() }.into(), theme::line().into()),
                            width: 4.0,
                            border: Border { radius: 2.0.into(), ..Default::default() },
                        },
                        handle: slider::Handle {
                            shape: slider::HandleShape::Circle { radius: 7.0 },
                            background: if muted { theme::dim() } else { theme::accent() }.into(),
                            border_width: 2.0,
                            border_color: theme::panel(),
                        },
                    }),
                text(format!("{v}")).font(theme::mono()).size(small + 1.0).color(if muted { theme::dim() } else { theme::text() }).width(30).align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        };
        // mute button: the bar's volume icon for outputs and apps, a label for the microphone
        let mute_btn = |content: Element<'static, Message>, on: Message| -> Element<'static, Message> {
            button(container(content).center_x(Length::Fill))
                .width(40)
                .padding([5, 0])
                .on_press(on)
                .style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                })
                .into()
        };
        let speaker = move |v: u8, muted: bool| -> Element<'static, Message> {
            svg(svg::Handle::from_memory(glyphs.volume(v, muted)))
                .width(16)
                .height(16)
                .style(move |_, _| svg::Style { color: Some(if muted { theme::dim() } else { theme::accent() }) })
                .into()
        };
        let picker = |devices: &[audio::Device], current: &str, f: fn(String) -> audio::Cmd| -> Element<'static, Message> {
            let chosen = devices.iter().find(|d| d.name == current).or(devices.first());
            if devices.len() < 2 {
                return text(chosen.map(|d| d.description.clone()).unwrap_or_else(|| "None".into())).color(theme::text()).into();
            }
            let pairs: Vec<(String, String)> = devices.iter().map(|d| (d.description.clone(), d.name.clone())).collect();
            let options: Vec<String> = pairs.iter().map(|p| p.0.clone()).collect();
            pick_list(options, chosen.map(|d| d.description.clone()), move |desc| {
                let name = pairs.iter().find(|p| p.0 == desc).map(|p| p.1.clone()).unwrap_or_default();
                Message::Audio(f(name), true)
            })
            .font(theme::font())
            .width(Length::Fill)
            .padding([6, 10])
            .style(|_, st| pick_list::Style {
                text_color: theme::text(),
                placeholder_color: theme::dim(),
                handle_color: theme::dim(),
                background: theme::surface().into(),
                border: Border {
                    color: if matches!(st, pick_list::Status::Opened { .. } | pick_list::Status::Hovered) { theme::accent() } else { theme::line() },
                    width: 1.0,
                    radius: 6.0.into(),
                },
            })
            .menu_style(|_| iced::overlay::menu::Style {
                background: theme::surface().into(),
                border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                text_color: theme::text(),
                selected_text_color: theme::on_accent(),
                selected_background: theme::accent().into(),
                shadow: Default::default(),
            })
            .into()
        };
        let divider = || container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line()));

        let a = &self.audio;
        let mut body = column![label("OUTPUT")].spacing(10);
        match a.sink() {
            None => body = body.push(text("No output device").color(theme::dim())),
            Some(d) => {
                let (name, v, m) = (d.name.clone(), d.volume, d.muted);
                body = body.push(picker(&a.sinks, &a.default_sink, audio::Cmd::DefaultSink));
                let n2 = name.clone();
                body = body.push(
                    row![
                        mute_btn(speaker(v, m), Message::Audio(audio::Cmd::SinkMute(name, !m), true)),
                        vol_slider(v, m, Box::new(move |x| audio::Cmd::SinkVolume(n2.clone(), x)))
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
            }
        }
        body = body.push(divider()).push(label("INPUT"));
        match a.source() {
            None => body = body.push(text("No microphone").color(theme::dim())),
            Some(d) => {
                let (name, v, m) = (d.name.clone(), d.volume, d.muted);
                body = body.push(picker(&a.sources, &a.default_source, audio::Cmd::DefaultSource));
                let n2 = name.clone();
                let mic = text(if m { "OFF" } else { "MIC" }).font(theme::mono()).size(small).color(if m { theme::error() } else { theme::accent() });
                body = body.push(
                    row![
                        mute_btn(mic.into(), Message::Audio(audio::Cmd::SourceMute(name, !m), true)),
                        vol_slider(v, m, Box::new(move |x| audio::Cmd::SourceVolume(n2.clone(), x)))
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
            }
        }
        if !a.streams.is_empty() {
            body = body.push(divider()).push(label("APPS"));
            for st in &a.streams {
                let (i, v, m) = (st.index, st.volume, st.muted);
                body = body.push(text(truncate(&st.app, 40)).size(small + 1.0).color(theme::text()));
                body = body.push(
                    row![
                        mute_btn(speaker(v, m), Message::Audio(audio::Cmd::StreamMute(i, !m), true)),
                        vol_slider(v, m, Box::new(move |x| audio::Cmd::StreamVolume(i, x)))
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
            }
        }
        self.popup(body.into(), 360.0, Message::CloseVolume)
    }

    /// A menu card next to the bar's right end (its status icons), over a transparent layer
    /// that closes it when clicked.
    /// Screenshot or Record, then Screen, Window and Area buttons that take one or start one; under
    /// them the latest screenshots (click one to open it), or the recording's sound. While a
    /// recording is going: how long, and Stop.
    fn shot_panel(&self, compact: bool) -> Element<'_, Message> {
        let glyphs = icons::of(self.config.icons);
        let small = theme::SIZE - 2.0;
        let video = self.record_mode || self.recording.is_some();
        let link = |label: &'static str, msg: Message| {
            button(text(label).size(small).color(theme::accent())).padding([2, 6]).on_press(msg).style(|_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                border: Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            })
        };
        let kind_btn = |k: screenshot::Kind| -> Element<'_, Message> {
            let label = text(k.label()).size(theme::SIZE).color(theme::text());
            let glyph: Element<'_, Message> =
                if video { recording_ring() } else { svg(svg::Handle::from_memory(glyphs.camera)).width(20).height(20).style(|_, _| svg::Style { color: Some(theme::accent()) }).into() };
            let inner: Element<'_, Message> = if compact {
                container(label).center_x(Length::Fill).into()
            } else {
                column![glyph, label].spacing(6).align_x(Alignment::Center).width(Length::Fill).into()
            };
            button(inner)
                .width(Length::Fill)
                .padding(if compact { [7, 6] } else { [12, 6] })
                .on_press(if video { Message::Record(k) } else { Message::Screenshot(k) })
                .style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                })
                .into()
        };
        let mode = segmented(vec![("Screenshot", !video, Message::ShotMode(false)), ("Record", video, Message::ShotMode(true))]);
        let mut body = column![mode].spacing(10);
        match &self.recording {
            Some(r) => {
                body = body.push(
                    row![
                        recording_dot(),
                        text(format!("Recording  {}", record::elapsed(r.started))).font(theme::mono()).size(theme::SIZE).color(theme::text()).width(Length::Fill),
                        button(text("Stop").size(theme::SIZE).color(theme::panel())).padding([6, 16]).on_press(Message::RecordStop).style(|_, st| button::Style {
                            background: Some(if matches!(st, button::Status::Hovered) { theme::error().scale_alpha(0.85) } else { theme::error() }.into()),
                            border: Border { radius: 8.0.into(), ..Default::default() },
                            ..Default::default()
                        }),
                    ]
                    .spacing(10)
                    .padding([if compact { 4 } else { 10 }, 4])
                    .align_y(Alignment::Center),
                );
            }
            None => body = body.push(row![kind_btn(screenshot::Kind::Screen), kind_btn(screenshot::Kind::Window), kind_btn(screenshot::Kind::Area)].spacing(8)),
        }
        if video {
            body = body.push(
                row![
                    checkbox(self.config.record_sound).label("Record sound").on_toggle(Message::RecordSound).size(16).text_size(small).style(|_, st| {
                        let on = matches!(st, checkbox::Status::Active { is_checked: true } | checkbox::Status::Hovered { is_checked: true });
                        checkbox::Style {
                            background: if on { theme::accent() } else { theme::surface() }.into(),
                            icon_color: theme::panel(),
                            border: Border { color: if on { theme::accent() } else { theme::line() }, width: 1.0, radius: 4.0.into() },
                            text_color: Some(theme::dim()),
                        }
                    }),
                    Space::new().width(Length::Fill),
                    link("Open folder", Message::RecordsFolder),
                ]
                .align_y(Alignment::Center),
            );
            return body.into();
        }
        if !self.shots.is_empty() {
            let mut thumbs = row![].spacing(8);
            for shot in &self.shots {
                thumbs = thumbs.push(
                    button(image(shot.thumb.clone()).content_fit(iced::ContentFit::Cover).width(Length::Fill).height(if compact { 58 } else { 72 }))
                        .width(Length::FillPortion(1))
                        .padding(0)
                        .on_press(Message::ShotOpen(shot.file.clone()))
                        .style(|_, st| button::Style {
                            border: Border {
                                color: if matches!(st, button::Status::Hovered) { theme::accent() } else { theme::line() },
                                width: 1.0,
                                radius: 6.0.into(),
                            },
                            ..Default::default()
                        }),
                );
            }
            // keep the thumbnails the same width when there are fewer than SHOTS
            for _ in self.shots.len()..SHOTS {
                thumbs = thumbs.push(Space::new().width(Length::FillPortion(1)));
            }
            body = body.push(thumbs);
        }
        body = body.push(
            row![
                text(if self.shots.is_empty() { "Screenshots are saved and copied" } else { "Saved and copied" }).size(small).color(theme::dim()).width(Length::Fill),
                link("Open folder", Message::ShotsFolder),
            ]
            .align_y(Alignment::Center),
        );
        body.into()
    }

    /// The newest `n` clipboard entries: click one to copy it again, × to forget it.
    fn clip_list(&self, n: usize) -> Element<'_, Message> {
        if self.clips.is_empty() {
            return container(text("Text and images you copy show up here").size(theme::SIZE - 1.0).color(theme::dim())).padding([6, 6]).into();
        }
        let mut list = column![].spacing(2);
        for c in self.clips.iter().take(n) {
            let what: Element<'_, Message> = match &c.content {
                clipboard::Content::Text(t) => text(clipboard::one_line(t, 120)).size(theme::SIZE).color(theme::text()).wrapping(iced::widget::text::Wrapping::None).width(Length::Fill).into(),
                clipboard::Content::Image { picture, .. } => row![
                    container(image(picture.clone()).content_fit(iced::ContentFit::Cover).width(56).height(32)).style(|_| container::Style {
                        border: Border { color: theme::line(), width: 1.0, radius: 4.0.into() },
                        ..Default::default()
                    }),
                    text("Image").size(theme::SIZE).color(theme::dim()),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .into(),
            };
            let line = row![
                container(what).width(Length::Fill).clip(true),
                text(ago(c.time)).font(theme::mono()).size(theme::SIZE - 2.0).color(theme::dim()),
                button(text("×").size(theme::SIZE + 1.0).color(theme::dim()).center()).width(22).height(22).padding(0).on_press(Message::ClipRemove(c.id)).style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                    border: Border { radius: 11.0.into(), ..Default::default() },
                    ..Default::default()
                }),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            list = list.push(button(line).width(Length::Fill).padding([6, 8]).on_press(Message::ClipCopy(c.id)).style(|_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                border: Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }));
        }
        if self.clips.len() > n {
            let more = self.clips.len() - n;
            list = list.push(container(text(format!("{more} more: Super+V")).size(theme::SIZE - 2.0).color(theme::dim())).padding([4, 8]));
        }
        list.into()
    }

    /// The bar's notifications menu: do not disturb in the heading, then the side panel's list
    /// (grouped by app; click a group for its notifications), and Clear all.
    fn view_notes_menu(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let dnd = self.config.notify_dnd;
        let head = row![text("NOTIFICATIONS").font(theme::mono()).size(small).color(theme::dim()).width(Length::Fill), dnd_switch(dnd)].align_y(Alignment::Center);
        let mut body = column![container(head).padding(iced::Padding { left: 8.0, bottom: 4.0, ..Default::default() })].spacing(8);
        if dnd {
            body = body.push(
                container(text("Pop-ups are off. Notifications still collect here; urgent ones still show.").size(theme::SIZE - 1.0).color(theme::text()))
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(|_| container::Style { background: Some(Color { a: 0.12, ..theme::accent() }.into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() }),
            );
        }
        body = body.push(container(scrollable(self.notes_panel()).height(Length::Shrink)).max_height(560));
        if self.notes.len() > 1 && self.notes_group.is_none() {
            body = body.push(row![
                Space::new().width(Length::Fill),
                button(text("Clear all").size(small).color(theme::accent())).padding([2, 6]).on_press(Message::NotesClear).style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                    border: Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                }),
            ]);
        }
        self.popup(body.into(), 400.0, Message::CloseNotesMenu)
    }

    fn view_clip_menu(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let mut head = row![text("CLIPBOARD").font(theme::mono()).size(small).color(theme::dim()).width(Length::Fill)].align_y(Alignment::Center);
        if !self.clips.is_empty() {
            head = head.push(button(text("Clear").size(small).color(theme::accent())).padding([2, 6]).on_press(Message::ClipClear).style(|_, st| button::Style {
                background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                border: Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }));
        }
        let body = column![
            container(head).padding(iced::Padding { left: 8.0, bottom: 4.0, ..Default::default() }),
            container(scrollable(self.clip_list(clipboard::KEEP)).height(Length::Shrink)).max_height(560),
        ]
        .spacing(4);
        self.popup(body.into(), 380.0, Message::CloseClipMenu)
    }

    /// What UDisks says about the drives: the list, and a toast for one mounted by itself.
    fn on_drives(&mut self, e: drives::Event) -> Task<Message> {
        let g = icons::of(self.config.icons);
        match e {
            drives::Event::Volumes(v) => {
                self.drives = v;
                // the menu closes with the last drive
                if self.drives.is_empty() && self.drives_menu.is_some() {
                    return self.update(Message::CloseDrivesMenu);
                }
                Task::none()
            }
            drives::Event::Mounted(v) if self.config.notify_drives => {
                self.tern_toast(format!("{} is ready", v.name), format!("{}, {}: open it from the drive in the bar", v.kind, drives::size(v.size)), g.drive)
            }
            drives::Event::Mounted(_) => Task::none(),
            drives::Event::Failed(name, err) => self.tern_toast(format!("Couldn't open {name}"), err, g.drive),
        }
    }

    /// The bar's drives menu: each drive with its volumes, to open, mount or remove.
    fn view_drives_menu(&self) -> Element<'_, Message> {
        let small = theme::SIZE - 2.0;
        let g = icons::of(self.config.icons);
        let flat = |label: &'static str, on: Option<Message>, accent: bool| {
            button(text(label).size(small + 1.0).color(if on.is_none() { theme::dim() } else if accent { theme::accent() } else { theme::text() }))
                .padding([4, 10])
                .on_press_maybe(on)
                .style(|_, st| button::Style {
                    background: Some(if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                    border: Border { color: theme::line(), width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                })
        };
        let busy = self.drives_busy.is_some();
        let mut list = column![].spacing(8);
        let mut drive_order: Vec<&str> = Vec::new();
        for v in &self.drives {
            if !drive_order.contains(&v.drive.as_str()) {
                drive_order.push(&v.drive);
            }
        }
        for d in drive_order {
            let vols: Vec<&drives::Volume> = self.drives.iter().filter(|v| v.drive == d).collect();
            let first = vols[0];
            let working = self.drives_busy.as_deref() == Some(d) || vols.iter().any(|v| self.drives_busy.as_deref() == Some(v.path.as_str()));
            let mut card = column![].spacing(8);
            for v in &vols {
                let sub = match &v.mount {
                    Some(at) => format!("{} · {}", drives::size(v.size), at),
                    None => format!("{} · not mounted", drives::size(v.size)),
                };
                let mut line = row![
                    svg(svg::Handle::from_memory(g.drive)).width(20).height(20).style(|_, _| svg::Style { color: Some(theme::accent()) }),
                    column![
                        text(truncate(&v.name, 32)).color(theme::text()),
                        text(truncate_middle(&sub, 44)).font(theme::mono()).size(small).color(theme::dim()).wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                line = match &v.mount {
                    Some(at) => line.push(flat("Open", (!busy).then(|| Message::DriveOpen(at.clone())), true)),
                    None => line.push(flat("Mount", (!busy).then(|| Message::DriveMount(v.path.clone())), true)),
                };
                card = card.push(line);
            }
            // the drive as a whole: take it away safely
            let can_remove = first.power_off || first.eject;
            let any_mounted = vols.iter().any(|v| v.mount.is_some());
            let action: Element<'_, Message> = if working {
                text("Working…").size(small).color(theme::dim()).into()
            } else if can_remove {
                flat(if first.eject && !first.power_off { "Eject" } else { "Safely remove" }, (!busy).then(|| Message::DriveRemove(d.to_string())), false).into()
            } else if any_mounted {
                let p = vols.iter().find(|v| v.mount.is_some()).map(|v| v.path.clone()).unwrap_or_default();
                flat("Unmount", (!busy).then(|| Message::DriveUnmount(p)), false).into()
            } else {
                Space::new().into()
            };
            card = card.push(row![text(first.kind).font(theme::mono()).size(small).color(theme::dim()).width(Length::Fill), action].align_y(Alignment::Center));
            list = list.push(container(card).padding(12).width(Length::Fill).style(|_| container::Style {
                background: Some(theme::surface().into()),
                border: Border { color: theme::line(), width: 1.0, radius: 10.0.into() },
                ..Default::default()
            }));
        }
        let mut body = column![text("DRIVES").font(theme::mono()).size(small).color(theme::dim()), list].spacing(10);
        if let Some(e) = &self.drives_error {
            body = body.push(text(e.clone()).size(small).color(theme::error()));
        }
        self.popup(body.into(), 380.0, Message::CloseDrivesMenu)
    }

    fn view_shot_menu(&self) -> Element<'_, Message> {
        self.popup(self.shot_panel(false), 340.0, Message::CloseShotMenu)
    }

    /// Show the first waiting polkit request and start checking for it (the dialog opens if it
    /// isn't open), or close the dialog when none are left.
    fn pk_start(&mut self) -> Task<Message> {
        static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let Some(r) = self.pk_queue.first() else {
            self.pk = PkState::default();
            return match self.pk_window.take() {
                Some(id) => Task::done(Message::RemoveWindow(id)),
                None => Task::none(),
            };
        };
        let user = r.users.get(self.pk.user).or(r.users.first()).map(|u| u.name.clone()).unwrap_or_default();
        let (session, steps) = polkit::authenticate(user, r.cookie.clone());
        let generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.pk.generation = generation;
        self.pk.session = Some(session);
        self.pk.prompt = None;
        self.pk.info = None;
        self.pk.answered = false;
        self.pk.busy = self.pk.queued.is_some();
        let run = Task::run(steps, move |s| Message::PkStep(generation, s));
        if self.pk_window.is_some() {
            return Task::batch([run, iced_runtime::widget::operation::focus(PK_INPUT_ID)]);
        }
        let (id, open) = Message::layershell_open(NewLayerShellSettings {
            size: Some((0, 0)),
            layer: Layer::Overlay,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            exclusive_zone: Some(-1),
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            output_option: OutputOption::Active,
            events_transparent: false,
            namespace: Some("tern-polkit".into()),
        });
        self.pk_window = Some(id);
        Task::batch([open, run])
    }

    /// Open the permission dialog for the first question waiting, or close it when none are.
    fn access_show(&mut self) -> Task<Message> {
        // a fingerprint check for the question showing, and only that one
        let showing = self.access_queue.first().map(|a| a.id);
        let mut finger = Task::none();
        if self.access_finger.as_ref().map(|(id, _)| *id) != showing {
            if let Some((_, h)) = self.access_finger.take() {
                h.abort();
            }
            self.access_finger_step = None;
            if let Some(id) = showing {
                let (task, handle) = Task::run(fingerprint::verify(), move |s| Message::AccessFinger(id, s)).abortable();
                self.access_finger = Some((id, handle));
                finger = task;
            }
        }
        if self.access_queue.is_empty() {
            return match self.access_window.take() {
                Some(id) => Task::done(Message::RemoveWindow(id)),
                None => Task::none(),
            };
        }
        if self.access_window.is_some() {
            return finger;
        }
        let (id, open) = Message::layershell_open(NewLayerShellSettings {
            size: Some((0, 0)),
            layer: Layer::Overlay,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            exclusive_zone: Some(-1),
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            output_option: OutputOption::Active,
            events_transparent: false,
            namespace: Some("tern-access".into()),
        });
        self.access_window = Some(id);
        Task::batch([open, finger])
    }

    /// "Allow Spotify to use the camera?": the question for the app asking.
    fn view_access(&self) -> Element<'_, Message> {
        let Some(a) = self.access_queue.first() else { return Space::new().into() };
        let small = theme::SIZE - 2.0;
        let icon: Element<'_, Message> = if a.app_id.is_empty() {
            let glyphs = icons::of(self.config.icons);
            container(svg(svg::Handle::from_memory(glyphs.lock)).width(26).height(26).style(|_, _| svg::Style { color: Some(theme::accent()) }))
                .center(48)
                .style(|_| container::Style {
                    background: Some(Color { a: 0.14, ..theme::accent() }.into()),
                    border: Border { radius: 24.0.into(), ..Default::default() },
                    ..Default::default()
                })
                .into()
        } else {
            app_icon(&self.apps, &a.app_id, 48.0)
        };
        let mut words = column![text(a.title.clone()).size(theme::SIZE + 5.0).color(theme::text())].spacing(6);
        if !a.subtitle.is_empty() {
            words = words.push(text(a.subtitle.clone()).size(theme::SIZE).color(theme::text()));
        }
        if !a.body.is_empty() {
            words = words.push(text(a.body.clone()).size(small + 1.0).color(theme::dim()));
        }
        let mut body = column![icon, words].spacing(16).align_x(Alignment::Center);
        // the portal's checkboxes and options
        for (i, c) in a.choices.iter().enumerate() {
            if c.options.is_empty() {
                let on = c.value == "true";
                body = body.push(
                    row![
                        text(c.label.clone()).size(small + 1.0).color(theme::text()).width(Length::Fill),
                        toggler(on).size(18).on_toggle(move |b| Message::AccessChoice(i, if b { "true" } else { "false" }.into())),
                    ]
                    .align_y(Alignment::Center),
                );
            } else {
                let mut opts = row![text(c.label.clone()).size(small + 1.0).color(theme::text()).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
                for (oid, label) in &c.options {
                    let chosen = c.value == *oid;
                    opts = opts.push(button(text(label.clone()).size(small).color(if chosen { theme::text() } else { theme::dim() })).padding([3, 10]).on_press(Message::AccessChoice(i, oid.clone())).style(
                        move |_, st| button::Style {
                            background: Some(if chosen { Color { a: 0.14, ..theme::accent() } } else if matches!(st, button::Status::Hovered) { theme::surface2() } else { theme::surface() }.into()),
                            border: Border { color: if chosen { Color { a: 0.6, ..theme::accent() } } else { theme::line() }, width: 1.0, radius: 6.0.into() },
                            ..Default::default()
                        },
                    ));
                }
                body = body.push(opts);
            }
        }
        let btn = |t: String, primary: bool, m: Message| -> Element<'static, Message> {
            button(container(text(t).size(theme::SIZE).color(if primary { theme::on_accent() } else { theme::text() })).center_x(Length::Fill))
                .width(Length::Fill)
                .padding([9, 16])
                .on_press(m)
                .style(move |_, st| {
                    let hover = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(match (primary, hover) {
                            (true, false) => theme::accent(),
                            (true, true) => Color { a: 0.85, ..theme::accent() },
                            (false, true) => theme::surface2(),
                            (false, false) => theme::surface(),
                        }
                        .into()),
                        border: Border { color: if primary { theme::accent() } else { theme::line() }, width: 1.0, radius: 8.0.into() },
                        ..Default::default()
                    }
                })
                .into()
        };
        body = body.push(row![btn(a.deny.clone(), false, Message::AccessAnswer(false)), btn(a.grant.clone(), true, Message::AccessAnswer(true))].spacing(10));
        match &self.access_finger_step {
            Some(fingerprint::Step::Waiting) => body = body.push(text("Or touch the fingerprint reader to allow").size(small + 1.0).color(theme::dim())),
            Some(fingerprint::Step::Again(t)) => body = body.push(text(t.clone()).size(small + 1.0).color(theme::error())),
            _ => {}
        }
        body = body.push(text("You can change this later in Settings → Privacy.").size(small).color(theme::dim()));
        if self.access_queue.len() > 1 {
            body = body.push(text(format!("{} more waiting", self.access_queue.len() - 1)).size(small).color(theme::dim()));
        }
        let card = container(body).padding(24).width(400).style(|_| container::Style {
            background: Some(theme::panel().into()),
            border: Border { color: theme::line(), width: 1.0, radius: 14.0.into() },
            ..Default::default()
        });
        container(card).center(Length::Fill).style(|_| container::background(theme::scrim())).into()
    }

    /// Answer the helper's question.
    fn pk_answer(&mut self, answer: String) {
        if let Some(s) = &self.pk.session {
            s.answer(answer);
            self.pk.prompt = None;
            self.pk.answered = true;
            self.pk.busy = true;
            self.pk.error = None;
        }
    }

    /// The tray's icons for the bar (none: nothing).
    fn tray_icons(&self, size: f32) -> Option<Element<'_, Message>> {
        let shown: Vec<&tray::Item> = self.tray_items.iter().filter(|t| t.status != tray::Status::Passive).collect();
        if shown.is_empty() {
            return None;
        }
        let px = size + 2.0;
        let mut r = row![].spacing(10).align_y(Alignment::Center);
        for t in shown {
            let pic: Element<'_, Message> = match &t.icon {
                Some(tray::Icon::File(p)) if p.extension().is_some_and(|e| e == "svg") => {
                    // one-colour icons are drawn for light panels: give them the bar's text colour
                    let tint = t.symbolic.then_some(theme::text());
                    svg(svg::Handle::from_path(p)).width(px).height(px).style(move |_, _| svg::Style { color: tint }).into()
                }
                Some(tray::Icon::File(p)) => image(p.clone()).width(px).height(px).into(),
                Some(tray::Icon::Pixels(h)) => image(h.clone()).width(px).height(px).into(),
                None => {
                    let letter = t.title.chars().next().unwrap_or('?').to_uppercase().to_string();
                    container(text(letter).size(px * 0.6).color(theme::panel()))
                        .center(px)
                        .style(move |_| container::Style {
                            background: Some(theme::dim().into()),
                            border: Border { radius: (px / 2.0).into(), ..Default::default() },
                            ..Default::default()
                        })
                        .into()
                }
            };
            let attention = t.status == tray::Status::NeedsAttention;
            let pic: Element<'_, Message> = if attention {
                container(pic)
                    .padding(1)
                    .style(|_| container::Style { border: Border { color: theme::accent(), width: 1.0, radius: 4.0.into() }, ..Default::default() })
                    .into()
            } else {
                pic
            };
            let key = t.key.clone();
            let scroll_key = t.key.clone();
            r = r.push(
                mouse_area(pic)
                    .on_press(Message::TrayClick(key.clone()))
                    .on_right_press(Message::TrayMenu(key.clone()))
                    .on_middle_press(Message::TraySecondary(key))
                    .on_scroll(move |d| {
                        let (x, y) = match d {
                            iced::mouse::ScrollDelta::Lines { x, y } => (x * 120.0, y * 120.0),
                            iced::mouse::ScrollDelta::Pixels { x, y } => (x, y),
                        };
                        let vertical = y.abs() >= x.abs();
                        Message::TrayScroll(scroll_key.clone(), (if vertical { y } else { x }) as i32, vertical)
                    })
                    .interaction(iced::mouse::Interaction::Pointer),
            );
        }
        Some(r.into())
    }

    fn view_tray_menu(&self) -> Element<'_, Message> {
        self.view_tray_entries(self.tray_menu_data.as_ref())
    }

    /// A tray menu from its app's entries (the open one's, or a closing one's kept to draw).
    fn view_tray_entries<'a>(&'a self, data: Option<&'a (String, String, Option<Vec<tray::MenuEntry>>)>) -> Element<'a, Message> {
        let small = theme::SIZE - 2.0;
        let Some((key, _, entries)) = data else {
            return self.popup(Space::new().into(), 300.0, Message::CloseTrayMenu);
        };
        let title = self.tray_items.iter().find(|t| &t.key == key).map(|t| t.title.clone()).unwrap_or_default();
        let mut body = column![
            container(text(title.to_uppercase()).font(theme::mono()).size(small).color(theme::dim())).padding(iced::Padding { left: 8.0, bottom: 4.0, ..Default::default() })
        ]
        .spacing(1);
        let note = |t: &'static str| container(text(t).size(small + 1.0).color(theme::dim())).padding([4, 8]);
        match entries {
            None => body = body.push(note("Loading…")),
            Some(v) if v.iter().all(|e| e.separator) => body = body.push(note("This app's menu is empty")),
            Some(v) => {
                let mut rows = Vec::new();
                self.tray_rows(v, 0, &mut rows);
                for r in rows {
                    body = body.push(r);
                }
            }
        }
        let list = scrollable(body).height(Length::Shrink);
        self.popup(container(list).max_height(640).into(), 300.0, Message::CloseTrayMenu)
    }

    /// A tray menu's entries as rows, open submenus' entries indented under them.
    fn tray_rows<'a>(&'a self, entries: &'a [tray::MenuEntry], depth: u16, out: &mut Vec<Element<'a, Message>>) {
        let small = theme::SIZE - 2.0;
        for e in entries {
            if e.separator {
                out.push(container(container(Space::new()).width(Length::Fill).height(1).style(|_| container::background(theme::line()))).padding([4, 8]).into());
                continue;
            }
            let open = self.tray_menu_open.contains(&e.id);
            let color = if e.enabled { theme::text() } else { theme::dim() };
            let lead: Element<'a, Message> = match (&e.toggle, &e.icon) {
                (Some((radio, on)), _) => {
                    let mark = match (radio, on) {
                        (true, true) => "●",
                        (true, false) => "○",
                        (false, true) => "✓",
                        (false, false) => "",
                    };
                    container(text(mark).size(small + 1.0).color(theme::accent())).center(16).into()
                }
                (None, Some(tray::Icon::File(p))) if p.extension().is_some_and(|x| x == "svg") => svg(svg::Handle::from_path(p)).width(16).height(16).into(),
                (None, Some(tray::Icon::File(p))) => image(p.clone()).width(16).height(16).into(),
                (None, Some(tray::Icon::Pixels(h))) => image(h.clone()).width(16).height(16).into(),
                (None, None) => Space::new().width(16).into(),
            };
            let mut line = row![lead, text(e.label.clone()).size(theme::SIZE).color(color).width(Length::Fill)].spacing(8).align_y(Alignment::Center);
            if !e.children.is_empty() {
                line = line.push(text(if open { "⌄" } else { "›" }).size(theme::SIZE).color(theme::dim()));
            }
            let msg = if e.children.is_empty() { Message::TrayMenuPick(e.id) } else { Message::TraySubmenu(e.id) };
            let b = button(line)
                .width(Length::Fill)
                .padding(iced::Padding { top: 6.0, bottom: 6.0, left: 8.0 + 16.0 * depth as f32, right: 8.0 })
                .style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                    border: Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                });
            out.push(if e.enabled { b.on_press(msg).into() } else { b.into() });
            if open && !e.children.is_empty() {
                self.tray_rows(&e.children, depth + 1, out);
            }
        }
    }

    /// The password dialog for an app asking for administrator rights.
    fn view_polkit(&self) -> Element<'_, Message> {
        let Some(r) = self.pk_queue.first() else { return Space::new().into() };
        let small = theme::SIZE - 2.0;
        let glyphs = icons::of(self.config.icons);
        let lock = svg(svg::Handle::from_memory(glyphs.lock)).width(26).height(26).style(|_, _| svg::Style { color: Some(theme::accent()) });
        let head = row![
            container(lock).center(44).style(|_| container::Style {
                background: Some(Color { a: 0.14, ..theme::accent() }.into()),
                border: Border { radius: 22.0.into(), ..Default::default() },
                ..Default::default()
            }),
            column![
                text("Authentication required").size(theme::SIZE + 5.0).color(theme::text()),
                text(r.message.clone()).size(theme::SIZE).color(theme::dim()),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(14)
        .align_y(Alignment::Center);

        let btn = |t: &'static str, primary: bool, on: Option<Message>| -> Element<'static, Message> {
            let b = button(text(t).size(theme::SIZE).color(if primary { theme::on_accent() } else { theme::text() })).padding([8, 16]).style(move |_, st| {
                let hover = matches!(st, button::Status::Hovered);
                let disabled = matches!(st, button::Status::Disabled);
                button::Style {
                    background: Some(match (primary, hover) {
                        (true, _) if disabled => Color { a: 0.35, ..theme::accent() },
                        (true, false) => theme::accent(),
                        (true, true) => Color { a: 0.85, ..theme::accent() },
                        (false, true) => theme::surface2(),
                        (false, false) => theme::surface(),
                    }
                    .into()),
                    border: Border { color: if primary { theme::accent() } else { theme::line() }, width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                }
            });
            match on {
                Some(m) => b.on_press(m).into(),
                None => b.into(),
            }
        };

        let user = r.users.get(self.pk.user).or(r.users.first());
        let mut who = row![
            text("As").size(small + 1.0).color(theme::dim()),
            text(user.map(|u| u.label()).unwrap_or_default()).size(small + 1.0).color(theme::text()).width(Length::Fill)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if r.users.len() > 1 {
            who = who.push(
                button(text("Someone else").size(small).color(theme::accent())).padding([2, 6]).on_press(Message::PkUser).style(|_, st| button::Style {
                    background: matches!(st, button::Status::Hovered).then(|| theme::surface2().into()),
                    border: Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                }),
            );
        }

        let (placeholder, echo) = match &self.pk.prompt {
            Some((t, echo)) => (t.trim().trim_end_matches(':').to_string(), *echo),
            None => ("Password".to_string(), false),
        };
        let input = text_input(&placeholder, &self.pk.input)
            .id(PK_INPUT_ID)
            .secure(!echo)
            .on_input(Message::PkInput)
            .on_submit(Message::PkSubmit)
            .font(theme::font())
            .size(theme::SIZE + 1.0)
            .padding([10, 12])
            .style(|_, st| text_input::Style {
                background: theme::surface().into(),
                border: Border { color: if matches!(st, text_input::Status::Focused { .. }) { theme::accent() } else { theme::line() }, width: 1.0, radius: 8.0.into() },
                icon: theme::dim(),
                placeholder: theme::dim(),
                value: theme::text(),
                selection: Color { a: 0.4, ..theme::accent() },
            });

        let mut body = column![head, who, input].spacing(16);
        // what the helper says: a fingerprint prompt, a problem, or that it's checking
        if let Some(e) = &self.pk.error {
            body = body.push(text(e.clone()).size(small + 1.0).color(theme::error()));
        } else if self.pk.busy {
            let t = if self.pk.prompt.is_none() && self.pk.info.is_some() { self.pk.info.clone().unwrap_or_default() } else { "Checking…".into() };
            body = body.push(text(t).size(small + 1.0).color(theme::dim()));
        } else if let Some(i) = &self.pk.info {
            body = body.push(text(i.clone()).size(small + 1.0).color(theme::accent()));
        }
        let can_submit = !self.pk.busy && !self.pk.input.is_empty();
        body = body.push(
            row![
                text(r.action.clone()).font(theme::mono()).size(small - 1.0).color(theme::dim()).width(Length::Fill),
                btn("Cancel", false, Some(Message::PkCancel)),
                btn("Authenticate", true, can_submit.then_some(Message::PkSubmit)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
        let card = container(body).padding(24).width(460).style(|_| container::Style {
            background: Some(theme::panel().into()),
            border: Border { color: theme::line(), width: 1.0, radius: 14.0.into() },
            ..Default::default()
        });
        container(card).center(Length::Fill).style(|_| container::background(theme::scrim())).into()
    }

    fn popup<'a>(&self, body: Element<'a, Message>, width: f32, close: Message) -> Element<'a, Message> {
        let catcher = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(close);
        let card = mouse_area(container(body).padding(16).width(width).style(|_| container::Style {
            background: Some(theme::panel().into()),
            border: Border { color: theme::line(), width: 1.0, radius: 12.0.into() },
            ..Default::default()
        }))
        .on_press(Message::Noop);
        let top = self.config.bar_position == config::BarPosition::Top;
        // sliding out from the bar (down from a bar at the top, up from one at the bottom)
        let shown = self.drawing.get().map_or(1.0, |id| self.popup_shown(id));
        let card = reveal::reveal(card, shown).from_bottom(!top);
        let gap = theme::bar_height() as f32 + 8.0;
        // in Fit, a box as wide as the centred bar panel with the card at its right end
        let line: Element<'a, Message> = if self.config.bar_width == config::BarWidth::Fit && self.fit_panel_w > 0.0 {
            container(container(card).align_right(Length::Fixed(self.fit_panel_w))).center_x(Length::Fill).into()
        } else {
            container(card).align_right(Length::Fill).padding(iced::Padding { right: 8.0, ..Default::default() }).into()
        };
        let placed = if top {
            column![Space::new().height(gap), line, Space::new().height(Length::Fill)]
        } else {
            column![Space::new().height(Length::Fill), line, Space::new().height(gap)]
        };
        stack![catcher, placed].into()
    }
}

fn result_row(i: usize, item: &Item, selected: bool, pinned: bool) -> Element<'_, Message> {
    let icon: Element<'_, Message> = match &item.icon {
        Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(p).width(24).height(24).into(),
        Some(p) => image(p).width(24).height(24).into(),
        None => container(text(item.glyph).font(theme::mono()).color(theme::ACCENT2))
            .center(24)
            .style(|_| container::Style { background: Some(theme::surface().into()), border: Border { radius: 5.0.into(), ..Default::default() }, ..Default::default() })
            .into(),
    };
    let row = row![
        icon,
        container(text(truncate(&item.name, 70)).color(if selected { theme::accent() } else { theme::text() }).size(theme::SIZE + 1.0)).width(Length::Fill),
        text(truncate_middle(&item.sub, 48)).font(theme::mono()).size(theme::SIZE - 1.0).color(theme::dim()),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    // apps get a button to pin them to the top of the search (a tick when pinned: click to unpin)
    let row = match &item.app_id {
        Some(id) => row.push(
            button(text(if pinned { "✓" } else { "+" }).size(theme::SIZE + 2.0).color(if pinned { theme::on_accent() } else { theme::dim() }).center())
                .width(26)
                .height(26)
                .padding(0)
                .on_press(Message::TogglePin(id.clone()))
                .style(move |_, st| {
                    let hover = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(
                            if pinned {
                                theme::accent()
                            } else if hover {
                                Color { a: 0.18, ..theme::accent() }
                            } else {
                                Color::TRANSPARENT
                            }
                            .into(),
                        ),
                        border: Border { color: if pinned || hover { theme::accent() } else { theme::line() }, width: 1.0, radius: 13.0.into() },
                        ..Default::default()
                    }
                }),
        ),
        None => row,
    };
    let area = mouse_area(
        container(row)
            .padding([0, 10])
            .height(38)
            .center_y(38)
            .width(Length::Fill)
            .style(move |_| container::Style {
                // The focused window gets a teal tint; the selected row is drawn on top of that.
                background: match (selected, item.focused) {
                    (true, true) => Some(Color { a: 0.28, ..theme::ACCENT2 }.into()),
                    (false, true) => Some(Color { a: 0.14, ..theme::ACCENT2 }.into()),
                    (true, false) => Some(theme::surface2().into()),
                    (false, false) => None,
                },
                border: Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }),
    )
    .on_press(Message::Activate(i))
    .on_enter(Message::Hover(i));
    area.into()
}

/// A pinned app's width (26 px icon, 6 px padding each side) and the gap between pins.
const PIN_GAP: f32 = 6.0;
const PIN_SLOT: f32 = 38.0 + PIN_GAP;

/// Tern's logo, made once (a new handle each frame flickers): it stands in for a missing photo.
static TERN_LOGO: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| image::Handle::from_bytes(&include_bytes!("../../../assets/logo/tern-128.png")[..]));

/// Media controls, drawn for Tern (filled, so they read at small sizes).
const MEDIA_PLAY: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M8 5.6v12.8c0 .8.9 1.3 1.6.9l10-6.4c.6-.4.6-1.4 0-1.8l-10-6.4C8.9 4.3 8 4.8 8 5.6z"/></svg>"#;
const MEDIA_PAUSE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="6" y="5" width="4" height="14" rx="1.2"/><rect x="14" y="5" width="4" height="14" rx="1.2"/></svg>"#;
const MOON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>"#;
const MEDIA_PREV: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="5" y="5" width="2.6" height="14" rx="1"/><path d="M19 6.2v11.6c0 .8-.9 1.3-1.6.8L9.2 12.8c-.6-.4-.6-1.2 0-1.6l8.2-5.8c.7-.5 1.6 0 1.6.8z"/></svg>"#;
const MEDIA_NEXT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="16.4" y="5" width="2.6" height="14" rx="1"/><path d="M5 6.2v11.6c0 .8.9 1.3 1.6.8l8.2-5.8c.6-.4.6-1.2 0-1.6L6.6 5.4C5.9 4.9 5 5.4 5 6.2z"/></svg>"#;

/// How long ago, briefly: "now", "5m", "2h", or the date.
fn ago(t: chrono::DateTime<chrono::Local>) -> String {
    let secs = (chrono::Local::now() - t).num_seconds().max(0);
    match secs {
        0..60 => "now".into(),
        60..3600 => format!("{}m", secs / 60),
        3600..86400 => format!("{}h", secs / 3600),
        _ => t.format("%-d %b").to_string(),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { s.chars().take(max - 1).collect::<String>() + "…" }
}

fn truncate_middle(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let half = (max - 1) / 2;
    let head: String = s.chars().take(half).collect();
    let tail: String = s.chars().skip(n - half).collect();
    format!("{head}…{tail}")
}

/// Start a program detached from the shell, reaping it in the background.
///
/// The program runs in its own systemd scope (`app-tern-<name>-<n>.scope`), so it is not in
/// tern-shell.service's cgroup and survives `systemctl --user restart tern-shell`. Without
/// systemd-run it falls back to a plain child process.
/// A red dot: recording.
fn recording_dot<'a>() -> Element<'a, Message> {
    container(Space::new().width(10).height(10)).padding(0).style(|_| container::Style {
        background: Some(theme::error().into()),
        border: Border { radius: 5.0.into(), ..Default::default() },
        ..Default::default()
    })
    .center_y(Length::Shrink)
    .into()
}

/// A red dot in a ring: record.
fn recording_ring<'a>() -> Element<'a, Message> {
    container(container(Space::new().width(10).height(10)).style(|_| container::Style {
        background: Some(theme::error().into()),
        border: Border { radius: 5.0.into(), ..Default::default() },
        ..Default::default()
    }))
    .padding(3)
    .style(|_| container::Style { border: Border { color: theme::error(), width: 2.0, radius: 10.0.into() }, ..Default::default() })
    .into()
}

pub(crate) fn spawn(argv: &[&str]) {
    use std::os::unix::process::CommandExt;
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);

    let Some((prog, args)) = argv.split_first() else { return };
    let name: String = std::path::Path::new(prog)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '.' { c } else { '_' })
        .collect();
    let unit = format!("app-tern-{name}-{}-{}.scope", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));

    let scoped = std::process::Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", &format!("--unit={unit}"), "--"])
        .args(argv)
        .process_group(0)
        .spawn();
    let child = match scoped {
        Ok(c) => Ok(c),
        Err(_) => std::process::Command::new(prog).args(args).process_group(0).spawn(),
    };
    match child {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("tern-shell: could not start {prog}: {e}"),
    }
}

/// Change backlight brightness in percent ("+5", "-5" or "40") through logind, no root needed.
fn brightness(arg: &str) -> std::process::ExitCode {
    use std::process::ExitCode;
    let Some(dev) = std::fs::read_dir("/sys/class/backlight").ok().and_then(|mut d| d.next()).and_then(|e| e.ok()) else {
        eprintln!("no backlight device");
        return ExitCode::FAILURE;
    };
    let read = |f: &str| std::fs::read_to_string(dev.path().join(f)).ok().and_then(|s| s.trim().parse::<i64>().ok());
    let (Some(cur), Some(max)) = (read("brightness"), read("max_brightness")) else { return ExitCode::FAILURE };
    let pct = |p: i64| p * max / 100;
    let target = match arg.as_bytes().first() {
        Some(b'+') => cur + pct(arg[1..].parse().unwrap_or(5)),
        Some(b'-') => cur - pct(arg[1..].parse().unwrap_or(5)),
        _ => match arg.parse::<i64>() {
            Ok(p) => pct(p),
            Err(_) => {
                println!("{}%", cur * 100 / max.max(1));
                return ExitCode::SUCCESS;
            }
        },
    }
    .clamp(max / 100, max);
    let name = dev.file_name().to_string_lossy().into_owned();
    let ok = std::process::Command::new("busctl")
        .args(["call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", "backlight", &name, &target.to_string()])
        .status()
        .is_ok_and(|s| s.success());
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

#[cfg(test)]
mod switcher_tests {
    #[test]
    fn battery_is_accent_charging_or_fine_yellow_low_red_critical() {
        let bat = |state: &str| power::Battery { state: state.into(), ..Default::default() };
        assert_eq!(battery_colour(60.0, &bat("discharging"), 15), theme::accent());
        assert_eq!(battery_colour(12.0, &bat("discharging"), 15), theme::warning());
        assert_eq!(battery_colour(5.0, &bat("discharging"), 15), theme::error());
        assert_eq!(battery_colour(3.0, &bat("charging"), 15), theme::accent());
    }

    use super::*;

    fn ws(id: u64, idx: u8, name: Option<&str>, empty: bool) -> niri::Workspace {
        niri::Workspace { id, idx, output: String::new(), name: name.map(Into::into), active: idx == 1, empty }
    }

    #[test]
    fn lone_workspace_leaves_out_niris_spare() {
        let on = |o: &str, mut w: niri::Workspace| {
            w.output = o.into();
            w
        };
        let spaces = vec![on("A", ws(1, 1, None, false)), on("A", ws(2, 2, None, true)), on("B", ws(3, 1, None, false)), on("B", ws(4, 2, None, false)), on("B", ws(5, 3, None, true))];
        assert!(lone_workspace(&spaces, "A"));
        assert!(!lone_workspace(&spaces, "B"));
    }

    fn keys(sh: &Shell) -> Vec<String> {
        sh.sw_slots()
            .iter()
            .map(|s| match s {
                Slot::Ws(w) => format!("w{}", w.id),
                Slot::Blank(i, o) => format!("blank{i}{o}"),
                Slot::Plus(i, o) => format!("plus{i}{o}"),
            })
            .collect()
    }

    #[test]
    fn one_workspace_until_you_add_one_then_plus() {
        let mut sh = Shell::default();
        assert!(sh.sw_slots().is_empty(), "no niri, no previews");
        // one in use and niri's spare: just the one, and the +
        sh.sw_spaces = vec![ws(1, 1, None, false), ws(2, 2, None, true)];
        assert_eq!(keys(&sh), ["w1", "plus1"]);
        // only the spare: it's the first
        sh.sw_spaces = vec![ws(1, 1, None, true)];
        assert_eq!(keys(&sh), ["w1", "plus1"]);
        // on the spare: it shows
        sh.sw_spaces = vec![niri::Workspace { active: false, ..ws(1, 1, None, false) }, niri::Workspace { active: true, ..ws(2, 2, None, true) }];
        assert_eq!(keys(&sh), ["w1", "w2", "plus2"]);
        // three in use: the spare hides behind the +
        sh.sw_spaces = vec![ws(1, 1, None, false), ws(2, 2, None, false), ws(3, 3, None, false), ws(4, 4, None, true)];
        assert_eq!(keys(&sh), ["w1", "w2", "w3", "plus3"]);
    }

    /// Two monitors, a window on each and one niri doesn't place; the overview opened on eDP-1.
    fn two_monitors(mode: config::OverviewMonitors) -> Shell {
        let mut sh = Shell::default();
        sh.config.overview_monitors = mode;
        let screen = |name: &str, x: i32| niri::Screen { name: name.into(), label: name.into(), size: (1920.0, 1080.0), pos: (x, 0), scale: 1.0 };
        sh.sw_screens = vec![screen("eDP-1", 0), screen("DP-2", 1920)];
        sh.sw_spaces = vec![niri::Workspace { output: "eDP-1".into(), ..ws(1, 1, None, false) }, niri::Workspace { output: "DP-2".into(), ..ws(2, 1, None, false) }];
        let w = |id: u32| Window { id, title: String::new(), app_id: "app".into(), activated: false };
        sh.sw_list = vec![w(10), w(20), w(30)];
        let at = |id: u64, ws: u64| niri::Placed { id, workspace: Some(ws), ..Default::default() };
        sh.sw_place = [(10, at(10, 1)), (20, at(20, 2))].into_iter().collect();
        sh.sw_main_output = Some("eDP-1".into());
        sh.sw_sel = 1;
        sh
    }

    #[test]
    fn overview_on_each_monitor_shows_its_own_windows() {
        let mut sh = two_monitors(config::OverviewMonitors::Each);
        sh.sw_extra = vec![(window::Id::unique(), "DP-2".into())];
        // the first has its own and the one niri doesn't place; DP-2's has its own
        assert_eq!(sh.sw_shown(None), [0, 2]);
        assert_eq!(sh.sw_shown(Some("DP-2")), [1]);
        assert_eq!(sh.sw_main_workspaces().as_deref(), Some("eDP-1"));
        // all on one: everything, every monitor's workspaces
        let sh = two_monitors(config::OverviewMonitors::All);
        assert_eq!(sh.sw_shown(None), [0, 1, 2]);
        assert_eq!(sh.sw_main_workspaces(), None);
    }

    #[test]
    fn overview_on_the_active_monitor_only_drops_the_others() {
        let mut sh = two_monitors(config::OverviewMonitors::Active);
        sh.sw_keep_active_only();
        assert_eq!(sh.sw_list.iter().map(|w| w.id).collect::<Vec<_>>(), [10, 30]);
        // the selected window went with DP-2: the one before this instead
        assert_eq!(sh.sw_sel, 1);
        assert!(sh.sw_extra.is_empty() && sh.sw_open_extra().units() == 0);
        assert_eq!(sh.sw_main_workspaces().as_deref(), Some("eDP-1"));
    }

    #[test]
    fn each_monitor_has_its_own_workspaces() {
        let mut sh = Shell::default();
        let on = |o: &str, w: niri::Workspace| niri::Workspace { output: o.into(), ..w };
        let screen = |name: &str, x: i32| niri::Screen { name: name.into(), label: name.into(), size: (1920.0, 1080.0), pos: (x, 0), scale: 1.0 };
        sh.sw_screens = vec![screen("eDP-1", 0), screen("DP-2", 1920)];
        sh.sw_spaces = vec![
            on("eDP-1", ws(1, 1, None, false)),
            on("eDP-1", ws(2, 2, None, true)),
            on("DP-2", niri::Workspace { active: false, ..ws(3, 1, None, false) }),
            on("DP-2", ws(4, 2, Some("tern-4"), true)),
            on("DP-2", ws(5, 3, None, true)),
        ];
        let groups = sh.sw_groups(None);
        let names: Vec<(String, Vec<u64>)> = groups.iter().map(|(sc, sl)| (sc.as_ref().unwrap().name.clone(), sl.iter().map(|s| s.key()).collect())).collect();
        // left to right; each with its first, what you added, and its own +
        assert_eq!(names[0].0, "eDP-1");
        assert_eq!(names[0].1[..1], [1]);
        assert_eq!(names[1].0, "DP-2");
        assert_eq!(names[1].1[..2], [3, 4]);
        assert!(matches!(groups[1].1.last(), Some(Slot::Plus(2, o)) if o == "DP-2"));
        assert_ne!(groups[0].1.last().unwrap().key(), groups[1].1.last().unwrap().key(), "each + is its own");
        // the empty one you added on DP-2 can go; each monitor's first can't
        let removable: Vec<u64> = sh.sw_slots().iter().filter(|s| sh.sw_slot_removable(s)).map(|s| s.key()).collect();
        assert_eq!(removable, [4]);
    }

    #[test]
    fn only_extra_empty_workspaces_have_a_minus() {
        let mut sh = Shell::default();
        sh.sw_spaces = vec![ws(1, 1, None, false), ws(2, 2, Some("tern-2"), true), ws(3, 3, Some("tern-3"), true), ws(4, 4, Some("tern-4"), false), ws(5, 5, None, true)];
        let slots = sh.sw_slots();
        let removable: Vec<u64> = slots.iter().filter(|s| sh.sw_slot_removable(s)).map(|s| s.key()).collect();
        // 2 and 3 are empty ones you added; 4 has windows; 5 is niri's spare (behind the +)
        assert_eq!(removable, [2, 3]);
        assert_eq!(slots[1].clone().key(), 2);
        if let Slot::Ws(w) = &slots[1] {
            assert_eq!(w.label(), "2", "Tern's names show as numbers");
        }
    }

    #[test]
    fn niri_windows_pair_by_app_and_title() {
        let win = |id, app: &str, title: &str| Window { id, app_id: app.into(), title: title.into(), activated: false };
        let placed = |app: &str, title: &str, x: f32| niri::Placed { app_id: app.into(), title: title.into(), pos: Some((x, 0.0)), size: (100.0, 50.0), ..Default::default() };
        let list = [win(1, "term", "a"), win(2, "term", "b"), win(3, "web", "old title"), win(4, "mail", "x")];
        let m = match_placed(&list, vec![placed("term", "b", 20.0), placed("term", "a", 10.0), placed("web", "new title", 30.0)]);
        assert_eq!(m[&1].pos, Some((10.0, 0.0)));
        assert_eq!(m[&2].pos, Some((20.0, 0.0)));
        // the only window of its app, though its title changed
        assert_eq!(m[&3].pos, Some((30.0, 0.0)));
        assert!(!m.contains_key(&4));
    }

    #[test]
    fn the_ring_turns_smoothly_with_the_front_card_biggest() {
        let (r, ph) = (500.0, 200.0);
        let front = ring_place(0.0, 8, r, ph);
        assert_eq!((front.x, front.y, front.scale, front.squash, front.alpha), (0.0, 0.0, 1.0, 1.0, 1.0));
        // either side mirror each other; the back is smaller, higher and fainter
        let (left, right) = (ring_place(-1.0, 8, r, ph), ring_place(1.0, 8, r, ph));
        assert!((left.x + right.x).abs() < 1e-3 && right.x > 0.0);
        let back = ring_place(4.0, 8, r, ph);
        assert!(back.scale < right.scale && back.y < right.y && back.alpha < right.alpha && back.z < right.z);
        // all the way round is where it started
        assert!((ring_place(8.0, 8, r, ph).x - front.x).abs() < 1e-2);
        // no jumps as it turns
        let mut last = ring_place(-1.0, 8, r, ph);
        for i in 1..=200 {
            let c = ring_place(-1.0 + i as f32 * 0.01, 8, r, ph);
            assert!((c.x - last.x).abs() < 10.0 && (c.scale - last.scale).abs() < 0.01, "jump at {i}");
            last = c;
        }
    }

    #[test]
    fn the_deck_flips_the_front_card_away() {
        let (pw, ph) = (400.0, 250.0);
        let front = deck_place(0.0, pw, ph);
        assert_eq!((front.scale, front.squash, front.alpha), (1.0, 1.0, 1.0));
        // the next one waits behind, smaller and higher
        let next = deck_place(1.0, pw, ph);
        assert!(next.scale < 1.0 && next.y < 0.0 && next.z < front.z);
        // half way through flipping: narrower, to the left, fading, over the rest
        let half = deck_place(-0.5, pw, ph);
        assert!(half.squash < 0.8 && half.x < 0.0 && half.alpha < 1.0 && half.z > front.z);
        // gone once it has turned edge on; far down the deck can't be seen
        assert!(deck_place(-1.0, pw, ph).alpha < 1e-6);
        assert!(deck_place(6.0, pw, ph).alpha < 1e-6);
    }

    #[test]
    fn overview_colours_fall_back_to_the_accent() {
        use config::OverviewColour::*;
        assert_eq!(overview_colour(Custom, "#ff0000"), Color::from_rgb8(255, 0, 0));
        assert_eq!(overview_colour(Custom, "#ff00"), theme::accent());
        assert_eq!(overview_colour(Accent, "#ff0000"), theme::accent());
    }

    #[test]
    fn grid_uses_the_space() {
        let a = 16.0 / 10.0;
        // one window: one big picture
        let (c, pw, _) = switcher_layout(1, 1100.0, 900.0, a);
        assert_eq!(c, 1);
        assert!(pw > 1000.0);
        // two: side by side in a wide area, stacked in a tall one (whichever is bigger)
        assert_eq!(switcher_layout(2, 1600.0, 600.0, a).0, 2);
        assert_eq!(switcher_layout(2, 1100.0, 900.0, a).0, 1);
        // four make two rows of two, each bigger than in a row of four
        let (c4, pw4, _) = switcher_layout(4, 1100.0, 900.0, a);
        assert_eq!(c4, 2);
        assert!(pw4 > 400.0);
        // many: they shrink, then stop at the minimum and scroll
        let (c, _, ph) = switcher_layout(60, 1100.0, 900.0, a);
        assert_eq!(ph, SW_MIN_PREVIEW_H);
        assert!(c >= 5);
    }
    fn win(id: u32, title: &str) -> Window {
        Window { id, title: title.into(), app_id: "app".into(), activated: false }
    }

    #[test]
    fn overview_follows_windows_opening_and_closing() {
        let mut sh = Shell::default();
        sh.sw_list = vec![win(1, "a"), win(2, "b"), win(3, "c")];
        sh.sw_sel = 1;
        // an app opens: first in the list, and selected
        sh.windows = vec![win(4, "new"), win(1, "a"), win(2, "b"), win(3, "c")];
        sh.sync_switcher();
        assert_eq!(sh.sw_list.iter().map(|w| w.id).collect::<Vec<_>>(), [4, 1, 2, 3]);
        assert_eq!(sh.sw_sel, 0);
        // one closes elsewhere and a title changes: the selection stays on its window
        sh.sw_sel = 3;
        sh.windows = vec![win(4, "new — loaded"), win(1, "a"), win(3, "c")];
        sh.sync_switcher();
        assert_eq!(sh.sw_list.iter().map(|w| w.id).collect::<Vec<_>>(), [4, 1, 3]);
        assert_eq!(sh.sw_list[sh.sw_sel].id, 3);
        assert_eq!(sh.sw_list[0].title, "new — loaded");
        // closed from the overview but still listed while it closes: not added back
        sh.sw_list.retain(|w| w.id != 1);
        sh.sw_closing.insert(1);
        sh.sync_switcher();
        assert_eq!(sh.sw_list.iter().map(|w| w.id).collect::<Vec<_>>(), [4, 3]);
    }

    #[test]
    fn hidden_apps_stay_out_of_the_overview() {
        let mut sh = Shell::default();
        sh.config.switcher_hidden_apps = vec!["secret".into()];
        let mut hidden = win(9, "terminal");
        hidden.app_id = "secret".into();
        sh.sw_list = vec![win(1, "a")];
        // its title changes while the overview is open: still not added
        sh.windows = vec![hidden.clone(), win(1, "a")];
        sh.sync_switcher();
        assert_eq!(sh.sw_list.iter().map(|w| w.id).collect::<Vec<_>>(), [1]);
    }
}

#[cfg(test)]
mod bar_tests {
    use super::*;

    #[test]
    fn main_monitor_is_the_picked_one_else_the_biggest() {
        let screens = vec![("eDP-1".to_string(), 1920.0 * 1080.0), ("DP-2".to_string(), 2560.0 * 1440.0)];
        assert_eq!(config::main_monitor("", &screens).as_deref(), Some("DP-2"));
        assert_eq!(config::main_monitor("eDP-1", &screens).as_deref(), Some("eDP-1"));
        // picked but unplugged: the biggest of the rest
        assert_eq!(config::main_monitor("HDMI-A-1", &screens).as_deref(), Some("DP-2"));
        assert_eq!(config::main_monitor("", &[]), None);
    }

    #[test]
    fn bar_hides_niris_spare_workspace() {
        let ws = |name: &str, active: bool| toplevels::Workspace { key: 0, name: name.into(), active, urgent: false };
        let names = |all: &[toplevels::Workspace]| bar_workspaces(all).iter().map(|w| w.name.clone()).collect::<Vec<_>>();
        // one workspace in use, and niri's spare after it: one dot
        assert_eq!(names(&[ws("1", true), ws("2", false)]), ["1"]);
        // on the spare: both
        assert_eq!(names(&[ws("1", false), ws("2", true)]), ["1", "2"]);
        // a second with windows on it pushes the spare to third
        assert_eq!(names(&[ws("1", true), ws("2", false), ws("3", false)]), ["1", "2"]);
        // one Tern keeps (named) stays, even last
        assert_eq!(names(&[ws("1", true), ws("tern-7", false)]), ["1", "tern-7"]);
        // only one: always shown
        assert_eq!(names(&[ws("1", false)]), ["1"]);
    }
}

