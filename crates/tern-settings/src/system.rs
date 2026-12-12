//! The System page, where Tern Settings opens: this computer at a glance (the device, the
//! system, processor, memory, storage, graphics, displays, battery, network and uptime), read
//! from /proc, /sys and a few tools when the page is shown.

use iced::widget::{column, container, progress_bar, row, text};
use iced::{Alignment, Border, Length};

use crate::ui::{self, El};

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub host: String,
    /// "Dell Inc. Latitude 7430".
    pub device: String,
    pub os: String,
    pub kernel: String,
    pub niri: String,
    pub user: String,
    pub cpu: String,
    pub threads: usize,
    /// Bytes: (used, total).
    pub memory: Option<(u64, u64)>,
    pub disk: Option<(u64, u64)>,
    pub gpus: Vec<String>,
    /// "eDP-1 · 1920×1080 at 60 Hz, scale 1.25".
    pub displays: Vec<String>,
    /// Percent and state ("Charging", "Discharging", "Full", "Not charging").
    pub battery: Option<(u8, String)>,
    pub network: Option<String>,
    pub uptime_s: u64,
}

fn read_file(p: &str) -> String {
    std::fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn run(prog: &str, args: &[&str]) -> String {
    std::process::Command::new(prog).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Everything at once (blocking; a few tens of milliseconds).
pub fn read() -> Info {
    let os = read_file("/etc/os-release")
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string()))
        .unwrap_or_else(|| "Linux".into());
    let vendor = read_file("/sys/class/dmi/id/sys_vendor");
    let product = read_file("/sys/class/dmi/id/product_name");
    let device = match (vendor.is_empty(), product.is_empty()) {
        (false, false) if product.starts_with(&vendor) => product,
        (false, false) => format!("{vendor} {product}"),
        (_, false) => product,
        _ => String::new(),
    };
    let cpuinfo = read_file("/proc/cpuinfo");
    let cpu = cpuinfo.lines().find_map(|l| l.strip_prefix("model name").map(|v| v.trim_start_matches([' ', '\t', ':']).to_string())).unwrap_or_default();
    let cpu = cpu.replace("(R)", "").replace("(TM)", "").split_whitespace().collect::<Vec<_>>().join(" ");
    let threads = cpuinfo.lines().filter(|l| l.starts_with("processor")).count();
    let meminfo = read_file("/proc/meminfo");
    let kb = |k: &str| meminfo.lines().find_map(|l| l.strip_prefix(k)?.split_whitespace().next()?.parse::<u64>().ok()).map(|n| n * 1024);
    let memory = kb("MemTotal:").zip(kb("MemAvailable:")).map(|(t, a)| (t.saturating_sub(a), t));
    let disk = run("df", &["-B1", "--output=used,size", "/"]).lines().nth(1).and_then(|l| {
        let mut f = l.split_whitespace().map(|n| n.parse::<u64>().ok());
        Some((f.next()??, f.next()??))
    });
    let gpus = run("lspci", &[])
        .lines()
        .filter(|l| ["VGA compatible controller", "3D controller", "Display controller"].iter().any(|k| l.contains(k)))
        .filter_map(|l| l.splitn(3, ':').nth(2).map(|s| s.split(" (rev").next().unwrap_or(s).trim().to_string()))
        .collect();
    let displays = serde_json::from_str::<serde_json::Value>(&run("niri", &["msg", "-j", "outputs"]))
        .ok()
        .and_then(|v| v.as_object().cloned())
        .map(|o| {
            o.values()
                .filter_map(|out| {
                    let name = out["name"].as_str()?;
                    let mode = &out["modes"][out["current_mode"].as_u64()? as usize];
                    let hz = mode["refresh_rate"].as_f64().unwrap_or(0.0) / 1000.0;
                    let scale = out["logical"]["scale"].as_f64().unwrap_or(1.0);
                    let mut s = format!("{name} · {}×{} at {:.0} Hz", mode["width"], mode["height"], hz);
                    if (scale - 1.0).abs() > 0.01 {
                        s += &format!(", scale {scale}");
                    }
                    Some(s)
                })
                .collect()
        })
        .unwrap_or_default();
    let battery = std::fs::read_dir("/sys/class/power_supply").ok().and_then(|d| {
        d.flatten().find_map(|e| {
            let p = e.path();
            (std::fs::read_to_string(p.join("type")).ok()?.trim() == "Battery")
                .then(|| Some((std::fs::read_to_string(p.join("capacity")).ok()?.trim().parse().ok()?, std::fs::read_to_string(p.join("status")).unwrap_or_default().trim().to_string())))?
        })
    });
    let network = run("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show", "--active"])
        .lines()
        .filter(|l| !l.ends_with(":loopback") && !l.ends_with(":bridge") && !l.contains("tun"))
        .map(|l| {
            let (name, kind) = l.rsplit_once(':').unwrap_or((l, ""));
            let kind = if kind.contains("wireless") { "Wi-Fi" } else if kind.contains("ethernet") { "Ethernet" } else { kind };
            format!("{} ({kind})", name.replace("\\:", ":"))
        })
        .next();
    Info {
        host: read_file("/proc/sys/kernel/hostname"),
        device,
        os,
        kernel: read_file("/proc/sys/kernel/osrelease"),
        niri: run("niri", &["--version"]).trim().to_string(),
        user: tern_common::account::me().map(|u| format!("{} ({})", u.display(), u.name)).unwrap_or_default(),
        cpu,
        threads,
        memory,
        disk,
        gpus,
        displays,
        battery,
        network,
        uptime_s: read_file("/proc/uptime").split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0),
    }
}

/// "15.6 GB".
pub fn size(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1000.0 { format!("{:.1} TB", gb / 1000.0) } else if gb >= 10.0 { format!("{gb:.0} GB") } else { format!("{gb:.1} GB") }
}

fn uptime(s: u64) -> String {
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    match (d, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m} min"),
        _ => format!("{d} d {h} h"),
    }
}

/// A tile: a heading, a value, a detail line, and a bar when there's a share to show.
fn tile(title: &str, value: String, detail: String, share: Option<f32>) -> El {
    let mut c = column![text(title.to_string()).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()), text(value).size(ui::SIZE + 2.0).color(ui::text_colour())].spacing(4);
    if !detail.is_empty() {
        c = c.push(text(detail).size(ui::SIZE - 1.0).color(ui::dim()));
    }
    if let Some(f) = share {
        let warn = f > 0.9;
        c = c.push(progress_bar(0.0..=1.0, f).girth(5).style(move |_| progress_bar::Style {
            background: ui::line().into(),
            bar: if warn { ui::error() } else { ui::accent() }.into(),
            border: Border { radius: 3.0.into(), ..Default::default() },
        }));
    }
    container(c)
        .padding(14)
        .width(Length::FillPortion(1))
        .style(|_| container::Style { background: Some(ui::surface().into()), border: Border { color: ui::line(), width: 1.0, radius: 10.0.into() }, ..Default::default() })
        .into()
}

pub fn view(info: &Option<Info>) -> El {
    let Some(i) = info else { return text("Reading this computer…").color(ui::dim()).into() };
    let hero = ui::card(
        row![
            iced::widget::image(crate::LOGO.clone()).width(96).height(96),
            column![
                text(if i.host.is_empty() { "This computer".to_string() } else { i.host.clone() }).size(26).color(ui::text_colour()),
                text(if i.device.is_empty() { i.os.clone() } else { format!("{} · {}", i.device, i.os) }).color(ui::accent()),
                text(format!("Tern {} on {}", env!("CARGO_PKG_VERSION"), if i.niri.is_empty() { "niri" } else { &i.niri })).size(ui::SIZE - 1.0).color(ui::dim()),
            ]
            .spacing(5)
            .width(Length::Fill),
        ]
        .spacing(20)
        .align_y(Alignment::Center)
        .padding([14, 0]),
    );
    let pair = |a: El, b: El| -> El { row![a, b].spacing(12).into() };
    let mem = match i.memory {
        Some((u, t)) => tile("MEMORY", size(t), format!("{} in use", size(u)), Some(u as f32 / t.max(1) as f32)),
        None => tile("MEMORY", "–".into(), String::new(), None),
    };
    let disk = match i.disk {
        Some((u, t)) => tile("STORAGE", size(t), format!("{} used, {} free", size(u), size(t.saturating_sub(u))), Some(u as f32 / t.max(1) as f32)),
        None => tile("STORAGE", "–".into(), String::new(), None),
    };
    let cpu = tile("PROCESSOR", if i.cpu.is_empty() { "–".into() } else { i.cpu.clone() }, format!("{} threads", i.threads), None);
    let gpu = tile("GRAPHICS", i.gpus.first().cloned().unwrap_or_else(|| "–".into()), i.gpus.iter().skip(1).cloned().collect::<Vec<_>>().join(" · "), None);
    let display = tile(
        "DISPLAYS",
        match i.displays.len() {
            0 => "–".to_string(),
            1 => "1 display".to_string(),
            n => format!("{n} displays"),
        },
        i.displays.join("\n"),
        None,
    );
    let battery = match &i.battery {
        Some((p, st)) => tile("BATTERY", format!("{p}%"), st.clone(), Some(*p as f32 / 100.0)),
        None => tile("POWER", "Plugged in".into(), "No battery".into(), None),
    };
    let net = tile("NETWORK", i.network.clone().unwrap_or_else(|| "Not connected".into()), String::new(), None);
    let sys = tile("SYSTEM", i.os.clone(), format!("Linux {} · up {}", i.kernel, uptime(i.uptime_s)), None);
    let you = tile("SIGNED IN", i.user.clone(), String::new(), None);
    let tern = tile("DESKTOP", format!("Tern {}", env!("CARGO_PKG_VERSION")), if i.niri.is_empty() { String::new() } else { format!("on {}", i.niri) }, None);

    column![
        hero,
        ui::section("HARDWARE"),
        pair(cpu, mem),
        pair(gpu, disk),
        pair(display, battery),
        ui::section("SOFTWARE"),
        pair(sys, tern),
        pair(net, you),
    ]
    .spacing(12)
    .into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_and_times() {
        assert_eq!(super::size(16_000_000_000), "16 GB");
        assert_eq!(super::size(512_000_000_000), "512 GB");
        assert_eq!(super::size(2_000_000_000_000), "2.0 TB");
        assert_eq!(super::uptime(3 * 3600 + 5 * 60), "3 h 5 min");
        assert_eq!(super::uptime(2 * 86400 + 3600), "2 d 1 h");
    }
}
