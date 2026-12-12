//! The CPU settings tern-powerd changes, each a sysfs file, and a snapshot of them as they were
//! so they can be put back (when Dynamic goes off, or tern-powerd stops):
//!
//! - the energy/performance preference (EPP: intel_pstate and amd-pstate in active mode), which
//!   the processor's own frequency control follows, every policy's;
//! - the governor, only where EPP needs it ("performance" pins EPP, so "powersave" while on);
//! - turbo: intel_pstate's no_turbo, else cpufreq's boost (global, or each policy's);
//! - without EPP (acpi-cpufreq, ARM cpufreq…), a ceiling on each policy's clock instead.

use std::path::{Path, PathBuf};

use crate::cpu::read;

const CPUFREQ: &str = "/sys/devices/system/cpu/cpufreq";

#[derive(Debug, Clone)]
enum Boost {
    /// intel_pstate: 1 is off.
    NoTurbo(PathBuf),
    /// cpufreq/boost or each policy's boost: 1 is on.
    Boost(Vec<PathBuf>),
    None,
}

#[derive(Debug, Clone)]
struct Policy {
    dir: PathBuf,
    epp: Option<Vec<String>>,
    hw_min: u64,
    hw_max: u64,
}

#[derive(Debug, Clone)]
pub struct Knobs {
    policies: Vec<Policy>,
    boost: Boost,
}

/// What a level asks of the CPU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Want {
    /// EPP names in order of preference: the first the CPU offers is used.
    pub epp: &'static [&'static str],
    pub boost: bool,
    /// Without EPP: the share of the clock range allowed.
    pub clock: f32,
}

/// Files and their values, to put back. Saved to disk too, so a tern-powerd that crashed puts
/// back the real originals, not its own values, when it starts again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot(pub Vec<(PathBuf, String)>);

impl Snapshot {
    pub fn to_text(&self) -> String {
        self.0.iter().map(|(p, v)| format!("{}\t{v}\n", p.display())).collect()
    }

    pub fn from_text(t: &str) -> Snapshot {
        Snapshot(t.lines().filter_map(|l| l.split_once('\t')).map(|(p, v)| (PathBuf::from(p), v.to_string())).collect())
    }
}

fn write(p: &Path, v: &str) -> Result<(), String> {
    std::fs::write(p, v).map_err(|e| format!("{}: {e}", p.display()))
}

impl Knobs {
    pub fn detect() -> Knobs {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(CPUFREQ)
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("policy"))).collect())
            .unwrap_or_default();
        dirs.sort_by_key(|p| p.file_name().and_then(|n| n.to_string_lossy().trim_start_matches("policy").parse::<u32>().ok()).unwrap_or(0));
        let policies = dirs
            .into_iter()
            .map(|dir| {
                let epp = dir
                    .join("energy_performance_preference")
                    .exists()
                    .then(|| read(dir.join("energy_performance_available_preferences")).unwrap_or_default().split_whitespace().map(String::from).collect::<Vec<_>>())
                    .filter(|v| !v.is_empty());
                let num = |f: &str| read(dir.join(f)).and_then(|s| s.parse().ok()).unwrap_or(0);
                Policy { hw_min: num("cpuinfo_min_freq"), hw_max: num("cpuinfo_max_freq"), epp, dir }
            })
            .collect::<Vec<_>>();
        let no_turbo = PathBuf::from("/sys/devices/system/cpu/intel_pstate/no_turbo");
        let global = PathBuf::from(CPUFREQ).join("boost");
        let each: Vec<PathBuf> = policies.iter().map(|p| p.dir.join("boost")).filter(|p| p.exists()).collect();
        let boost = if no_turbo.exists() {
            Boost::NoTurbo(no_turbo)
        } else if global.exists() {
            Boost::Boost(vec![global])
        } else if !each.is_empty() {
            Boost::Boost(each)
        } else {
            Boost::None
        };
        Knobs { policies, boost }
    }

    pub fn has_epp(&self) -> bool {
        self.policies.iter().any(|p| p.epp.is_some())
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut f = Vec::new();
        for p in &self.policies {
            if p.epp.is_some() {
                f.push(p.dir.join("scaling_governor"));
                f.push(p.dir.join("energy_performance_preference"));
            } else {
                f.push(p.dir.join("scaling_max_freq"));
            }
        }
        match &self.boost {
            Boost::NoTurbo(p) => f.push(p.clone()),
            Boost::Boost(v) => f.extend(v.iter().cloned()),
            Boost::None => {}
        }
        f
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot(self.files().into_iter().filter_map(|p| read(&p).map(|v| (p, v))).collect())
    }

    /// Put the snapshot back: EPP before the governor (EPP can't change once it's "performance").
    /// `only_boost`: just turbo, for when another program has set a profile of its own.
    pub fn restore(&self, snap: &Snapshot, only_boost: bool) -> Vec<String> {
        let boost_files: Vec<PathBuf> = match &self.boost {
            Boost::NoTurbo(p) => vec![p.clone()],
            Boost::Boost(v) => v.clone(),
            Boost::None => vec![],
        };
        let mut errors = Vec::new();
        let mut items: Vec<&(PathBuf, String)> = snap.0.iter().filter(|(p, _)| !only_boost || boost_files.contains(p)).collect();
        items.sort_by_key(|(p, _)| p.ends_with("scaling_governor"));
        for (p, v) in items {
            if read(p).as_deref() != Some(v.as_str()) {
                if let Err(e) = write(p, v) {
                    errors.push(e);
                }
            }
        }
        errors
    }

    /// Set what a level wants, writing only what differs (it's checked every tick, so a change
    /// made behind its back is corrected). Returns (EPP, turbo) as set, for the status.
    pub fn apply(&self, want: &Want) -> (String, String, Vec<String>) {
        let mut errors = Vec::new();
        let mut epp_now = String::new();
        for p in &self.policies {
            if let Some(avail) = &p.epp {
                let gov = p.dir.join("scaling_governor");
                if read(&gov).as_deref() == Some("performance") {
                    if let Err(e) = write(&gov, "powersave") {
                        errors.push(e);
                    }
                }
                let Some(name) = want.epp.iter().find(|n| avail.iter().any(|a| a == *n)) else { continue };
                let f = p.dir.join("energy_performance_preference");
                if read(&f).as_deref() != Some(*name) {
                    if let Err(e) = write(&f, name) {
                        errors.push(e);
                    }
                }
                epp_now = name.to_string();
            } else if p.hw_max > p.hw_min {
                let cap = p.hw_min + ((p.hw_max - p.hw_min) as f32 * want.clock.clamp(0.0, 1.0)) as u64;
                let f = p.dir.join("scaling_max_freq");
                if read(&f).and_then(|s| s.parse::<u64>().ok()) != Some(cap) {
                    if let Err(e) = write(&f, &cap.to_string()) {
                        errors.push(e);
                    }
                }
                epp_now = format!("clock up to {:.1} GHz", cap as f32 / 1e6);
            }
        }
        let boost_now = match &self.boost {
            Boost::NoTurbo(p) => {
                let v = if want.boost { "0" } else { "1" };
                if read(p).as_deref() != Some(v) {
                    if let Err(e) = write(p, v) {
                        errors.push(e);
                    }
                }
                if want.boost { "on" } else { "off" }
            }
            Boost::Boost(files) => {
                let v = if want.boost { "1" } else { "0" };
                for p in files {
                    if read(p).as_deref() != Some(v) {
                        if let Err(e) = write(p, v) {
                            errors.push(e);
                        }
                    }
                }
                if want.boost { "on" } else { "off" }
            }
            Boost::None => "not available",
        };
        (epp_now, boost_now.to_string(), errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_text_round_trips() {
        let s = Snapshot(vec![
            (PathBuf::from("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference"), "balance_power".into()),
            (PathBuf::from("/sys/devices/system/cpu/intel_pstate/no_turbo"), "1".into()),
        ]);
        assert_eq!(Snapshot::from_text(&s.to_text()), s);
    }
}
