//! Location and weather: the place you chose on the Time & Weather page, the units to show, and
//! the forecast for it from Open-Meteo (open-meteo.com, free, no key). Place search uses
//! Open-Meteo's geocoding API. Requests go through `curl`, called off the UI thread.
//! Settings live in `~/.config/tern/weather.toml`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A place from Open-Meteo's geocoding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    /// State or region, when there is one.
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
    /// IANA timezone, e.g. `Australia/Melbourne`.
    #[serde(default)]
    pub timezone: String,
}

impl Place {
    /// "Melbourne, Victoria, Australia".
    pub fn label(&self) -> String {
        [self.name.as_str(), self.region.as_str(), self.country.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ")
    }
}

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindUnit {
    Kmh,
    Mph,
    Ms,
    Kn,
}

impl WindUnit {
    pub const ALL: [WindUnit; 4] = [WindUnit::Kmh, WindUnit::Mph, WindUnit::Ms, WindUnit::Kn];

    pub fn label(self) -> &'static str {
        match self {
            WindUnit::Kmh => "km/h",
            WindUnit::Mph => "mph",
            WindUnit::Ms => "m/s",
            WindUnit::Kn => "kn",
        }
    }

    fn api(self) -> &'static str {
        match self {
            WindUnit::Kmh => "kmh",
            WindUnit::Mph => "mph",
            WindUnit::Ms => "ms",
            WindUnit::Kn => "kn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Where the weather is for; `None` until one is chosen (then there is no weather).
    pub place: Option<Place>,
    pub temperature: TempUnit,
    pub wind: WindUnit,
    /// Minutes between updates.
    pub refresh_min: u32,
    /// Show the weather in the overview's side panel and the calendar.
    pub enabled: bool,
    /// Show a notification with the weather each time it updates.
    pub notify: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { place: None, temperature: TempUnit::Celsius, wind: WindUnit::Kmh, refresh_min: 30, enabled: true, notify: false }
    }
}

pub fn path() -> PathBuf {
    crate::config_dir().join("weather.toml")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(crate::config_dir())?;
        std::fs::write(path(), format!("# Tern Settings' Time & Weather page. Weather from Open-Meteo.\n{text}"))
    }

    pub fn modified() -> Option<std::time::SystemTime> {
        std::fs::metadata(path()).and_then(|m| m.modified()).ok()
    }

    pub fn temp_symbol(&self) -> &'static str {
        match self.temperature {
            TempUnit::Celsius => "°C",
            TempUnit::Fahrenheit => "°F",
        }
    }
}

/// A day of the forecast.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// `YYYY-MM-DD`, in the place's timezone.
    pub date: String,
    pub code: u8,
    pub max: f32,
    pub min: f32,
    /// Chance of rain or snow, in percent.
    pub precip_chance: Option<u8>,
}

/// An hour of the forecast.
#[derive(Debug, Clone, PartialEq)]
pub struct Hour {
    /// `YYYY-MM-DDTHH:MM`, in the place's timezone.
    pub time: String,
    pub code: u8,
    pub is_day: bool,
    pub temperature: f32,
    /// Chance of rain or snow, in percent.
    pub precip_chance: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub temperature: f32,
    pub feels_like: f32,
    pub humidity: Option<u8>,
    pub wind: f32,
    pub code: u8,
    pub is_day: bool,
    /// Today first.
    pub days: Vec<Day>,
    /// From the hour it was asked for on.
    pub hours: Vec<Hour>,
    /// The place's timezone, in seconds ahead of UTC.
    pub utc_offset: i32,
}

impl Weather {
    /// The hours from `now` on (`YYYY-MM-DDTHH:MM` in the place's timezone), the one under way
    /// first: an older forecast's first hours may have passed.
    pub fn hours_from<'a>(&'a self, now: &str) -> impl Iterator<Item = &'a Hour> {
        // the times sort as text; up to the hour, so the one under way counts
        let hour = now.get(..13).unwrap_or(now).to_string();
        self.hours.iter().filter(move |h| h.time.get(..13).is_some_and(|t| t >= hour.as_str()))
    }

    /// The weather in a few words, for a notification: a heading and a line under it.
    pub fn summary(&self, s: &Settings) -> (String, String) {
        let place = s.place.as_ref().map(|p| format!("{}: ", p.name)).unwrap_or_default();
        let title = format!("{place}{:.0}{}, {}", self.temperature, s.temp_symbol(), describe(self.code).to_lowercase());
        let mut body = format!("Feels like {:.0}°", self.feels_like);
        if let Some(d) = self.days.first() {
            body.push_str(&format!(" · today {:.0}° to {:.0}°", d.min, d.max));
            if let Some(p) = d.precip_chance.filter(|p| *p >= 20) {
                body.push_str(&format!(" · {p}% chance of rain or snow"));
            }
        }
        (title, body)
    }
}

/// A WMO weather code in words.
pub fn describe(code: u8) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm, hail",
        _ => "Unknown",
    }
}

/// A plain symbol for a WMO weather code (in most fonts, unlike emoji).
pub fn symbol(code: u8, is_day: bool) -> &'static str {
    match code {
        0 | 1 if is_day => "☀",
        0 | 1 => "☾",
        2 => "⛅",
        3 | 45 | 48 => "☁",
        51..=67 | 80..=82 => "☂",
        71..=77 | 85 | 86 => "❄",
        95..=99 => "⚡",
        _ => "·",
    }
}

fn curl(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("curl")
        .args(["-fsS", "--max-time", "15", "-A", "tern-weather"])
        .args(args)
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if e.is_empty() { "Couldn't reach Open-Meteo".into() } else { e })
    }
}

/// Find places by name (Open-Meteo geocoding). Blocking.
pub fn search(name: &str) -> Result<Vec<Place>, String> {
    let body = curl(&["--get", "https://geocoding-api.open-meteo.com/v1/search", "--data-urlencode", &format!("name={}", name.trim()), "-d", "count=8", "-d", "language=en", "-d", "format=json"])?;
    parse_places(&body)
}

pub fn parse_places(body: &str) -> Result<Vec<Place>, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let Some(list) = v["results"].as_array() else { return Ok(vec![]) };
    Ok(list
        .iter()
        .filter_map(|r| {
            Some(Place {
                name: r["name"].as_str()?.to_string(),
                region: r["admin1"].as_str().unwrap_or("").to_string(),
                country: r["country"].as_str().unwrap_or("").to_string(),
                latitude: r["latitude"].as_f64()?,
                longitude: r["longitude"].as_f64()?,
                timezone: r["timezone"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect())
}

/// The weather now and the next days for the chosen place. Blocking.
pub fn fetch(s: &Settings) -> Result<Weather, String> {
    let p = s.place.as_ref().ok_or("No place chosen")?;
    let unit = match s.temperature {
        TempUnit::Celsius => "celsius",
        TempUnit::Fahrenheit => "fahrenheit",
    };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
         &timezone=auto&forecast_days=7&forecast_hours=24&temperature_unit={unit}&wind_speed_unit={}",
        p.latitude,
        p.longitude,
        s.wind.api()
    );
    parse_forecast(&curl(&[&url])?)
}

pub fn parse_forecast(body: &str) -> Result<Weather, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if let Some(reason) = v["reason"].as_str() {
        return Err(reason.to_string());
    }
    let c = &v["current"];
    let f = |x: &serde_json::Value| x.as_f64().map(|n| n as f32);
    let d = &v["daily"];
    let col = |k: &str| d[k].as_array().cloned().unwrap_or_default();
    let (dates, codes, maxs, mins, chances) = (col("time"), col("weather_code"), col("temperature_2m_max"), col("temperature_2m_min"), col("precipitation_probability_max"));
    let days = (0..dates.len())
        .filter_map(|i| {
            Some(Day {
                date: dates[i].as_str()?.to_string(),
                code: codes.get(i)?.as_u64()? as u8,
                max: f(maxs.get(i)?)?,
                min: f(mins.get(i)?)?,
                precip_chance: chances.get(i).and_then(|x| x.as_u64()).map(|n| n as u8),
            })
        })
        .collect();
    let h = &v["hourly"];
    let hours = h["time"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, time)| {
            Some(Hour {
                time: time.as_str()?.to_string(),
                code: h["weather_code"][i].as_u64()? as u8,
                is_day: h["is_day"][i].as_u64() != Some(0),
                temperature: f(&h["temperature_2m"][i])?,
                precip_chance: h["precipitation_probability"][i].as_u64().map(|n| n as u8),
            })
        })
        .collect();
    Ok(Weather {
        temperature: f(&c["temperature_2m"]).ok_or("No current weather")?,
        feels_like: f(&c["apparent_temperature"]).unwrap_or_default(),
        humidity: c["relative_humidity_2m"].as_u64().map(|n| n as u8),
        wind: f(&c["wind_speed_10m"]).unwrap_or_default(),
        code: c["weather_code"].as_u64().unwrap_or(0) as u8,
        is_day: c["is_day"].as_u64() != Some(0),
        days,
        hours,
        utc_offset: v["utc_offset_seconds"].as_i64().unwrap_or(0) as i32,
    })
}

/// The system timezone (`timedatectl`), e.g. `Australia/Melbourne`.
pub fn system_timezone() -> Option<String> {
    let out = std::process::Command::new("timedatectl").args(["show", "-p", "Timezone", "--value"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Every timezone the system knows.
pub fn timezones() -> Vec<String> {
    std::process::Command::new("timedatectl")
        .arg("list-timezones")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_open_meteo() {
        let places = parse_places(
            r#"{"results":[{"id":1,"name":"Melbourne","latitude":-37.814,"longitude":144.96332,"timezone":"Australia/Melbourne","country":"Australia","admin1":"Victoria"},{"id":2,"name":"Melbourne","latitude":28.08,"longitude":-80.6,"country":"United States"}]}"#,
        )
        .unwrap();
        assert_eq!(places.len(), 2);
        assert_eq!(places[0].label(), "Melbourne, Victoria, Australia");
        assert_eq!(places[1].timezone, "");
        assert!(parse_places(r#"{"generationtime_ms":0.1}"#).unwrap().is_empty());
        let w = parse_forecast(
            r#"{"utc_offset_seconds":39600,
                "hourly":{"time":["2026-12-06T14:00","2026-12-06T15:00","2026-12-06T16:00"],"weather_code":[2,3,null],"temperature_2m":[18.4,19.0,19.5],"precipitation_probability":[5,null,10],"is_day":[1,0,1]},
                "current":{"temperature_2m":18.4,"apparent_temperature":17.1,"relative_humidity_2m":62,"weather_code":2,"wind_speed_10m":14.2,"is_day":1},
                "daily":{"time":["2026-12-06","2026-12-07"],"weather_code":[2,61],"temperature_2m_max":[22.1,19.0],"temperature_2m_min":[12.3,11.8],"precipitation_probability_max":[10,80]}}"#,
        )
        .unwrap();
        assert_eq!(w.code, 2);
        assert_eq!(w.days.len(), 2);
        assert_eq!(w.days[1].precip_chance, Some(80));
        assert_eq!(w.utc_offset, 39600);
        // an hour with no weather is left out
        assert_eq!(w.hours.len(), 2);
        assert!(w.hours[0].is_day && !w.hours[1].is_day);
        assert_eq!(w.hours[1].precip_chance, None);
        // the hour under way still counts, and passed ones don't
        assert_eq!(w.hours_from("2026-12-06T14:59").count(), 2);
        assert_eq!(w.hours_from("2026-12-06T15:10").next().unwrap().temperature, 19.0);
        let s = Settings { place: Some(places[0].clone()), ..Default::default() };
        assert_eq!(w.summary(&s), ("Melbourne: 18°C, partly cloudy".into(), "Feels like 17° · today 12° to 22°".into()));
        assert_eq!(describe(61), "Light rain");
        assert!(parse_forecast(r#"{"error":true,"reason":"Latitude must be in range"}"#).is_err());
    }
}
