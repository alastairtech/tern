//! Font families installed on the system, for the settings window, and turning a
//! family name from the settings into an iced `Font`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::Font;

/// Families that can show Latin text, and the monospaced ones, sorted, from fontconfig.
pub fn installed() -> (Vec<String>, Vec<String>) {
    let list = |args: &[&str]| -> Vec<String> {
        let out = std::process::Command::new("fc-list").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        out.lines().filter_map(|l| l.split(',').next()).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect()
    };
    let skip = |f: &String| {
        let l = f.to_lowercase();
        l.contains("emoji") || l.contains("symbol") || l.contains("signwriting") || l.contains("dingbat")
    };
    let mut text: Vec<String> = list(&[":lang=en", "family"]).into_iter().filter(|f| !skip(f)).collect();
    // monospaced (100) and dual-width (90) fonts both work for numbers
    let mut mono: Vec<String> = list(&[":spacing=100", "family"]).into_iter().chain(list(&[":spacing=90", "family"])).filter(|f| !skip(f)).collect();
    for v in [&mut text, &mut mono] {
        v.sort_by_key(|f| f.to_lowercase());
        v.dedup();
    }
    (text, mono)
}

/// The font for a family name; empty means `fallback`.
/// iced wants a `&'static str`, so each distinct name is kept for the life of the process.
pub fn font(name: &str, fallback: Font) -> Font {
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let name = name.trim();
    if name.is_empty() {
        return fallback;
    }
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap();
    let s: &'static str = names.entry(name.to_string()).or_insert_with(|| Box::leak(name.to_string().into_boxed_str()));
    Font { family: iced::font::Family::Name(s), ..fallback }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_and_names() {
        let (text, mono) = super::installed();
        assert!(text.windows(2).all(|w| w[0].to_lowercase() <= w[1].to_lowercase()));
        assert!(!text.iter().chain(&mono).any(|f| f.to_lowercase().contains("emoji")));
        let a = super::font("Open Sans", iced::Font::DEFAULT);
        let b = super::font(" Open Sans ", iced::Font::DEFAULT);
        assert_eq!(a, b);
        assert_eq!(super::font("", iced::Font::MONOSPACE), iced::Font::MONOSPACE);
        eprintln!("{} text fonts, mono: {mono:?}", text.len());
    }
}
