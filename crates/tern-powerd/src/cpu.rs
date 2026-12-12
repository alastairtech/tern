//! The processor's layout: which CPUs (hardware threads) are online, which are the efficient
//! ones, and how threads pair up into cores. Read from sysfs, for the kinds in use today:
//!
//! - Intel hybrid (12th gen on): the kernel lists the P-cores in /sys/devices/cpu_core/cpus and
//!   the E-cores in /sys/devices/cpu_atom/cpus.
//! - ARM big.LITTLE and DynamIQ: each CPU's cpu_capacity (1024 for the biggest); the smallest
//!   tier is the efficient one.
//! - AMD with compact cores (Zen 4c/5c next to Zen 4/5) and anything else mixed: the compact
//!   cores top out at a clearly lower clock (cpuinfo_max_freq).
//! - All the same: no efficient cores, so background work is packed onto a few cores at the end
//!   (the rest then stay in their deepest sleep), the same idea.

use std::path::Path;

pub fn read(p: impl AsRef<Path>) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn cpu_file(cpu: u32, rest: &str) -> String {
    format!("/sys/devices/system/cpu/cpu{cpu}/{rest}")
}

/// "0-3,8,10-11" to [0, 1, 2, 3, 8, 10, 11].
pub fn parse_list(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for part in s.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                    out.extend(a..=b);
                }
            }
            None => out.extend(part.trim().parse::<u32>().ok()),
        }
    }
    out
}

/// [0, 1, 2, 3, 8, 10, 11] to "0-3,8,10-11" (sorted first), for AllowedCPUs= and for people.
pub fn format_list(cpus: &[u32]) -> String {
    let mut v = cpus.to_vec();
    v.sort_unstable();
    v.dedup();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let start = v[i];
        while i + 1 < v.len() && v[i + 1] == v[i] + 1 {
            i += 1;
        }
        parts.push(if v[i] == start { start.to_string() } else { format!("{start}-{}", v[i]) });
        i += 1;
    }
    parts.join(",")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Topology {
    pub cpus: Vec<u32>,
    /// Where background work goes, in the order to fill them: threads of one core together, cores
    /// in order, so the cores not needed stay asleep.
    pub efficient: Vec<u32>,
    /// The efficient cores really are a different, more efficient kind (else it's packing).
    pub hybrid: bool,
    /// The CPU and its layout, for people.
    pub description: String,
}

/// The first CPU of each CPU's core (its thread siblings), to keep threads of a core together.
pub fn core_of(cpu: u32) -> u32 {
    read(cpu_file(cpu, "topology/thread_siblings_list")).map(|s| parse_list(&s)).and_then(|v| v.first().copied()).unwrap_or(cpu)
}

fn by_core(mut cpus: Vec<u32>, core: impl Fn(u32) -> u32) -> Vec<u32> {
    cpus.sort_by_key(|c| (core(*c), *c));
    cpus
}

fn cores(cpus: &[u32], core: impl Fn(u32) -> u32) -> usize {
    let mut c: Vec<u32> = cpus.iter().map(|c| core(*c)).collect();
    c.sort_unstable();
    c.dedup();
    c.len()
}

fn model_name() -> String {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    for key in ["model name", "Model", "Hardware"] {
        if let Some(v) = info.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string())) {
            return v;
        }
    }
    "This processor".into()
}

pub fn detect() -> Topology {
    let cpus = read("/sys/devices/system/cpu/online").map(|s| parse_list(&s)).unwrap_or_default();
    let name = model_name();
    let atom = read("/sys/devices/cpu_atom/cpus").map(|s| parse_list(&s));
    let core = read("/sys/devices/cpu_core/cpus").map(|s| parse_list(&s));
    let capacity = |c: u32| read(cpu_file(c, "cpu_capacity")).and_then(|s| s.parse::<u32>().ok());
    let max_freq = |c: u32| read(cpu_file(c, "cpufreq/cpuinfo_max_freq")).and_then(|s| s.parse::<u32>().ok());
    from_parts(&cpus, &name, atom, core, capacity, max_freq, core_of)
}

/// The layout from what sysfs says (split out to be tested).
pub fn from_parts(
    cpus: &[u32],
    name: &str,
    atom: Option<Vec<u32>>,
    pcore: Option<Vec<u32>>,
    capacity: impl Fn(u32) -> Option<u32>,
    max_freq: impl Fn(u32) -> Option<u32>,
    core: impl Fn(u32) -> u32 + Copy,
) -> Topology {
    let online = |v: Vec<u32>| v.into_iter().filter(|c| cpus.contains(c)).collect::<Vec<u32>>();
    let mut topo = Topology { cpus: cpus.to_vec(), efficient: Vec::new(), hybrid: false, description: String::new() };

    // Intel hybrid
    if let (Some(atom), Some(pcore)) = (atom, pcore) {
        let (atom, pcore) = (online(atom), online(pcore));
        if !atom.is_empty() && !pcore.is_empty() {
            topo.description = format!(
                "{name}: {} performance cores ({} threads) and {} efficient cores",
                cores(&pcore, core),
                pcore.len(),
                cores(&atom, core)
            );
            topo.efficient = by_core(atom, core);
            topo.hybrid = true;
            return topo;
        }
    }

    // a smallest tier, by capacity (ARM), else by top clock (AMD compact cores, others)
    for (by, what) in [(&capacity as &dyn Fn(u32) -> Option<u32>, "capacity"), (&max_freq, "clock")] {
        let vals: Vec<(u32, u32)> = cpus.iter().filter_map(|c| by(*c).map(|v| (*c, v))).collect();
        if vals.len() != cpus.len() || vals.is_empty() {
            continue;
        }
        let max = vals.iter().map(|v| v.1).max().unwrap_or(0) as f32;
        let min = vals.iter().map(|v| v.1).min().unwrap_or(0) as f32;
        // a real difference in kind: AMD's preferred cores differ by a few percent only
        if min >= max * if what == "capacity" { 0.8 } else { 0.85 } {
            continue;
        }
        let small: Vec<u32> = vals.iter().filter(|v| (v.1 as f32) <= min * 1.1).map(|v| v.0).collect();
        let big = cpus.len() - small.len();
        topo.description = format!("{name}: {} efficient cores and {} faster ones ({} threads)", cores(&small, core), cores(&cpus.iter().copied().filter(|c| !small.contains(c)).collect::<Vec<_>>(), core), big);
        topo.efficient = by_core(small, core);
        topo.hybrid = true;
        return topo;
    }

    // all the same: pack background work onto the last quarter of the cores (at least one)
    let ordered = by_core(cpus.to_vec(), core);
    let n_cores = cores(cpus, core);
    let keep = n_cores.div_ceil(4).max(1);
    let mut chosen_cores: Vec<u32> = ordered.iter().map(|c| core(*c)).collect();
    chosen_cores.dedup();
    let chosen_cores: Vec<u32> = chosen_cores.into_iter().rev().take(keep).collect();
    topo.efficient = ordered.into_iter().filter(|c| chosen_cores.contains(&core(*c))).collect();
    topo.description = format!("{name}: {n_cores} cores of one kind ({} threads)", cpus.len());
    topo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        assert_eq!(parse_list("0-3,8,10-11\n"), [0, 1, 2, 3, 8, 10, 11]);
        assert_eq!(format_list(&[11, 0, 1, 2, 3, 8, 10]), "0-3,8,10-11");
        assert_eq!(format_list(&[5]), "5");
        assert_eq!(parse_list(""), Vec::<u32>::new());
    }

    // i7-1265U: 2 P-cores with two threads each (0-3), 8 E-cores (4-11)
    fn smt_pairs_below_4(c: u32) -> u32 {
        if c < 4 { c & !1 } else { c }
    }

    #[test]
    fn intel_hybrid() {
        let cpus: Vec<u32> = (0..12).collect();
        let t = from_parts(&cpus, "i7", Some((4..12).collect()), Some((0..4).collect()), |_| None, |_| None, smt_pairs_below_4);
        assert!(t.hybrid);
        assert_eq!(t.efficient, (4..12).collect::<Vec<_>>());
        assert_eq!(t.description, "i7: 2 performance cores (4 threads) and 8 efficient cores");
    }

    #[test]
    fn arm_three_tiers_takes_the_littlest() {
        let cpus: Vec<u32> = (0..8).collect();
        let cap = |c: u32| Some(match c {
            0..=3 => 300,
            4..=6 => 700,
            _ => 1024,
        });
        let t = from_parts(&cpus, "arm", None, None, cap, |_| None, |c| c);
        assert!(t.hybrid);
        assert_eq!(t.efficient, [0, 1, 2, 3]);
    }

    #[test]
    fn amd_preferred_cores_are_not_hybrid() {
        let cpus: Vec<u32> = (0..16).collect();
        // per-core boost clocks a few percent apart, threads paired (0,1) (2,3)…
        let t = from_parts(&cpus, "ryzen", None, None, |_| None, |c| Some(5_100_000 - c * 20_000), |c| c & !1);
        assert!(!t.hybrid);
        // 8 cores: the last two, both threads each
        assert_eq!(t.efficient, [12, 13, 14, 15]);
    }

    #[test]
    fn amd_compact_cores() {
        let cpus: Vec<u32> = (0..24).collect();
        // 4 Zen 5 cores (0-7) at 5.1 GHz, 8 Zen 5c (8-23) at 3.3 GHz
        let t = from_parts(&cpus, "ryzen ai", None, None, |_| None, |c| Some(if c < 8 { 5_100_000 } else { 3_300_000 }), |c| c & !1);
        assert!(t.hybrid);
        assert_eq!(t.efficient, (8..24).collect::<Vec<_>>());
    }
}
