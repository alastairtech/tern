//! Unlocking with a fingerprint, alongside the password: Tern asks fprintd itself (through
//! `fprintd-verify`), so nothing needs adding to the PAM configuration. A match unlocks; after
//! a few misses it stops and leaves the password.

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

async fn verify_once(out: &mut iced::futures::channel::mpsc::Sender<Event>) -> Outcome {
    let child = tokio::process::Command::new("fprintd-verify").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn();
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
        let mut misses = 0;
        // checks that ended without a verdict in a row (the reader may be busy after resume)
        let mut dead = 0;
        loop {
            match verify_once(&mut out).await {
                Outcome::Match => {
                    let _ = out.send(Event::Match).await;
                    return;
                }
                Outcome::NoMatch => {
                    misses += 1;
                    dead = 0;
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
