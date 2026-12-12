//! Choosing a level from the measurements: pure, so it can be tested.
//!
//! Five levels, from Idle to Max. Each tick the demand picks a target level; the level rises to it
//! at once (so a burst of work gets speed straight away) and falls one step at a time, only after
//! the demand has stayed lower for a while (so it doesn't flap). On battery it asks for more
//! before going up.
//!
//! Turbo stays on at every level: the energy preference decides how readily the processor uses it.
//! (Turbo off made short bursts of work run longer and cost more than they saved.)
//!
//! The efficiency check: Busy and Max ask for more speed than the level below, which costs power.
//! When the computer has been working flat out at one of them for ten seconds, it tries the level
//! below for two seconds, measuring work done (instructions, where the counters can be read) and
//! watts. If the lower level does nearly the same work for clearly less power (cores waiting on
//! memory, say), the higher one wasn't paying off: it stays a level lower for the next minute,
//! then tries again (the workload may have changed).
//!
//! And at the package's sustained power limit, Max can't make it faster, only use the budget up
//! sooner: it stays at Heavy.

use std::collections::VecDeque;

use crate::knobs::Want;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Idle = 0,
    Light = 1,
    Busy = 2,
    Heavy = 3,
    Max = 4,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Idle => "Idle",
            Level::Light => "Light",
            Level::Busy => "Busy",
            Level::Heavy => "Heavy",
            Level::Max => "Max",
        }
    }

    fn from_index(i: u8) -> Level {
        match i {
            0 => Level::Idle,
            1 => Level::Light,
            2 => Level::Busy,
            3 => Level::Heavy,
            _ => Level::Max,
        }
    }

    fn down(self) -> Level {
        Level::from_index((self as u8).saturating_sub(1))
    }

    /// What the CPU is set to at this level.
    pub fn want(self) -> Want {
        match self {
            Level::Idle => Want { epp: &["power", "balance_power"], boost: true, clock: 0.5 },
            Level::Light => Want { epp: &["balance_power", "power"], boost: true, clock: 0.7 },
            Level::Busy => Want { epp: &["balance_performance", "default", "balance_power"], boost: true, clock: 1.0 },
            Level::Heavy => Want { epp: &["balance_performance", "default", "performance"], boost: true, clock: 1.0 },
            Level::Max => Want { epp: &["performance", "balance_performance"], boost: true, clock: 1.0 },
        }
    }

    /// Background work kept on the efficient cores (from Heavy up, it may run anywhere).
    pub fn steer(self) -> bool {
        self <= Level::Busy
    }
}

/// One tick's measurements, as the policy needs them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub avg: f32,
    pub top: f32,
    pub pressure: f32,
    pub watts: Option<f32>,
    pub work: f32,
    pub on_battery: bool,
    /// The package is drawing close to its sustained power limit.
    pub at_limit: bool,
}

impl Input {
    /// Working flat out: the CPU's speed is what limits it.
    fn saturated(&self) -> bool {
        self.top > 0.85 || self.avg > 0.85 || self.pressure > 0.02
    }
}

/// The level the demand asks for, and why.
pub fn demand(i: &Input) -> (Level, &'static str) {
    // on battery it takes more to go up
    let k = if i.on_battery { 1.4 } else { 1.0 };
    if i.pressure > 0.25 * k || i.avg > (0.75 * k).min(0.95) {
        (Level::Max, "work is waiting for every core")
    } else if i.pressure > 0.06 * k || i.avg > 0.4 * k {
        (Level::Heavy, "many cores are busy")
    } else if i.top > (0.8 * k).min(0.95) || i.avg > 0.2 * k {
        (Level::Busy, "a busy core needs more speed")
    } else if i.avg > 0.05 * k || i.top > 0.3 * k {
        (Level::Light, "a little work")
    } else {
        (Level::Idle, "next to nothing to do")
    }
}

/// Ticks a lower demand must last before stepping down (at 2 a second: 3 seconds).
pub const HOLD: u32 = 6;
/// On battery, ticks of Max demand before going to Max.
const MAX_ON_BATTERY: u32 = 4;
/// Saturated ticks at Busy or Max before trying the level below, how long the try lasts, and how
/// long a level that didn't pay off is left out.
const PROBE_AFTER: u32 = 20;
const PROBE_TICKS: u32 = 4;
const CAP_TICKS: u32 = 120;
/// Ticks of the level being tried to compare (the first is left out: clocks are settling).
const WINDOW: usize = 4;
/// Ticks in a row near the power limit before it counts (a single reading can spike).
const AT_LIMIT: u32 = 2;

#[derive(Debug, Clone)]
struct Probe {
    from: Level,
    ticks: u32,
    before: (f32, f32),
    during: Vec<(f32, f32)>,
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub level: Level,
    pub reason: String,
    lower_for: u32,
    max_for: u32,
    at_limit_for: u32,
    /// Saturated ticks in a row at this level.
    flat_out: u32,
    /// The last few ticks' (work, watts) at this level, saturated.
    recent: VecDeque<(f32, f32)>,
    probe: Option<Probe>,
    /// A level left out for now, and for how many more ticks.
    cap: Option<(Level, u32)>,
}

impl Default for Policy {
    fn default() -> Policy {
        Policy { level: Level::Light, reason: String::new(), lower_for: 0, max_for: 0, at_limit_for: 0, flat_out: 0, recent: VecDeque::new(), probe: None, cap: None }
    }
}

fn mean(v: &[(f32, f32)]) -> (f32, f32) {
    let n = v.len().max(1) as f32;
    (v.iter().map(|x| x.0).sum::<f32>() / n, v.iter().map(|x| x.1).sum::<f32>() / n)
}

impl Policy {
    /// One tick: the level to set now.
    pub fn step(&mut self, i: &Input) -> Level {
        let (mut target, why) = demand(i);
        let mut reason = why.to_string();

        // a level that didn't pay off stays out for a while
        if let Some((cap, left)) = self.cap {
            if left == 0 {
                self.cap = None;
            } else {
                self.cap = Some((cap, left - 1));
                if target > cap {
                    target = cap;
                    reason = format!("{} wasn't worth its power just now", Level::from_index(cap as u8 + 1).name());
                }
            }
        }

        // at the power limit, Max buys nothing: Heavy, and down from Max at once
        self.at_limit_for = if i.at_limit { self.at_limit_for + 1 } else { 0 };
        if self.at_limit_for >= AT_LIMIT {
            if target == Level::Max {
                target = Level::Heavy;
                reason = "at the processor's power limit: Max wouldn't make it faster".into();
            }
            if self.level == Level::Max && self.probe.is_none() {
                self.level = Level::Heavy;
                self.lower_for = 0;
                self.flat_out = 0;
                self.recent.clear();
            }
        }

        // on battery, Max only for work that keeps waiting
        if target == Level::Max && i.on_battery {
            self.max_for += 1;
            if self.max_for < MAX_ON_BATTERY {
                target = Level::Heavy;
            }
        } else {
            self.max_for = 0;
        }

        // trying the level below
        if let Some(p) = &mut self.probe {
            if !i.saturated() || target < p.from {
                // the work changed: the try says nothing
                let from = p.from;
                self.probe = None;
                self.flat_out = 0;
                self.recent.clear();
                if target >= from {
                    self.level = from;
                }
            } else {
                p.ticks += 1;
                if p.ticks > 1 {
                    if let Some(w) = i.watts {
                        p.during.push((i.work, w));
                    }
                }
                if p.ticks < PROBE_TICKS {
                    self.reason = format!("checking whether {} is worth its power", p.from.name());
                    return self.level;
                }
                let (from, before, during) = (p.from, p.before, std::mem::take(&mut p.during));
                self.probe = None;
                self.flat_out = 0;
                self.recent.clear();
                if !during.is_empty() {
                    let (work, watts) = mean(&during);
                    let (work0, watts0) = before;
                    if work >= work0 * 0.97 && watts <= watts0 * 0.9 {
                        self.cap = Some((from.down(), CAP_TICKS));
                        self.reason = format!(
                            "{} wasn't worth its power: {:.0}% of the work for {:.0}% of the watts",
                            from.name(),
                            work / work0.max(0.001) * 100.0,
                            watts / watts0.max(0.001) * 100.0
                        );
                        return self.level;
                    }
                }
                self.level = from;
                self.reason = format!("{} is worth its power", from.name());
                return self.level;
            }
        }

        // up at once, down a step at a time
        if target > self.level {
            self.level = target;
            self.lower_for = 0;
            self.flat_out = 0;
            self.recent.clear();
        } else if target < self.level {
            self.lower_for += 1;
            if self.lower_for >= HOLD {
                self.level = self.level.down();
                self.lower_for = 0;
                self.flat_out = 0;
                self.recent.clear();
            }
        } else {
            self.lower_for = 0;
        }
        self.reason = reason;

        // flat out at a level whose extra speed costs: time to check it's paying off
        if (self.level == Level::Busy || self.level == Level::Max) && i.saturated() && target >= self.level {
            if let Some(w) = i.watts {
                self.flat_out += 1;
                self.recent.push_back((i.work, w));
                while self.recent.len() > WINDOW {
                    self.recent.pop_front();
                }
                if self.flat_out >= PROBE_AFTER && self.recent.len() == WINDOW {
                    let before = mean(self.recent.make_contiguous());
                    self.probe = Some(Probe { from: self.level, ticks: 0, before, during: Vec::new() });
                    self.level = self.level.down();
                    self.reason = format!("checking whether {} is worth its power", Level::from_index(self.level as u8 + 1).name());
                }
            }
        } else {
            self.flat_out = 0;
            self.recent.clear();
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(avg: f32, top: f32, pressure: f32) -> Input {
        Input { avg, top, pressure, watts: Some(10.0), work: 5.0, on_battery: false, at_limit: false }
    }

    #[test]
    fn demand_levels() {
        assert_eq!(demand(&input(0.01, 0.05, 0.0)).0, Level::Idle);
        assert_eq!(demand(&input(0.08, 0.2, 0.0)).0, Level::Light);
        assert_eq!(demand(&input(0.1, 0.95, 0.0)).0, Level::Busy);
        assert_eq!(demand(&input(0.5, 1.0, 0.0)).0, Level::Heavy);
        assert_eq!(demand(&input(0.9, 1.0, 0.3)).0, Level::Max);
        // on battery the same single busy core is still Light-ish work
        let b = Input { on_battery: true, ..input(0.08, 0.5, 0.0) };
        assert_eq!(demand(&b).0, Level::Light);
    }

    #[test]
    fn up_at_once_down_slowly() {
        let mut p = Policy::default();
        assert_eq!(p.step(&input(0.9, 1.0, 0.3)), Level::Max);
        for _ in 0..HOLD - 1 {
            assert_eq!(p.step(&input(0.0, 0.0, 0.0)), Level::Max);
        }
        assert_eq!(p.step(&input(0.0, 0.0, 0.0)), Level::Heavy);
        // a blip of demand resets the wait
        p.step(&input(0.5, 1.0, 0.0));
        assert_eq!(p.level, Level::Heavy);
    }

    #[test]
    fn max_on_battery_waits() {
        let mut p = Policy::default();
        let i = Input { on_battery: true, ..input(1.0, 1.0, 0.5) };
        for _ in 0..MAX_ON_BATTERY - 1 {
            assert_eq!(p.step(&i), Level::Heavy);
        }
        assert_eq!(p.step(&i), Level::Max);
    }

    /// Flat out at Max for a minute: try Heavy; if it does the same work for less power, stay
    /// there for a while.
    #[test]
    fn leaves_out_a_level_that_does_not_pay() {
        let mut p = Policy::default();
        let max = Input { watts: Some(30.0), work: 20.0, ..input(1.0, 1.0, 0.5) };
        for _ in 0..PROBE_AFTER - 1 {
            assert_eq!(p.step(&max), Level::Max);
        }
        assert_eq!(p.step(&max), Level::Heavy, "trying the level below");
        // at Heavy: 98% of the work for 70% of the power
        let heavy = Input { watts: Some(21.0), work: 19.6, ..max };
        for _ in 0..PROBE_TICKS {
            assert_eq!(p.step(&heavy), Level::Heavy);
        }
        assert!(p.reason.contains("wasn't worth"), "{}", p.reason);
        // the demand still says Max, but it stays at Heavy
        assert_eq!(p.step(&max), Level::Heavy);
        for _ in 0..CAP_TICKS + 1 {
            p.step(&max);
        }
        assert_eq!(p.step(&max), Level::Max, "tried again later");
    }

    #[test]
    fn no_max_at_the_power_limit() {
        let mut p = Policy::default();
        let max = input(1.0, 1.0, 0.5);
        assert_eq!(p.step(&max), Level::Max);
        let limited = Input { at_limit: true, ..max };
        assert_eq!(p.step(&limited), Level::Max, "one reading isn't enough");
        assert_eq!(p.step(&limited), Level::Heavy);
        assert!(p.reason.contains("power limit"), "{}", p.reason);
        assert_eq!(p.step(&limited), Level::Heavy);
        // off the limit: Max again
        assert_eq!(p.step(&max), Level::Max);
    }

    #[test]
    fn turbo_stays_on() {
        for l in [Level::Idle, Level::Light, Level::Busy, Level::Heavy, Level::Max] {
            assert!(l.want().boost, "{}", l.name());
        }
    }

    #[test]
    fn keeps_a_level_that_pays() {
        let mut p = Policy::default();
        let max = Input { watts: Some(30.0), work: 20.0, ..input(1.0, 1.0, 0.5) };
        for _ in 0..PROBE_AFTER {
            p.step(&max);
        }
        assert_eq!(p.level, Level::Heavy);
        // at Heavy: 80% of the work: Max was worth it
        let heavy = Input { watts: Some(21.0), work: 16.0, ..max };
        for _ in 0..PROBE_TICKS {
            p.step(&heavy);
        }
        assert_eq!(p.level, Level::Max);
        assert!(p.reason.contains("is worth"), "{}", p.reason);
    }
}
