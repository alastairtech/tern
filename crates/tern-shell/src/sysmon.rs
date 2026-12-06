//! CPU and memory use for the side panel: read from /proc every [`EVERY`] all the time (cheap),
//! so the graphs cover the last [`SPAN`] as soon as the overview opens.
use std::collections::VecDeque;
use std::time::Duration;

use iced::widget::canvas::{self, Cache, Frame, Geometry, Path, Stroke, gradient};
use iced::{Color, Point, Rectangle, Renderer, Theme, mouse};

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
    /// The last /proc/stat totals (busy, all), for the use since.
    last_cpu: Option<(u64, u64)>,
    /// The graphs, drawn again only when a reading comes.
    pub cpu_cache: Cache,
    pub mem_cache: Cache,
}

impl SysMon {
    /// Take a reading.
    pub fn sample(&mut self) {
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
        self.cpu_cache.clear();
        self.mem_cache.clear();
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

/// A small area graph of the last [`SPAN`], 0–100 %, newest at the right.
pub struct Graph<'a> {
    pub data: &'a VecDeque<f32>,
    pub color: Color,
    pub guide: Color,
    pub cache: &'a Cache,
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
            let n = self.data.len();
            if n < 2 {
                return;
            }
            // the whole span across the width: a short history starts part way along
            let step = w / (POINTS - 1) as f32;
            let x0 = w - (n - 1) as f32 * step;
            // 2 px of room at the top so a full line isn't cut
            let y = |v: f32| 2.0 + (h - 3.0) * (1.0 - v / 100.0);
            let pts: Vec<Point> = self.data.iter().enumerate().map(|(i, v)| Point::new(x0 + i as f32 * step, y(*v))).collect();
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
                .add_stop(0.0, Color { a: 0.38, ..self.color })
                .add_stop(1.0, Color { a: 0.02, ..self.color });
            frame.fill(&area, fill);
            frame.stroke(&line, Stroke::default().with_color(self.color).with_width(1.5).with_line_join(canvas::LineJoin::Round));
            // the latest reading
            frame.fill(&Path::circle(pts[n - 1], 2.5), self.color);
        });
        vec![geo]
    }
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
}
