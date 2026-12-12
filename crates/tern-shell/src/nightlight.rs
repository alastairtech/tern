//! The night light: warmer colours at night through wlsunset (wlr-gamma-control, which niri
//! offers). tern-shell runs it as the Displays page sets, and starts it again with new options
//! when they change. wlsunset fades in and out itself, by the sun where you are or at set times.

use std::process::{Child, Command};

use crate::config::{Config, NightSchedule};

/// Daytime colour temperature: no change.
const DAY_K: u32 = 6500;
/// How long the fade in and out takes with set times, in seconds.
const FADE_S: u32 = 1200;

#[derive(Default)]
pub struct NightLight {
    child: Option<Child>,
    /// The options it's running with.
    running: Vec<String>,
    /// When it was last started: one that's missing or keeps exiting is tried once a minute.
    started: Option<std::time::Instant>,
    /// The weather file's last change, and the place read from it then.
    weather_seen: Option<std::time::SystemTime>,
    place: Option<(f64, f64)>,
}

impl NightLight {
    /// Run, restart or stop wlsunset to match the settings. Cheap when nothing changed, so it
    /// can run with every settings check.
    pub fn apply(&mut self, cfg: &Config) {
        self.reap();
        let want = if cfg.night_light { self.args(cfg) } else { vec![] };
        let retry_wait = self.started.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60));
        if want == self.running && (want.is_empty() || self.child.is_some() || retry_wait) {
            return;
        }
        self.stop();
        if want.is_empty() {
            return;
        }
        // one left by an earlier tern-shell (restarted in place) would fight this one
        let _ = Command::new("pkill").args(["-u", &std::env::var("USER").unwrap_or_default(), "-x", "wlsunset"]).status();
        match Command::new("wlsunset").args(&want).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
            Ok(c) => self.child = Some(c),
            Err(e) => eprintln!("night light: couldn't start wlsunset ({e}); install it with: sudo pacman -S wlsunset"),
        }
        self.running = want;
        self.started = Some(std::time::Instant::now());
    }

    /// wlsunset's options: how warm, and by the sun (where you are) or at set times. Without a
    /// place, the sun schedule falls back to the set times.
    fn args(&mut self, cfg: &Config) -> Vec<String> {
        let warm = cfg.night_light_warmth.clamp(1500, DAY_K - 100);
        if cfg.night_light_schedule == NightSchedule::Manual {
            // warm all day: wlsunset needs day warmer than night, so 1 K (not visible) above
            // it, with any times
            return ["-t", &warm.to_string(), "-T", &(warm + 1).to_string(), "-S", "06:00", "-s", "18:00"].map(String::from).to_vec();
        }
        let mut a = vec!["-t".to_string(), warm.to_string(), "-T".into(), DAY_K.to_string()];
        let place = if cfg.night_light_schedule == NightSchedule::Sun { self.place() } else { None };
        if let Some((lat, lon)) = place {
            a.extend(["-l".into(), format!("{lat:.2}"), "-L".into(), format!("{lon:.2}")]);
        } else {
            // zero-padded HH:MM, as wlsunset documents
            let hhmm = |s: &str, fallback: &str| Config::parse_hhmm(s).map_or_else(|| fallback.to_string(), |v| format!("{:02}:{:02}", v / 60, v % 60));
            // wlsunset's sunset is when it comes on, its sunrise when it goes off
            a.extend(["-s".into(), hhmm(&cfg.night_light_from, "20:00"), "-S".into(), hhmm(&cfg.night_light_to, "07:00"), "-d".into(), FADE_S.to_string()]);
        }
        a
    }

    /// The Time & weather page's place, read again only when its file changes.
    fn place(&mut self) -> Option<(f64, f64)> {
        let seen = std::fs::metadata(tern_common::weather::path()).and_then(|m| m.modified()).ok();
        if seen != self.weather_seen {
            self.weather_seen = seen;
            self.place = tern_common::weather::Settings::load().place.map(|p| (p.latitude, p.longitude));
        }
        self.place
    }

    /// Forget a wlsunset that has exited, so the next check starts it again.
    fn reap(&mut self) {
        if let Some(c) = &mut self.child
            && c.try_wait().ok().flatten().is_some()
        {
            self.child = None;
        }
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if !self.running.is_empty() {
            // turned off: also one an earlier tern-shell left
            let _ = Command::new("pkill").args(["-u", &std::env::var("USER").unwrap_or_default(), "-x", "wlsunset"]).status();
        }
        self.running.clear();
    }
}

impl Drop for NightLight {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_times_become_wlsunset_options() {
        let cfg = Config { night_light: true, night_light_schedule: NightSchedule::Times, night_light_from: "21:30".into(), night_light_to: "6:45".into(), night_light_warmth: 3500, ..Config::default() };
        let a = NightLight::default().args(&cfg);
        assert_eq!(a, ["-t", "3500", "-T", "6500", "-s", "21:30", "-S", "06:45", "-d", "1200"]);
    }

    #[test]
    fn manual_is_warm_all_day() {
        let cfg = Config { night_light: true, night_light_schedule: NightSchedule::Manual, night_light_warmth: 3500, ..Config::default() };
        let a = NightLight::default().args(&cfg);
        assert_eq!(&a[..4], ["-t", "3500", "-T", "3501"]);
    }

    #[test]
    fn bad_times_fall_back() {
        let cfg = Config { night_light: true, night_light_schedule: NightSchedule::Times, night_light_from: "25:00".into(), night_light_to: "".into(), ..Config::default() };
        let a = NightLight::default().args(&cfg);
        assert!(a.windows(2).any(|w| w == ["-s", "20:00"]) && a.windows(2).any(|w| w == ["-S", "07:00"]));
    }

    #[test]
    fn hhmm() {
        assert_eq!(Config::parse_hhmm("07:30"), Some(450));
        assert_eq!(Config::parse_hhmm("24:00"), None);
        assert_eq!(Config::parse_hhmm("noon"), None);
    }
}
