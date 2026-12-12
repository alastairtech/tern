//! Instructions completed, from the processor's performance counters: the real measure of work
//! done. Busy time times clock overstates it whenever cores wait on memory (they're "busy" at a
//! high clock and get nothing more done), which is exactly when more speed doesn't pay.
//!
//! One counter per CPU, system-wide (perf_event_open with pid -1: root, or CAP_PERFMON). On Intel
//! hybrid chips each CPU's counter is opened on its own kind's PMU (cpu_core or cpu_atom), with
//! the PMU's type in the config's top 32 bits, as the kernel asks for hybrid hardware events.

use std::fs::File;
use std::io::Read;
use std::os::fd::FromRawFd;

use crate::cpu::{parse_list, read};

/// perf_event_attr, its first version (64 bytes): all that's needed to count.
#[repr(C)]
#[derive(Default)]
struct Attr {
    kind: u32,
    size: u32,
    config: u64,
    sample_period: u64,
    sample_type: u64,
    read_format: u64,
    /// disabled, inherit, pinned… (all off: counting starts at once, kernel and user both)
    flags: u64,
    wakeup_events: u32,
    bp_type: u32,
    config1: u64,
}

const PERF_TYPE_HARDWARE: u32 = 0;
const PERF_COUNT_HW_INSTRUCTIONS: u64 = 1;
const PERF_FLAG_FD_CLOEXEC: libc::c_ulong = 1 << 3;

fn open(cpu: u32, pmu: Option<u64>) -> Option<File> {
    let attr = Attr {
        kind: PERF_TYPE_HARDWARE,
        size: std::mem::size_of::<Attr>() as u32,
        config: PERF_COUNT_HW_INSTRUCTIONS | pmu.map_or(0, |t| t << 32),
        ..Default::default()
    };
    let fd = unsafe { libc::syscall(libc::SYS_perf_event_open, &attr as *const Attr, -1 as libc::c_int, cpu as libc::c_int, -1 as libc::c_int, PERF_FLAG_FD_CLOEXEC) };
    (fd >= 0).then(|| unsafe { File::from_raw_fd(fd as i32) })
}

pub struct Instructions {
    counters: Vec<(File, u64)>,
}

impl Instructions {
    /// A counter on each CPU, or None when the counters can't be had (not root, a virtual machine
    /// without them, a kernel without perf).
    pub fn open(cpus: &[u32]) -> Option<Instructions> {
        // hybrid: which PMU each CPU belongs to
        let mut pmus: Vec<(Vec<u32>, u64)> = Vec::new();
        for kind in ["cpu_core", "cpu_atom"] {
            if let (Some(list), Some(t)) = (read(format!("/sys/devices/{kind}/cpus")), read(format!("/sys/devices/{kind}/type")).and_then(|t| t.parse().ok())) {
                pmus.push((parse_list(&list), t));
            }
        }
        let mut counters = Vec::new();
        for &cpu in cpus {
            let pmu = pmus.iter().find(|(list, _)| list.contains(&cpu)).map(|(_, t)| *t);
            let mut f = open(cpu, pmu).or_else(|| open(cpu, None))?;
            let n = read_count(&mut f)?;
            counters.push((f, n));
        }
        (!counters.is_empty()).then_some(Instructions { counters })
    }

    /// Instructions completed on all CPUs since last asked.
    pub fn since(&mut self) -> u64 {
        let mut total = 0;
        for (f, last) in &mut self.counters {
            if let Some(n) = read_count(f) {
                total += n.saturating_sub(*last);
                *last = n;
            }
        }
        total
    }
}

fn read_count(f: &mut File) -> Option<u64> {
    let mut b = [0u8; 8];
    f.read_exact(&mut b).ok()?;
    Some(u64::from_ne_bytes(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attr_is_the_first_version() {
        // PERF_ATTR_SIZE_VER0
        assert_eq!(std::mem::size_of::<Attr>(), 64);
    }
}
