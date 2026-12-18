//! A spectrum of what's playing, for drawing: an output's monitor read with `parec` on a
//! thread and cut into bands on a log scale by an FFT (shown late while casting, to match), and
//! bars that leap up and fall back with caps that linger at the peaks. The Sound page draws it
//! big; UniBar's Now playing card can draw it soft behind itself.

use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How many bars.
pub const BARS: usize = 56;
/// Samples a second read, and per FFT (about 85 ms, a new one every 21 ms).
const RATE: f32 = 24000.0;
const N: usize = 2048;
const HOP: usize = 512;
/// The bars' range, in Hz.
pub const LOW: f32 = 35.0;
pub const HIGH: f32 = 11000.0;
/// Bands older than this are of sound that stopped: the monitor sends nothing while silent.
const STALE: Duration = Duration::from_millis(150);
/// The longest delay kept for.
const KEEP: Duration = Duration::from_secs(10);

/// How far behind to show the sound, in ms: while casting, the device plays it seconds after
/// the computer sends it (tern-shell measures how long and sets this).
static DELAY_MS: AtomicU32 = AtomicU32::new(0);
/// Counts changes of the default output, so captures of `@DEFAULT_MONITOR@` follow it.
static DEFAULT_GEN: AtomicU32 = AtomicU32::new(0);

pub fn set_delay(d: Duration) {
    DELAY_MS.store(d.as_millis().min(KEEP.as_millis()) as u32, Ordering::Relaxed);
}

pub fn delay() -> Duration {
    Duration::from_millis(DELAY_MS.load(Ordering::Relaxed) as u64)
}

/// The default output changed (in this process): captures start again on the new one.
pub fn default_changed() {
    DEFAULT_GEN.fetch_add(1, Ordering::Relaxed);
}

/// One analysis: when, the bands, and the stretch of sound it was of.
struct Frame {
    at: Instant,
    bands: Vec<f32>,
    wave: Vec<f32>,
}

/// Reads an output's monitor (what its speakers get) on a thread, while something wants it.
#[derive(Default)]
pub struct Capture {
    device: String,
    generation: u32,
    frames: Arc<Mutex<VecDeque<Frame>>>,
    child: Option<Arc<Mutex<Child>>>,
    stop: Option<Arc<AtomicBool>>,
}

/// Samples kept for the waveform (about 43 ms).
pub const WAVE: usize = 1024;

impl Capture {
    /// Listen to `device` (a monitor source, like `<sink>.monitor` or `@DEFAULT_MONITOR@`),
    /// as a stream called `name`. Cheap to call again: it starts over only when the device
    /// (or for `@DEFAULT_MONITOR@`, the default output) changes.
    pub fn start(&mut self, device: &str, name: &str) {
        let generation = DEFAULT_GEN.load(Ordering::Relaxed);
        if self.stop.is_some() && self.device == device && (self.generation == generation || !device.starts_with('@')) {
            return;
        }
        self.end();
        self.device = device.to_string();
        self.generation = generation;
        let child = Command::new("parec")
            .args(["--raw", "--format=s16le", "--channels=1", &format!("--rate={}", RATE as u32), "--latency-msec=20"])
            .arg(format!("--device={device}"))
            .arg(format!("--client-name={name}"))
            .arg(format!("--stream-name={name}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        let Some(mut out) = child.stdout.take() else { return };
        let child = Arc::new(Mutex::new(child));
        let stop = Arc::new(AtomicBool::new(false));
        let (frames, quit, proc) = (self.frames.clone(), stop.clone(), child.clone());
        std::thread::spawn(move || {
            let mut ring = vec![0f32; N];
            let mut fresh = 0usize;
            let mut buf = [0u8; HOP * 2];
            let mut odd: Option<u8> = None;
            while !quit.load(Ordering::Relaxed) {
                let Ok(n) = out.read(&mut buf) else { break };
                if n == 0 {
                    break;
                }
                // samples, carrying a byte split between reads
                let mut bytes: Vec<u8> = odd.take().into_iter().collect();
                bytes.extend_from_slice(&buf[..n]);
                if bytes.len() % 2 == 1 {
                    odd = bytes.pop();
                }
                let samples: Vec<f32> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect();
                ring.drain(..samples.len().min(N));
                ring.extend(samples.iter().rev().take(N).rev());
                ring.resize(N, 0.0);
                fresh += samples.len();
                if fresh >= HOP {
                    fresh = 0;
                    let frame = Frame { at: Instant::now(), bands: analyse(&ring), wave: ring[N - WAVE..].to_vec() };
                    if let Ok(mut f) = frames.lock() {
                        // only as many as the delay needs
                        let keep = delay() + STALE * 2;
                        while f.front().is_some_and(|o| o.at.elapsed() > keep) {
                            f.pop_front();
                        }
                        f.push_back(frame);
                    }
                }
            }
            if let Ok(mut c) = proc.lock() {
                let _ = c.kill();
                let _ = c.wait();
            }
        });
        self.child = Some(child);
        self.stop = Some(stop);
    }

    pub fn end(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        // a silent monitor sends nothing, so the thread may be waiting: end parec under it
        if let Some(c) = self.child.take()
            && let Ok(mut c) = c.lock()
        {
            let _ = c.kill();
        }
        if let Ok(mut f) = self.frames.lock() {
            f.clear();
        }
    }

    pub fn running(&self) -> bool {
        self.stop.is_some()
    }

    /// What to show now: the newest analysis at least the delay old, unless it's of sound that
    /// had stopped by then.
    fn shown<T>(&self, pick: impl Fn(&Frame) -> T) -> Option<T> {
        let f = self.frames.lock().ok()?;
        let d = delay();
        let frame = f.iter().rev().find(|fr| fr.at.elapsed() >= d)?;
        (frame.at.elapsed() < d + STALE).then(|| pick(frame))
    }

    /// The latest stretch of sound, -1 to 1; empty before the first and once the sound stops.
    pub fn wave(&self) -> Vec<f32> {
        self.shown(|f| f.wave.clone()).unwrap_or_default()
    }

    /// The latest bands, 0 to 1 each; empty before the first and once the sound stops.
    pub fn bands(&self) -> Vec<f32> {
        self.shown(|f| f.bands.clone()).unwrap_or_default()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.end();
    }
}

/// In-place radix-2 FFT; `re` and `im` the same power-of-two length.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

/// A band's edge: `i` of `BARS` along the log scale.
fn edge(i: usize) -> f32 {
    LOW * (HIGH / LOW).powf(i as f32 / BARS as f32)
}

/// Where `f` Hz falls across the bars, from 0 to 1.
pub fn x_of(f: f32) -> f32 {
    ((f / LOW).ln() / (HIGH / LOW).ln()).clamp(0.0, 1.0)
}

/// `N` samples into `BARS` levels from 0 to 1: Hann-windowed, each band its loudest bin, in
/// dB with a tilt of 3 dB an octave (music has less up high; this shows it level).
pub fn analyse(samples: &[f32]) -> Vec<f32> {
    let n = samples.len();
    let mut re: Vec<f32> = samples.iter().enumerate().map(|(i, s)| s * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0f32; n];
    fft(&mut re, &mut im);
    // a full-scale sine reads 1 (the window halves it)
    let scale = 4.0 / n as f32;
    let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt() * scale;
    let bin = |f: f32| f * n as f32 / RATE;
    (0..BARS)
        .map(|i| {
            let (lo, hi) = (edge(i), edge(i + 1));
            let (a, b) = (bin(lo).floor() as usize, (bin(hi).ceil() as usize).max(bin(lo).floor() as usize + 1).min(n / 2));
            let peak = (a.max(1)..b.max(a.max(1) + 1)).map(mag).fold(0.0, f32::max);
            let mid = (lo * hi).sqrt();
            let db = 20.0 * (peak + 1e-9).log10() + 3.0 * (mid / 1000.0).log2();
            ((db + 62.0) / 58.0).clamp(0.0, 1.0)
        })
        .collect()
}

/// The bars as drawn: each leaps to a louder level and falls back slowly; its cap stays at the
/// peak a moment, then drops.
#[derive(Debug, Clone, Default)]
pub struct Bars {
    pub level: Vec<f32>,
    pub cap: Vec<f32>,
    hold: Vec<u8>,
}

impl Bars {
    /// One frame on, toward `target` (empty: fall to rest).
    pub fn step(&mut self, target: &[f32]) {
        self.step_by(target, 0.65, 0.03);
    }

    /// The same, rising `rise` of the way to a louder level each frame and falling `fall`.
    pub fn step_by(&mut self, target: &[f32], rise: f32, fall: f32) {
        self.level.resize(BARS, 0.0);
        self.cap.resize(BARS, 0.0);
        self.hold.resize(BARS, 0);
        for i in 0..BARS {
            let t = target.get(i).copied().unwrap_or(0.0);
            let l = &mut self.level[i];
            *l = if t > *l { *l + (t - *l) * rise } else { (*l - fall).max(t) };
            if *l >= self.cap[i] {
                self.cap[i] = *l;
                self.hold[i] = 14;
            } else if self.hold[i] > 0 {
                self.hold[i] -= 1;
            } else {
                self.cap[i] = (self.cap[i] - 0.012).max(*l);
            }
        }
    }

    pub fn moving(&self) -> bool {
        self.cap.iter().any(|c| *c > 0.001)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amp: f32) -> Vec<f32> {
        (0..N).map(|i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / RATE).sin()).collect()
    }

    #[test]
    fn a_tone_lights_its_own_bar() {
        let b = analyse(&sine(1000.0, 0.5));
        let loudest = (0..BARS).max_by(|&a, &c| b[a].total_cmp(&b[c])).unwrap();
        assert!(edge(loudest) <= 1000.0 && 1000.0 <= edge(loudest + 1) * 1.05, "bar {loudest}");
        // far away it's quiet
        assert!(b[2] < 0.2 && b[BARS - 2] < 0.2);
    }

    #[test]
    fn silence_is_still() {
        assert!(analyse(&vec![0.0; N]).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn bars_leap_up_and_fall_back() {
        let mut b = Bars::default();
        let mut t = vec![0.0; BARS];
        t[5] = 1.0;
        b.step(&t);
        assert!(b.level[5] > 0.6);
        for _ in 0..60 {
            b.step(&[]);
        }
        assert_eq!(b.level[5], 0.0);
        // the cap lingers after the bar falls, then follows
        assert!(b.cap[5] < 1.0);
        for _ in 0..200 {
            b.step(&[]);
        }
        assert!(!b.moving());
    }
}
