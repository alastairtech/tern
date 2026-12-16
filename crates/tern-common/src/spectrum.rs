//! A spectrum of what's playing, for drawing: an output's monitor read with `parec` on a
//! thread and cut into bands on a log scale by an FFT, and bars that leap up and fall back with
//! caps that linger at the peaks. The Sound page draws it big; UniBar's Now playing card can
//! draw it soft behind itself.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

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
const STALE: std::time::Duration = std::time::Duration::from_millis(150);

/// Reads an output's monitor (what its speakers get) on a thread, while something wants it.
#[derive(Default)]
pub struct Capture {
    device: String,
    bands: Arc<Mutex<(Vec<f32>, Option<Instant>)>>,
    /// The last stretch of the sound itself, for an oscilloscope.
    wave: Arc<Mutex<Vec<f32>>>,
    stop: Option<Arc<AtomicBool>>,
}

/// Samples kept for the waveform (about 43 ms).
pub const WAVE: usize = 1024;

impl Capture {
    /// Listen to `device` (a monitor source, like `<sink>.monitor` or `@DEFAULT_MONITOR@`),
    /// as a stream called `name`. Once: again only when the device changes.
    pub fn start(&mut self, device: &str, name: &str) {
        if self.stop.is_some() && self.device == device {
            return;
        }
        self.end();
        self.device = device.to_string();
        let child = Command::new("parec")
            .args(["--raw", "--format=s16le", "--channels=1", &format!("--rate={}", RATE as u32), "--latency-msec=20"])
            .arg(format!("--device={device}"))
            .arg(format!("--client-name={name}"))
            .arg(format!("--stream-name={name}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let (bands, wave, quit) = (self.bands.clone(), self.wave.clone(), stop.clone());
        std::thread::spawn(move || {
            let Some(mut out) = child.stdout.take() else { return };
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
                    let b = analyse(&ring);
                    if let Ok(mut out) = bands.lock() {
                        *out = (b, Some(Instant::now()));
                    }
                    if let Ok(mut w) = wave.lock() {
                        *w = ring[N - WAVE..].to_vec();
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        self.stop = Some(stop);
    }

    pub fn end(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        if let Ok(mut b) = self.bands.lock() {
            *b = (Vec::new(), None);
        }
    }

    pub fn running(&self) -> bool {
        self.stop.is_some()
    }

    /// The latest stretch of sound, -1 to 1; empty before the first and once the sound stops.
    pub fn wave(&self) -> Vec<f32> {
        let fresh = self.bands.lock().is_ok_and(|b| b.1.is_some_and(|t| t.elapsed() < STALE));
        if fresh { self.wave.lock().map(|w| w.clone()).unwrap_or_default() } else { Vec::new() }
    }

    /// The latest bands, 0 to 1 each; empty before the first and once the sound stops.
    pub fn bands(&self) -> Vec<f32> {
        match self.bands.lock() {
            Ok(b) if b.1.is_some_and(|t| t.elapsed() < STALE) => b.0.clone(),
            _ => Vec::new(),
        }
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
