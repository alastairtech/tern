//! Screen recordings, made by wf-recorder (niri lends it the screen through wlr-screencopy):
//! the screen, the focused window's part of it, or an area picked with slurp. Saved as MP4 in
//! ~/Videos/Recordings, encoded on the GPU (VAAPI) where it can be, else by x264.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::screenshot::Kind;

/// A recording under way.
#[derive(Debug, Clone)]
pub struct Recording {
    pub file: PathBuf,
    pub started: Instant,
    pid: u32,
    /// wf-recorder, until `ended` takes it to wait on.
    child: Arc<Mutex<Option<tokio::process::Child>>>,
}

/// Where recordings go: Recordings in the Videos folder.
pub fn folder() -> PathBuf {
    let videos = std::process::Command::new("xdg-user-dir")
        .arg("VIDEOS")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_absolute() && p.as_os_str() != std::env::var_os("HOME").unwrap_or_default());
    videos.unwrap_or_else(|| Path::new(&std::env::var("HOME").unwrap_or_default()).join("Videos")).join("Recordings")
}

fn installed(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

fn log_file() -> PathBuf {
    tern_common::cache_dir().join("record.log")
}

/// The last lines wf-recorder wrote, to say why it stopped.
fn log_tail() -> String {
    let log = std::fs::read_to_string(log_file()).unwrap_or_default();
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].join("\n")
}

async fn niri_json(what: &str) -> Option<Value> {
    let out = tokio::process::Command::new("niri").args(["msg", "-j", what]).output().await.ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// The focused window's place on the screens, as wf-recorder's `-g` takes it ("x,y wxh",
/// logical pixels across all the screens), from niri's window, workspaces and outputs.
fn window_geometry(window: &Value, workspaces: &Value, outputs: &Value) -> Option<String> {
    let layout = &window["layout"];
    let pair = |v: &Value| Some((v[0].as_f64()?, v[1].as_f64()?));
    let (tx, ty) = pair(&layout["tile_pos_in_workspace_view"])?;
    let (ox, oy) = pair(&layout["window_offset_in_tile"]).unwrap_or((0.0, 0.0));
    let (w, h) = pair(&layout["window_size"])?;
    let ws = window["workspace_id"].as_u64()?;
    let output = workspaces.as_array()?.iter().find(|w| w["id"].as_u64() == Some(ws))?["output"].as_str()?;
    let logical = &outputs[output]["logical"];
    let (sx, sy) = (logical["x"].as_f64()?, logical["y"].as_f64()?);
    Some(format!("{},{} {}x{}", (sx + tx + ox).round(), (sy + ty + oy).round(), w.round(), h.round()))
}

/// What to record, as wf-recorder's arguments. Err("") when the pick was cancelled.
async fn target(kind: Kind) -> Result<Vec<String>, String> {
    match kind {
        Kind::Screen => {
            let out = niri_json("focused-output").await;
            let name = out.as_ref().and_then(|o| o["name"].as_str()).ok_or("niri didn't say which screen is in use")?;
            Ok(vec!["-o".into(), name.into()])
        }
        Kind::Window => {
            let (w, ws, outs) = (niri_json("focused-window").await, niri_json("workspaces").await, niri_json("outputs").await);
            let g = match (w, ws, outs) {
                (Some(w), Some(ws), Some(o)) => window_geometry(&w, &ws, &o),
                _ => None,
            };
            Ok(vec!["-g".into(), g.ok_or("There's no window to record")?])
        }
        Kind::Area => {
            if !installed("slurp") {
                return Err("Picking an area needs slurp: sudo pacman -S slurp".into());
            }
            let out = tokio::process::Command::new("slurp").output().await.map_err(|e| e.to_string())?;
            let g = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !out.status.success() || g.is_empty() {
                return Err(String::new());
            }
            Ok(vec!["-g".into(), g])
        }
    }
}

/// The sound going to the speakers: the default output's monitor.
async fn speakers() -> Option<String> {
    let out = tokio::process::Command::new("pactl").arg("get-default-sink").output().await.ok()?;
    let sink = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!sink.is_empty()).then(|| format!("{sink}.monitor"))
}

/// Start recording, after `delay` (for menus to get out of the way). Err("") when the area
/// pick was cancelled; else Err says why it couldn't.
pub async fn start(kind: Kind, sound: bool, delay: Duration) -> Result<Recording, String> {
    tokio::time::sleep(delay).await;
    if !installed("wf-recorder") {
        return Err("Screen recording needs wf-recorder: sudo pacman -S wf-recorder slurp".into());
    }
    let what = target(kind).await?;
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    let file = dir.join(format!("Recording {}.mp4", chrono::Local::now().format("%Y-%m-%d %H.%M.%S")));
    let mut args = what;
    args.extend(["-y".into(), "-f".into(), file.to_string_lossy().into_owned()]);
    if sound && let Some(monitor) = speakers().await {
        args.push(format!("--audio={monitor}"));
    }
    // the GPU's encoder where there is one; x264 when it won't start
    let gpu = Path::new("/dev/dri/renderD128");
    let mut tries: Vec<Vec<&str>> = vec![];
    if gpu.exists() {
        tries.push(vec!["-c", "h264_vaapi", "-d", "/dev/dri/renderD128"]);
    }
    tries.push(vec!["-c", "libx264", "-x", "yuv420p", "-p", "preset=veryfast", "-p", "crf=23"]);
    for codec in tries {
        let log = std::fs::File::create(log_file()).map_err(|e| e.to_string())?;
        let mut child = tokio::process::Command::new("wf-recorder")
            .args(&args)
            .args(&codec)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log)
            .spawn()
            .map_err(|e| format!("Couldn't start wf-recorder: {e}"))?;
        // still going after a moment: it's recording
        if tokio::time::timeout(Duration::from_millis(1200), child.wait()).await.is_err() {
            let pid = child.id().unwrap_or(0);
            return Ok(Recording { file, started: Instant::now(), pid, child: Arc::new(Mutex::new(Some(child))) });
        }
        let _ = std::fs::remove_file(&file);
    }
    Err(format!("wf-recorder stopped: {}", log_tail()))
}

/// Stop: wf-recorder finishes the file on an interrupt.
pub fn stop(r: &Recording) {
    if r.pid > 0 {
        // SAFETY: plain syscall on our own child (still there: `ended` hasn't reaped it)
        unsafe { libc::kill(r.pid as i32, libc::SIGINT) };
    }
}

/// When the recording ends (stopped, or wf-recorder gave up): the file, or why there's none.
pub async fn ended(r: Recording) -> (PathBuf, Result<(), String>) {
    let child = r.child.lock().ok().and_then(|mut c| c.take());
    if let Some(mut child) = child {
        let _ = child.wait().await;
    }
    let size = std::fs::metadata(&r.file).map(|m| m.len()).unwrap_or(0);
    // under a second's worth of MP4 is a header and no pictures
    if size > 2048 {
        return (r.file, Ok(()));
    }
    let _ = std::fs::remove_file(&r.file);
    (r.file, Err(format!("Nothing was recorded. {}", log_tail()).trim().to_string()))
}

/// m:ss (or h:mm:ss).
pub fn elapsed(since: Instant) -> String {
    let s = since.elapsed().as_secs();
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_window_on_its_screen() {
        let window = serde_json::json!({"workspace_id": 3, "layout": {"tile_pos_in_workspace_view": [7.0, 46.0], "window_offset_in_tile": [2.0, 2.0], "window_size": [1265, 1383]}});
        let workspaces = serde_json::json!([{"id": 1, "output": "eDP-1"}, {"id": 3, "output": "DP-2"}]);
        let outputs = serde_json::json!({"eDP-1": {"logical": {"x": 358, "y": 1440}}, "DP-2": {"logical": {"x": 100, "y": 0}}});
        assert_eq!(window_geometry(&window, &workspaces, &outputs).as_deref(), Some("109,48 1265x1383"));
        // not on screen (scrolled away): nothing to record
        let hidden = serde_json::json!({"workspace_id": 3, "layout": {"tile_pos_in_workspace_view": null, "window_size": [10, 10]}});
        assert_eq!(window_geometry(&hidden, &workspaces, &outputs), None);
    }

    #[test]
    fn says_how_long() {
        assert_eq!(elapsed(Instant::now()), "0:00");
        assert_eq!(elapsed(Instant::now() - Duration::from_secs(3725)), "1:02:05");
    }
}
