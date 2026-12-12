//! Keeping background work on as few efficient cores as it needs, so the rest (the performance
//! cores especially) can stay in their deepest sleep, and are free for the app you're using.
//!
//! Background work is system services (system.slice) and each logged-in person's background apps
//! (their background.slice). Through systemd: AllowedCPUs= on the slice, --runtime, so nothing is
//! saved and a restart forgets it. The apps you use (app.slice, session.slice) are left alone.
//!
//! How many: enough of the efficient CPUs that the background work fills about half of them, at
//! least one core's threads. More are given at once when it needs them (or its work starts to
//! wait), fewer only after a while. When it would need nearly all of them, or the level says work
//! may run anywhere, the limit is lifted.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::cpu::format_list;
use crate::sample::Sampler;

/// Wait between making the set smaller.
const SHRINK_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
enum Target {
    System,
    /// A person's background.slice: their name (for systemctl --user -M) and uid (for its cgroup).
    User(String, u32),
}

impl Target {
    fn cgroup(&self) -> PathBuf {
        match self {
            Target::System => PathBuf::from("/sys/fs/cgroup/system.slice"),
            Target::User(_, uid) => PathBuf::from(format!("/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/background.slice")),
        }
    }

    fn set(&self, cpus: &str) -> Result<(), String> {
        let prop = format!("AllowedCPUs={cpus}");
        let out = match self {
            Target::System => Command::new("systemctl").args(["set-property", "--runtime", "system.slice", &prop]).output(),
            Target::User(name, _) => Command::new("systemctl").args(["--user", "-M", &format!("{name}@"), "set-property", "--runtime", "background.slice", &prop]).output(),
        }
        .map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    }
}

/// The people logged in, from logind: (name, uid).
fn users() -> Vec<(String, u32)> {
    let Ok(out) = Command::new("loginctl").args(["list-users", "--no-legend"]).output() else { return vec![] };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let uid = it.next()?.parse().ok()?;
            Some((it.next()?.to_string(), uid))
        })
        .filter(|(_, uid)| *uid >= 1000)
        .collect()
}

pub struct Steer {
    efficient: Vec<u32>,
    /// The threads that make up one core, at the start of `efficient`: the least it's given.
    min: usize,
    /// How many of `efficient` background work has now (None: all CPUs).
    pub size: Option<usize>,
    /// The slices it has limited, to free them again.
    applied: Vec<Target>,
    /// When the set last changed (None: never).
    changed_at: Option<Instant>,
    /// Who's logged in, asked every 10 seconds.
    users: (Vec<(String, u32)>, Option<Instant>),
    pub error: Option<String>,
}

/// How many efficient CPUs background work using `used` CPUs' worth (with `pressure` percent of
/// its time waiting) should have, of `n`, at least `min`. None: no limit.
pub fn size_for(used: f32, pressure: f32, n: usize, min: usize) -> Option<usize> {
    if n == 0 || used > n as f32 * 0.7 || pressure > 10.0 {
        return None;
    }
    let mut want = ((used / 0.5).ceil() as usize).max(min).min(n);
    // waiting a little: one more core's worth
    if pressure > 2.0 {
        want = (want + min).min(n);
    }
    Some(want)
}

/// Whether to change from `now` to `want`: more, or no limit, at once; fewer, or a limit again,
/// only once the last change is `SHRINK_AFTER` old (or there's been none).
fn should_change(now: Option<usize>, want: Option<usize>, since_change: Option<Duration>) -> bool {
    match (now, want) {
        (a, b) if a == b => false,
        (Some(a), Some(b)) if b > a => true,
        (Some(_), None) => true,
        _ => since_change.is_none_or(|d| d >= SHRINK_AFTER),
    }
}

impl Steer {
    pub fn new(efficient: Vec<u32>, core_threads: usize) -> Steer {
        let min = core_threads.max(1).min(efficient.len().max(1));
        Steer { efficient, min, size: None, applied: Vec::new(), changed_at: None, users: (Vec::new(), None), error: None }
    }

    /// The CPUs background work may use now, for the status ("all" when unlimited).
    pub fn describe(&self) -> String {
        match self.size {
            Some(n) => format_list(&self.efficient[..n]),
            None => "all".into(),
        }
    }

    /// Each tick: fit the set to the background work, or lift it when `allowed` is false.
    pub fn update(&mut self, allowed: bool, sampler: &mut Sampler, dt: f32) {
        if self.users.1.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            self.users = (users(), Some(Instant::now()));
        }
        let mut targets = vec![Target::System];
        targets.extend(self.users.0.iter().map(|(n, u)| Target::User(n.clone(), *u)));
        let (mut used, mut pressure) = (0.0f32, 0.0f32);
        for t in &targets {
            if let Some((u, p)) = sampler.cgroup(&t.cgroup(), dt) {
                used += u;
                pressure = pressure.max(p);
            }
        }
        let want = if allowed { size_for(used, pressure, self.efficient.len(), self.min) } else { None };
        if should_change(self.size, want, self.changed_at.map(|t| t.elapsed())) {
            self.changed_at = Some(Instant::now());
            self.size = want;
            self.apply(&targets);
        } else if self.size.is_some() {
            // someone new logged in: limit theirs too
            let missing: Vec<Target> = targets.iter().filter(|t| !self.applied.contains(t)).cloned().collect();
            if !missing.is_empty() {
                self.apply(&missing);
            }
        }
    }

    fn apply(&mut self, targets: &[Target]) {
        let cpus = self.size.map(|n| format_list(&self.efficient[..n])).unwrap_or_default();
        self.error = None;
        for t in targets {
            match t.set(&cpus) {
                Ok(()) => {
                    if self.size.is_some() {
                        if !self.applied.contains(t) {
                            self.applied.push(t.clone());
                        }
                    } else {
                        self.applied.retain(|a| a != t);
                    }
                }
                // a person without a user manager (logged in over ssh with lingering off…): skip
                Err(_) if matches!(t, Target::User(..)) => {}
                Err(e) => self.error = Some(format!("Couldn't limit system services to the efficient cores: {e}")),
            }
        }
    }

    /// Lift any limit on every slice it handles, set by it or by a tern-powerd that crashed.
    pub fn release_all(&mut self) {
        let mut targets = vec![Target::System];
        targets.extend(users().into_iter().map(|(n, u)| Target::User(n, u)));
        for t in targets {
            let cpus = std::fs::read_to_string(t.cgroup().join("cpuset.cpus")).unwrap_or_default();
            if !cpus.trim().is_empty() {
                let _ = t.set("");
            }
        }
        self.size = None;
        self.applied.clear();
    }

    /// Lift every limit it set.
    pub fn release(&mut self) {
        self.size = None;
        let targets = std::mem::take(&mut self.applied);
        for t in &targets {
            let _ = t.set("");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        // 8 E-cores, one thread each
        assert_eq!(size_for(0.1, 0.0, 8, 1), Some(1));
        assert_eq!(size_for(1.2, 0.0, 8, 1), Some(3));
        assert_eq!(size_for(1.2, 5.0, 8, 1), Some(4));
        assert_eq!(size_for(6.0, 0.0, 8, 1), None);
        assert_eq!(size_for(0.5, 20.0, 8, 1), None);
        // packing on two-thread cores: at least a core's two threads
        assert_eq!(size_for(0.1, 0.0, 4, 2), Some(2));
    }

    #[test]
    fn grows_at_once_shrinks_later() {
        let soon = Some(Duration::from_secs(1));
        let later = Some(SHRINK_AFTER);
        assert!(should_change(None, Some(2), None), "the first limit");
        assert!(should_change(Some(2), Some(4), soon));
        assert!(should_change(Some(2), None, soon));
        assert!(!should_change(Some(4), Some(2), soon));
        assert!(should_change(Some(4), Some(2), later));
        assert!(!should_change(None, Some(2), soon), "not straight back after lifting it");
        assert!(!should_change(Some(2), Some(2), later));
    }
}
