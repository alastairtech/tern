//! The fullscreen visualizer, opened from the Now playing card: what's playing (the default
//! output's monitor, through tern_common::spectrum) drawn in one of several styles, from flat
//! bars to 3D wireframes and chunky pixels, in colours spun round the accent. Space or a click
//! moves to the next style, T shows what's playing, Esc closes.

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Frame, Geometry, LineCap, Path, Stroke, gradient};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, mouse};
use tern_common::spectrum::{BARS, Bars, Capture};

use crate::Message;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Spectrum,
    Scope,
    Radial,
    Warp,
    Tunnel,
    Crystal,
    Polygon,
    Prism,
    Swarm,
    Terrain,
    Pixels,
}

impl Mode {
    pub const ALL: [Mode; 11] = [
        Mode::Spectrum,
        Mode::Scope,
        Mode::Radial,
        Mode::Warp,
        Mode::Tunnel,
        Mode::Crystal,
        Mode::Polygon,
        Mode::Prism,
        Mode::Swarm,
        Mode::Terrain,
        Mode::Pixels,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Spectrum => "Spectrum",
            Mode::Scope => "Scope",
            Mode::Radial => "Radial",
            Mode::Warp => "Warp",
            Mode::Tunnel => "Tunnel",
            Mode::Crystal => "Crystal",
            Mode::Polygon => "Polygon",
            Mode::Prism => "Prism",
            Mode::Swarm => "Swarm",
            Mode::Terrain => "Terrain",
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
const SHARDS: usize = 70;
/// Prism's shards start this far off and fly in.
const SHARD_FAR: f32 = 16.0;
const DARTS: usize = 380;
/// Terrain: rows of the landscape kept, how far apart, and how wide (each side of the middle).
const LAND_ROWS: usize = 36;
const LAND_GAP: f32 = 0.5;
const LAND_COLS: usize = 28;
/// Auto: how long each style shows, and how long the crossfade to the next takes.
const CYCLE_SECS: u64 = 60;
const FADE_SECS: f32 = 3.0;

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
    /// Prism: the shards flying in, and the view's roll.
    shards: Vec<Shard>,
    roll: f32,
    /// Swarm: each dart's start angle, distance out, height and pace; and how far it has swirled.
    darts: Vec<[f32; 4]>,
    swirl: f32,
    /// Terrain: the spectrum's recent past, one row per stretch flown (newest last), and where
    /// the last row went in.
    land: VecDeque<Vec<f32>>,
    land_at: f32,
    /// Auto: moving on to the next style every minute; when it next does; and the style being
    /// faded from, since when.
    pub cycle: bool,
    /// Random (R): the next style is any other one, not the one after.
    pub random: bool,
    next_at: Instant,
    pub fading: Option<(Mode, Instant)>,
    /// The low end and everything, smoothed, 0 to 1.
    bass: f32,
    level: f32,
    /// Auto gain: the loudest band lately, so quiet music fills the screen too.
    norm: f32,
    /// The same for the waveform.
    wave_norm: f32,
    beat: Beat,
    /// A beat's kick, 1 when it lands and dying away fast: pushes in and kicks each style.
    pub punch: f32,
    /// Round the colour wheel: drifting all the way round, and jumping on beats (eased).
    hue: f32,
    hue_to: f32,
    last: Option<Instant>,
    /// When the style last changed (its name shows for a moment).
    pub changed: Instant,
    pub opened: Instant,
}

impl Visualizer {
    pub fn new(mode: Mode, cycle: bool) -> Visualizer {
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
            shards: Vec::with_capacity(SHARDS),
            roll: 0.0,
            darts: Vec::with_capacity(DARTS),
            swirl: 0.0,
            land: VecDeque::new(),
            land_at: 0.0,
            cycle: false,
            random: false,
            next_at: Instant::now(),
            fading: None,
            bass: 0.0,
            level: 0.0,
            norm: 0.3,
            wave_norm: 0.2,
            beat: Beat::default(),
            punch: 0.0,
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
        for _ in 0..SHARDS {
            let s = v.shard(true);
            v.shards.push(s);
        }
        for _ in 0..DARTS {
            let (a, r) = (v.rand() * TAU, 0.5 + v.rand().sqrt() * 3.2);
            let y = (v.rand() - 0.5) * 2.0 * (0.25 + r * 0.2);
            v.darts.push([a, r, y, 0.6 + 1.2 / r]);
        }
        v.set_cycle(cycle);
        v.capture.start("@DEFAULT_MONITOR@", "Tern visualizer");
        v
    }

    /// Straight to a style (by hand: no fade, and the minute starts again).
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.changed = Instant::now();
        self.fading = None;
        self.next_at = Instant::now() + Duration::from_secs(CYCLE_SECS);
    }

    /// The style to go to next: the one after, or (random) any other.
    pub fn next(&mut self) -> Mode {
        if !self.random {
            return self.mode.step(1);
        }
        let n = Mode::ALL.len();
        let skip = 1 + (self.rand() * (n - 1) as f32) as usize % (n - 1);
        Mode::ALL[(self.mode.index() + skip) % n]
    }

    /// Auto on or off.
    pub fn set_cycle(&mut self, on: bool) {
        self.cycle = on;
        self.next_at = Instant::now() + Duration::from_secs(CYCLE_SECS);
    }

    /// How far through the crossfade from the last style, 0 to 1 (None when not fading).
    pub fn fade(&self) -> Option<(Mode, f32)> {
        self.fading.map(|(m, at)| (m, (at.elapsed().as_secs_f32() / FADE_SECS).min(1.0)))
    }

    /// A new shard, somewhere ahead (anywhere in the distance at first).
    fn shard(&mut self, anywhere: bool) -> Shard {
        let z = if anywhere { 1.0 + self.rand() * (SHARD_FAR - 1.0) } else { SHARD_FAR };
        let pos = [0.15 + self.rand() * 4.5, 0.15 + self.rand() * 3.0, z];
        let turn = [self.rand() * TAU, self.rand() * TAU, self.rand() * TAU];
        let tv = [self.rand() * 2.0 - 1.0, self.rand() * 2.0 - 1.0, self.rand() * 2.0 - 1.0];
        let size = 0.25 + self.rand() * 0.45;
        let (hue, cube) = (self.rand(), self.rand() < 0.4);
        Shard { pos, turn, tv, size, hue, cube }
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

        // onto the new default output, when casting starts or stops (cheap when it hasn't)
        self.capture.start("@DEFAULT_MONITOR@", "Tern visualizer");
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

        // a beat: a kick, and the colours leap round the wheel
        self.punch *= (-dt * 6.0).exp();
        if self.beat.hit(bass_now, dt) {
            self.punch = 1.0;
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

        let flown = dt * (0.6 + self.level * 4.0 + self.bass * 4.0 + self.punch * 10.0);
        self.travel += flown;
        self.turn += dt * (0.12 + self.bass * 1.6 + self.punch * 5.0);

        // prism: shards fly in, turning harder with the music
        let twist = 1.0 + self.bass * 3.0 + self.punch * 8.0;
        for i in 0..self.shards.len() {
            let s = &mut self.shards[i];
            s.pos[2] -= flown * 2.2;
            for k in 0..3 {
                s.turn[k] += s.tv[k] * dt * twist;
            }
            if s.pos[2] < 0.4 {
                self.shards[i] = self.shard(false);
            }
        }
        self.roll += dt * (0.08 + self.bass * 0.5 + self.punch * 1.5);
        self.swirl += dt * (0.35 + self.level * 1.8 + self.bass * 2.0 + self.punch * 5.0);

        // terrain: a new row of the spectrum each stretch flown
        while self.travel - self.land_at > LAND_GAP {
            self.land_at += LAND_GAP;
            self.land.push_back(self.bars.level.clone());
            while self.land.len() > LAND_ROWS {
                self.land.pop_front();
            }
        }

        // auto: on to the next style, fading
        if self.fading.is_some_and(|(_, at)| at.elapsed().as_secs_f32() >= FADE_SECS) {
            self.fading = None;
        }
        if self.cycle && now >= self.next_at {
            self.fading = Some((self.mode, now));
            self.mode = self.next();
            self.changed = now;
            self.next_at = now + Duration::from_secs(CYCLE_SECS);
        }
    }

    /// What to draw, in colours spun round `accent`.
    pub fn scene(&self, accent: Color) -> Scene<'_> {
        Scene { v: self, hue: hue_of(accent), a: 1.0 }
    }
}

/// One of Prism's shards: a rainbow triangle or a wire cube, where it is (in the top right
/// quarter: the rest is its mirror images), turned how and how fast, how big, its hue.
#[derive(Debug, Clone, Copy)]
struct Shard {
    pos: [f32; 3],
    turn: [f32; 3],
    tv: [f32; 3],
    size: f32,
    hue: f32,
    cube: bool,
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

/// One of the Polygon style's solids: its faces, where it is, how big, turned how, its hue.
type Thing<'a> = (&'a [[[f32; 3]; 3]], [f32; 3], f32, [f32; 3], f32);

/// A convex solid round the middle as triangles, each wound to face outward.
fn solid(verts: &[[f32; 3]], tris: impl IntoIterator<Item = [usize; 3]>) -> Vec<[[f32; 3]; 3]> {
    tris.into_iter()
        .map(|[a, b, c]| {
            let (a, b, c) = (verts[a], verts[b], verts[c]);
            let n = cross(sub(b, a), sub(c, a));
            let mid = [a[0] + b[0] + c[0], a[1] + b[1] + c[1], a[2] + b[2] + c[2]];
            if dot(n, mid) < 0.0 { [a, c, b] } else { [a, b, c] }
        })
        .collect()
}

/// The octahedron: eight faces, one per corner of the cube round it.
fn octahedron() -> Vec<[[f32; 3]; 3]> {
    let v = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    solid(&v, (0..8).map(|i| [i & 1, 2 + (i >> 1 & 1), 4 + (i >> 2 & 1)]))
}

/// The icosahedron's twenty faces (every three corners all an edge apart).
fn ico_faces() -> Vec<[[f32; 3]; 3]> {
    let (v, e) = icosahedron();
    let near = |i: usize, j: usize| e.contains(&(i.min(j), i.max(j)));
    let mut tris = Vec::new();
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            for k in j + 1..v.len() {
                if near(i, j) && near(j, k) && near(i, k) {
                    tris.push([i, j, k]);
                }
            }
        }
    }
    solid(&v, tris)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[derive(Clone, Copy)]
pub struct Scene<'a> {
    v: &'a Visualizer,
    hue: f32,
    /// How much of this scene shows (it fades while the styles crossfade).
    a: f32,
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
        // the beat: push in
        let zoom = 1.0 + v.punch * 0.07;
        f.translate(iced::Vector::new(w / 2.0, h / 2.0));
        f.scale(zoom);
        f.translate(iced::Vector::new(-w / 2.0, -h / 2.0));
        // mid crossfade: the old style fading out under the new one fading in
        match v.fade() {
            Some((old, x)) => {
                Scene { a: 1.0 - x, ..*self }.paint(&mut f, old, w, h);
                Scene { a: x, ..*self }.paint(&mut f, v.mode, w, h);
            }
            None => self.paint(&mut f, v.mode, w, h),
        }

        vec![f.into_geometry()]
    }
}

impl Scene<'_> {
    fn paint(&self, f: &mut Frame, mode: Mode, w: f32, h: f32) {
        match mode {
            Mode::Spectrum => self.spectrum(f, w, h),
            Mode::Scope => self.scope(f, w, h),
            Mode::Radial => self.radial(f, w, h),
            Mode::Warp => self.warp(f, w, h),
            Mode::Tunnel => self.tunnel(f, w, h),
            Mode::Crystal => self.crystal(f, w, h),
            Mode::Polygon => self.polygon(f, w, h),
            Mode::Prism => self.prism(f, w, h),
            Mode::Swarm => self.swarm(f, w, h),
            Mode::Terrain => self.terrain(f, w, h),
            Mode::Pixels => self.pixels(f, w, h),
        }
    }

    /// A colour as much as this scene shows.
    fn fa(&self, c: Color) -> Color {
        Color { a: c.a * self.a, ..c }
    }

    /// The palette: round from the accent by `t` (0 to 1 covers a third of the wheel), drifting.
    fn col(&self, t: f32, v: f32, a: f32) -> Color {
        let spread = 0.3 + self.v.level * 0.5;
        hsv(self.hue + self.v.hue + t * spread, 0.7 + 0.3 * self.v.punch, v, a * self.a)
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
                f.fill_rectangle(Point::new(x, mid - cap * room - 8.0), Size::new(bw, 3.0), self.fa(Color::from_rgba(1.0, 1.0, 1.0, 0.9)));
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
                f.stroke(&path, Stroke::default().with_color(Color { a: 0.18 * self.a, ..c }).with_width(10.0));
                f.stroke(&path, Stroke::default().with_color(self.fa(Color::from_rgba(1.0, 1.0, 1.0, 0.95))).with_width(2.0));
            } else {
                f.stroke(&path, Stroke::default().with_color(Color { a: a * 0.6 * self.a, ..c }).with_width(2.0));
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
                        Self::line(f, p, q, Color { a: 0.18 * self.a, ..c }, 8.0 * (kp + kq) / 2.0);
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
                            Self::line(f, p, q, self.fa(Color::from_rgba(1.0, 1.0, 1.0, 0.75)), 1.5);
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

    /// Low-poly, like an old console's 3D: flat-shaded gems orbiting a turning centrepiece over
    /// a scrolling chequered floor, everything snapped to a 320x240 grid so the corners jitter,
    /// with banded light and fog and faint scanlines.
    fn polygon(&self, f: &mut Frame, w: f32, h: f32) {
        let v = self.v;
        let px = (w / 320.0).max(h / 240.0).round().max(2.0);
        let snap = |p: Point| Point::new((p.x / px).round() * px, (p.y / px).round() * px);
        let (cx, cy, fov) = (w / 2.0, h / 2.0, h * 1.1);
        // the camera: above and behind, tipped down
        let (ps, pc) = 0.22f32.sin_cos();
        let view = |p: [f32; 3]| {
            let (y, z) = (p[1] - 1.6, p[2] + 7.0);
            [p[0], y * pc + z * ps, -y * ps + z * pc]
        };
        let screen = |q: [f32; 3]| snap(Point::new(cx + q[0] / q[2] * fov, cy - q[1] / q[2] * fov));
        let band = |b: usize| v.bars.level.get(b.min(BARS - 1)).copied().unwrap_or(0.0);
        // light and fog in hard steps
        let steps = |x: f32, n: f32| (x.clamp(0.0, 1.0) * n).round() / n;
        let fog = |z: f32| steps(1.0 - (z - 3.0) / 17.0, 4.0);
        let poly = |f: &mut Frame, pts: &[Point], c: Color| {
            f.fill(
                &Path::new(|p| {
                    p.move_to(pts[0]);
                    for q in &pts[1..] {
                        p.line_to(*q);
                    }
                    p.close();
                }),
                c,
            );
        };

        // the floor, far tiles first, rolling toward us
        let floor = -1.5;
        let (whole, off) = (v.travel.floor() as i64, v.travel.fract());
        for j in (0..18).rev() {
            for i in -10..10 {
                let z0 = j as f32 - 3.0 - off;
                let corners = [[i as f32, floor, z0 + 1.0], [i as f32 + 1.0, floor, z0 + 1.0], [i as f32 + 1.0, floor, z0], [i as f32, floor, z0]].map(view);
                if corners.iter().any(|q| q[2] < 0.6) {
                    continue;
                }
                let lit = (i as i64 + j as i64 + whole).rem_euclid(2) == 0;
                let l = band(((i + 10) as usize) * BARS / 20);
                let depth = fog(corners[0][2]);
                let c = if lit { self.col(0.55, (0.25 + l * 0.75) * depth, 1.0) } else { self.col(0.15, 0.08 + 0.1 * depth, 1.0) };
                poly(f, &corners.map(screen), c);
            }
        }

        // the solids: where each one is, how big, turned how, and its colour
        let gem = octahedron();
        let core = ico_faces();
        // (faces, where, size, turn, hue)
        let mut things: Vec<Thing> = Vec::new();
        let ring = 8;
        for k in 0..ring {
            let l = (0..4).map(|d| band(k * BARS / ring + d)).sum::<f32>() / 4.0;
            let a = v.turn * 1.5 + k as f32 / ring as f32 * TAU;
            let at = [a.cos() * 3.0, -0.4 + (v.t * 2.0 + k as f32).sin() * 0.2 + l * 0.9, a.sin() * 3.0];
            let turn = [v.t * 1.3 + k as f32, v.t * 0.9 + k as f32 * 0.7, 0.0];
            things.push((&gem, at, 0.35 + l * 0.55 + v.punch * 0.12, turn, k as f32 / ring as f32));
        }
        things.push((&core, [0.0, 0.1 + v.bass * 0.3, 0.0], 0.8 + v.bass * 0.35 + v.punch * 0.15, v.spin, 0.5));

        // blob shadows on the floor, smaller the higher up
        for (_, at, size, _, _) in &things {
            let r = size * (1.1 - (at[1] - floor) * 0.15).max(0.3);
            let pts: Vec<[f32; 3]> = (0..8).map(|i| {
                let a = i as f32 / 8.0 * TAU;
                view([at[0] + a.cos() * r, floor, at[2] + a.sin() * r])
            }).collect();
            if pts.iter().all(|q| q[2] > 0.6) {
                poly(f, &pts.into_iter().map(screen).collect::<Vec<_>>(), self.fa(Color::from_rgba(0.0, 0.0, 0.0, 0.4)));
            }
        }

        // every face facing us, far ones first
        let light = {
            let l = [0.5, 0.8, -0.45];
            let n = dot(l, l).sqrt();
            [l[0] / n, l[1] / n, l[2] / n]
        };
        let mut faces: Vec<(f32, [Point; 3], Color)> = Vec::new();
        for (tris, at, size, turn, hue) in &things {
            for tri in tris.iter() {
                let world = tri.map(|p| {
                    let r = rotate([p[0] * size, p[1] * size, p[2] * size], *turn);
                    [r[0] + at[0], r[1] + at[1], r[2] + at[2]]
                });
                let q = world.map(view);
                if q.iter().any(|q| q[2] < 0.6) {
                    continue;
                }
                let n = cross(sub(q[1], q[0]), sub(q[2], q[0]));
                if dot(n, q[0]) >= 0.0 {
                    continue;
                }
                let nw = cross(sub(world[1], world[0]), sub(world[2], world[0]));
                let shade = 0.2 + 0.8 * steps(dot(nw, light) / dot(nw, nw).sqrt(), 4.0).max(0.0);
                let z = (q[0][2] + q[1][2] + q[2][2]) / 3.0;
                faces.push((z, q.map(screen), self.col(*hue, shade * (0.5 + 0.5 * fog(z)), 1.0)));
            }
        }
        faces.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, pts, c) in &faces {
            poly(f, pts, *c);
        }

        // scanlines, one every other virtual row
        let mut y = 0.0;
        while y < h {
            f.fill_rectangle(Point::new(0.0, y + px), Size::new(w, px * 0.5), self.fa(Color::from_rgba(0.0, 0.0, 0.0, 0.18)));
            y += px * 2.0;
        }
    }

    /// A kaleidoscope: rainbow shards and wire cubes flying in down a square tunnel, drawn in
    /// one quarter and mirrored into the other three, the whole view slowly rolling.
    fn prism(&self, f: &mut Frame, w: f32, h: f32) {
        let v = self.v;
        let fov = w.max(h) * 0.5;
        let band = |i: usize| v.bars.level.get(i % BARS).copied().unwrap_or(0.0);
        // a quarter's worth of things, far first, as (depth, draw)
        let quarter = |f: &mut Frame| {
            // the tunnel: square rings coming at us
            let off = v.travel * 2.2 % 1.6;
            for k in (0..12).rev() {
                let z = k as f32 * 1.6 + 0.6 - off;
                if z < 0.4 {
                    continue;
                }
                let r = 5.0 / z * fov * 0.25;
                let near = (1.0 - z / 19.0).clamp(0.0, 1.0);
                let l = band(k * 4);
                let c = self.col(0.1 + k as f32 * 0.03, 0.6 + l * 0.4, near * (0.35 + l * 0.5));
                f.stroke(
                    &Path::new(|p| {
                        p.move_to(Point::new(0.0, r));
                        p.line_to(Point::new(r, r));
                        p.line_to(Point::new(r, 0.0));
                    }),
                    Stroke::default().with_color(c).with_width(0.5 + near * 2.5),
                );
            }
            Self::line(f, Point::ORIGIN, Point::new(fov * 2.0, fov * 2.0), self.col(0.2, 1.0, 0.25), 1.0);
            let mut order: Vec<&Shard> = v.shards.iter().collect();
            order.sort_by(|a, b| b.pos[2].total_cmp(&a.pos[2]));
            for (i, s) in order.into_iter().enumerate() {
                let z = s.pos[2];
                let near = (1.0 - z / SHARD_FAR).clamp(0.0, 1.0);
                let size = s.size * (1.0 + band(i) * 1.3 + v.punch * 0.4);
                let at = |p: [f32; 3]| {
                    let q = rotate([p[0] * size, p[1] * size, p[2] * size], s.turn);
                    let z = (s.pos[2] + q[2]).max(0.2);
                    Point::new((s.pos[0] + q[0]) / z * fov, (s.pos[1] + q[1]) / z * fov)
                };
                if s.cube {
                    let c = self.fa(Color { a: near * 0.9, ..Color::WHITE });
                    for a in 0..8u8 {
                        for bit in [1u8, 2, 4] {
                            let b = a | bit;
                            if b != a {
                                let corner = |n: u8| [if n & 1 == 0 { -0.5 } else { 0.5 }, if n & 2 == 0 { -0.5 } else { 0.5 }, if n & 4 == 0 { -0.5 } else { 0.5 }];
                                Self::line(f, at(corner(a)), at(corner(b)), c, 0.6 + near * 1.6);
                            }
                        }
                    }
                } else {
                    let (p, q, r) = (at([0.0, -0.7, 0.0]), at([0.65, 0.4, 0.0]), at([-0.65, 0.4, 0.0]));
                    let mid = Point::new((q.x + r.x) / 2.0, (q.y + r.y) / 2.0);
                    let tint = s.hue + v.t * 0.05;
                    let shade = gradient::Linear::new(p, mid)
                        .add_stop(0.0, hsv(self.hue + v.hue + tint, 0.9, 1.0, near * self.a))
                        .add_stop(0.5, hsv(self.hue + v.hue + tint + 0.25, 0.9, 1.0, near * self.a))
                        .add_stop(1.0, hsv(self.hue + v.hue + tint + 0.5, 0.9, 0.9, near * self.a));
                    f.fill(
                        &Path::new(|b| {
                            b.move_to(p);
                            b.line_to(q);
                            b.line_to(r);
                            b.close();
                        }),
                        shade,
                    );
                }
            }
        };
        for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            f.with_save(|f| {
                f.translate(iced::Vector::new(w / 2.0, h / 2.0));
                f.rotate(v.roll);
                f.scale_nonuniform(iced::Vector::new(sx, sy));
                quarter(f);
            });
        }
    }

    /// Darts whirling round a glowing core in a tilted 3D vortex, the inner ones fastest.
    fn swarm(&self, f: &mut Frame, w: f32, h: f32) {
        let v = self.v;
        let (cx, cy) = (w / 2.0, h / 2.0);
        let scale = w.min(h) * 0.5;
        let tilt = [0.55 + (v.t * 0.13).sin() * 0.2, v.t * 0.05, (v.t * 0.09).sin() * 0.15];
        let spread = 1.0 + v.bass * 0.5 + v.punch * 0.35;
        let place = |d: &[f32; 4], ahead: f32| {
            let a = d[0] + v.swirl * d[3] + ahead;
            let r = d[1] * spread;
            rotate([a.cos() * r, d[2] + (a * 3.0 + d[0]).sin() * 0.15, a.sin() * r], tilt)
        };
        // the core
        for (k, r) in [(0.0, 0.5), (0.3, 0.32), (0.6, 0.18)] {
            let r = scale * r * (0.35 + v.bass * 0.5 + v.punch * 0.3);
            f.fill(&Path::circle(Point::new(cx, cy), r), self.col(k, 1.0, 0.12 + k * 0.4));
        }
        let mut order: Vec<(f32, usize)> = v.darts.iter().enumerate().map(|(i, d)| (place(d, 0.0)[2], i)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, i) in order {
            let d = &v.darts[i];
            let (Some((tail, near)), Some((tip, _))) = (project(place(d, 0.0), cx, cy, scale, 6.0), project(place(d, 0.06 + v.punch * 0.05), cx, cy, scale, 6.0)) else {
                continue;
            };
            let (dx, dy) = (tip.x - tail.x, tip.y - tail.y);
            let len = (dx * dx + dy * dy).sqrt().max(0.01);
            let side = 2.0 + near * 3.0;
            let (nx, ny) = (-dy / len * side, dx / len * side);
            let l = v.bars.level.get(i % BARS).copied().unwrap_or(0.0);
            let c = self.col(d[1] / 3.7 + l * 0.3, 0.5 + 0.5 * near.min(1.2) / 1.2 + l * 0.3, 0.55 + 0.45 * l);
            f.fill(
                &Path::new(|p| {
                    p.move_to(tip);
                    p.line_to(Point::new(tail.x + nx, tail.y + ny));
                    p.line_to(Point::new(tail.x - nx, tail.y - ny));
                    p.close();
                }),
                c,
            );
        }
    }

    /// Flying low over a wireframe landscape made of the spectrum's recent past, mirrored
    /// about the bass in the middle.
    fn terrain(&self, f: &mut Frame, w: f32, h: f32) {
        let v = self.v;
        let (cx, cy, fov) = (w / 2.0, h * 0.38, h * 0.9);
        let (ps, pc) = 0.18f32.sin_cos();
        let view = |p: [f32; 3]| {
            let (y, z) = (p[1] - 1.1, p[2] + 1.0);
            [p[0], y * pc + z * ps, -y * ps + z * pc]
        };
        let screen = |q: [f32; 3]| (q[2] > 0.3).then(|| Point::new(cx + q[0] / q[2] * fov, cy - q[1] / q[2] * fov));
        let n = v.land.len();
        let since = v.travel - v.land_at;
        // each row's points, far rows first
        let rows: Vec<(f32, Vec<Option<Point>>)> = v
            .land
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let age = (n - 1 - i) as f32;
                let z = (LAND_ROWS as f32 - age) * LAND_GAP - since - 1.0;
                let pts = (0..LAND_COLS * 2)
                    .map(|c| {
                        let from_mid = (c as f32 - LAND_COLS as f32 + 0.5).abs();
                        let b = (from_mid as usize * BARS / LAND_COLS).min(BARS - 1);
                        let l = row.get(b).copied().unwrap_or(0.0);
                        let x = (c as f32 - LAND_COLS as f32 + 0.5) * 0.32;
                        screen(view([x, l * 1.8, z]))
                    })
                    .collect();
                (z, pts)
            })
            .collect();
        let deep = LAND_ROWS as f32 * LAND_GAP;
        for (i, (z, pts)) in rows.iter().enumerate() {
            let near = (1.0 - z / deep).clamp(0.0, 1.0);
            let c = self.col(near * 0.6, 0.4 + near * 0.6, near.powf(0.8));
            for pair in pts.windows(2) {
                if let [Some(a), Some(b)] = pair {
                    Self::line(f, *a, *b, c, 0.5 + near * 1.8);
                }
            }
            // the lines along the ground to the next row nearer
            if let Some((_, next)) = rows.get(i + 1) {
                let c = Color { a: c.a * 0.45, ..c };
                for (a, b) in pts.iter().zip(next) {
                    if let (Some(a), Some(b)) = (a, b) {
                        Self::line(f, *a, *b, c, 0.5 + near);
                    }
                }
            }
        }
        // a glow along the horizon
        let glow = gradient::Linear::new(Point::new(0.0, cy - h * 0.25), Point::new(0.0, cy + 2.0))
            .add_stop(0.0, self.col(0.4, 1.0, 0.0))
            .add_stop(1.0, self.col(0.4, 1.0, 0.25 + v.bass * 0.3));
        f.fill(&Path::rectangle(Point::new(0.0, cy - h * 0.25), Size::new(w, h * 0.25)), glow);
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
                    if tip { self.fa(Color::from_rgb(1.0, 1.0, 1.0)) } else { self.col(c as f32 / cols as f32 + 0.5, 1.0, 1.0) }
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
        assert_eq!(Mode::from_index(99), Mode::ALL[99 % Mode::ALL.len()]);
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
    fn auto_moves_on_and_fades() {
        let mut v = Visualizer::new(Mode::Swarm, true);
        v.capture.end();
        v.next_at = Instant::now();
        v.step();
        assert_eq!(v.mode, Mode::Terrain);
        let (from, x) = v.fade().unwrap();
        assert_eq!(from, Mode::Swarm);
        assert!(x < 0.1);
        // by hand: straight there
        v.set_mode(Mode::Prism);
        assert!(v.fade().is_none());
    }

    #[test]
    fn random_never_stays_put() {
        let mut v = Visualizer::new(Mode::Spectrum, false);
        v.capture.end();
        v.random = true;
        let mut seen = std::collections::HashSet::new();
        for _ in 0..300 {
            let m = v.next();
            assert_ne!(m, v.mode);
            v.set_mode(m);
            seen.insert(m);
        }
        assert_eq!(seen.len(), Mode::ALL.len());
    }

    #[test]
    fn solids_face_outward() {
        for (tris, n) in [(octahedron(), 8), (ico_faces(), 20)] {
            assert_eq!(tris.len(), n);
            for [a, b, c] in tris {
                let mid = [a[0] + b[0] + c[0], a[1] + b[1] + c[1], a[2] + b[2] + c[2]];
                assert!(dot(cross(sub(b, a), sub(c, a)), mid) > 0.0);
            }
        }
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
