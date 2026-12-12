//! CPU, memory, GPU and network use for the side panel: read every [`EVERY`] all the time
//! (cheap), so the graphs cover the last [`SPAN`] as soon as the overview opens.
use std::collections::VecDeque;
use std::time::Duration;

use iced::widget::canvas::{self, Cache, Frame, Geometry, Path, Stroke, gradient};
use iced::{Color, Point, Rectangle, Renderer, Theme, mouse};

use crate::hw;

/// How often a reading is taken, and how far back the graphs go.
pub const EVERY: Duration = Duration::from_secs(2);
pub const SPAN: Duration = Duration::from_secs(300);
const POINTS: usize = (SPAN.as_secs() / EVERY.as_secs()) as usize;

#[derive(Default)]
pub struct SysMon {
    /// Use in percent, oldest first.
    pub cpu: VecDeque<f32>,
    pub mem: VecDeque<f32>,
    /// Memory in use and in all, in KiB.
    pub mem_used: u64,
    pub mem_total: u64,
    /// GPU use in percent; None in `gpu_name` when it's left out.
    pub gpu: VecDeque<f32>,
    pub gpu_name: Option<String>,
    /// Network bytes a second in and out, and the interface they're from (None when left out).
    pub rx: VecDeque<f32>,
    pub tx: VecDeque<f32>,
    pub net_iface: Option<String>,
    /// The last /proc/stat totals (busy, all), for the use since.
    last_cpu: Option<(u64, u64)>,
    /// The GPU being read, and the setting it was picked for.
    gpu_meter: Option<(String, Option<hw::GpuMeter>)>,
    net_meter: hw::NetMeter,
    /// The graphs, drawn again only when a reading comes.
    pub cpu_cache: Cache,
    pub mem_cache: Cache,
    pub gpu_cache: Cache,
    pub net_cache: Cache,
}

impl SysMon {
    /// Take a reading, of the GPU and interface picked in the settings (`""` for the usual one,
    /// `"none"` for none).
    pub fn sample(&mut self, gpu: &str, net: &str) {
        if let Some((busy, all)) = cpu_times() {
            if let Some((b0, a0)) = self.last_cpu {
                let (db, da) = (busy.saturating_sub(b0), all.saturating_sub(a0));
                if da > 0 {
                    push(&mut self.cpu, (db as f32 / da as f32 * 100.0).clamp(0.0, 100.0));
                }
            }
            self.last_cpu = Some((busy, all));
        }
        if let Some((used, total)) = mem() {
            self.mem_used = used;
            self.mem_total = total;
            push(&mut self.mem, used as f32 / total as f32 * 100.0);
        }
        self.sample_gpu(gpu);
        self.sample_net(net);
        self.cpu_cache.clear();
        self.mem_cache.clear();
        self.gpu_cache.clear();
        self.net_cache.clear();
    }

    fn sample_gpu(&mut self, choice: &str) {
        if self.gpu_meter.as_ref().is_none_or(|(c, _)| c != choice) {
            // picked again: one that's gone falls back to the usual one
            let meter = (choice != "none").then(hw::gpus).and_then(|all| {
                let pick = all.iter().find(|g| g.id == choice).or(all.first())?;
                Some(hw::GpuMeter::new(pick.clone()))
            });
            self.gpu_name = meter.as_ref().map(|m| m.gpu.name.clone());
            self.gpu.clear();
            self.gpu_meter = Some((choice.to_string(), meter));
        }
        if let Some((_, Some(m))) = &mut self.gpu_meter
            && let Some(v) = m.read()
        {
            push(&mut self.gpu, v);
        }
    }

    fn sample_net(&mut self, choice: &str) {
        let iface = match choice {
            "none" => None,
            "" => hw::default_interface(),
            i => Some(i.to_string()),
        };
        if iface != self.net_iface {
            self.rx.clear();
            self.tx.clear();
            self.net_iface = iface;
        }
        let Some(i) = &self.net_iface else { return };
        if let Some((rx, tx)) = self.net_meter.read(i) {
            push(&mut self.rx, rx);
            push(&mut self.tx, tx);
        }
    }
}

fn push(v: &mut VecDeque<f32>, x: f32) {
    if v.len() == POINTS {
        v.pop_front();
    }
    v.push_back(x);
}

/// Busy and total CPU time from /proc/stat's first line (all cores).
fn cpu_times() -> Option<(u64, u64)> {
    let s = std::fs::read_to_string("/proc/stat").ok()?;
    parse_cpu(s.lines().next()?)
}

fn parse_cpu(line: &str) -> Option<(u64, u64)> {
    let mut it = line.split_whitespace();
    (it.next()? == "cpu").then_some(())?;
    // user nice system idle iowait irq softirq steal (guest time is already in user)
    let v: Vec<u64> = it.take(8).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return None;
    }
    let all: u64 = v.iter().sum();
    let idle = v[3] + v[4];
    Some((all - idle, all))
}

/// Memory in use (all but what's available) and in all, in KiB.
fn mem() -> Option<(u64, u64)> {
    parse_mem(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

fn parse_mem(s: &str) -> Option<(u64, u64)> {
    let field = |name: &str| s.lines().find_map(|l| l.strip_prefix(name)?.trim().trim_end_matches("kB").trim().parse::<u64>().ok());
    let (total, avail) = (field("MemTotal:")?, field("MemAvailable:")?);
    (total > 0).then(|| (total.saturating_sub(avail), total))
}

/// A small area graph of the last [`SPAN`], newest at the right: 0–100 %, or 0 to the highest
/// reading when `max` is None. A second series is drawn over the first, in its own colour.
pub struct Graph<'a> {
    pub data: &'a VecDeque<f32>,
    pub color: Color,
    pub second: Option<(&'a VecDeque<f32>, Color)>,
    pub max: Option<f32>,
    pub guide: Color,
    pub cache: &'a Cache,
}

/// Bytes a second, short: "840 B/s", "12 KB/s", "1.4 MB/s".
pub fn rate(b: f32) -> String {
    const K: f32 = 1024.0;
    if b < K {
        format!("{b:.0} B/s")
    } else if b < K * K {
        let k = b / K;
        if k < 10.0 { format!("{k:.1} KB/s") } else { format!("{k:.0} KB/s") }
    } else if b < K * K * K {
        let mb = b / K / K;
        if mb < 10.0 { format!("{mb:.1} MB/s") } else { format!("{mb:.0} MB/s") }
    } else {
        format!("{:.1} GB/s", b / K / K / K)
    }
}

/// The top of a graph scaled to its readings: a round number of bytes a second above the highest,
/// and at least 64 KB/s so an idle line stays near the floor.
pub fn rate_scale(a: &VecDeque<f32>, b: &VecDeque<f32>) -> f32 {
    let top = a.iter().chain(b).fold(0.0f32, |m, v| m.max(*v)).max(64.0 * 1024.0);
    let step = 2f32.powf(top.log2().ceil());
    if step * 0.75 >= top { step * 0.75 } else { step }
}

impl<Message> canvas::Program<Message> for Graph<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let geo = self.cache.draw(renderer, bounds.size(), |frame: &mut Frame| {
            let (w, h) = (frame.width(), frame.height());
            // faint guides at a half and the floor
            for y in [h * 0.5, h - 0.5] {
                frame.stroke(&Path::line(Point::new(0.0, y), Point::new(w, y)), Stroke::default().with_color(self.guide).with_width(1.0));
            }
            let max = self.max.unwrap_or(100.0).max(f32::EPSILON);
            for (data, color) in std::iter::once((self.data, self.color)).chain(self.second) {
                series(frame, data, color, max);
            }
        });
        vec![geo]
    }
}

/// The Dynamic power graph: what tern-powerd chose, shaded behind (deeper for a higher level,
/// none while it was off), and over it the work done and the power it took, each scaled to its
/// own highest, so you can see it fitting the processor to the work.
pub struct Tuning<'a> {
    pub levels: &'a [Option<u8>],
    pub work: &'a VecDeque<f32>,
    pub watts: &'a VecDeque<f32>,
    pub work_color: Color,
    pub watts_color: Color,
    pub level_color: Color,
    pub guide: Color,
    pub cache: &'a Cache,
}

/// The top of a graph: the highest reading, rounded up a little, at least `floor`.
pub fn scale(data: &VecDeque<f32>, floor: f32) -> f32 {
    let top = data.iter().fold(floor, |m, v| m.max(*v));
    (top * 1.15).ceil()
}

impl<Message> canvas::Program<Message> for Tuning<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let geo = self.cache.draw(renderer, bounds.size(), |frame: &mut Frame| {
            let (w, h) = (frame.width(), frame.height());
            // the levels: a band per point, a fifth deeper for each level up
            let n = self.levels.len();
            let step = w / (POINTS - 1) as f32;
            let x0 = w - n.saturating_sub(1) as f32 * step;
            for (i, l) in self.levels.iter().enumerate() {
                let Some(l) = l else { continue };
                let x = (x0 + (i as f32 - 0.5) * step).max(0.0);
                let a = 0.05 + 0.07 * *l as f32;
                let band = h * (0.2 + 0.2 * *l as f32);
                frame.fill_rectangle(Point::new(x, h - band), iced::Size::new(step + 0.5, band), Color { a, ..self.level_color });
            }
            for y in [h * 0.5, h - 0.5] {
                frame.stroke(&Path::line(Point::new(0.0, y), Point::new(w, y)), Stroke::default().with_color(self.guide).with_width(1.0));
            }
            series(frame, self.work, self.work_color, scale(self.work, 1.0));
            line_only(frame, self.watts, self.watts_color, scale(self.watts, 5.0));
        });
        vec![geo]
    }
}

/// A series as a line, without the fill (the second line over another's).
fn line_only(frame: &mut Frame, data: &VecDeque<f32>, color: Color, max: f32) {
    let (w, h) = (frame.width(), frame.height());
    let n = data.len();
    if n < 2 {
        return;
    }
    let step = w / (POINTS - 1) as f32;
    let x0 = w - (n - 1) as f32 * step;
    let y = |v: f32| 2.0 + (h - 3.0) * (1.0 - (v / max).clamp(0.0, 1.0));
    let pts: Vec<Point> = data.iter().enumerate().map(|(i, v)| Point::new(x0 + i as f32 * step, y(*v))).collect();
    let line = Path::new(|b| {
        b.move_to(pts[0]);
        for p in &pts[1..] {
            b.line_to(*p);
        }
    });
    frame.stroke(&line, Stroke::default().with_color(color).with_width(1.5).with_line_join(canvas::LineJoin::Round));
    frame.fill(&Path::circle(pts[n - 1], 2.5), color);
}

fn series(frame: &mut Frame, data: &VecDeque<f32>, color: Color, max: f32) {
            let (w, h) = (frame.width(), frame.height());
            let n = data.len();
            if n < 2 {
                return;
            }
            // the whole span across the width: a short history starts part way along
            let step = w / (POINTS - 1) as f32;
            let x0 = w - (n - 1) as f32 * step;
            // 2 px of room at the top so a full line isn't cut
            let y = |v: f32| 2.0 + (h - 3.0) * (1.0 - (v / max).clamp(0.0, 1.0));
            let pts: Vec<Point> = data.iter().enumerate().map(|(i, v)| Point::new(x0 + i as f32 * step, y(*v))).collect();
            let line = Path::new(|b| {
                b.move_to(pts[0]);
                for p in &pts[1..] {
                    b.line_to(*p);
                }
            });
            let area = Path::new(|b| {
                b.move_to(Point::new(pts[0].x, h));
                for p in &pts {
                    b.line_to(*p);
                }
                b.line_to(Point::new(pts[n - 1].x, h));
                b.close();
            });
            let fill = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, h))
                .add_stop(0.0, Color { a: 0.38, ..color })
                .add_stop(1.0, Color { a: 0.02, ..color });
            frame.fill(&area, fill);
            frame.stroke(&line, Stroke::default().with_color(color).with_width(1.5).with_line_join(canvas::LineJoin::Round));
            // the latest reading
            frame.fill(&Path::circle(pts[n - 1], 2.5), color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_proc() {
        assert_eq!(parse_cpu("cpu  100 0 50 800 50 0 0 0 0 0"), Some((150, 1000)));
        assert_eq!(parse_cpu("cpu0 1 2 3 4 5"), None);
        let m = "MemTotal:       16000000 kB\nMemFree:  100 kB\nMemAvailable:    4000000 kB\n";
        assert_eq!(parse_mem(m), Some((12000000, 16000000)));
    }

    #[test]
    fn keeps_five_minutes() {
        let mut v = VecDeque::new();
        for i in 0..POINTS + 10 {
            push(&mut v, i as f32);
        }
        assert_eq!(v.len(), 150);
        assert_eq!(v[0], 10.0);
    }

    #[test]
    fn scales_rates() {
        let v = |x: f32| VecDeque::from([x]);
        assert_eq!(rate_scale(&v(0.0), &v(0.0)), 64.0 * 1024.0);
        assert_eq!(rate_scale(&v(1_000_000.0), &v(10.0)), 1024.0 * 1024.0);
        assert_eq!(rate_scale(&v(10.0), &v(700_000.0)), 768.0 * 1024.0);
    }
}
