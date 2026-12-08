//! GPUs and network interfaces for the side panel's System card: what there is, and how busy
//! each one is. Shared with tern-settings, which lists them so one can be picked.
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

/// A graphics card, as /sys/class/drm shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    /// Its PCI address (0000:00:02.0), which stays the same across boots unlike the card number.
    pub id: String,
    /// /sys/class/drm/cardN
    pub card: PathBuf,
    /// The kernel driver: i915, xe, amdgpu, nvidia, nouveau…
    pub driver: String,
    /// A name to show: "Intel Iris Xe Graphics".
    pub name: String,
    /// The one the firmware started on, which is drawing the desktop.
    pub boot: bool,
}

/// Every graphics card, the one drawing the desktop first.
pub fn gpus() -> Vec<Gpu> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    let mut out: Vec<Gpu> = Vec::new();
    let mut names: Option<String> = None;
    for e in dir.flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        // card0, card1… (not card1-eDP-1, the connectors)
        if !file.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let card = e.path();
        let dev = card.join("device");
        let Ok(real) = std::fs::canonicalize(&dev) else { continue };
        let id = real.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or(file);
        if out.iter().any(|g| g.id == id) {
            continue;
        }
        let uevent = std::fs::read_to_string(dev.join("uevent")).unwrap_or_default();
        let driver = uevent.lines().find_map(|l| l.strip_prefix("DRIVER=")).unwrap_or("").to_string();
        let hex = |f: &str| read(&dev.join(f)).and_then(|s| u16::from_str_radix(s.trim_start_matches("0x"), 16).ok());
        let name = match (hex("vendor"), hex("device")) {
            (Some(v), Some(d)) => {
                let ids = names.get_or_insert_with(|| ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"].iter().find_map(|p| std::fs::read_to_string(p).ok()).unwrap_or_default());
                gpu_name(ids, v, d)
            }
            _ => driver.clone(),
        };
        let boot = read(&dev.join("boot_vga")).as_deref() == Some("1");
        out.push(Gpu { id, card, driver, name, boot });
    }
    out.sort_by(|a, b| b.boot.cmp(&a.boot).then_with(|| a.card.cmp(&b.card)));
    out
}

/// "Intel Iris Xe Graphics" from pci.ids: the vendor's short name and the part in brackets of
/// the device's (its marketing name), or the whole of it.
fn gpu_name(ids: &str, vendor: u16, device: u16) -> String {
    let short = match vendor {
        0x8086 => Some("Intel"),
        0x1002 => Some("AMD"),
        0x10de => Some("NVIDIA"),
        _ => None,
    };
    let v = format!("{vendor:04x}");
    let d = format!("\t{device:04x}");
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&v));
    let vname = lines.next().map(|l| l[4..].trim().to_string());
    let dname = lines.take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix(&d)).map(|n| n.trim().to_string());
    let vendor_name = short.map(str::to_string).or(vname).unwrap_or_else(|| format!("{vendor:04x}"));
    match dname {
        Some(n) => {
            let n = match (n.find('['), n.rfind(']')) {
                (Some(a), Some(b)) if b > a + 1 => n[a + 1..b].to_string(),
                _ => n,
            };
            format!("{vendor_name} {n}")
        }
        None => format!("{vendor_name} graphics ({device:04x})"),
    }
}

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// How busy one GPU is, read every few seconds.
pub struct GpuMeter {
    pub gpu: Gpu,
    /// Intel: the time spent idle (RC6) at the last reading.
    idle: Option<(u64, Instant)>,
    /// NVIDIA: nvidia-smi started at the last reading, read at this one so it never holds the
    /// shell up.
    smi: Option<Child>,
    last: Option<f32>,
}

impl GpuMeter {
    pub fn new(gpu: Gpu) -> Self {
        GpuMeter { gpu, idle: None, smi: None, last: None }
    }

    /// Use now, in percent; None when this driver doesn't say.
    pub fn read(&mut self) -> Option<f32> {
        let dev = self.gpu.card.join("device");
        // a card that's powered down is idle, and reading it would wake it (a laptop's
        // discrete GPU, most of the time)
        if read(&dev.join("power/runtime_status")).as_deref() == Some("suspended") {
            self.idle = None;
            return Some(0.0);
        }
        match self.gpu.driver.as_str() {
            "amdgpu" => read(&dev.join("gpu_busy_percent")).and_then(|s| s.parse().ok()),
            "i915" | "xe" => {
                // the render engine's time idle; busy is the rest
                let paths: Vec<PathBuf> = if self.gpu.driver == "xe" {
                    vec![dev.join("tile0/gt0/gtidle/idle_residency_ms")]
                } else {
                    vec![self.gpu.card.join("gt/gt0/rc6_residency_ms"), self.gpu.card.join("power/rc6_residency_ms")]
                };
                let idle: u64 = paths.iter().find_map(|p| read(p)?.parse().ok())?;
                let now = Instant::now();
                let busy = self.idle.and_then(|(i0, t0)| {
                    let ms = now.duration_since(t0).as_secs_f64() * 1000.0;
                    (ms > 0.0).then(|| ((1.0 - idle.saturating_sub(i0) as f64 / ms) * 100.0).clamp(0.0, 100.0) as f32)
                });
                self.idle = Some((idle, now));
                busy
            }
            "nvidia" => {
                if let Some(c) = &mut self.smi {
                    if let Ok(Some(_)) = c.try_wait() {
                        let c = self.smi.take()?;
                        let out = c.wait_with_output().ok()?;
                        self.last = String::from_utf8_lossy(&out.stdout).trim().parse().ok();
                    }
                }
                if self.smi.is_none() {
                    // nvidia-smi writes PCI domains with eight digits
                    let bus = if self.gpu.id.len() == 12 { format!("0000{}", self.gpu.id) } else { self.gpu.id.clone() };
                    self.smi = Command::new("nvidia-smi")
                        .args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits", "-i", &bus])
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .spawn()
                        .ok();
                }
                self.last
            }
            _ => None,
        }
    }
}

impl Drop for GpuMeter {
    fn drop(&mut self) {
        if let Some(mut c) = self.smi.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// The network interfaces, wired and wireless ones first; not loopback. (tern-settings lists them.)
#[allow(dead_code)]
pub fn interfaces() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir("/sys/class/net") else { return Vec::new() };
    let mut v: Vec<(bool, String)> = dir
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "lo" && !n.starts_with("veth"))
        .map(|n| (!Path::new("/sys/class/net").join(&n).join("device").exists(), n))
        .collect();
    v.sort();
    v.into_iter().map(|(_, n)| n).collect()
}

/// The interface the default route goes out of: the one the internet is on.
pub fn default_interface() -> Option<String> {
    parse_route(&std::fs::read_to_string("/proc/net/route").ok()?)
}

fn parse_route(s: &str) -> Option<String> {
    s.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            // Iface Destination Gateway Flags RefCnt Use Metric Mask
            (f.len() > 7 && f[1] == "00000000" && f[7] == "00000000").then(|| (f[6].parse::<u32>().unwrap_or(u32::MAX), f[0].to_string()))
        })
        .min()
        .map(|(_, i)| i)
}

/// Bytes a second in and out of one interface.
#[derive(Default)]
pub struct NetMeter {
    last: Option<(String, u64, u64, Instant)>,
}

impl NetMeter {
    /// (received, sent) in bytes a second since the last reading of the same interface.
    pub fn read(&mut self, iface: &str) -> Option<(f32, f32)> {
        let stat = Path::new("/sys/class/net").join(iface).join("statistics");
        let rx: u64 = read(&stat.join("rx_bytes"))?.parse().ok()?;
        let tx: u64 = read(&stat.join("tx_bytes"))?.parse().ok()?;
        let now = Instant::now();
        let rate = match &self.last {
            Some((i, r0, t0, at)) if i == iface => {
                let s = now.duration_since(*at).as_secs_f32();
                (s > 0.0).then(|| (rx.saturating_sub(*r0) as f32 / s, tx.saturating_sub(*t0) as f32 / s))
            }
            _ => None,
        };
        self.last = Some((iface.to_string(), rx, tx, now));
        rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_gpus() {
        let ids = "# comment\n8086  Intel Corporation\n\t46a6  Alder Lake-P GT2 [Iris Xe Graphics]\n\t46a8  Alder Lake-UP3 GT2\n10de  NVIDIA Corporation\n";
        assert_eq!(gpu_name(ids, 0x8086, 0x46a6), "Intel Iris Xe Graphics");
        assert_eq!(gpu_name(ids, 0x8086, 0x46a8), "Intel Alder Lake-UP3 GT2");
        assert_eq!(gpu_name(ids, 0x10de, 0x2820), "NVIDIA graphics (2820)");
        assert_eq!(gpu_name("", 0x1af4, 0x1050), "1af4 graphics (1050)");
    }

    #[test]
    fn finds_default_route() {
        let r = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                 wlp0s20f3\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                 eth0\t00000000\t0100A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                 wlp0s20f3\t0000A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(parse_route(r).as_deref(), Some("eth0"));
        assert_eq!(parse_route("Iface\n"), None);
    }
}
