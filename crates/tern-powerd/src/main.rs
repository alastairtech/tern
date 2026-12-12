//! tern-powerd: the Dynamic power profile. A system service (root) that measures the workload
//! twice a second and fits the CPU to it: its energy preference and turbo, and the cores
//! background work may use, so only the cores needed are awake. See policy.rs for how it decides,
//! cpu.rs for the processors it knows, knobs.rs and steer.rs for what it changes.
//!
//! It acts only while Dynamic is on (`dynamic on` on its socket, from Tern's battery menu or Tern
//! Settings; remembered across restarts). Turning it off, or stopping the service, puts every
//! setting back as it was. Another program choosing a power profile (power-profiles-daemon's)
//! turns it off too.
//!
//!   tern-powerd           run the service (as root)
//!   tern-powerd status    what it's doing
//!   tern-powerd watch     the same, every second
//!   tern-powerd on|off    turn Dynamic on or off
//!   tern-powerd compare   the same workload under each power profile, and the energy each took
//!                         (--quick: shorter; --all: Performance too; --rounds N)
//!   tern-powerd detect    the CPU layout and settings it would use, and a few seconds of readings
//!                         (no root needed; power readings need it)

mod compare;
mod cpu;
mod knobs;
mod perf;
mod policy;
mod sample;
mod steer;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tern_common::powerd::{HISTORY_EVERY, HISTORY_POINTS, Point, SOCKET, Status};

const TICK: Duration = Duration::from_millis(500);
/// Whether Dynamic is on, kept across restarts.
const STATE: &str = "/var/lib/tern-powerd/dynamic";
/// The settings as they were before it changed them, while it has: put back after a crash.
const SAVED: &str = "/run/tern-powerd/saved";
/// Power tools that keep changing the same settings: Dynamic stays off while one runs.
const RIVALS: [&str; 2] = ["auto-cpufreq.service", "system76-power.service"];

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

#[derive(Default)]
struct Shared {
    want: bool,
    /// Why it can't be on, if it can't.
    blocked: Option<String>,
    status: Status,
    history: VecDeque<Point>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("run") => daemon(),
        Some("status") => match tern_common::powerd::request("status") {
            Ok(t) => print!("{}", describe(&Status::parse(&t))),
            Err(e) => fail(&e),
        },
        Some("watch") => loop {
            match tern_common::powerd::request("status") {
                Ok(t) => print!("\x1b[2J\x1b[H{}", describe(&Status::parse(&t))),
                Err(e) => fail(&e),
            }
            std::io::stdout().flush().ok();
            std::thread::sleep(Duration::from_secs(1));
        },
        Some("history") => match tern_common::powerd::request("history") {
            Ok(t) => print!("{t}"),
            Err(e) => fail(&e),
        },
        Some("detect") => detect(),
        Some("compare") => compare::compare(&args[1..]),
        Some(w @ ("on" | "off")) => {
            if let Err(e) = tern_common::powerd::set_dynamic(w == "on") {
                fail(&e);
            }
        }
        Some(other) => fail(&format!("unknown command: {other} (status, watch, history, on, off, compare, detect)")),
    }
}

fn fail(e: &str) -> ! {
    eprintln!("tern-powerd: {e}");
    std::process::exit(1)
}

/// The status for people, in the terminal.
fn describe(s: &Status) -> String {
    let mut out = format!("Dynamic:     {}\n", if s.on { "on" } else { "off" });
    if !s.error.is_empty() {
        out += &format!("Problem:     {}\n", s.error);
    }
    out += &format!("CPU:         {}\n", s.cpu);
    if s.on {
        out += &format!("Level:       {} ({})\n", s.level, s.reason);
        out += &format!("Energy pref: {}\nTurbo:       {}\n", s.epp, s.boost);
        out += &format!("Background:  {}\n", if s.background == "all" { "any CPU".to_string() } else { format!("CPUs {}", s.background) });
    }
    match s.watts {
        Some(w) => out += &format!("Power:       {w:.1} W\nWork:        {:.1} {} ({:.2} per watt)\n", s.work, s.unit, s.work / w.max(0.01)),
        None => out += &format!("Work:        {:.1} {}\n", s.work, s.unit),
    }
    out
}

/// What it finds here, and what it would choose from a few seconds of readings.
fn detect() {
    let topo = cpu::detect();
    let knobs = knobs::Knobs::detect();
    println!("{}", topo.description);
    println!("Efficient CPUs: {} ({})", cpu::format_list(&topo.efficient), if topo.hybrid { "a more efficient kind" } else { "all one kind: packing" });
    println!("Energy preference: {}", if knobs.has_epp() { "yes" } else { "no (clock ceilings instead)" });
    println!("Settings it would save and change:");
    for (p, v) in knobs.snapshot().0 {
        println!("  {} = {v}", p.display());
    }
    let mut sampler = sample::Sampler::new();
    let mut policy = policy::Policy::default();
    println!(
        "Readings (power from {}{}; work as {}{}):",
        sampler.power_source(),
        sampler.limit().map_or(String::new(), |l| format!(", sustained limit {l:.0} W")),
        sampler.work_unit(),
        if sampler.work_unit() == "GHz busy" { ": instruction counters need root" } else { "" }
    );
    for _ in 0..6 {
        std::thread::sleep(TICK);
        let s = sampler.sample();
        let input = policy_input(&s);
        let level = policy.step(&input);
        println!(
            "  busy {:>3.0}% (busiest CPU {:>3.0}%), waiting {:>4.1}%, {:>5.2} {}, {}: {} ({})",
            s.avg * 100.0,
            s.top * 100.0,
            s.pressure * 100.0,
            input.work,
            sampler.work_unit(),
            s.watts.map_or("power unknown".into(), |w| format!("{w:.1} W")),
            level.name(),
            policy.reason
        );
    }
}

/// The policy's view of a sample: work as instructions where they can be counted, and whether
/// the package is close to its sustained power limit.
fn policy_input(s: &sample::Sample) -> policy::Input {
    policy::Input {
        avg: s.avg,
        top: s.top,
        pressure: s.pressure,
        watts: s.watts,
        work: s.instructions.unwrap_or(s.work),
        on_battery: tern_common::power::on_battery(),
        at_limit: s.watts.zip(s.limit).is_some_and(|(w, l)| w >= l * 0.9),
    }
}

fn read_state() -> bool {
    std::fs::read_to_string(STATE).is_ok_and(|s| s.trim() == "on")
}

fn write_state(on: bool) {
    if let Some(dir) = Path::new(STATE).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(STATE, if on { "on\n" } else { "off\n" });
}

/// power-profiles-daemon's (or tuned-ppd's) profile now.
fn ppd_profile() -> Option<String> {
    let out = Command::new("busctl")
        .args(["--system", "get-property", "org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles", "org.freedesktop.UPower.PowerProfiles", "ActiveProfile"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let start = s.find('"')? + 1;
    Some(s[start..start + s[start..].find('"')?].to_string())
}

fn rival() -> Option<String> {
    RIVALS
        .iter()
        .find(|u| Command::new("systemctl").args(["is-active", "-q", u]).status().is_ok_and(|s| s.success()))
        .map(|u| format!("{} is running and tunes the CPU itself: stop it to use Dynamic", u.trim_end_matches(".service")))
}

fn daemon() {
    if unsafe { libc::geteuid() } != 0 {
        fail("the service runs as root (systemctl start tern-powerd)");
    }
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
    }

    let topo = cpu::detect();
    let knobs = knobs::Knobs::detect();
    let mut sampler = sample::Sampler::new();
    let core_threads = topo.efficient.first().map_or(1, |c| {
        let core = cpu::core_of(*c);
        topo.efficient.iter().filter(|e| cpu::core_of(**e) == core).count()
    });
    let mut steer = steer::Steer::new(topo.efficient.clone(), core_threads);
    let cpu_text = format!(
        "{}; background work goes to {} CPUs {}{}",
        topo.description,
        if topo.hybrid { "the efficient" } else { "packed onto" },
        cpu::format_list(&topo.efficient),
        if knobs.has_epp() { "" } else { " (no energy preference here: clock ceilings instead)" }
    );

    // after a crash: put back what it had changed
    if let Ok(t) = std::fs::read_to_string(SAVED) {
        let errors = knobs.restore(&knobs::Snapshot::from_text(&t), false);
        for e in errors {
            eprintln!("putting back: {e}");
        }
        let _ = std::fs::remove_file(SAVED);
    }
    steer.release_all();

    let shared = Arc::new(Mutex::new(Shared { want: read_state(), ..Default::default() }));
    {
        let shared = shared.clone();
        std::thread::spawn(move || serve(shared));
    }
    eprintln!(
        "tern-powerd: {cpu_text}; power from {}{}; work as {}",
        sampler.power_source(),
        sampler.limit().map_or(String::new(), |l| format!(" (sustained limit {l:.0} W)")),
        sampler.work_unit()
    );

    let mut policy = policy::Policy::default();
    let mut engaged: Option<(knobs::Snapshot, Option<String>)> = None;
    let mut tick: u64 = 0;
    let mut note = String::new();
    let mut window: Vec<(Option<u8>, Option<f32>, f32, f32, u32)> = Vec::new();
    let per_point = (HISTORY_EVERY.as_millis() / TICK.as_millis()).max(1) as usize;
    let mut blocked: Option<String> = None;
    let (mut epp, mut boost) = (String::new(), String::new());

    while !STOP.load(Ordering::SeqCst) {
        let started = Instant::now();
        let s = sampler.sample();
        if tick % 20 == 0 {
            blocked = rival().or_else(|| (!knobs.has_epp() && knobs.snapshot().0.is_empty()).then(|| "This CPU has nothing tern-powerd can tune".to_string()));
        }
        let want = {
            let mut sh = shared.lock().unwrap();
            sh.blocked = blocked.clone();
            sh.want
        };

        let mut errors: Vec<String> = Vec::new();
        if want && blocked.is_none() && engaged.is_none() {
            let snap = knobs.snapshot();
            let _ = std::fs::create_dir_all(Path::new(SAVED).parent().unwrap());
            let _ = std::fs::write(SAVED, snap.to_text());
            engaged = Some((snap, ppd_profile()));
            policy = policy::Policy::default();
            note.clear();
        } else if (!want || blocked.is_some()) && engaged.is_some() {
            let (snap, _) = engaged.take().unwrap();
            steer.release();
            errors.extend(knobs.restore(&snap, false));
            let _ = std::fs::remove_file(SAVED);
        }

        if let Some((snap, ppd)) = &engaged {
            // another program chose a profile: it's theirs now (turbo goes back as it was;
            // the profile has set the rest)
            if tick % 10 == 5 {
                let now = ppd_profile();
                if now.is_some() && ppd.is_some() && now != *ppd {
                    steer.release();
                    errors.extend(knobs.restore(snap, true));
                    let _ = std::fs::remove_file(SAVED);
                    note = format!("Turned off: the {} power profile was chosen", now.unwrap_or_default());
                    engaged = None;
                    shared.lock().unwrap().want = false;
                    write_state(false);
                }
            }
        }

        if engaged.is_some() {
            let input = policy_input(&s);
            let level = policy.step(&input);
            let (e, b, errs) = knobs.apply(&level.want());
            (epp, boost) = (e, b);
            errors.extend(errs);
            steer.update(level.steer(), &mut sampler, s.dt);
        }

        // the history, a point every couple of seconds
        let level = engaged.is_some().then_some(policy.level as u8);
        window.push((level, s.watts, s.instructions.unwrap_or(s.work), s.avg, steer.size.unwrap_or(0) as u32));
        if window.len() >= per_point {
            let n = window.len() as f32;
            let watts: Vec<f32> = window.iter().filter_map(|w| w.1).collect();
            let point = Point {
                level: window.iter().filter_map(|w| w.0).max(),
                watts: (!watts.is_empty()).then(|| watts.iter().sum::<f32>() / watts.len() as f32),
                work: window.iter().map(|w| w.2).sum::<f32>() / n,
                avg: window.iter().map(|w| w.3).sum::<f32>() / n,
                cpus: window.iter().map(|w| w.4).max().unwrap_or(0),
            };
            window.clear();
            let mut sh = shared.lock().unwrap();
            sh.history.push_back(point);
            while sh.history.len() > HISTORY_POINTS {
                sh.history.pop_front();
            }
        }

        let on = engaged.is_some();
        let error = blocked.clone().or_else(|| steer.error.clone()).or_else(|| errors.first().cloned()).unwrap_or_else(|| note.clone());
        let status = Status {
            on,
            level: if on { policy.level.name().into() } else { String::new() },
            reason: if on { policy.reason.clone() } else { String::new() },
            watts: s.watts,
            work: s.instructions.unwrap_or(s.work),
            unit: sampler.work_unit().into(),
            cpu: cpu_text.clone(),
            background: steer.describe(),
            epp: if on { epp.clone() } else { String::new() },
            boost: if on { boost.clone() } else { String::new() },
            error,
        };
        shared.lock().unwrap().status = status;

        tick += 1;
        std::thread::sleep(TICK.saturating_sub(started.elapsed()));
    }

    if let Some((snap, _)) = engaged.take() {
        steer.release();
        for e in knobs.restore(&snap, false) {
            eprintln!("putting back: {e}");
        }
        let _ = std::fs::remove_file(SAVED);
    }
    let _ = std::fs::remove_file(SOCKET);
}

/// The uid of the program at the other end of the socket.
fn peer_uid(s: &UnixStream) -> Option<u32> {
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut len) };
    (r == 0).then_some(cred.uid)
}

/// Someone at the computer (an active local session, as logind says), or root, may turn it on
/// or off, as power-profiles-daemon lets them choose a profile. Anyone may ask its status.
fn may_change(uid: u32) -> bool {
    uid == 0 || std::fs::read_to_string(format!("/run/systemd/users/{uid}")).is_ok_and(|t| t.lines().any(|l| l == "STATE=active"))
}

fn serve(shared: Arc<Mutex<Shared>>) {
    let _ = std::fs::remove_file(SOCKET);
    let listener = match UnixListener::bind(SOCKET) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("tern-powerd: can't listen on {SOCKET}: {e}");
            return;
        }
    };
    let _ = std::fs::set_permissions(SOCKET, std::fs::Permissions::from_mode(0o666));
    for conn in listener.incoming() {
        let Ok(mut conn) = conn else { continue };
        conn.set_read_timeout(Some(Duration::from_secs(2))).ok();
        conn.set_write_timeout(Some(Duration::from_secs(2))).ok();
        let mut line = String::new();
        if BufReader::new(&conn).read_line(&mut line).is_err() {
            continue;
        }
        let uid = peer_uid(&conn);
        let reply = answer(&shared, line.trim(), uid);
        let _ = conn.write_all(reply.as_bytes());
    }
}

fn answer(shared: &Mutex<Shared>, line: &str, uid: Option<u32>) -> String {
    match line {
        "status" => shared.lock().unwrap().status.format(),
        "history" => shared.lock().unwrap().history.iter().map(|p| p.format() + "\n").collect(),
        // the processor package's energy counters, for tern-powerd compare (a line each:
        // rapl MICROJOULES WRAPS_AT); nothing when there are none
        "energy" => sample::rapl_counters().into_iter().map(|(uj, range)| format!("rapl {uj} {range}\n")).collect(),
        "dynamic on" | "dynamic off" => {
            if !uid.is_some_and(may_change) {
                return "error: only someone logged in at this computer can change it\n".into();
            }
            let on = line == "dynamic on";
            let mut sh = shared.lock().unwrap();
            if on {
                if let Some(b) = &sh.blocked {
                    return format!("error: {b}\n");
                }
            }
            sh.want = on;
            drop(sh);
            write_state(on);
            // answer once it has (the next tick), so whoever asked reads the new state
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until {
                let sh = shared.lock().unwrap();
                if sh.status.on == on || sh.blocked.is_some() {
                    break;
                }
                drop(sh);
                std::thread::sleep(Duration::from_millis(50));
            }
            "ok\n".into()
        }
        other => format!("error: unknown request: {other}\n"),
    }
}
