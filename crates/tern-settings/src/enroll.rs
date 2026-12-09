//! Adding and removing your fingerprints through fprintd on the system bus, so Tern Settings
//! can guide you through it in a dialog. fprintd asks polkit before either (your own password,
//! remembered for a while), and Tern's shell shows that password prompt: the calls allow
//! interactive authorisation for it.

use iced::futures::{SinkExt, StreamExt};
use zbus::proxy::MethodFlags;
use zbus::zvariant::OwnedObjectPath;

const FPRINT: &str = "net.reactivated.Fprint";
const DEVICE: &str = "net.reactivated.Fprint.Device";

/// What the reader says while a finger is added.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// fprintd is asking polkit, which may show Tern's password prompt.
    Asking,
    /// Ready: this many good touches (or swipes, on a swipe reader) make a fingerprint.
    Ready { stages: u32, swipe: bool },
    /// One good touch.
    Passed,
    /// That touch didn't count: why, in a few words.
    Retry(String),
    Done,
    Failed(String),
}

async fn device(conn: &zbus::Connection) -> zbus::Result<zbus::Proxy<'static>> {
    let manager = zbus::Proxy::new(conn, FPRINT, "/net/reactivated/Fprint/Manager", "net.reactivated.Fprint.Manager").await?;
    let path: OwnedObjectPath = manager.call("GetDefaultDevice", &()).await?;
    zbus::Proxy::new(conn, FPRINT, path, DEVICE).await
}

/// A call polkit may stop to ask your password for. Each takes one string (Claim's "" is
/// whoever is asking).
async fn ask(dev: &zbus::Proxy<'_>, method: &str, arg: &str) -> zbus::Result<()> {
    dev.call_with_flags::<_, _, ()>(method, MethodFlags::AllowInteractiveAuth.into(), &(arg,)).await?;
    Ok(())
}

/// Add `finger` (fprintd's name, like "right-index-finger") for you. Dropping the stream
/// drops the bus connection, and fprintd then stops and lets go of the reader.
pub fn add(finger: String) -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(16, async move |mut out| {
        let end = match run(&finger, &mut out).await {
            Ok(e) => e,
            Err(e) => Event::Failed(error_text(&e)),
        };
        let _ = out.send(end).await;
    })
}

async fn run(finger: &str, out: &mut iced::futures::channel::mpsc::Sender<Event>) -> zbus::Result<Event> {
    let conn = zbus::Connection::system().await?;
    let dev = device(&conn).await?;
    let stages = dev.get_property::<i32>("num-enroll-stages").await.unwrap_or(0).max(1) as u32;
    let swipe = dev.get_property::<String>("scan-type").await.is_ok_and(|t| t == "swipe");
    let _ = out.send(Event::Asking).await;
    // "" is whoever is asking: you
    ask(&dev, "Claim", "").await?;
    let mut status = dev.receive_signal("EnrollStatus").await?;
    if let Err(e) = ask(&dev, "EnrollStart", finger).await {
        let _ = dev.call::<_, _, ()>("Release", &()).await;
        return Err(e);
    }
    let _ = out.send(Event::Ready { stages, swipe }).await;
    let mut end = Event::Failed("The reader stopped answering".into());
    while let Some(sig) = status.next().await {
        let Ok((what, done)) = sig.body().deserialize::<(String, bool)>() else { continue };
        match what.as_str() {
            "enroll-completed" => {
                end = Event::Done;
                break;
            }
            "enroll-stage-passed" => {
                let _ = out.send(Event::Passed).await;
            }
            other if !done => {
                let _ = out.send(Event::Retry(retry_text(other).into())).await;
            }
            other => {
                end = Event::Failed(fail_text(other).into());
                break;
            }
        }
    }
    let _ = dev.call::<_, _, ()>("EnrollStop", &()).await;
    let _ = dev.call::<_, _, ()>("Release", &()).await;
    Ok(end)
}

/// Remove `finger` of yours.
pub async fn remove(finger: String) -> Result<(), String> {
    async {
        let conn = zbus::Connection::system().await?;
        let dev = device(&conn).await?;
        ask(&dev, "Claim", "").await?;
        let r = ask(&dev, "DeleteEnrolledFinger", &finger).await;
        let _ = dev.call::<_, _, ()>("Release", &()).await;
        r
    }
    .await
    .map_err(|e| error_text(&e))
}

fn retry_text(status: &str) -> &'static str {
    match status {
        "enroll-swipe-too-short" => "Too quick: swipe more slowly",
        "enroll-finger-not-centered" => "Not centred: put your finger in the middle of the reader",
        "enroll-remove-and-retry" => "Lift your finger and touch again",
        _ => "That touch didn't read: try again",
    }
}

fn fail_text(status: &str) -> &'static str {
    match status {
        "enroll-duplicate" => "That finger is already added (perhaps as a different finger)",
        "enroll-data-full" => "The reader has no room for another fingerprint",
        "enroll-disconnected" => "The reader was disconnected",
        _ => "The reader couldn't add this finger",
    }
}

fn error_text(e: &zbus::Error) -> String {
    let s = e.to_string();
    if s.contains("PermissionDenied") || s.contains("NotAuthorized") || s.contains("AuthenticationFailed") {
        "Not allowed: the password wasn't confirmed".into()
    } else if s.contains("AlreadyInUse") {
        "Something else is using the reader: close it and try again".into()
    } else if s.contains("NoSuchDevice") || s.contains("ServiceUnknown") {
        "No fingerprint reader found".into()
    } else {
        format!("fprintd: {s}")
    }
}
