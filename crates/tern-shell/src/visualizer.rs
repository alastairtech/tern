//! The fullscreen visualizer, opened from the Now playing card: what's playing (the default
//! output's monitor, through tern_common::spectrum) drawn in one of several styles, from flat
//! bars to 3D wireframes and chunky pixels, in colours spun round the accent. Space or a click
//! moves to the next style, T shows what's playing, Esc closes.

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::time::Instant;

use iced::widget::canvas::{self, Frame, Geometry, LineCap, Path, Stroke, gradient};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, mouse};
use tern_common::spectrum::{BARS, Bars, Capture};

use crate::Message;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Spectrum,
    Scope,
    Radial,
    Warp,
    Tunnel,
    Crystal,
    Pixels,
}

impl Mode {
    pub const ALL: [Mode; 7] = [Mode::Spectrum, Mode::Scope, Mode::Radial, Mode::Warp, Mode::Tunnel, Mode::Crystal, Mode::Pixels];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Spectrum => "Spectrum",
            Mode::Scope => "Scope",
            Mode::Radial => "Radial",
            Mode::Warp => "Warp",
            Mode::Tunnel => "Tunnel",
            Mode::Crystal => "Crystal",
            Mode::Pixels => "Pixels",
        }
    }

    pub fn index(self) -> usize {
        Mode::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }

    /// `n` styles on from this one (backwards when negative), round and round.
    pub fn step(self, n: i32) -> Mode {
        Mode::ALL[(self.index() as i32 + n).rem_euclid(Mode::ALL.len() as i32) as usize]
    }

    pub fn from_index(i: u32) -> Mode {
        Mode::ALL[i as usize % Mode::ALL.len()]
    }
}

/// How many past frames the scope and the crystal leave behind them.
const ECHOES: usize = 10;
const STARS: usize = 420;
/// The tunnel's rings, and how far apart they are.
const RINGS: usize = 22;
const RING_GAP: f32 = 0.55;

pub struct Visualizer {
    pub mode: Mode,
    capture: Capture,
    bars: Bars,
    /// The waveform's recent shapes, newest last (for the scope's echoes).
    trails: VecDeque<Vec<f32>>,
    /// Stars as (x, y, depth): depth runs from 1 (far) toward 0 (here).
    stars: Vec<[f32; 3]>,
    seed: u32,
    /// Seconds since it opened.
    t: f32,
    /// The crystal's turn about each axis, and where it was the last few frames.
    spin: [f32; 3],
    echoes: VecDeque<([f32; 3], f32)>,
    /// How far down the tunnel it has flown.
    travel: f32,
    /// The radial ring's turn.
    turn: f32,
    /// The low end and everything, smoothed, 0 to 1.
    bass: f32,
    level: f32,
    /// Auto gain: the loudest band lately, so quiet music fills the screen too.
    norm: f32,
    /// The same for the waveform.
    wave_norm: f32,
    beat: Beat,
    /// A beat's kick, 1 when it lands and dying away fast: shakes and zooms.
    pub punch: f32,
    /// Which way the camera jolts on this beat.
    jolt: (f32, f32),
    /// Round the colour wheel: drifting all the way round, and jumping on beats (eased).
    hue: f32,
    hue_to: f32,
    last: Option<Instant>,
    /// When the style last changed (its name shows for a moment).
    pub changed: Instant,
    pub opened: Instant,
}

impl Visualizer {
    pub fn new(mode: Mode) -> Visualizer {
        let mut v = Visualizer {
            mode,
            capture: Capture::default(),
            bars: Bars::default(),
            trails: VecDeque::new(),
            stars: Vec::with_capacity(STARS),
            seed: 0x9e37_79b9,
            t: 0.0,
            spin: [0.3, 0.0, 0.1],
            echoes: VecDeque::new(),
            travel: 0.0,
            turn: 0.0,
            bass: 0.0,
            level: 0.0,
            norm: 0.3,
            wave_norm: 0.2,
            beat: Beat::default(),
            punch: 0.0,
            jolt: (0.0, 0.0),
            hue: 0.0,
            hue_to: 0.0,
            last: None,
            changed: Instant::now(),
            opened: Instant::now(),
        };
        for _ in 0..STARS {
            let s = v.star(true);
            v.stars.push(s);
        }
        v.capture.start("@DEFAULT_MONITOR@", "Tern visualizer");
        v
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.changed = Instant::now();
        self.trails.clear();
        self.echoes.clear();
    }

    /// A number from 0 to 1 (xorshift: pretty enough for stars).
    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    /// A new star somewhere out in front, anywhere in the distance at first.
    fn star(&mut self, anywhere: bool) -> [f32; 3] {
        let (x, y) = (self.rand() * 2.0 - 1.0, self.rand() * 2.0 - 1.0);
        let z = if anywhere { 0.05 + self.rand() * 0.95 } else { 1.0 };
        [x, y, z]
    }

    /// One frame on.
    pub fn step(&mut self) {
        let now = Instant::now();
        let dt = self.last.map_or(1.0 / 60.0, |l| (now - l).as_secs_f32()).min(0.05);
        self.last = Some(now);
        self.t += dt;

        // auto gain: against the loudest band lately (falling back over a few seconds), and
        // stretched so the quiet parts drop away and the loud ones hit the top
        let bands = self.capture.bands();
        let top = bands.iter().copied().fold(0.0, f32::max);
        self.norm = top.max(self.norm * (1.0 - dt * 0.25)).max(0.25);
        let scaled: Vec<f32> = bands.iter().map(|b| ((b / self.norm - 0.12) / 0.88).clamp(0.0, 1.0).powf(1.4)).collect();
        // snap up, drop fast: spikes, not drifting
        self.bars.step_by(&scaled, 0.9, 0.07);
        let lv = &self.bars.level;
        let bass_now = lv.iter().take(7).sum::<f32>() / 7.0;
        let level_now = lv.iter().sum::<f32>() / lv.len().max(1) as f32;
        let ease = |v: &mut f32, to: f32| *v += (to - *v) * if to > *v { 0.8 } else { 0.15 };
        ease(&mut self.bass, bass_now);
        ease(&mut self.level, level_now);

        // a beat: a kick, a jolt, and the colours leap round the wheel
        self.punch *= (-dt * 6.0).exp();
        if self.beat.hit(bass_now, dt) {
            self.punch = 1.0;
            let a = self.rand() * TAU;
            self.jolt = (a.cos(), a.sin());
            self.hue_to += 0.1 + self.rand() * 0.22;
        }
        // and drift all the way round every 40 s or so, faster when it's loud
        self.hue_to += dt * (0.025 + self.level * 0.04);
        self.hue += (self.hue_to - self.hue) * (dt * 5.0).min(1.0);

        // the scope's shape, thinned to 256 points, scaled up to fill the height
        let wave = self.capture.wave();
        let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        self.wave_norm = peak.max(self.wave_norm * (1.0 - dt * 0.5)).max(0.05);
        let thin: Vec<f32> = if wave.is_empty() { vec![0.0; 256] } else { (0..256).map(|i| (wave[i * wave.len() / 256] / self.wave_norm).clamp(-1.2, 1.2)).collect() };
        self.trails.push_back(thin);
        while self.trails.len() > ECHOES {
            self.trails.pop_front();
        }

        // stars rush in faster the louder it is, and surge on the beat
        let speed = 0.12 + self.level * 2.0 + self.bass * 2.5 + self.punch * 6.0;
        for i in 0..self.stars.len() {
            self.stars[i][2] -= dt * speed;
            if self.stars[i][2] <= 0.03 {
                self.stars[i] = self.star(false);
            }
        }

        // the crystal turns, faster with the music, wrenched round on the beat
        let kick = 0.25 + self.level * 2.5 + self.bass * 3.5 + self.punch * 9.0;
        self.spin[0] += dt * 0.31 * kick;
        self.spin[1] += dt * 0.47 * kick;
        self.spin[2] += dt * 0.13 * kick;
        self.echoes.push_back((self.spin, self.bass + self.punch * 0.6));
        while self.echoes.len() > ECHOES {
            self.echoes.pop_front();
        }

        self.travel += dt * (0.6 + self.level * 4.0 + self.bass * 4.0 + self.punch * 10.0);
        self.turn += dt * (0.12 + self.bass * 1.6 + self.punch * 5.0);
    }

    /// What to draw, in colours spun round `accent`.
    pub fn scene(&self, accent: Color) -> Scene<'_> {
        Scene { v: self, hue: hue_of(accent) }
    }
}

/// Finds beats: the bass jumping well above its own recent average.
#[derive(Debug, Default)]
struct Beat {
    avg: f32,
    prev: f32,
    since: f32,
}

impl Beat {
    /// The bass now (0 to 1), `dt` seconds after the last; true on a beat: climbing sharply,
    /// to well above where it has been.
    fn hit(&mut self, bass: f32, dt: f32) -> bool {
        self.since += dt;
        let rising = bass - self.prev > 0.05;
        self.prev = bass;
        let hit = rising && bass > self.avg * 1.3 + 0.1 && self.since > 0.16;
        // the average follows over about half a second
        self.avg += (bass - self.avg) * (dt * 2.0).min(1.0);
        if hit {
            self.since = 0.0;
        }
        hit
    }
}

impl Drop for Visualizer {
    fn drop(&mut self) {
        self.capture.end();
    }
}

/// A colour's hue, 0 to 1.
fn hue_of(c: Color) -> f32 {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = max - min;
    if d < 1e-4 {
        return 0.6;
    }
    let h = if max == c.r {
        ((c.g - c.b) / d).rem_euclid(6.0)
    } else if max == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    h / 6.0
}

fn hsv(h: f32, s: f32, v: f32, a: f32) -> Color {
    let h = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Color { r: r + m, g: g + m, b: b + m, a }
}

/// Turn a point about the x, y and z axes.
fn rotate(p: [f32; 3], a: [f32; 3]) -> [f32; 3] {
    let [mut x, mut y, mut z] = p;
    let (s, c) = a[0].sin_cos();
    (y, z) = (y * c - z * s, y * s + z * c);
    let (s, c) = a[1].sin_cos();
    (x, z) = (x * c + z * s, -x * s + z * c);
    let (s, c) = a[2].sin_cos();
    (x, y) = (x * c - y * s, x * s + y * c);
    [x, y, z]
}

/// A point in front of the camera onto the screen: its place and how near it is (bigger nearer).
fn project(p: [f32; 3], cx: f32, cy: f32, scale: f32, cam: f32) -> Option<(Point, f32)> {
    let z = p[2] + cam;
    (z > 0.05).then(|| {
        let k = cam / z;
        (Point::new(cx + p[0] * k * scale, cy + p[1] * k * scale), k)
    })
}

/// The icosahedron's twelve corners (edges are the pairs 2 apart).
fn icosahedron() -> (Vec<[f32; 3]>, Vec<(usize, usize)>) {
    let phi = (1.0 + 5f32.sqrt()) / 2.0;
    let mut v = Vec::new();
    for a in [-1.0, 1.0] {
        for b in [-phi, phi] {
            v.push([0.0, a, b]);
            v.push([a, b, 0.0]);
            v.push([b, 0.0, a]);
        }
    }
    let mut e = Vec::new();
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            let d: f32 = (0..3).map(|k| (v[i][k] - v[j][k]).powi(2)).sum::<f32>().sqrt();
            if (d - 2.0).abs() < 0.01 {
                e.push((i, j));
            }
        }
    }
    (v, e)
}

pub struct Scene<'a> {
    v: &'a Visualizer,
    hue: f32,
}

impl canvas::Program<Message> for Scene<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let v = self.v;
        // a dark backdrop in the colours of the moment, brightening with the bass
        let h0 = self.hue + v.hue;
        let back = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.3, h))
            .add_stop(0.0, hsv(h0, 0.85, 0.07 + v.bass * 0.10, 1.0))
            .add_stop(1.0, hsv(h0 + 0.35, 0.85, 0.03 + v.level * 0.05, 1.0));
        f.fill(&Path::rectangle(Point::ORIGIN, bounds.size()), back);
        // the beat: shake the camera and push in
        let shake = v.punch * v.punch * 22.0;
        let wobble = (v.t * 61.0).sin() * 0.5;
        let zoom = 1.0 + v.punch * 0.07;
        f.translate(iced::Vector::new(w / 2.0 + v.jolt.0 * shake + wobble * shake, h / 2.0 + v.jolt.1 * shake));
        f.scale(zoom);
        f.translate(iced::Vector::new(-w / 2.0, -h / 2.0));
        match self.v.mode {
            Mode::Spectrum => self.spectrum(&mut f, w, h),
            Mode::Scope => self.scope(&mut f, w, h),
            Mode::Radial => self.radial(&mut f, w, h),
            Mode::Warp => self.warp(&mut f, w, h),
            Mode::Tunnel => self.tunnel(&mut f, w, h),
            Mode::Crystal => self.crystal(&mut f, w, h),
            Mode::Pixels => self.pixels(&mut f, w, h),
        }

        vec![f.into_geometry()]
    }
}

impl Scene<'_> {
    /// The palette: round from the accent by `t` (0 to 1 covers a third of the wheel), drifting.
    fn col(&self, t: f32, v: f32, a: f32) -> Color {
        let spread = 0.3 + self.v.level * 0.5;
        hsv(self.hue + self.v.hue + t * spread, 0.7 + 0.3 * self.v.punch, v, a)
    }

    fn line(f: &mut Frame, a: Point, b: Point, c: Color, w: f32) {
        f.stroke(&Path::line(a, b), Stroke::default().with_color(c).with_width(w).with_line_cap(LineCap::Round));
    }

    /// Bars up from a line across the middle and mirrored down, with caps at the peaks.
    fn spectrum(&self, f: &mut Frame, w: f32, h: f32) {
        let pad = w * 0.06;
        let slot = (w - 2.0 * pad) / BARS as f32;
        let bw = slot * 0.7;
        let mid = h * 0.56;
        let room = h * 0.4 * (1.0 + self.v.punch * 0.3);
        for i in 0..BARS {
            let l = self.v.bars.level.get(i).copied().unwrap_or(0.0);
            let cap = self.v.bars.cap.get(i).copied().unwrap_or(0.0);
            let x = pad + i as f32 * slot + (slot - bw) / 2.0;
            let bh = (l * room).max(2.0);
            let t = i as f32 / BARS as f32;
            f.fill_rectangle(Point::new(x - 3.0, mid - bh - 3.0), Size::new(bw + 6.0, bh + 3.0), self.col(t, 1.0, 0.12 * l));
            // in blocks, like an old hi-fi's lights
            let block = (bw * 0.5).clamp(4.0, 10.0);
            let mut y = mid - block;
            let mut k = 0.0;
            while y > mid - bh {
                f.fill_rectangle(Point::new(x, y), Size::new(bw, block - 2.0), self.col(t + k * 0.004, 0.55 + 0.45 * (k / 40.0).min(1.0), 1.0));
                y -= block;
                k += 1.0;
            }
            // the mirror, faint
            f.fill_rectangle(Point::new(x, mid + 2.0), Size::new(bw, bh * 0.45), self.col(t, 0.8, 0.18));
            if cap > 0.01 {
                f.fill_rectangle(Point::new(x, mid - cap * room - 8.0), Size::new(bw, 3.0), Color::from_rgba(1.0, 1.0, 1.0, 0.9));
            }
        }
        Self::line(f, Point::new(pad, mid + 1.0), Point::new(w - pad, mid + 1.0), self.col(0.5, 1.0, 0.35), 1.0);
    }

    /// The waveform across the screen, its last few shapes echoing outward and fading.
    fn scope(&self, f: &mut Frame, w: f32, h: f32) {
        let n = self.v.trails.len();
        let mid = h / 2.0;
        for (age_rev, wave) in self.v.trails.iter().enumerate() {
            let age = (n - 1 - age_rev) as f32;
            let grow = 1.0 + age * 0.12;
            let a = (1.0 - age / ECHOES as f32).powi(2);
            let amp = h * 0.3 * grow * (1.0 + self.v.punch * 0.9);
            let path = Path::new(|p| {
                for (i, s) in wave.iter().enumerate() {
                    let x = w / 2.0 + (i as f32 / (wave.len() - 1) as f32 - 0.5) * w * 0.92 * (1.0 + age * 0.04);
                    let pt = Point::new(x, mid + s * amp);
                    if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
                }
            });
            let c = self.col(age / ECHOES as f32, 1.0, 1.0);
            if age == 0.0 {
                f.stroke(&path, Stroke::default().with_color(Color { a: 0.18, ..c }).with_width(10.0));
                f.stroke(&path, Stroke::default().with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.95)).with_width(2.0));
            } else {
                f.stroke(&path, Stroke::default().with_color(Color { a: a * 0.6, ..c }).with_width(2.0));
            }
        }
    }

    /// Bars round a ring that turns and swells with the bass (the album art sits inside).
    fn radial(&self, f: &mut Frame, w: f32, h: f32) {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let m = w.min(h);
        let r0 = radial_radius(m) * (1.0 + 0.3 * self.v.bass + 0.45 * self.v.punch);
        let bw = (TAU * r0 / (2.0 * BARS as f32)) * 0.6;
        for i in 0..BARS {
            let l = self.v.bars.level.get(i).copied().unwrap_or(0.0);
            let t = i as f32 / BARS as f32;
            for side in [-1.0, 1.0] {
                let a = self.v.turn - PI / 2.0 + side * (i as f32 + 0.5) / BARS as f32 * PI;
                let (s, c) = a.sin_cos();
                let (r1, r2) = (r0 + 6.0, r0 + 6.0 + 4.0 + l * m * 0.4 * (1.0 + self.v.punch * 0.5));
                let (p1, p2) = (Point::new(cx + c * r1, cy + s * r1), Point::new(cx + c * r2, cy + s * r2));
                Self::line(f, p1, p2, self.col(t, 1.0, 0.2), bw + 6.0);
                Self::line(f, p1, p2, self.col(t, 1.0, 1.0), bw);
            }
        }
        f.stroke(&Path::circle(Point::new(cx, cy), r0), Stroke::default().with_color(self.col(0.0, 1.0, 0.7)).with_width(2.0 + self.v.bass * 8.0));
        f.stroke(&Path::circle(Point::new(cx, cy), r0 + m * 0.36), Stroke::default().with_color(self.col(0.6, 1.0, 0.08 + 0.2 * self.v.level)).with_width(1.0));
    }

    /// Stars streaking past, out of the middle.
    fn warp(&self, f: &mut Frame, w: f32, h: f32) {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let scale = w.max(h) * 0.5;
        let streak = 0.02 + self.v.level * 0.1 + self.v.bass * 0.15 + self.v.punch * 0.35;
        for (i, s) in self.v.stars.iter().enumerate() {
            let near = (1.0 - s[2]).clamp(0.0, 1.0);
            let at = Point::new(cx + s[0] / s[2] * scale * 0.5, cy + s[1] / s[2] * scale * 0.5);
            let z0 = (s[2] + streak).min(1.2);
            let from = Point::new(cx + s[0] / z0 * scale * 0.5, cy + s[1] / z0 * scale * 0.5);
            let c = self.col((i % 16) as f32 / 16.0, 1.0, near.powf(1.5));
            Self::line(f, from, at, c, 0.5 + near * 3.0);
        }
    }

    /// Flying down a twisting tunnel of rings, each bulging with its band.
    fn tunnel(&self, f: &mut Frame, w: f32, h: f32) {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let scale = w.min(h) * 0.42;
        let sides = 10;
        let off = self.v.travel % RING_GAP;
        let first = (self.v.travel / RING_GAP).floor() as i64;
        // the rings, far ones first
        let mut rings: Vec<(f32, Vec<Point>, Color, f32)> = Vec::new();
        for k in (0..RINGS).rev() {
            let z = k as f32 * RING_GAP - off;
            let id = first + k as i64;
            let band = (id.rem_euclid(BARS as i64)) as usize;
            let l = self.v.bars.level.get(band).copied().unwrap_or(0.0);
            let twist = id as f32 * 0.18 + self.v.t * 0.3;
            // the tunnel sways, further ahead more
            let sway = [(self.v.t * 0.7 + z * 0.35).sin() * z * 0.12, (self.v.t * 0.5 + z * 0.25).cos() * z * 0.08];
            let r = 1.0 + l * 0.9 + self.v.punch * 0.35;
            let pts: Vec<Point> = (0..sides)
                .filter_map(|j| {
                    let a = twist + j as f32 / sides as f32 * TAU;
                    project([a.cos() * r + sway[0], a.sin() * r + sway[1], z], cx, cy, scale, 1.0).map(|p| p.0)
                })
                .collect();
            if pts.len() == sides {
                let fade = (1.0 - z / (RINGS as f32 * RING_GAP)).clamp(0.0, 1.0);
                rings.push((z, pts, self.col(band as f32 / BARS as f32, 1.0, fade), fade));
            }
        }
        for (i, (_, pts, c, fade)) in rings.iter().enumerate() {
            let ring = Path::new(|p| {
                p.move_to(pts[0]);
                for q in &pts[1..] {
                    p.line_to(*q);
                }
                p.close();
            });
            f.stroke(&ring, Stroke::default().with_color(*c).with_width(0.5 + fade * 3.0));
            // lines along the tunnel to the next ring nearer
            if let Some((_, next, _, _)) = rings.get(i + 1) {
                for (a, b) in pts.iter().zip(next) {
                    Self::line(f, *a, *b, Color { a: c.a * 0.4, ..*c }, 0.5 + fade);
                }
            }
        }
    }

    /// A wireframe crystal turning in space, its points pushed out by the music, a cube turning
    /// the other way inside it, and the last few turns left behind as fading afterimages.
    fn crystal(&self, f: &mut Frame, w: f32, h: f32) {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let scale = w.min(h) * 0.2;
        let (verts, edges) = icosahedron();
        let n = self.v.echoes.len();
        for (age_rev, (spin, bass)) in self.v.echoes.iter().enumerate() {
            let age = (n - 1 - age_rev) as f32;
            let a = if age == 0.0 { 1.0 } else { 0.35 * (1.0 - age / ECHOES as f32) };
            let pushed: Vec<[f32; 3]> = verts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let l = self.v.bars.level.get(i * BARS / verts.len()).copied().unwrap_or(0.0);
                    let k = 1.0 + l * 1.2 + bass * 0.35;
                    rotate([p[0] * k, p[1] * k, p[2] * k], *spin)
                })
                .collect();
            for (e, (i, j)) in edges.iter().enumerate() {
                if let (Some((p, kp)), Some((q, kq))) = (project(pushed[*i], cx, cy, scale, 5.0), project(pushed[*j], cx, cy, scale, 5.0)) {
                    let c = self.col(e as f32 / edges.len() as f32, 1.0, a);
                    if age == 0.0 {
                        Self::line(f, p, q, Color { a: 0.18, ..c }, 8.0 * (kp + kq) / 2.0);
                    }
                    Self::line(f, p, q, c, 1.0 + (kp + kq));
                }
            }
            // the cube inside, the other way round
            if age == 0.0 {
                let inner = [-spin[0] * 1.3, -spin[1] * 0.9, spin[2] * 1.7];
                let s = 0.7 + bass * 0.5;
                let cube: Vec<[f32; 3]> = (0..8).map(|b| rotate([if b & 1 == 0 { -s } else { s }, if b & 2 == 0 { -s } else { s }, if b & 4 == 0 { -s } else { s }], inner)).collect();
                for a in 0..8 {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        if b != a
                            && let (Some((p, _)), Some((q, _))) = (project(cube[a], cx, cy, scale, 5.0), project(cube[b], cx, cy, scale, 5.0))
                        {
                            Self::line(f, p, q, Color::from_rgba(1.0, 1.0, 1.0, 0.75), 1.5);
                        }
                    }
                }
            }
        }
        // the points, bright
        let spin = self.v.spin;
        for (i, p) in verts.iter().enumerate() {
            let l = self.v.bars.level.get(i * BARS / verts.len()).copied().unwrap_or(0.0);
            let k = 1.0 + l * 1.2 + self.v.bass * 0.35 + self.v.punch * 0.6;
            if let Some((q, near)) = project(rotate([p[0] * k, p[1] * k, p[2] * k], spin), cx, cy, scale, 5.0) {
                f.fill(&Path::circle(q, 2.0 + near * 3.0 + l * 6.0), self.col(i as f32 / 12.0, 1.0, 1.0));
            }
        }
    }

    /// Chunky pixels: a plasma that boils with the bass, and the spectrum over it in blocks.
    fn pixels(&self, f: &mut Frame, w: f32, h: f32) {
        let cols = 72usize;
        let cell = w / cols as f32;
        let rows = (h / cell).ceil() as usize;
        let t = self.v.t;
        let boil = 1.0 + self.v.bass * 4.0 + self.v.punch * 6.0;
        let (mx, my) = (cols as f32 / 2.0, rows as f32 / 2.0);
        // the spectrum's height in each column, in cells
        let tops: Vec<usize> = (0..cols)
            .map(|c| {
                let l = self.v.bars.level.get(c * BARS / cols).copied().unwrap_or(0.0);
                (l * rows as f32 * 0.7) as usize
            })
            .collect();
        for r in 0..rows {
            for (c, &top) in tops.iter().enumerate() {
                let (x, y) = (c as f32, r as f32);
                let d = ((x - mx).powi(2) + (y - my).powi(2)).sqrt();
                let v = (x * 0.16 + t).sin() + (y * 0.13 + t * 1.3).sin() + ((x + y) * 0.09 + t * 0.7).sin() + (d * 0.25 - t * 2.0 * boil).sin();
                let v = v / 4.0;
                let lit = rows - r <= top;
                let colour = if lit {
                    // the spectrum: bright, whiter at its tip
                    let tip = rows - r == top;
                    if tip { Color::from_rgb(1.0, 1.0, 1.0) } else { self.col(c as f32 / cols as f32 + 0.5, 1.0, 1.0) }
                } else {
                    // posterised, like an old console's palette
                    let q = ((v * 0.5 + 0.5) * 6.0).floor() / 6.0;
                    self.col(q * 0.9, 0.18 + 0.32 * q + self.v.level * 0.3 + self.v.punch * 0.35, 1.0)
                };
                f.fill_rectangle(Point::new(x * cell, y * cell), Size::new(cell - 1.0, cell - 1.0), colour);
            }
        }
    }
}

/// The radial style's inner circle, for the album art to sit in.
pub fn radial_radius(min_side: f32) -> f32 {
    min_side * 0.16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_go_round_both_ways() {
        assert_eq!(Mode::Spectrum.step(1), Mode::Scope);
        assert_eq!(Mode::Spectrum.step(-1), Mode::Pixels);
        assert_eq!(Mode::Pixels.step(1), Mode::Spectrum);
        assert_eq!(Mode::from_index(Mode::Crystal.index() as u32), Mode::Crystal);
        assert_eq!(Mode::from_index(99), Mode::ALL[99 % 7]);
    }

    #[test]
    fn beats_are_jumps_in_the_bass() {
        let mut b = Beat::default();
        let dt = 1.0 / 60.0;
        // a steady hum settles without beating
        let steady = (0..120).filter(|_| b.hit(0.3, dt)).count();
        assert!(steady <= 1, "{steady}");
        // a kick lands
        assert!(b.hit(0.9, dt));
        // not again straight away
        assert!(!b.hit(0.95, dt));
        // kicks four to the bar at 120 bpm: each one found
        let mut hits = 0;
        for i in 0..240 {
            let bass = if (i + 15) % 30 < 3 { 0.9 } else { 0.2 };
            if b.hit(bass, dt) {
                hits += 1;
            }
        }
        assert_eq!(hits, 8);
    }

    #[test]
    fn the_crystal_has_thirty_edges() {
        let (v, e) = icosahedron();
        assert_eq!((v.len(), e.len()), (12, 30));
    }

    #[test]
    fn colours_round_trip_their_hue() {
        for h in [0.0, 0.2, 0.5, 0.8] {
            assert!((hue_of(hsv(h, 0.8, 0.9, 1.0)) - h).abs() < 0.01, "{h}");
        }
    }

    #[test]
    fn turning_keeps_distance_and_nearer_is_bigger() {
        let p = rotate([1.0, 2.0, 3.0], [0.4, 1.1, -0.7]);
        assert!(((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 14f32.sqrt()).abs() < 1e-4);
        let (_, near) = project([0.0, 0.0, -1.0], 0.0, 0.0, 1.0, 5.0).unwrap();
        let (_, far) = project([0.0, 0.0, 1.0], 0.0, 0.0, 1.0, 5.0).unwrap();
        assert!(near > far);
        assert!(project([0.0, 0.0, -6.0], 0.0, 0.0, 1.0, 5.0).is_none());
    }
}
