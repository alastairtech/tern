//! The device information behind the Tern logo: what an administrator asks for first. Read as
//! the greeter account, so only what anyone may read (no serial number: that's root's).

use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub key: String,
    pub value: String,
    /// Worth a look: no network, updates waiting.
    pub warn: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub host: String,
    pub model: String,
    pub groups: Vec<(&'static str, Vec<Row>)>,
}

impl Info {
    /// Everything as lines of text, for the QR code.
    pub fn text(&self) -> String {
        let mut t = format!("{}\n{}\n", self.host, self.model);
        for (_, rows) in &self.groups {
            for r in rows {
                t += &format!("{}: {}\n", r.key, r.value);
            }
        }
        t
    }
}

fn row(key: &str, value: impl Into<String>) -> Row {
    Row { key: key.into(), value: value.into(), warn: false }
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn run(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).env("LC_ALL", "C").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

pub fn hostname() -> String {
    let h = read("/proc/sys/kernel/hostname");
    if h.is_empty() { "this computer".into() } else { h }
}

/// Blocking: a few small commands.
pub fn gather() -> Info {
    let vendor = read("/sys/class/dmi/id/sys_vendor");
    let product = read("/sys/class/dmi/id/product_name");
    let filler = |s: &str| s.is_empty() || s.to_lowercase().contains("to be filled") || s == "System Product Name";
    let model = match (filler(&vendor), filler(&product)) {
        (false, false) if !product.starts_with(&vendor) => format!("{vendor} {product}"),
        (_, false) => product,
        (false, true) => vendor,
        _ => String::new(),
    };

    // network: each interface with an address, plus Wi-Fi's network name
    let mut net = vec![];
    let devices = run("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]);
    let addrs = run("ip", &["-o", "-4", "addr", "show", "scope", "global"]);
    let addr_of = |dev: &str| addrs.lines().find(|l| l.split_whitespace().nth(1) == Some(dev)).and_then(|l| l.split_whitespace().nth(3)).map(|a| a.split('/').next().unwrap_or(a).to_string());
    let mut any = false;
    for l in devices.lines() {
        let f: Vec<&str> = l.split(':').collect();
        if f.len() < 4 || !matches!(f[1], "wifi" | "ethernet") {
            continue;
        }
        let kind = if f[1] == "wifi" { "Wi-Fi" } else { "Wired" };
        let mac = read(&format!("/sys/class/net/{}/address", f[0]));
        match (f[2].starts_with("connected"), addr_of(f[0])) {
            (true, Some(ip)) => {
                any = true;
                let what = if f[1] == "wifi" { format!("{} · {ip}", f[3]) } else { ip };
                net.push(row(kind, what));
            }
            _ => net.push(row(kind, if f[1] == "wifi" { "Not connected" } else { "Unplugged" })),
        }
        if !mac.is_empty() {
            net.push(row(&format!("MAC ({kind})"), mac));
        }
    }
    if !any {
        net.insert(0, Row { key: "Network".into(), value: "Not connected".into(), warn: true });
    }
    let ssh = run("systemctl", &["is-active", "sshd"]).trim() == "active";
    net.push(row("Remote login (SSH)", if ssh { "On" } else { "Off" }));

    // system
    let os = read("/etc/os-release").lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|s| s.trim_matches('"').to_string()).unwrap_or_else(|| "Linux".into());
    let pending = run("pacman", &["-Qu"]).lines().filter(|l| !l.trim().is_empty()).count();
    let mut system = vec![row("Operating system", os), row("Kernel", read("/proc/sys/kernel/osrelease")), row("Tern", env!("CARGO_PKG_VERSION"))];
    if std::path::Path::new("/usr/bin/pacman").exists() {
        system.push(Row {
            key: "Updates".into(),
            value: match pending {
                0 => "None waiting".into(),
                1 => "1 waiting".into(),
                n => format!("{n} waiting"),
            },
            warn: pending > 0,
        });
    }

    // hardware
    let cpu = read("/proc/cpuinfo").lines().find_map(|l| l.strip_prefix("model name").map(|r| r.trim_start_matches([' ', '\t', ':']).trim().to_string())).unwrap_or_default();
    let mem_kb: u64 = read("/proc/meminfo").lines().find_map(|l| l.strip_prefix("MemTotal:")).and_then(|r| r.split_whitespace().next()?.parse().ok()).unwrap_or(0);
    let mut hw = vec![row("Processor", cpu.replace("(R)", "").replace("(TM)", "").replace("  ", " ")), row("Memory", format!("{:.0} GB", mem_kb as f64 / 1_000_000.0))];
    let df = run("df", &["-B1", "--output=avail,size", "/"]);
    if let Some(l) = df.lines().nth(1) {
        let n: Vec<u64> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if n.len() == 2 {
            hw.push(Row { key: "Storage".into(), value: format!("{} GB free of {} GB", n[0] / 1_000_000_000, n[1] / 1_000_000_000), warn: n[0] * 10 < n[1] });
        }
    }
    if let Some(bat) = std::fs::read_dir("/sys/class/power_supply").ok().into_iter().flatten().flatten().map(|e| e.path()).find(|p| read(&format!("{}/type", p.display())) == "Battery") {
        let b = |f: &str| read(&format!("{}/{f}", bat.display()));
        let mut v = format!("{}%", b("capacity"));
        let status = b("status").to_lowercase();
        if !status.is_empty() && status != "unknown" {
            v += &format!(" · {status}");
        }
        let full: f64 = b("energy_full").parse().or_else(|_| b("charge_full").parse()).unwrap_or(0.0);
        let design: f64 = b("energy_full_design").parse().or_else(|_| b("charge_full_design").parse()).unwrap_or(0.0);
        if full > 0.0 && design > 0.0 {
            v += &format!(" · health {:.0}%", (full / design * 100.0).min(100.0));
        }
        hw.push(row("Battery", v));
    }
    let crypt = run("lsblk", &["-n", "-o", "TYPE"]).lines().any(|l| l.trim() == "crypt");
    hw.push(row("Disk encryption", if crypt { "On" } else { "Off" }));

    // running
    let up: f64 = read("/proc/uptime").split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let (d, h, m) = ((up / 86400.0) as u64, (up / 3600.0) as u64 % 24, (up / 60.0) as u64 % 60);
    let uptime = match (d, h) {
        (0, 0) => format!("{m} minutes"),
        (0, _) => format!("{h} hours, {m} minutes"),
        _ => format!("{d} days, {h} hours"),
    };
    let mut people: Vec<String> = run("loginctl", &["list-sessions", "--no-legend"])
        .lines()
        .filter_map(|l| l.split_whitespace().nth(2).map(str::to_string))
        .filter(|u| u != "greeter" && u != "root")
        .collect();
    people.sort();
    people.dedup();
    let names: Vec<String> = people.iter().map(|u| tern_common::account::users().into_iter().find(|x| &x.name == u).map(|x| x.display().to_string()).unwrap_or_else(|| u.clone())).collect();
    let running = vec![row("Up for", uptime), row("Logged in", if names.is_empty() { "Nobody".into() } else { names.join(", ") })];

    Info { host: hostname(), model, groups: vec![("NETWORK", net), ("SYSTEM", system), ("HARDWARE", hw), ("RUNNING", running)] }
}
