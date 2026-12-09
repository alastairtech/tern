//! Unlocking with a fingerprint, alongside the password: Tern asks fprintd itself (through
//! `fprintd-verify`), so nothing needs adding to the PAM configuration. A match unlocks; after
//! a few misses it stops and leaves the password.
//!
//! Many readers (Broadcom's among them) can only check a touch against one finger at a time,
//! and fprintd then checks only the first finger enrolled. So Tern checks each enrolled finger
//! in turn, starting with the one that last unlocked, and only counts a miss once none matched.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use iced::futures::SinkExt;
use tokio::io::{AsyncBufReadExt, BufReader};

/// Misses before giving up (the password still works).
const MAX_MISSES: u32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The reader is waiting for a finger.
    Ready,
    /// Not that finger: touch again to try the next one enrolled.
    NextFinger,
    /// Not recognised; try again.
    NoMatch,
    /// Read badly (too short, off-centre…): try again.
    Retry,
    Match,
    /// Too many misses: use the password.
    GaveUp,
    /// No reader, nothing enrolled, or fprintd isn't there.
    Unavailable,
}

/// One verify: how it ended.
enum Outcome {
    Match,
    NoMatch,
    /// Ended without a verdict; `true` if it got as far as waiting for a finger.
    Ended(bool),
}

/// The finger that last unlocked, tried first next time.
fn last_finger_file() -> PathBuf {
    tern_common::cache_dir().join("last-finger")
}

/// Your enrolled fingers, the one that last unlocked first. Empty if fprintd can't say.
async fn fingers() -> Vec<String> {
    let user = std::env::var("USER").unwrap_or_default();
    let out = tokio::process::Command::new("fprintd-list").arg(&user).stdin(Stdio::null()).stderr(Stdio::null()).output().await;
    let enrolled = match out {
        Ok(o) => tern_common::account::parse_fprintd_list(&String::from_utf8_lossy(&o.stdout)).enrolled,
        Err(_) => Vec::new(),
    };
    let last = std::fs::read_to_string(last_finger_file()).unwrap_or_default();
    order(enrolled, last.trim())
}

fn order(mut enrolled: Vec<String>, last: &str) -> Vec<String> {
    if let Some(i) = enrolled.iter().position(|f| f == last) {
        let f = enrolled.remove(i);
        enrolled.insert(0, f);
    }
    enrolled
}

/// Check one finger (`None`: let fprintd choose).
async fn verify_once(out: &mut iced::futures::channel::mpsc::Sender<Event>, finger: Option<&str>) -> Outcome {
    let mut cmd = tokio::process::Command::new("fprintd-verify");
    if let Some(f) = finger {
        cmd.args(["-f", f]);
    }
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn();
    let Ok(mut child) = child else { return Outcome::Ended(false) };
    let Some(stdout) = child.stdout.take() else { return Outcome::Ended(false) };
    let mut lines = BufReader::new(stdout).lines();
    let mut ready = false;
    while let Ok(Some(l)) = lines.next_line().await {
        if l.starts_with("Verify started") || l.starts_with("Verifying:") {
            if !ready {
                ready = true;
                let _ = out.send(Event::Ready).await;
            }
        } else if let Some(r) = l.strip_prefix("Verify result: ") {
            if r.starts_with("verify-match") {
                return Outcome::Match;
            } else if r.starts_with("verify-no-match") {
                return Outcome::NoMatch;
            } else if r.starts_with("verify-retry") || r.starts_with("verify-swipe") || r.starts_with("verify-finger") || r.starts_with("verify-remove") {
                let _ = out.send(Event::Retry).await;
            }
        }
    }
    let _ = child.wait().await;
    Outcome::Ended(ready)
}

/// Keep a finger check going for as long as the lock screen is up.
pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(8, async |mut out| {
        let fingers = fingers().await;
        // which finger is next, and how many have missed since the last full miss
        let mut next = 0;
        let mut tried = 0;
        let mut misses = 0;
        // checks that ended without a verdict in a row (the reader may be busy after resume)
        let mut dead = 0;
        loop {
            let finger = fingers.get(next).map(String::as_str);
            match verify_once(&mut out, finger).await {
                Outcome::Match => {
                    if let Some(f) = finger {
                        let _ = std::fs::create_dir_all(tern_common::cache_dir());
                        let _ = std::fs::write(last_finger_file(), f);
                    }
                    let _ = out.send(Event::Match).await;
                    return;
                }
                Outcome::NoMatch => {
                    dead = 0;
                    tried += 1;
                    if !fingers.is_empty() {
                        next = (next + 1) % fingers.len();
                    }
                    if tried < fingers.len() {
                        // straight on: a finger still on the reader is checked against the next
                        let _ = out.send(Event::NextFinger).await;
                        continue;
                    }
                    tried = 0;
                    misses += 1;
                    if misses >= MAX_MISSES {
                        let _ = out.send(Event::GaveUp).await;
                        return;
                    }
                    let _ = out.send(Event::NoMatch).await;
                    tokio::time::sleep(Duration::from_millis(600)).await;
                }
                Outcome::Ended(ready) => {
                    // a reader that timed out goes again; one that never started is tried a few
                    // times, slower each time, then left alone
                    dead = if ready { 0 } else { dead + 1 };
                    if dead >= 4 {
                        let _ = out.send(Event::Unavailable).await;
                        return;
                    }
                    tokio::time::sleep(Duration::from_secs(2 * dead.max(1) as u64)).await;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::order;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn last_finger_goes_first() {
        let e = v(&["left-index-finger", "right-index-finger", "right-thumb"]);
        assert_eq!(order(e.clone(), "right-index-finger"), v(&["right-index-finger", "left-index-finger", "right-thumb"]));
        assert_eq!(order(e.clone(), ""), e);
        assert_eq!(order(e.clone(), "left-thumb"), e);
    }
}
