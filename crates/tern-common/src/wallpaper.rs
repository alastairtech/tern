//! Wallpaper settings (~/.config/tern/wallpaper.toml), written by tern-settings and read by
//! tern-wallpaper (the desktop) and tern-lock (the lock screen); plus the image work they share:
//! slideshow picks, blurred copies and thumbnails, cached in ~/.cache/tern.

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

impl Wallpaper {
    /// Folders to pick from: ~/Pictures/wallpapers and friends that exist, then the added ones.
    pub fn picker_folders(&self) -> Vec<PathBuf> {
        let home = crate::home();
        let mut out: Vec<PathBuf> = Vec::new();
        let candidates = [
            home.join("Pictures/Wallpapers"),
            home.join("Pictures/wallpapers"),
            home.join("Pictures/wallhaven"),
            home.join("Pictures"),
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
    /// The saved settings; the first time, DMS's wallpaper if there is one.
    pub fn load() -> Wallpaper {
        match std::fs::read_to_string(path()) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("tern: ignoring bad {}: {e}", path().display());
                Wallpaper::default()
            }),
            Err(_) => {
                let mut w = Wallpaper::default();
                if let Some(p) = dms_wallpaper() {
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

/// An image decoded to RGBA: width, height and pixels. Slow for big images: call off the UI thread.
pub fn decode_rgba(src: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(src).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    (w > 0 && h > 0).then(|| (w, h, img.into_raw()))
}

/// An image's size in pixels, without decoding it.
pub fn size_of(src: &Path) -> Option<(u32, u32)> {
    image::image_dimensions(src).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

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
