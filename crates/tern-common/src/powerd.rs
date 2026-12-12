//! Talking to tern-powerd, the system service behind the Dynamic power profile, over its socket.
//! One request per connection: a line in (`status`, `dynamic on`, `dynamic off`), lines out.
//! `status` answers `key=value` lines; the others `ok` or `error: …`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub const SOCKET: &str = "/run/tern-powerd.sock";

/// The profile name Tern uses for it, next to power-profiles-daemon's.
pub const PROFILE: &str = "dynamic";

/// What tern-powerd is doing, as `status` reports it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// Dynamic is on (tern-powerd is steering the CPU).
    pub on: bool,
    /// Idle, Light, Busy, Heavy or Max (empty when off).
    pub level: String,
    /// Why it's at that level, in words.
    pub reason: String,
    /// The processor package's power draw, in watts (RAPL, else the battery's rate).
    pub watts: Option<f32>,
    /// Work being done, in `unit`: billions of instructions a second where the counters can be
    /// read ("G instr/s"), else the busy share of each core times its clock, summed ("GHz busy").
    pub work: f32,
    pub unit: String,
    /// The CPU and how tern-powerd groups its cores.
    pub cpu: String,
    /// Where system services and background apps may run: CPU numbers, or "all".
    pub background: String,
    /// The energy preference and turbo it has set.
    pub epp: String,
    pub boost: String,
    /// Anything that stops it working (another power tool, no permission…).
    pub error: String,
}

impl Status {
    pub fn parse(text: &str) -> Status {
        let mut s = Status::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.to_string();
            match k {
                "dynamic" => s.on = v == "on",
                "level" => s.level = v,
                "reason" => s.reason = v,
                "watts" => s.watts = v.parse().ok(),
                "work" => s.work = v.parse().unwrap_or(0.0),
                "unit" => s.unit = v,
                "cpu" => s.cpu = v,
                "background" => s.background = v,
                "epp" => s.epp = v,
                "boost" => s.boost = v,
                "error" => s.error = v,
                _ => {}
            }
        }
        s
    }

    pub fn format(&self) -> String {
        let one = |s: &str| s.replace('\n', " ");
        let mut out = format!("dynamic={}\n", if self.on { "on" } else { "off" });
        for (k, v) in [
            ("level", &self.level),
            ("reason", &self.reason),
            ("cpu", &self.cpu),
            ("background", &self.background),
            ("epp", &self.epp),
            ("boost", &self.boost),
            ("unit", &self.unit),
            ("error", &self.error),
        ] {
            out += &format!("{k}={}\n", one(v));
        }
        if let Some(w) = self.watts {
            out += &format!("watts={w:.2}\n");
        }
        out += &format!("work={:.2}\n", self.work);
        out
    }

    /// "Light: 3.2 W, background on CPUs 4-11", for a status line.
    pub fn summary(&self) -> String {
        if !self.error.is_empty() {
            return self.error.clone();
        }
        if !self.on {
            return "Off".into();
        }
        let mut s = self.level.clone();
        if let Some(w) = self.watts {
            s += &format!(", {w:.1} W");
        }
        if !self.background.is_empty() && self.background != "all" {
            s += &format!(", background work on CPUs {}", self.background);
        }
        s
    }
}

/// One point of the history (every [`HISTORY_EVERY`], the last [`HISTORY_POINTS`]), for the side
/// panel's graph: answered to `history`, a line each, oldest first: `level watts work avg cpus`
/// (`-` for watts when there's no reading; cpus 0 when background work may use all of them).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    /// The highest level in the interval, 0 (Idle) to 4 (Max); None while Dynamic was off.
    pub level: Option<u8>,
    pub watts: Option<f32>,
    /// Work, in the status's unit, and the average busy share of the CPUs (0 to 1).
    pub work: f32,
    pub avg: f32,
    /// How many CPUs background work was kept to (0: all).
    pub cpus: u32,
}

pub const HISTORY_EVERY: Duration = Duration::from_secs(2);
pub const HISTORY_POINTS: usize = 150;

impl Point {
    pub fn format(&self) -> String {
        format!(
            "{} {} {:.2} {:.3} {}",
            self.level.map_or("-".into(), |l| l.to_string()),
            self.watts.map_or("-".into(), |w| format!("{w:.2}")),
            self.work,
            self.avg,
            self.cpus
        )
    }

    pub fn parse(line: &str) -> Option<Point> {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 5 {
            return None;
        }
        Some(Point { level: f[0].parse().ok(), watts: f[1].parse().ok(), work: f[2].parse().ok()?, avg: f[3].parse().ok()?, cpus: f[4].parse().ok()? })
    }
}

pub fn history() -> Option<Vec<Point>> {
    request("history").ok().map(|t| t.lines().filter_map(Point::parse).collect())
}

/// tern-powerd is installed and running (its socket is there).
pub fn available() -> bool {
    Path::new(SOCKET).exists()
}

/// Send one request and read the whole answer.
pub fn request(line: &str) -> Result<String, String> {
    let mut s = UnixStream::connect(SOCKET).map_err(|e| format!("tern-powerd isn't running ({e})"))?;
    let t = Some(Duration::from_secs(3));
    s.set_read_timeout(t).ok();
    s.set_write_timeout(t).ok();
    s.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut out = String::new();
    for l in BufReader::new(s).lines() {
        let l = l.map_err(|e| e.to_string())?;
        out += &l;
        out.push('\n');
    }
    Ok(out)
}

pub fn status() -> Option<Status> {
    request("status").ok().map(|t| Status::parse(&t))
}

/// Turn Dynamic on or off.
pub fn set_dynamic(on: bool) -> Result<(), String> {
    let reply = request(if on { "dynamic on" } else { "dynamic off" })?;
    let reply = reply.trim();
    match reply.strip_prefix("error: ") {
        Some(e) => Err(e.to_string()),
        None if reply == "ok" => Ok(()),
        None => Err(format!("tern-powerd answered: {reply}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_round_trips() {
        let s = Status {
            on: true,
            level: "Light".into(),
            reason: "a little work".into(),
            watts: Some(3.25),
            work: 1.5,
            unit: "G instr/s".into(),
            cpu: "Intel hybrid".into(),
            background: "4-11".into(),
            epp: "balance_power".into(),
            boost: "off".into(),
            error: String::new(),
        };
        assert_eq!(Status::parse(&s.format()), s);
        assert_eq!(s.summary(), "Light, 3.2 W, background work on CPUs 4-11");
    }

    #[test]
    fn points_round_trip() {
        let p = Point { level: Some(2), watts: Some(4.5), work: 3.25, avg: 0.125, cpus: 4 };
        assert_eq!(Point::parse(&p.format()), Some(p));
        let off = Point { level: None, watts: None, work: 0.5, avg: 0.0, cpus: 0 };
        assert_eq!(Point::parse(&off.format()), Some(off));
    }
}
