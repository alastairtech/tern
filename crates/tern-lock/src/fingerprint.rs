//! Unlocking with a fingerprint, alongside the password: Tern asks fprintd itself (through
//! `fprintd-verify`), so nothing needs adding to the PAM configuration. A match unlocks; after
//! a few misses it stops and leaves the password.
//!
//! The reader only listens while someone is there: for a while after the lock screen comes up,
//! after a key, the mouse or a touch, and after the computer wakes (see tern-lock's main). Left
//! listening, it overheats by libfprint's reckoning: after about three minutes of scanning,
//! libfprint calls the reader hot and refuses it (fprintd says `verify-disconnected`) until it
//! has cooled for a few minutes, and every try in that time warms it up again. A lock screen
//! that listened all the time found the reader dead when someone came back to it.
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
    /// Stopped listening, its time up; a key, the mouse or a touch starts it again.
    Asleep,
    /// The reader stopped working (libfprint says it's too hot, or it failed to start): left
    /// alone for a minute before it's tried again.
    Resting,
    /// Nothing enrolled, or fprintd isn't installed: no fingerprint this time.
    Unavailable,
}

/// How long the reader listens each time it's woken.
pub const LISTEN: Duration = Duration::from_secs(45);
/// The most it listens in one go, however busy the mouse: well short of libfprint's three
/// minutes.
pub const MOST: Duration = Duration::from_secs(90);

/// One verify: how it ended.
enum Outcome {
    Match,
    NoMatch,
    /// fprintd gave the reader up: hot, unplugged, or its driver in a muddle.
    Disconnected,
    /// Ended without a verdict; `true` if it got as far as waiting for a finger.
    Ended(bool),
}

/// The finger that last unlocked, tried first next time.
fn last_finger_file() -> PathBuf {
    tern_common::cache_dir().join("last-finger")
}

/// Your enrolled fingers, the one that last unlocked first. Empty if fprintd can't say (its
/// reader failed to start, say); None when the reader is there with nothing enrolled.
async fn fingers() -> Option<Vec<String>> {
    let user = std::env::var("USER").unwrap_or_default();
    let out = tokio::process::Command::new("fprintd-list").arg(&user).stdin(Stdio::null()).stderr(Stdio::null()).output().await;
    let found = match out {
        Ok(o) => tern_common::account::parse_fprintd_list(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => Default::default(),
    };
    if found.reader.is_some() && found.enrolled.is_empty() {
        return None;
    }
    let last = std::fs::read_to_string(last_finger_file()).unwrap_or_default();
    Some(order(found.enrolled, last.trim()))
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
            } else if r.starts_with("verify-disconnected") || r.starts_with("verify-unknown-error") {
                return Outcome::Disconnected;
            } else if r.starts_with("verify-retry") || r.starts_with("verify-swipe") || r.starts_with("verify-finger") || r.starts_with("verify-remove") {
                let _ = out.send(Event::Retry).await;
            }
        }
    }
    let _ = child.wait().await;
    Outcome::Ended(ready)
}

/// Listen for a finger for up to `LISTEN`, checking each enrolled finger in turn, and say how
/// it went. Dropping the stream stops it (fprintd-verify is killed, and fprintd lets go).
pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(8, async |mut out| {
        let mut tx = out.clone();
        let end = match tokio::time::timeout(MOST, listen(&mut tx)).await {
            Ok(e) => e,
            Err(_) => Event::Asleep,
        };
        let _ = out.send(end).await;
    })
}

/// Check fingers until one matches, too many miss, or the reader stops; the last event.
async fn listen(out: &mut iced::futures::channel::mpsc::Sender<Event>) -> Event {
    if !has("fprintd-verify") {
        return Event::Unavailable;
    }
    let Some(fingers) = fingers().await else { return Event::Unavailable };
    // which finger is next, and how many have missed since the last full miss
    let mut next = 0;
    let mut tried = 0;
    let mut misses = 0;
    // checks in a row that never got as far as a finger (fprintd starting, or its reader
    // failing to start: fprintd tries it afresh once it has been left alone half a minute)
    let mut dead = 0;
    loop {
        let finger = fingers.get(next).map(String::as_str);
        match verify_once(out, finger).await {
            Outcome::Match => {
                if let Some(f) = finger {
                    let _ = std::fs::create_dir_all(tern_common::cache_dir());
                    let _ = std::fs::write(last_finger_file(), f);
                }
                return Event::Match;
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
                    return Event::GaveUp;
                }
                let _ = out.send(Event::NoMatch).await;
                tokio::time::sleep(Duration::from_millis(600)).await;
            }
            // trying again at once only keeps a hot reader hot: let it rest
            Outcome::Disconnected => return Event::Resting,
            Outcome::Ended(true) => dead = 0,
            Outcome::Ended(false) => {
                dead += 1;
                if dead >= 3 {
                    return Event::Resting;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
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
