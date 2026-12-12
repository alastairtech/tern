//! Measuring the workload, each tick, as the change since the last:
//!
//! - how busy each CPU is (/proc/stat);
//! - how much work waits for a free CPU (pressure stall information, /proc/pressure/cpu): the
//!   surest sign more speed or cores would help;
//! - the processor package's power (RAPL energy counters, Intel and AMD), else the battery's
//!   discharge rate;
//! - the work done: instructions completed (perf.rs), else each CPU's busy share times its clock,
//!   summed (GHz of busy time), so power can be weighed against what it buys;
//! - the package's sustained power limit (RAPL's long_term constraint): at it, more speed can't
//!   be had, only spent;
//! - the CPU time and pressure of a cgroup (system.slice…), to size where background work runs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::cpu::read;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the last sample.
    pub dt: f32,
    /// Average busy share across CPUs, and the busiest CPU's (0 to 1).
    pub avg: f32,
    pub top: f32,
    /// Share of the time some task was waiting for a CPU (0 to 1).
    pub pressure: f32,
    pub watts: Option<f32>,
    /// GHz of busy time.
    pub work: f32,
    /// Billions of instructions completed a second, when the counters can be read.
    pub instructions: Option<f32>,
    /// The package's sustained power limit in watts (RAPL only).
    pub limit: Option<f32>,
}

struct Rapl {
    file: PathBuf,
    range: u64,
    last: u64,
}

pub struct Sampler {
    stat: HashMap<u32, (u64, u64)>,
    psi: Option<u64>,
    rapl: Vec<Rapl>,
    /// The packages' sustained power limits summed, in watts.
    limit: Option<f32>,
    instructions: Option<crate::perf::Instructions>,
    cgroups: HashMap<PathBuf, u64>,
    at: Instant,
}

/// The packages' long-term (sustained) power limits, summed, in watts.
fn rapl_limit() -> Option<f32> {
    let mut total = None;
    for e in std::fs::read_dir("/sys/class/powercap").ok()?.flatten() {
        let p = e.path();
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !name.starts_with("intel-rapl:") || name.matches(':').count() != 1 || !read(p.join("name")).is_some_and(|n| n.starts_with("package")) {
            continue;
        }
        for i in 0..3 {
            if read(p.join(format!("constraint_{i}_name"))).as_deref() == Some("long_term") {
                if let Some(uw) = read(p.join(format!("constraint_{i}_power_limit_uw"))).and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0) {
                    *total.get_or_insert(0.0) += uw / 1e6;
                }
            }
        }
    }
    total
}

/// Each CPU's (busy, total) jiffies from /proc/stat.
pub fn parse_stat(text: &str) -> HashMap<u32, (u64, u64)> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("cpu") else { continue };
        let mut it = rest.split_whitespace();
        let Some(Ok(cpu)) = it.next().map(|n| n.parse::<u32>()) else { continue };
        let v: Vec<u64> = it.filter_map(|n| n.parse().ok()).collect();
        if v.len() < 5 {
            continue;
        }
        // user nice system idle iowait irq softirq steal (guest time is in user already)
        let total: u64 = v.iter().take(8).sum();
        let idle = v[3] + v[4];
        out.insert(cpu, (total - idle, total));
    }
    out
}

/// `total=` of the "some" line of a pressure file, in microseconds.
pub fn parse_psi_total(text: &str) -> Option<u64> {
    text.lines().find(|l| l.starts_with("some"))?.split_whitespace().find_map(|f| f.strip_prefix("total="))?.parse().ok()
}

/// `avg10=` of the "some" line, in percent.
pub fn parse_psi_avg10(text: &str) -> Option<f32> {
    text.lines().find(|l| l.starts_with("some"))?.split_whitespace().find_map(|f| f.strip_prefix("avg10="))?.parse().ok()
}

fn rapl_zones() -> Vec<Rapl> {
    let mut out = Vec::new();
    let Ok(dir) = std::fs::read_dir("/sys/class/powercap") else { return out };
    for e in dir.flatten() {
        let p = e.path();
        // the package zones (intel-rapl:0, intel-rapl:1…), not their parts or the mmio copy
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !name.starts_with("intel-rapl:") || name.matches(':').count() != 1 {
            continue;
        }
        if !read(p.join("name")).is_some_and(|n| n.starts_with("package")) {
            continue;
        }
        let file = p.join("energy_uj");
        let (Some(last), Some(range)) = (read(&file).and_then(|s| s.parse().ok()), read(p.join("max_energy_range_uj")).and_then(|s| s.parse().ok())) else {
            continue;
        };
        out.push(Rapl { file, range, last });
    }
    out
}

/// The package energy counters now, each (microjoules, the value it wraps at), for `energy` on
/// the socket (they're root's to read).
pub fn rapl_counters() -> Vec<(u64, u64)> {
    rapl_zones().into_iter().map(|z| (z.last, z.range)).collect()
}

/// The battery's discharge rate in watts, when it's discharging.
pub fn battery_watts() -> Option<f32> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let mut total = None;
    for e in dir.flatten() {
        let p = e.path();
        if read(p.join("type")).as_deref() != Some("Battery") || read(p.join("status")).as_deref() != Some("Discharging") {
            continue;
        }
        let num = |f: &str| read(p.join(f)).and_then(|s| s.parse::<f64>().ok());
        let w = num("power_now").map(|uw| uw / 1e6).or_else(|| Some(num("current_now")? * num("voltage_now")? / 1e12))?;
        *total.get_or_insert(0.0) += w as f32;
    }
    total
}

impl Sampler {
    pub fn new() -> Sampler {
        let stat = std::fs::read_to_string("/proc/stat").map(|t| parse_stat(&t)).unwrap_or_default();
        let psi = std::fs::read_to_string("/proc/pressure/cpu").ok().and_then(|t| parse_psi_total(&t));
        let cpus: Vec<u32> = stat.keys().copied().collect();
        let rapl = rapl_zones();
        // the limit is the package's, so it's only compared with the package's own power
        let limit = if rapl.is_empty() { None } else { rapl_limit() };
        Sampler { stat, psi, rapl, limit, instructions: crate::perf::Instructions::open(&cpus), cgroups: HashMap::new(), at: Instant::now() }
    }

    /// How work is measured, for the status and the graph's key.
    pub fn work_unit(&self) -> &'static str {
        if self.instructions.is_some() { "G instr/s" } else { "GHz busy" }
    }

    pub fn limit(&self) -> Option<f32> {
        self.limit
    }

    /// The power reading's source, for the status.
    pub fn power_source(&self) -> &'static str {
        if self.rapl.is_empty() { "battery" } else { "RAPL" }
    }

    pub fn sample(&mut self) -> Sample {
        let now = Instant::now();
        let dt = now.duration_since(self.at).as_secs_f32().max(0.001);
        self.at = now;
        let mut s = Sample { dt, ..Default::default() };

        let stat = std::fs::read_to_string("/proc/stat").map(|t| parse_stat(&t)).unwrap_or_default();
        let mut n = 0;
        for (cpu, (busy, total)) in &stat {
            let Some((b0, t0)) = self.stat.get(cpu) else { continue };
            let dt_j = total.saturating_sub(*t0);
            if dt_j == 0 {
                continue;
            }
            let u = (busy.saturating_sub(*b0) as f32 / dt_j as f32).clamp(0.0, 1.0);
            n += 1;
            s.avg += u;
            s.top = s.top.max(u);
            let khz = read(format!("/sys/devices/system/cpu/cpu{cpu}/cpufreq/scaling_cur_freq")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            s.work += u * khz / 1e6;
        }
        if n > 0 {
            s.avg /= n as f32;
        }
        self.stat = stat;

        if let Some(total) = std::fs::read_to_string("/proc/pressure/cpu").ok().and_then(|t| parse_psi_total(&t)) {
            if let Some(t0) = self.psi {
                s.pressure = (total.saturating_sub(t0) as f32 / 1e6 / dt).clamp(0.0, 1.0);
            }
            self.psi = Some(total);
        }

        if let Some(c) = &mut self.instructions {
            s.instructions = Some((c.since() as f64 / 1e9 / dt as f64) as f32);
        }
        s.limit = self.limit;

        if !self.rapl.is_empty() {
            let mut joules = 0.0;
            let mut ok = true;
            for z in &mut self.rapl {
                let Some(v) = read(&z.file).and_then(|s| s.parse::<u64>().ok()) else {
                    ok = false;
                    continue;
                };
                let d = if v >= z.last { v - z.last } else { v + z.range - z.last };
                z.last = v;
                joules += d as f64 / 1e6;
            }
            s.watts = ok.then_some((joules / dt as f64) as f32);
        } else {
            s.watts = battery_watts();
        }
        s
    }

    /// A cgroup's CPU use since last asked, in CPUs' worth (2.0: two CPUs busy), and its pressure
    /// (avg10, percent). None when it isn't there.
    pub fn cgroup(&mut self, dir: &Path, dt: f32) -> Option<(f32, f32)> {
        let stat = std::fs::read_to_string(dir.join("cpu.stat")).ok()?;
        let usec: u64 = stat.lines().find_map(|l| l.strip_prefix("usage_usec ")).and_then(|v| v.trim().parse().ok())?;
        let pressure = std::fs::read_to_string(dir.join("cpu.pressure")).ok().and_then(|t| parse_psi_avg10(&t)).unwrap_or(0.0);
        let used = match self.cgroups.insert(dir.to_path_buf(), usec) {
            Some(prev) => usec.saturating_sub(prev) as f32 / 1e6 / dt.max(0.001),
            None => 0.0,
        };
        Some((used, pressure))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_files() {
        let stat = "cpu  10 0 10 100 0 0 0 0 0 0\ncpu0 4 0 4 50 2 0 0 0 0 0\ncpu1 6 0 6 50 0 0 0 0 0 0\nintr 1 2\n";
        let s = parse_stat(stat);
        assert_eq!(s[&0], (8, 60));
        assert_eq!(s[&1], (12, 62));
        assert!(!s.contains_key(&2));
        let psi = "some avg10=1.50 avg60=0.00 avg300=0.00 total=6858510\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
        assert_eq!(parse_psi_total(psi), Some(6858510));
        assert_eq!(parse_psi_avg10(psi), Some(1.5));
    }
}
