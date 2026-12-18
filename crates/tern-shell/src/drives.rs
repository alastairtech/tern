//! Removable drives (USB sticks and disks, SD cards, discs) through UDisks2: what's plugged in,
//! mounting new ones as they arrive, and unmounting and powering them off so they can be pulled
//! out safely. UDisks' polkit rules let the active local session do all of this without a password.
//!
//! Nothing is mounted while the screen is locked: a drive plugged in then waits until it's
//! unlocked, so a stranger's stick can't reach the filesystem drivers behind your back.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const DEST: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FS: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";

/// One filesystem on a removable drive (a stick with two partitions is two of these).
#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    /// Its block device's object path, which mounting and unmounting go through.
    pub path: String,
    /// The drive it's on.
    pub drive: String,
    /// Its label, else the drive's maker and model, else its size.
    pub name: String,
    /// What it is: "USB drive", "SD card", "Disc"…
    pub kind: &'static str,
    pub size: u64,
    /// Where it's mounted, if it is.
    pub mount: Option<String>,
    /// The drive can be powered off (most USB ones), or its media ejected (discs).
    pub power_off: bool,
    pub eject: bool,
    /// The kernel's device, for messages: /dev/sdb1.
    pub device: String,
}

#[derive(Debug, Clone)]
pub enum Event {
    /// Everything plugged in now.
    Volumes(Vec<Volume>),
    /// Mounted by itself on being plugged in.
    Mounted(Volume),
    /// Couldn't mount a new one.
    Failed(String, String),
}

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

async fn objects(conn: &zbus::Connection) -> Option<Objects> {
    let reply = conn.call_method(Some(DEST), ROOT, Some("org.freedesktop.DBus.ObjectManager"), "GetManagedObjects", &()).await.ok()?;
    reply.body().deserialize::<Objects>().ok()
}

fn get<'a>(props: &'a HashMap<String, OwnedValue>, k: &str) -> Option<&'a OwnedValue> {
    props.get(k)
}
fn flag(props: &HashMap<String, OwnedValue>, k: &str) -> bool {
    get(props, k).and_then(|v| bool::try_from(v).ok()).unwrap_or(false)
}
fn string(props: &HashMap<String, OwnedValue>, k: &str) -> String {
    get(props, k).and_then(|v| <&str>::try_from(v).ok().map(str::to_string)).unwrap_or_default()
}
fn path(props: &HashMap<String, OwnedValue>, k: &str) -> String {
    get(props, k).and_then(|v| zbus::zvariant::ObjectPath::try_from(&**v).ok().map(|p| p.to_string())).unwrap_or_default()
}
fn number(props: &HashMap<String, OwnedValue>, k: &str) -> u64 {
    get(props, k).and_then(|v| u64::try_from(v).ok()).unwrap_or(0)
}
/// A bytestring (`ay`), without its trailing NUL.
fn bytes(v: &OwnedValue) -> Option<String> {
    let b: Vec<u8> = v.try_clone().ok()?.try_into().ok()?;
    Some(String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default()).into_owned())
}
fn mount_points(props: &HashMap<String, OwnedValue>) -> Vec<String> {
    let Some(v) = get(props, "MountPoints") else { return Vec::new() };
    let Ok(list) = Vec::<Vec<u8>>::try_from(v.try_clone().unwrap_or_else(|_| OwnedValue::from(0u8))) else { return Vec::new() };
    list.into_iter().map(|b| String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default()).into_owned()).filter(|s| !s.is_empty()).collect()
}

/// "16 GB": a size as drives are sold (powers of 1000).
pub fn size(b: u64) -> String {
    let b = b as f64;
    if b >= 1e12 {
        format!("{:.1} TB", b / 1e12)
    } else if b >= 1e9 {
        format!("{:.0} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", b / 1e3)
    }
}

/// The removable filesystems in UDisks' objects, and which of them it wants mounted by itself.
fn volumes(objs: &Objects) -> Vec<(Volume, bool)> {
    let mut out = Vec::new();
    for (p, ifaces) in objs {
        let (Some(block), Some(fs)) = (ifaces.get(BLOCK), ifaces.get(FS)) else { continue };
        // UDisks marks internal disks as system ones, and anything not to show as ignored
        if flag(block, "HintSystem") || flag(block, "HintIgnore") {
            continue;
        }
        let drive_path = path(block, "Drive");
        let Some(drive) = objs.iter().find(|(dp, _)| dp.as_str() == drive_path).and_then(|(_, i)| i.get(DRIVE)) else { continue };
        let bus = string(drive, "ConnectionBus");
        let media = string(drive, "Media");
        let kind = if media.starts_with("optical") || flag(drive, "Optical") {
            "Disc"
        } else if media.starts_with("flash_sd") || media.starts_with("flash") && bus != "usb" || bus == "sdio" {
            "SD card"
        } else if bus == "usb" {
            "USB drive"
        } else {
            "Drive"
        };
        let label = string(block, "IdLabel");
        let model = [string(drive, "Vendor"), string(drive, "Model")].into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        let size_b = number(block, "Size");
        let name = if !label.trim().is_empty() {
            label.trim().to_string()
        } else if !model.is_empty() {
            model
        } else {
            format!("{} {}", size(size_b), kind.to_lowercase())
        };
        let device = get(block, "PreferredDevice").and_then(bytes).or_else(|| get(block, "Device").and_then(bytes)).unwrap_or_default();
        let v = Volume {
            path: p.to_string(),
            drive: drive_path,
            name,
            kind,
            size: size_b,
            mount: mount_points(fs).into_iter().next(),
            power_off: flag(drive, "CanPowerOff"),
            eject: flag(drive, "Ejectable") && flag(drive, "MediaRemovable"),
            device,
        };
        out.push((v, flag(block, "HintAuto")));
    }
    out.sort_by(|a, b| a.0.drive.cmp(&b.0.drive).then(a.0.path.cmp(&b.0.path)));
    out
}

/// Is the screen locked? Tern's lock screen, or logind's word for another one.
async fn locked() -> bool {
    let pgrep = tokio::process::Command::new("sh").args(["-c", r#"pgrep -u "$(id -u)" -r D,R,S,T -x tern-lock >/dev/null"#]).status().await.is_ok_and(|s| s.success());
    if pgrep {
        return true;
    }
    let out = tokio::process::Command::new("loginctl").args(["show-session", "self", "-p", "LockedHint", "--value"]).output().await;
    out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "yes")
}

async fn call(path: &str, iface: &str, method: &str) -> Result<OwnedValue, String> {
    let conn = zbus::Connection::system().await.map_err(|e| e.to_string())?;
    let opts: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
    let reply = conn.call_method(Some(DEST), path, Some(iface), method, &(opts,)).await.map_err(|e| nice_error(&e))?;
    Ok(reply.body().deserialize::<OwnedValue>().unwrap_or_else(|_| OwnedValue::from(0u8)))
}

/// UDisks' errors, said plainly.
fn nice_error(e: &zbus::Error) -> String {
    let s = e.to_string();
    if s.contains("DeviceBusy") || s.contains("target is busy") {
        "It's in use: close the files and windows open from it, then try again".into()
    } else if s.contains("NotAuthorized") {
        "Not allowed (polkit refused it)".into()
    } else if s.contains("NotMounted") {
        "It isn't mounted".into()
    } else {
        s.rsplit(": ").next().unwrap_or(&s).trim().to_string()
    }
}

/// Mount a volume; where it went.
pub async fn mount(path: String) -> Result<String, String> {
    let v = call(&path, FS, "Mount").await?;
    Ok(<&str>::try_from(&v).map(str::to_string).unwrap_or_default())
}

/// Unmount every volume on a drive, then power it off (or eject its disc) so it can be pulled
/// out. Which of them are on the drive is looked up again, so a second partition isn't left behind.
pub async fn remove(drive: String) -> Result<(), String> {
    let conn = zbus::Connection::system().await.map_err(|e| e.to_string())?;
    let objs = objects(&conn).await.ok_or("UDisks isn't running")?;
    let on_it: Vec<Volume> = volumes(&objs).into_iter().map(|(v, _)| v).filter(|v| v.drive == drive).collect();
    for v in on_it.iter().filter(|v| v.mount.is_some()) {
        call(&v.path, FS, "Unmount").await?;
    }
    let first = on_it.first();
    if first.is_some_and(|v| v.power_off) {
        call(&drive, DRIVE, "PowerOff").await?;
    } else if first.is_some_and(|v| v.eject) {
        call(&drive, DRIVE, "Eject").await?;
    }
    Ok(())
}

/// Just unmount one volume (drives that can't be powered off).
pub async fn unmount(path: String) -> Result<(), String> {
    call(&path, FS, "Unmount").await.map(|_| ())
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(16, async |mut out| {
        let Ok(conn) = zbus::Connection::system().await else { return std::future::pending().await };
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender(DEST).map(|b| b.build());
        let Ok(rule) = rule else { return std::future::pending().await };
        let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &conn, Some(64)).await else {
            eprintln!("tern-shell: can't watch UDisks, so drives won't show in the bar");
            return std::future::pending().await;
        };
        // what was there when the shell started isn't mounted by itself (you may have unmounted it)
        let mut seen: HashSet<String> = HashSet::new();
        let mut first = true;
        // new ones waiting for the screen to be unlocked
        let mut waiting: Vec<String> = Vec::new();
        loop {
            let Some(objs) = objects(&conn).await else {
                // UDisks starts on demand: wait for it
                if signals.next().await.is_none() {
                    return;
                }
                continue;
            };
            let all = volumes(&objs);
            let now: HashSet<String> = all.iter().map(|(v, _)| v.path.clone()).collect();
            if !first {
                for (v, auto) in &all {
                    if !seen.contains(&v.path) && *auto && v.mount.is_none() {
                        waiting.push(v.path.clone());
                    }
                }
            }
            first = false;
            waiting.retain(|p| now.contains(p));
            seen = now;
            let _ = out.send(Event::Volumes(all.iter().map(|(v, _)| v.clone()).collect())).await;

            if !waiting.is_empty() && !crate::config::Config::load().drives_automount {
                waiting.clear();
            }
            if !waiting.is_empty() && !locked().await {
                for p in std::mem::take(&mut waiting) {
                    let Some((v, _)) = all.iter().find(|(v, _)| v.path == p) else { continue };
                    match mount(p.clone()).await {
                        Ok(at) => {
                            let _ = out.send(Event::Mounted(Volume { mount: Some(at), ..v.clone() })).await;
                        }
                        // mounted already (by a file manager, say): nothing to say
                        Err(e) if e.contains("AlreadyMounted") || e.contains("already mounted") => {}
                        Err(e) => {
                            let _ = out.send(Event::Failed(v.name.clone(), e)).await;
                        }
                    }
                }
                // the mounts change the list
                continue;
            }
            // wait for UDisks to change something (a burst of signals counts once), or, with a
            // drive waiting for the screen to unlock, look again in a moment
            let next = async {
                let got = signals.next().await;
                while tokio::time::timeout(Duration::from_millis(250), signals.next()).await.is_ok_and(|s| s.is_some()) {}
                got
            };
            if waiting.is_empty() {
                if next.await.is_none() {
                    return;
                }
            } else {
                tokio::select! {
                    s = next => if s.is_none() { return },
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size(15_931_539_456), "16 GB");
        assert_eq!(size(1_000_204_886_016), "1.0 TB");
        assert_eq!(size(512_000_000), "512 MB");
    }

    /// Talks to the real UDisks: run by hand with `--ignored` to see what it finds.
    #[tokio::test]
    #[ignore]
    async fn lists_volumes() {
        let conn = zbus::Connection::system().await.unwrap();
        let objs = objects(&conn).await.unwrap();
        println!("{} objects", objs.len());
        for (v, auto) in volumes(&objs) {
            println!("{v:?} auto={auto}");
        }
    }
}
