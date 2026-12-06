//! A fingerprint as a yes: while a permission prompt is open, fprintd checks a finger on the
//! reader, and a match answers Allow. fprintd lets the active session's user verify their own
//! fingerprints without a password.

use iced::futures::{SinkExt, StreamExt};
use zbus::zvariant::OwnedObjectPath;

const FPRINT: &str = "net.reactivated.Fprint";
const DEVICE: &str = "net.reactivated.Fprint.Device";
/// Tries before giving up (each failed touch is one).
const TRIES: u32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Ready: touch the reader.
    Waiting,
    /// That finger didn't match, or the touch wasn't read; try again.
    Again(String),
    Matched,
    /// No reader, no fingerprints, or too many tries: only the buttons answer.
    Off,
}

/// Check fingers until one matches or the stream is dropped (dropping the connection with it
/// lets fprintd release the reader).
pub fn verify() -> impl iced::futures::Stream<Item = Step> {
    iced::stream::channel(8, async |mut out| {
        let step = run(&mut out).await;
        let _ = out.send(step.unwrap_or(Step::Off)).await;
    })
}

async fn run(out: &mut iced::futures::channel::mpsc::Sender<Step>) -> zbus::Result<Step> {
    let conn = zbus::Connection::system().await?;
    let manager = zbus::Proxy::new(&conn, FPRINT, "/net/reactivated/Fprint/Manager", "net.reactivated.Fprint.Manager").await?;
    let path: OwnedObjectPath = manager.call("GetDefaultDevice", &()).await?;
    let dev = zbus::Proxy::new(&conn, FPRINT, path, DEVICE).await?;
    // none enrolled is an error from fprintd
    let fingers: Vec<String> = dev.call("ListEnrolledFingers", &("",)).await?;
    if fingers.is_empty() {
        return Ok(Step::Off);
    }
    dev.call::<_, _, ()>("Claim", &("",)).await?;
    let mut status = dev.receive_signal("VerifyStatus").await?;
    let mut result = Step::Off;
    'tries: for _ in 0..TRIES {
        dev.call::<_, _, ()>("VerifyStart", &("any",)).await?;
        let _ = out.send(Step::Waiting).await;
        while let Some(sig) = status.next().await {
            let Ok((what, done)) = sig.body().deserialize::<(String, bool)>() else { continue };
            match what.as_str() {
                "verify-match" => {
                    result = Step::Matched;
                    let _ = dev.call::<_, _, ()>("VerifyStop", &()).await;
                    break 'tries;
                }
                "verify-disconnected" | "verify-unknown-error" => break 'tries,
                other => {
                    let _ = out.send(Step::Again(retry_text(other).into())).await;
                }
            }
            if done {
                let _ = dev.call::<_, _, ()>("VerifyStop", &()).await;
                continue 'tries;
            }
        }
        break;
    }
    let _ = dev.call::<_, _, ()>("Release", &()).await;
    Ok(result)
}

fn retry_text(status: &str) -> &'static str {
    match status {
        "verify-no-match" => "Not a match. Try again",
        "verify-swipe-too-short" => "Too quick. Try again",
        "verify-finger-not-centered" => "Put your finger in the middle of the reader",
        "verify-remove-and-retry" => "Lift your finger and try again",
        _ => "Try again",
    }
}
