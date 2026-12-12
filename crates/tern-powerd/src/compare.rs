//! `tern-powerd compare`: the same workload under each power profile, measuring the energy it
//! takes, to see whether Dynamic saves power here and what it costs in speed.
//!
//! For each profile, after letting the computer settle:
//!
//! 1. Idle: nothing, for a set time (the background's share).
//! 2. Light: a short burst of work four times a second, for a set time (browsing, typing).
//! 3. One core: a fixed job on one thread (where turbo counts most), timed.
//! 4. All cores: a fixed job on every CPU, timed.
//!
//! The jobs mix arithmetic with reads and writes over a buffer bigger than the caches, as real
//! programs do (all arithmetic would flatter turbo). They're sized once, at the start, and the same
//! for every profile, so the energy to finish them compares directly.
//!
//! Energy is the processor package's (RAPL), through tern-powerd (only root reads the counters);
//! without RAPL, the battery's discharge rate, sampled. On battery, the battery's own drop for each
//! profile is shown too: the whole computer, screen included. It runs as you: profiles are switched
//! as the battery menu does, and the one you had is put back at the end, or on Ctrl+C.

use std::hint::black_box;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tern_common::powerd;

use crate::sample::battery_watts;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn stopped() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// Sleep, waking early for Ctrl+C.
fn sleep(d: Duration) {
    let until = Instant::now() + d;
    while !stopped() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50).min(until.saturating_duration_since(Instant::now())));
    }
}

// --- the work ---

/// Each thread's buffer: 16 MiB, past the caches of most laptops.
const BUF: usize = 2 << 20;

/// One unit of work: arithmetic and scattered reads and writes. Returns something so it isn't
/// optimised away.
fn unit(buf: &mut [u64], x: &mut u64) -> u64 {
    let mut acc = 0u64;
    for _ in 0..256 {
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        let i = (*x as usize) % buf.len();
        acc = acc.wrapping_add(buf[i]).rotate_left(5);
        buf[i] ^= *x;
    }
    acc
}

fn worker(units: u64, seed: u64) -> u64 {
    let mut buf = vec![seed; BUF];
    let mut x = seed | 1;
    let mut acc = 0u64;
    for n in 0..units {
        if n % 256 == 0 && stopped() {
            break;
        }
        acc = acc.wrapping_add(unit(&mut buf, &mut x));
    }
    black_box(acc)
}

/// Units a second on one thread, now.
fn calibrate() -> f64 {
    let mut buf = vec![7u64; BUF];
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    // warm up: the buffer in memory, the clock up
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(300) {
        black_box(unit(&mut buf, &mut x));
    }
    let t = Instant::now();
    let mut n = 0u64;
    while t.elapsed() < Duration::from_millis(700) {
        black_box(unit(&mut buf, &mut x));
        n += 1;
    }
    n as f64 / t.elapsed().as_secs_f64()
}

// --- measuring ---

/// Joules used since it was made, read when asked.
enum Meter {
    /// The package counters at the start, and those seen last (to count wraps).
    Rapl { total: f64, last: Vec<(u64, u64)> },
    /// The battery's rate, summed by a thread four times a second, in microjoules.
    Battery(Arc<AtomicU64>),
}

fn rapl_now() -> Option<Vec<(u64, u64)>> {
    let t = powerd::request("energy").ok()?;
    let v: Vec<(u64, u64)> = t
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            (it.next()? == "rapl").then_some(())?;
            Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
        })
        .collect();
    (!v.is_empty()).then_some(v)
}

impl Meter {
    fn new() -> Option<Meter> {
        if let Some(last) = rapl_now() {
            return Some(Meter::Rapl { total: 0.0, last });
        }
        battery_watts()?;
        let uj = Arc::new(AtomicU64::new(0));
        let sum = uj.clone();
        std::thread::spawn(move || {
            let mut t = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let dt = t.elapsed().as_secs_f64();
                t = Instant::now();
                if let Some(w) = battery_watts() {
                    sum.fetch_add((w as f64 * dt * 1e6) as u64, Ordering::Relaxed);
                }
            }
        });
        Some(Meter::Battery(uj))
    }

    fn source(&self) -> &'static str {
        match self {
            Meter::Rapl { .. } => "the processor package (RAPL)",
            Meter::Battery(_) => "the battery's discharge rate (the whole computer, screen included)",
        }
    }

    fn joules(&mut self) -> f64 {
        match self {
            Meter::Rapl { total, last } => {
                if let Some(now) = rapl_now() {
                    for ((v, range), (v0, _)) in now.iter().zip(last.iter()) {
                        let d = if v >= v0 { v - v0 } else { v + range - v0 };
                        *total += d as f64 / 1e6;
                    }
                    *last = now;
                }
                *total
            }
            Meter::Battery(uj) => uj.load(Ordering::Relaxed) as f64 / 1e6,
        }
    }
}

/// The battery's energy now, in watt-hours, when it's discharging (else None).
fn battery_wh() -> Option<f64> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let mut total = None;
    for e in dir.flatten() {
        let p = e.path();
        let read = |f: &str| std::fs::read_to_string(p.join(f)).ok().map(|s| s.trim().to_string());
        if read("type").as_deref() != Some("Battery") || read("status").as_deref() != Some("Discharging") {
            continue;
        }
        let num = |f: &str| read(f).and_then(|s| s.parse::<f64>().ok());
        let wh = num("energy_now").map(|v| v / 1e6).or_else(|| Some(num("charge_now")? * num("voltage_now")? / 1e12))?;
        *total.get_or_insert(0.0) += wh;
    }
    total
}

// --- profiles ---

const PP: [&str; 3] = ["org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles", "org.freedesktop.UPower.PowerProfiles"];

fn busctl(args: &[&str]) -> Option<String> {
    let out = Command::new("busctl").arg("--system").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn ppd_active() -> Option<String> {
    let s = busctl(&["get-property", PP[0], PP[1], PP[2], "ActiveProfile"])?;
    let start = s.find('"')? + 1;
    Some(s[start..start + s[start..].find('"')?].to_string())
}

fn ppd_profiles() -> Vec<String> {
    let s = busctl(&["get-property", PP[0], PP[1], PP[2], "Profiles"]).unwrap_or_default();
    let mut out = Vec::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find("\"Profile\" s \"") {
        rest = &rest[i + 13..];
        if let Some(end) = rest.find('"') {
            out.push(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    out
}

/// Switch to a profile: Dynamic is tern-powerd's, the rest power-profiles-daemon's (Dynamic off
/// first, as the battery menu does).
fn switch(name: &str) -> Result<(), String> {
    if name == powerd::PROFILE {
        return powerd::set_dynamic(true);
    }
    if powerd::available() {
        powerd::set_dynamic(false)?;
    }
    busctl(&["set-property", PP[0], PP[1], PP[2], "ActiveProfile", "s", name]).map(|_| ()).ok_or_else(|| format!("couldn't switch to {name}"))
}

fn label(name: &str) -> &str {
    match name {
        "power-saver" => "Battery saver",
        "balanced" => "Balanced",
        "performance" => "Performance",
        "dynamic" => "Dynamic",
        other => other,
    }
}

// --- the run ---

struct Plan {
    settle: Duration,
    idle: Duration,
    light: Duration,
    one_core_units: u64,
    all_core_units: u64,
    burst_units: u64,
    cpus: u64,
}

#[derive(Debug, Clone, Default)]
struct Run {
    /// Joules and seconds for each phase: idle, light, one core, all cores.
    joules: [f64; 4],
    secs: [f64; 4],
    battery_wh: Option<f64>,
}

fn phase(meter: &mut Meter, f: impl FnOnce()) -> (f64, f64) {
    let (j0, t0) = (meter.joules(), Instant::now());
    f();
    (meter.joules() - j0, t0.elapsed().as_secs_f64())
}

fn run_profile(plan: &Plan, meter: &mut Meter) -> Run {
    let mut r = Run::default();
    let wh0 = battery_wh();
    let (j, t) = phase(meter, || sleep(plan.idle));
    (r.joules[0], r.secs[0]) = (j, t);
    let (j, t) = phase(meter, || {
        let mut buf = vec![3u64; BUF];
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let until = Instant::now() + plan.light;
        while !stopped() && Instant::now() < until {
            let tick = Instant::now();
            for _ in 0..plan.burst_units {
                black_box(unit(&mut buf, &mut x));
            }
            sleep(Duration::from_millis(250).saturating_sub(tick.elapsed()));
        }
    });
    (r.joules[1], r.secs[1]) = (j, t);
    let (j, t) = phase(meter, || {
        black_box(worker(plan.one_core_units, 11));
    });
    (r.joules[2], r.secs[2]) = (j, t);
    let (j, t) = phase(meter, || {
        let each = plan.all_core_units / plan.cpus;
        let threads: Vec<_> = (0..plan.cpus).map(|i| std::thread::spawn(move || worker(each, 13 + i))).collect();
        for t in threads {
            let _ = black_box(t.join());
        }
    });
    (r.joules[3], r.secs[3]) = (j, t);
    r.battery_wh = wh0.zip(battery_wh()).map(|(a, b)| a - b);
    r
}

fn mean(runs: &[Run]) -> Run {
    let n = runs.len().max(1) as f64;
    let mut m = Run::default();
    for r in runs {
        for i in 0..4 {
            m.joules[i] += r.joules[i] / n;
            m.secs[i] += r.secs[i] / n;
        }
    }
    let wh: Vec<f64> = runs.iter().filter_map(|r| r.battery_wh).collect();
    m.battery_wh = (wh.len() == runs.len() && !wh.is_empty()).then(|| wh.iter().sum::<f64>() / n);
    m
}

pub fn compare(args: &[String]) {
    let quick = args.iter().any(|a| a == "--quick");
    let all = args.iter().any(|a| a == "--all");
    let rounds: usize = args.iter().position(|a| a == "--rounds").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(1).max(1);
    if let Some(bad) = args.iter().enumerate().find(|(i, a)| !["--quick", "--all", "--rounds"].contains(&a.as_str()) && !(i > &0 && args[i - 1] == "--rounds")) {
        crate::fail(&format!("unknown option: {} (--quick, --all, --rounds N)", bad.1));
    }

    // the profiles: power-profiles-daemon's (Performance only with --all), and Dynamic
    let have = ppd_profiles();
    let mut profiles: Vec<String> = ["power-saver", "balanced"].iter().filter(|p| have.iter().any(|h| h == *p)).map(|p| p.to_string()).collect();
    if all && have.iter().any(|h| h == "performance") {
        profiles.push("performance".into());
    }
    if powerd::available() {
        profiles.push(powerd::PROFILE.into());
    } else {
        eprintln!("tern-powerd isn't running, so Dynamic is left out (tern powerd install)");
    }
    if profiles.len() < 2 {
        crate::fail("there aren't two power profiles to compare (power-profiles-daemon or tuned-ppd, and tern-powerd)");
    }
    let Some(mut meter) = Meter::new() else {
        crate::fail("nothing to measure energy with: tern-powerd must be running to read the processor's counters (RAPL), or the computer on battery");
    };

    // the profile in use now, to put back
    let was_dynamic = powerd::status().is_some_and(|s| s.on);
    let was_ppd = ppd_active();
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }

    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get()) as u64;
    let (settle, idle, light, one, every) = if quick { (5, 10, 15, 5.0, 4.0) } else { (15, 30, 40, 15.0, 10.0) };
    println!("Comparing {} on {} CPUs: energy from {}.", profiles.iter().map(|p| label(p)).collect::<Vec<_>>().join(", "), cpus, meter.source());
    if battery_wh().is_some() {
        println!("On battery: the battery's own drop is shown too.");
    } else {
        println!("On AC power. (Unplugged, the battery's drop for each profile is shown too.)");
    }
    println!("Leave the computer alone while it runs: other work shows up in the numbers. Ctrl+C stops it and puts your profile back.");
    let rate = calibrate();
    let plan = Plan {
        settle: Duration::from_secs(settle),
        idle: Duration::from_secs(idle),
        light: Duration::from_secs(light),
        one_core_units: (rate * one) as u64,
        // all cores: about the same work per CPU as a few seconds of one, whatever the profile
        all_core_units: (rate * every * cpus as f64 * 0.6) as u64,
        burst_units: (rate * 0.012).max(1.0) as u64,
        cpus,
    };
    let per = settle + idle + light + one as u64 + every as u64;
    println!("About {} minutes ({} rounds of {} profiles).\n", (per * (profiles.len() * rounds) as u64).div_ceil(60), rounds, profiles.len());

    let mut results: Vec<Vec<Run>> = vec![Vec::new(); profiles.len()];
    'rounds: for round in 0..rounds {
        // every other round in reverse, so warming up over the run doesn't favour one
        let order: Vec<usize> = if round % 2 == 0 { (0..profiles.len()).collect() } else { (0..profiles.len()).rev().collect() };
        for i in order {
            let name = &profiles[i];
            print!("{} round {}: switching", label(name), round + 1);
            std::io::Write::flush(&mut std::io::stdout()).ok();
            if let Err(e) = switch(name) {
                println!(" — couldn't: {e}");
                continue;
            }
            print!(", settling");
            std::io::Write::flush(&mut std::io::stdout()).ok();
            sleep(plan.settle);
            if stopped() {
                break 'rounds;
            }
            print!(", running");
            std::io::Write::flush(&mut std::io::stdout()).ok();
            let r = run_profile(&plan, &mut meter);
            if stopped() {
                println!(" — stopped");
                break 'rounds;
            }
            println!(" — {:.0} J", r.joules.iter().sum::<f64>());
            results[i].push(r);
        }
    }

    // put back the profile there was
    let back = match (&was_ppd, was_dynamic) {
        (Some(p), true) => switch(p).and_then(|_| powerd::set_dynamic(true)),
        (Some(p), false) => switch(p),
        (None, true) => powerd::set_dynamic(true),
        (None, false) => Ok(()),
    };
    if let Err(e) = back {
        eprintln!("Couldn't put your power profile back: {e}");
    }

    let means: Vec<(String, Run)> = profiles.iter().zip(results.iter()).filter(|(_, r)| !r.is_empty()).map(|(p, r)| (p.clone(), mean(r))).collect();
    if means.is_empty() {
        return;
    }
    println!("\n{}", report(&means));
}

/// The table, and Dynamic against the others in words.
fn report(means: &[(String, Run)]) -> String {
    let mut out = String::new();
    let battery = means.iter().all(|(_, r)| r.battery_wh.is_some());
    out += &format!("{:<14} {:>15} {:>15} {:>17} {:>17} {:>9}", "", "Idle", "Light", "One core", "All cores", "Energy");
    if battery {
        out += &format!(" {:>10}", "Battery");
    }
    out.push('\n');
    for (name, r) in means {
        let w = |i: usize| r.joules[i] / r.secs[i].max(0.001);
        out += &format!(
            "{:<14} {:>6.0} J {:>4.1} W {:>6.0} J {:>4.1} W {:>7.0} J {:>6.1} s {:>7.0} J {:>6.1} s {:>7.0} J",
            label(name),
            r.joules[0],
            w(0),
            r.joules[1],
            w(1),
            r.joules[2],
            r.secs[2],
            r.joules[3],
            r.secs[3],
            r.joules.iter().sum::<f64>()
        );
        if let Some(wh) = r.battery_wh.filter(|_| battery) {
            out += &format!(" {:>7.2} Wh", wh);
        }
        out.push('\n');
    }
    out += "\nIdle and Light run for a set time (lower energy is better); One core and All cores are fixed jobs (energy to finish them, and how long they took).\n";

    let Some((_, d)) = means.iter().find(|(n, _)| n == powerd::PROFILE) else { return out };
    let dj: f64 = d.joules.iter().sum();
    for (name, r) in means.iter().filter(|(n, _)| n != powerd::PROFILE) {
        let rj: f64 = r.joules.iter().sum();
        let pct = |a: f64, b: f64| (a / b.max(0.001) - 1.0) * 100.0;
        let words = |p: f64, less: &str, more: &str| {
            if p.abs() < 0.5 {
                "about the same".to_string()
            } else if p < 0.0 {
                format!("{:.0}% {less}", -p)
            } else {
                format!("{p:.0}% {more}")
            }
        };
        let more_less = |p: f64| words(p, "less", "more");
        let faster_slower = |p: f64| words(p, "less time", "longer");
        out += &format!(
            "\nAgainst {}: Dynamic used {} energy in all ({} idle, {} light); the one-core job took {}, the all-core job {}.",
            label(name),
            more_less(pct(dj, rj)),
            more_less(pct(d.joules[0], r.joules[0])),
            more_less(pct(d.joules[1], r.joules[1])),
            faster_slower(pct(d.secs[2], r.secs[2])),
            faster_slower(pct(d.secs[3], r.secs[3])),
        );
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_compares_dynamic() {
        let r = |j: [f64; 4], s: [f64; 4]| Run { joules: j, secs: s, battery_wh: None };
        let means = vec![
            ("balanced".to_string(), r([30.0, 60.0, 200.0, 300.0], [30.0, 40.0, 15.0, 10.0])),
            ("dynamic".to_string(), r([27.0, 48.0, 190.0, 300.0], [30.0, 40.0, 15.0, 10.5])),
        ];
        let out = report(&means);
        assert!(out.contains("Dynamic used 4% less energy in all (10% less idle, 20% less light)"), "{out}");
        assert!(out.contains("the one-core job took about the same, the all-core job 5% longer"), "{out}");
    }

    #[test]
    fn work_is_deterministic() {
        assert_eq!(worker(10, 5), worker(10, 5));
    }
}
