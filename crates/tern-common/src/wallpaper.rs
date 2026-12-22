//! Wallpaper settings (~/.config/tern/wallpaper.toml), written by tern-settings and read by
//! tern-wallpaper (the desktop) and tern-lock (the lock screen); plus the image work they share:
//! slideshow picks, blurred copies and thumbnails, cached in ~/.cache/tern, and the picture laid
//! out for each screen in tiles that draw at once (tern-wallpaper and the overview).

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Image,
    Colour,
    Gradient,
    Slideshow,
}

/// How an image covers the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Cover the screen, cropping what doesn't fit.
    Fill,
    /// Show the whole image, with the background colour around it.
    Fit,
    /// Stretch to the screen's shape.
    Stretch,
    /// Actual size in the middle.
    Centre,
    /// Repeat at actual size.
    Tile,
}

impl Fit {
    pub const ALL: [Fit; 5] = [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Centre, Fit::Tile];

    pub fn name(self) -> &'static str {
        match self {
            Fit::Fill => "Fill",
            Fit::Fit => "Fit",
            Fit::Stretch => "Stretch",
            Fit::Centre => "Centre",
            Fit::Tile => "Tile",
        }
    }
}

/// How a slideshow moves from one picture to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transition {
    /// At once.
    None,
    /// The new picture fades in over the old.
    Crossfade,
    /// The old fades to black, the new up from it.
    FadeBlack,
    /// The new pushes the old off to the left.
    Slide,
    /// The new slides in from the right over the old.
    Cover,
    /// The new is uncovered from left to right.
    Wipe,
    /// The new is uncovered in bands, like opening blinds.
    Blinds,
    /// The new opens out from the middle.
    Split,
    /// A different one of the others each time.
    Random,
}

impl Transition {
    pub const ALL: [Transition; 9] = [
        Transition::None,
        Transition::Crossfade,
        Transition::FadeBlack,
        Transition::Slide,
        Transition::Cover,
        Transition::Wipe,
        Transition::Blinds,
        Transition::Split,
        Transition::Random,
    ];
    /// The ones Random picks from.
    pub const EFFECTS: [Transition; 7] =
        [Transition::Crossfade, Transition::FadeBlack, Transition::Slide, Transition::Cover, Transition::Wipe, Transition::Blinds, Transition::Split];

    pub fn name(self) -> &'static str {
        match self {
            Transition::None => "None",
            Transition::Crossfade => "Crossfade",
            Transition::FadeBlack => "Fade through black",
            Transition::Slide => "Slide",
            Transition::Cover => "Slide over",
            Transition::Wipe => "Wipe",
            Transition::Blinds => "Blinds",
            Transition::Split => "Split",
            Transition::Random => "Random",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Transition::None => "The next picture shows at once",
            Transition::Crossfade => "The next picture fades in over the last",
            Transition::FadeBlack => "The last picture fades to black, and the next fades up from it",
            Transition::Slide => "The next picture pushes the last off to the left",
            Transition::Cover => "The next picture slides in from the right over the last",
            Transition::Wipe => "The next picture is uncovered from left to right",
            Transition::Blinds => "The next picture is uncovered in bands, like opening blinds",
            Transition::Split => "The next picture opens out from the middle",
            Transition::Random => "A different one of these each time",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    pub source: Source,
    pub image: String,
    pub fit: Fit,
    /// Solid colour, and the background around a fitted or centred image.
    pub colour: String,
    pub gradient_from: String,
    pub gradient_to: String,
    /// Degrees, 0 = upwards, clockwise.
    pub gradient_angle: u32,
    /// Slideshow: the folder, minutes per image, and random rather than name order.
    pub folder: String,
    pub interval_min: u32,
    pub shuffle: bool,
    /// How many times "Next picture" was pressed: moves the slideshow on without waiting.
    pub slide_offset: u64,
    /// Slideshow: how it moves to the next picture, and how long that takes in ms.
    pub transition: Transition,
    pub transition_ms: u32,
    /// Blur radius in px at 1920 wide (0 = sharp), and darkening in percent.
    pub blur: u32,
    pub dim: u32,
}

impl Default for Desktop {
    fn default() -> Self {
        Desktop {
            source: Source::Image,
            image: String::new(),
            fit: Fit::Fill,
            colour: "#0d1117".into(),
            gradient_from: "#1b2b3f".into(),
            gradient_to: "#0d1117".into(),
            gradient_angle: 160,
            folder: String::new(),
            interval_min: 30,
            shuffle: true,
            slide_offset: 0,
            transition: Transition::Crossfade,
            transition_ms: 1000,
            blur: 0,
            dim: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LockSource {
    /// Whatever the desktop shows now.
    Desktop,
    Image,
    Colour,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lock {
    pub source: LockSource,
    pub image: String,
    pub colour: String,
    pub blur: u32,
    pub dim: u32,
}

impl Default for Lock {
    fn default() -> Self {
        Lock { source: LockSource::Desktop, image: String::new(), colour: "#0d1117".into(), blur: 24, dim: 40 }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Wallpaper {
    pub desktop: Desktop,
    pub lock: Lock,
    /// Folders added in Tern Settings to pick wallpapers from, besides the usual ones.
    pub folders: Vec<String>,
}

/// Tern's own wallpapers (assets/wallpapers): where `tern update` puts them, then where a
/// distribution's package does.
pub fn tern_wallpaper_dirs() -> [PathBuf; 2] {
    [crate::data_dir().join("wallpapers"), PathBuf::from("/usr/share/backgrounds/tern")]
}

/// The wallpaper Tern starts with.
pub const TERN_DEFAULT_WALLPAPER: &str = "tern-01-migration.webp";

/// Tern's default wallpaper, from the first place it's installed.
fn tern_default_wallpaper() -> Option<String> {
    tern_wallpaper_dirs()
        .into_iter()
        .map(|d| d.join(TERN_DEFAULT_WALLPAPER))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

impl Wallpaper {
    /// Folders to pick from: ~/Pictures/wallpapers and friends that exist, Tern's own, then the
    /// added ones.
    pub fn picker_folders(&self) -> Vec<PathBuf> {
        let home = crate::home();
        let mut out: Vec<PathBuf> = Vec::new();
        let [tern_user, tern_system] = tern_wallpaper_dirs();
        let candidates = [
            home.join("Pictures/Wallpapers"),
            home.join("Pictures/wallpapers"),
            home.join("Pictures/wallhaven"),
            home.join("Pictures"),
            tern_user,
            tern_system,
            PathBuf::from("/usr/share/backgrounds"),
        ];
        for p in candidates.into_iter().chain(self.folders.iter().map(PathBuf::from)) {
            if p.is_dir() && !out.contains(&p) && !images_in(&p).is_empty() {
                out.push(p);
            }
        }
        out
    }
}

pub fn path() -> PathBuf {
    crate::config_dir().join("wallpaper.toml")
}

impl Wallpaper {
    /// The saved settings; the first time, DMS's wallpaper if there is one, else Tern's own.
    pub fn load() -> Wallpaper {
        match std::fs::read_to_string(path()) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("tern: ignoring bad {}: {e}", path().display());
                Wallpaper::default()
            }),
            Err(_) => {
                let mut w = Wallpaper::default();
                if let Some(p) = dms_wallpaper().or_else(tern_default_wallpaper) {
                    w.desktop.image = p;
                }
                w
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        // write then rename, so readers never see half a file
        let tmp = p.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("# Wallpaper settings. Edited by Tern Settings.\n{text}"))?;
        std::fs::rename(tmp, p)
    }

    /// When the file last changed, to notice edits.
    pub fn modified() -> Option<SystemTime> {
        std::fs::metadata(path()).and_then(|m| m.modified()).ok()
    }
}

/// DMS's current wallpaper, to start from the same one.
fn dms_wallpaper() -> Option<String> {
    let state = crate::home().join(".local/state/DankMaterialShell/session.json");
    let text = std::fs::read_to_string(state).ok()?;
    let i = text.find("\"wallpaperPath\"")?;
    let rest = &text[i + "\"wallpaperPath\"".len()..];
    let start = rest.find('"')? + 1;
    let end = rest[start..].find('"')? + start;
    let p = rest[start..end].to_string();
    Path::new(&p).is_file().then_some(p)
}

/// The images in a folder (not its subfolders), by name.
pub fn images_in(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| is_image(p)).collect())
        .unwrap_or_default();
    out.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    out
}

pub fn is_image(p: &Path) -> bool {
    p.is_file()
        && p.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp"))
}

fn interval_secs(d: &Desktop) -> u64 {
    d.interval_min.max(1) as u64 * 60
}

/// The slideshow's image now. Worked out from the clock, so every program agrees on it:
/// changes fall on whole multiples of the interval (every 30 minutes: at :00 and :30).
pub fn slideshow_pick(d: &Desktop, now: SystemTime) -> Option<PathBuf> {
    let images = images_in(Path::new(&d.folder));
    if images.is_empty() {
        return None;
    }
    let n = images.len() as u64;
    let slot = now.duration_since(UNIX_EPOCH).ok()?.as_secs() / interval_secs(d) + d.slide_offset;
    let i = if d.shuffle {
        // a fresh random order each time round, so nothing repeats until all have been shown
        let (round, pos) = (slot / n, (slot % n) as usize);
        let mut order: Vec<usize> = (0..images.len()).collect();
        for k in (1..order.len()).rev() {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (round, k).hash(&mut h);
            order.swap(k, (h.finish() % (k as u64 + 1)) as usize);
        }
        order[pos]
    } else {
        (slot % n) as usize
    };
    Some(images[i].clone())
}

/// When the slideshow next changes by itself.
pub fn next_change(d: &Desktop, now: SystemTime) -> SystemTime {
    let secs = now.duration_since(UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    let step = interval_secs(d);
    UNIX_EPOCH + std::time::Duration::from_secs((secs / step + 1) * step)
}

/// The desktop's image now, if it shows one.
pub fn desktop_image(d: &Desktop) -> Option<PathBuf> {
    match d.source {
        Source::Image => Some(PathBuf::from(&d.image)).filter(|p| p.is_file()),
        Source::Slideshow => slideshow_pick(d, SystemTime::now()),
        _ => None,
    }
}

/// A cache file name for `src` with `tag`, changing when the file does.
fn cached(dir: &str, src: &Path, tag: &str, ext: &str) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    tag.hash(&mut h);
    if let Ok(m) = std::fs::metadata(src) {
        m.len().hash(&mut h);
        m.modified().ok().hash(&mut h);
    }
    crate::cache_dir().join(dir).join(format!("{:016x}.{ext}", h.finish()))
}

/// `src` blurred by `radius` (px at 1920 wide). Slow the first time (call off the UI thread),
/// then cached. The image is shrunk first: blur hides the lost detail and it is much faster.
pub fn blurred(src: &Path, radius: u32) -> Option<PathBuf> {
    if radius == 0 {
        return Some(src.to_path_buf());
    }
    let out = cached("blur", src, &format!("r{radius}"), "png");
    if out.is_file() {
        return Some(out);
    }
    let img = image::open(src).ok()?;
    let work_w = 960u32.min(img.width());
    let small = img.resize(work_w, u32::MAX, image::imageops::FilterType::Triangle);
    let sigma = radius as f32 * work_w as f32 / 1920.0;
    let blurred = image::imageops::fast_blur(&small.to_rgb8(), sigma.max(0.5));
    std::fs::create_dir_all(out.parent()?).ok()?;
    blurred.save(&out).ok()?;
    Some(out)
}

/// A small copy of `src` for pickers, cached.
pub fn thumbnail(src: &Path) -> Option<PathBuf> {
    let out = cached("thumbs", src, "320", "jpg");
    if out.is_file() {
        return Some(out);
    }
    let img = image::open(src).ok()?;
    let t = img.thumbnail(320, 320).to_rgb8();
    std::fs::create_dir_all(out.parent()?).ok()?;
    t.save(&out).ok()?;
    Some(out)
}

/// An image decoded, for laying out with `screen_tiles`. Slow for big images: off the UI thread.
pub fn decode(src: &Path) -> Option<RgbaImage> {
    let img = image::open(src).ok()?.into_rgba8();
    (img.width() > 0 && img.height() > 0).then_some(img)
}

pub use image::RgbaImage;

/// A tile's side in pixels: 512 × 512 × 4 bytes is 1 MB. iced uploads an image under 2 MB in
/// the frame that first draws it, and a bigger one on a thread, drawing nothing until it's there.
pub const TILE: u32 = 512;

/// A picture laid out on one screen as the desktop shows it, cut into tiles.
#[derive(Debug, Clone)]
pub struct Tiles {
    /// The screen's size in logical pixels, and its scale.
    pub logical: (f32, f32),
    pub scale: f32,
    /// Its size in pixels.
    pub width: u32,
    pub height: u32,
    /// Rows of tiles, top to bottom: each tile's width, height and RGBA pixels.
    pub rows: Vec<Vec<(u32, u32, Vec<u8>)>>,
}

/// `src` laid out by `fit` on `colour`, on a screen of `logical` size and `scale`, in tiles.
/// Off the UI thread: scaling a big picture takes a moment.
pub fn screen_tiles(src: &RgbaImage, fit: Fit, colour: [u8; 3], logical: (f32, f32), scale: f32) -> Tiles {
    let (pw, ph) = (((logical.0 * scale).round() as u32).max(1), ((logical.1 * scale).round() as u32).max(1));
    let screen = lay_out(src, fit, colour, pw, ph, scale);
    let mut rows = Vec::new();
    for y in (0..ph).step_by(TILE as usize) {
        let mut line = Vec::new();
        for x in (0..pw).step_by(TILE as usize) {
            let (w, h) = (TILE.min(pw - x), TILE.min(ph - y));
            line.push((w, h, image::imageops::crop_imm(&screen, x, y, w, h).to_image().into_raw()));
        }
        rows.push(line);
    }
    Tiles { logical, scale, width: pw, height: ph, rows }
}

/// The whole screen's picture, `pw` × `ph` pixels, as the desktop lays it out.
pub fn lay_out(src: &RgbaImage, fit: Fit, colour: [u8; 3], pw: u32, ph: u32, scale: f32) -> RgbaImage {
    use image::imageops::{self, FilterType};
    let (iw, ih) = (src.width().max(1) as f32, src.height().max(1) as f32);
    let (fw, fh) = (pw as f32, ph as f32);
    let mut screen = RgbaImage::from_pixel(pw, ph, image::Rgba([colour[0], colour[1], colour[2], 255]));
    let resize = |img: &RgbaImage, w: f32, h: f32| imageops::resize(img, (w.round() as u32).max(1), (h.round() as u32).max(1), FilterType::Triangle);
    // centred on the screen (cropped by it if bigger)
    let centred = |screen: &mut RgbaImage, img: &RgbaImage| {
        let (x, y) = ((pw as i64 - img.width() as i64) / 2, (ph as i64 - img.height() as i64) / 2);
        imageops::overlay(screen, img, x, y);
    };
    match fit {
        Fit::Fill => {
            // only the part that shows is scaled, straight to the screen's size
            let s = (fw / iw).max(fh / ih);
            let (cw, ch) = ((fw / s).min(iw), (fh / s).min(ih));
            let (cx, cy) = (((iw - cw) / 2.0) as u32, ((ih - ch) / 2.0) as u32);
            let part = imageops::crop_imm(src, cx, cy, (cw as u32).max(1), (ch as u32).max(1)).to_image();
            imageops::overlay(&mut screen, &resize(&part, fw, fh), 0, 0);
        }
        Fit::Fit => {
            let s = (fw / iw).min(fh / ih);
            centred(&mut screen, &resize(src, iw * s, ih * s));
        }
        Fit::Stretch => imageops::overlay(&mut screen, &resize(src, fw, fh), 0, 0),
        // these are at the image's size in logical pixels
        Fit::Centre | Fit::Tile => {
            let img = if (scale - 1.0).abs() < 0.01 { src.clone() } else { resize(src, iw * scale, ih * scale) };
            if fit == Fit::Centre {
                centred(&mut screen, &img);
            } else {
                for y in (0..ph).step_by(img.height().max(1) as usize) {
                    for x in (0..pw).step_by(img.width().max(1) as usize) {
                        imageops::overlay(&mut screen, &img, x as i64, y as i64);
                    }
                }
            }
        }
    }
    screen
}

/// Every screen's logical size and scale, from niri (each size once). Blocks: off the UI thread.
pub fn screen_sizes() -> Vec<((f32, f32), f32)> {
    let Ok(out) = std::process::Command::new("niri").args(["msg", "-j", "outputs"]).stderr(std::process::Stdio::null()).output() else { return Vec::new() };
    let outs: std::collections::HashMap<String, serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let mut sizes: Vec<((f32, f32), f32)> = outs
        .values()
        .filter_map(|o| {
            let l = &o["logical"];
            Some(((l["width"].as_f64()? as f32, l["height"].as_f64()? as f32), l["scale"].as_f64().unwrap_or(1.0) as f32))
        })
        .collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sizes.dedup();
    sizes
}

/// An image's size in pixels, without decoding it.
pub fn size_of(src: &Path) -> Option<(u32, u32)> {
    image::image_dimensions(src).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves(w: u32, h: u32) -> RgbaImage {
        // left half red, right half blue
        RgbaImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) })
    }

    #[test]
    fn tiles_cover_the_screen_and_stay_small() {
        let t = screen_tiles(&halves(6000, 4000), Fit::Fill, [0, 0, 0], (2560.0, 1440.0), 1.0);
        assert_eq!((t.rows.len(), t.rows[0].len()), (3, 5));
        let (w, h): (u32, u32) = (t.rows[0].iter().map(|x| x.0).sum(), t.rows.iter().map(|r| r[0].1).sum());
        assert_eq!((w, h, t.width, t.height), (2560, 1440, 2560, 1440));
        assert!(t.rows.iter().flatten().all(|x| x.2.len() < 2 * 1024 * 1024 && x.2.len() == (x.0 * x.1 * 4) as usize));
    }

    #[test]
    fn fit_leaves_the_colour_around() {
        // a wide picture on a square screen: bands of the colour above and below
        let s = lay_out(&halves(400, 100), Fit::Fit, [0, 255, 0], 200, 200, 1.0);
        assert_eq!(s.get_pixel(100, 10).0, [0, 255, 0, 255]);
        assert_eq!(s.get_pixel(10, 100).0, [255, 0, 0, 255]);
        assert_eq!(s.get_pixel(190, 100).0, [0, 0, 255, 255]);
    }

    #[test]
    fn fill_crops_the_sides() {
        let s = lay_out(&halves(400, 100), Fit::Fill, [0, 255, 0], 100, 100, 1.0);
        assert_eq!(s.get_pixel(5, 50).0, [255, 0, 0, 255]);
        assert_eq!(s.get_pixel(95, 50).0, [0, 0, 255, 255]);
    }

    #[test]
    fn centre_is_at_logical_size() {
        let s = lay_out(&halves(10, 10), Fit::Centre, [0, 255, 0], 100, 100, 2.0);
        assert_eq!(s.get_pixel(41, 50).0, [255, 0, 0, 255]);
        assert_eq!(s.get_pixel(39, 50).0, [0, 255, 0, 255]);
        assert_eq!(s.get_pixel(59, 50).0, [0, 0, 255, 255]);
    }

    #[test]
    fn old_settings_get_a_crossfade() {
        let d: Desktop = toml::from_str("source = \"slideshow\"\n").unwrap();
        assert_eq!((d.transition, d.transition_ms), (Transition::Crossfade, 1000));
        let d: Desktop = toml::from_str("transition = \"fade-black\"\n").unwrap();
        assert_eq!(d.transition, Transition::FadeBlack);
    }

    #[test]
    fn round_trips_and_defaults() {
        let w: Wallpaper = toml::from_str("[desktop]\nsource = \"gradient\"\nfit = \"tile\"\n[lock]\nsource = \"colour\"\n").unwrap();
        assert_eq!(w.desktop.source, Source::Gradient);
        assert_eq!(w.desktop.fit, Fit::Tile);
        assert_eq!(w.desktop.interval_min, 30);
        assert_eq!(w.lock.source, LockSource::Colour);
        assert_eq!(w.lock.blur, 24);
        let back: Wallpaper = toml::from_str(&toml::to_string_pretty(&w).unwrap()).unwrap();
        assert_eq!(back, w);
    }

    #[test]
    fn slideshow_is_stable_within_a_slot() {
        let dir = std::env::temp_dir().join(format!("tern-slides-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.png", "b.jpg", "c.webp", "notes.txt"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        let d = Desktop { source: Source::Slideshow, folder: dir.to_string_lossy().into(), interval_min: 10, shuffle: false, ..Default::default() };
        assert_eq!(images_in(&dir).len(), 3);
        let t = UNIX_EPOCH + std::time::Duration::from_secs(600 * 7 + 5);
        assert_eq!(slideshow_pick(&d, t), slideshow_pick(&d, t + std::time::Duration::from_secs(300)));
        assert_eq!(slideshow_pick(&d, t).unwrap().file_name().unwrap(), "b.jpg"); // slot 7 % 3 = 1
        assert_eq!(next_change(&d, t), UNIX_EPOCH + std::time::Duration::from_secs(600 * 8));
        let next = Desktop { slide_offset: 1, ..d.clone() };
        assert_eq!(slideshow_pick(&next, t).unwrap().file_name().unwrap(), "c.webp");
        // shuffled: each round shows every picture once
        let sh = Desktop { shuffle: true, ..d.clone() };
        for round in 0..4u64 {
            let mut seen: Vec<PathBuf> = (0..3).map(|k| slideshow_pick(&sh, UNIX_EPOCH + std::time::Duration::from_secs(600 * (round * 3 + k))).unwrap()).collect();
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), 3);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
