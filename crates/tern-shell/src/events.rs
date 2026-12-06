//! Changes as they happen, so the bar doesn't wait for its next poll: sound (`pactl subscribe`:
//! volume, mute, the default output), power (`udevadm monitor`: charger in or out, battery level)
//! and the network (`nmcli monitor`). Each watcher restarts if it exits; the 5-second poll stays
//! as a fallback.

use std::process::Stdio;
use std::time::Duration;

use iced::futures::SinkExt;
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Audio,
    Power,
    Network,
    /// The screen's brightness, in percent (sent once at the start, then on each change).
    Brightness(u8),
}

/// Which lines from a watcher are worth a refresh.
fn wanted(kind: Event, line: &str) -> bool {
    match kind {
        // "Event 'change' on sink #59"; clients come and go with every wpctl call, skip those
        Event::Audio => line.contains("on sink") || line.contains("on server") || line.contains("on card"),
        // "UDEV  [1234.5] change /devices/.../power_supply/AC (power_supply)"
        Event::Power => line.starts_with("UDEV"),
        Event::Network => !line.trim().is_empty(),
        Event::Brightness(_) => false,
    }
}

async fn watch(kind: Event, cmd: &'static str, args: &'static [&'static str], tx: tokio::sync::mpsc::UnboundedSender<Event>) {
    let mut wait = 1;
    loop {
        let child = tokio::process::Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn();
        if let Ok(mut child) = child {
            if let Some(out) = child.stdout.take() {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    if wanted(kind, &l) {
                        wait = 1;
                        if tx.send(kind).is_err() {
                            return;
                        }
                    }
                }
            }
            let _ = child.wait().await;
        }
        // gone (or not installed): try again, less often each time
        tokio::time::sleep(Duration::from_secs(wait)).await;
        wait = (wait * 2).min(60);
    }
}

/// The backlight writes no events, so read it often: a tiny sysfs file, ten times a second.
async fn backlight(tx: tokio::sync::mpsc::UnboundedSender<Event>) {
    let Some(dir) = std::fs::read_dir("/sys/class/backlight").ok().and_then(|d| d.flatten().next()).map(|e| e.path()) else { return };
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok().and_then(|s| s.trim().parse::<u64>().ok());
    let Some(max) = read("max_brightness").filter(|m| *m > 0) else { return };
    let mut last = None;
    loop {
        if let Some(b) = read("brightness") {
            let pct = ((b * 100 + max / 2) / max).min(100) as u8;
            if last != Some(pct) {
                last = Some(pct);
                if tx.send(Event::Brightness(pct)).is_err() {
                    return;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(16, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(watch(Event::Audio, "pactl", &["subscribe"], tx.clone()));
        tokio::spawn(watch(Event::Power, "udevadm", &["monitor", "--udev", "--subsystem-match=power_supply"], tx.clone()));
        tokio::spawn(watch(Event::Network, "nmcli", &["monitor"], tx.clone()));
        tokio::spawn(backlight(tx));
        while let Some(first) = rx.recv().await {
            // a burst (a mute flips sink, card and server) becomes one refresh per kind
            let mut kinds = vec![first];
            tokio::time::sleep(Duration::from_millis(40)).await;
            while let Ok(k) = rx.try_recv() {
                if !kinds.contains(&k) {
                    kinds.push(k);
                }
            }
            for k in kinds {
                if out.send(k).await.is_err() {
                    return;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_lines_that_matter() {
        assert!(wanted(Event::Audio, "Event 'change' on sink #59"));
        assert!(!wanted(Event::Audio, "Event 'new' on client #2128"));
        assert!(wanted(Event::Power, "UDEV  [5102.31] change   /devices/LNXSYSTM:00/ACPI0003:00/power_supply/AC (power_supply)"));
        assert!(!wanted(Event::Power, "monitor will print the received events for:"));
    }
}
