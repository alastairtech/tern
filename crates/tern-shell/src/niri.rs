//! What niri says about its workspaces and windows, for the overview: where each window is on
//! the screen (for the zoom), which workspace it is on and where in that workspace's columns (for
//! the workspace previews), and moving windows between workspaces. Read from niri's socket
//! ($NIRI_SOCKET); without niri there is nothing, and the overview does without.
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// A window as niri places it, in logical pixels from the output's top left.
#[derive(Debug, Clone, Default)]
pub struct Placed {
    /// niri's id for it.
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub workspace: Option<u64>,
    /// Its top left on the screen, when it is in view.
    pub pos: Option<(f32, f32)>,
    pub size: (f32, f32),
    /// Column and place in the column (from 1), when it is tiled.
    pub cell: Option<(usize, usize)>,
    /// The tile it's in (the window and its border).
    pub tile: (f32, f32),
}

/// A workspace, on one output.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub id: u64,
    pub idx: u8,
    /// The output it's on ("DP-2").
    pub output: String,
    pub name: Option<String>,
    /// The one showing on the output.
    pub active: bool,
    /// No windows on it.
    pub empty: bool,
}

/// Names Tern gives the workspaces it adds (niri keeps named workspaces when they're empty).
/// Shown by number, as niri's own are.
pub const NAME_PREFIX: &str = "tern-";

impl Workspace {
    /// What to call it: its own name, else its number.
    pub fn label(&self) -> String {
        match &self.name {
            Some(n) if !n.starts_with(NAME_PREFIX) => n.clone(),
            _ => self.idx.to_string(),
        }
    }
}

impl Snapshot {
    /// An output's workspaces, in order.
    pub fn on(&self, output: &str) -> Vec<Workspace> {
        on(&self.workspaces, output)
    }
}

/// The workspaces on one output, in order.
pub fn on(spaces: &[Workspace], output: &str) -> Vec<Workspace> {
    spaces.iter().filter(|w| w.output == output).cloned().collect()
}

/// Monitors in the order they sit: top to bottom where they overlap side to side (stacked),
/// else left to right.
fn order(a: &Screen, b: &Screen) -> std::cmp::Ordering {
    let overlap = (a.pos.0 as f32) < b.pos.0 as f32 + b.size.0 && (b.pos.0 as f32) < a.pos.0 as f32 + a.size.0;
    if overlap { a.pos.1.cmp(&b.pos.1).then(a.pos.0.cmp(&b.pos.0)) } else { a.pos.0.cmp(&b.pos.0).then(a.pos.1.cmp(&b.pos.1)) }
}

/// A monitor: its connector, a name to show, and its size and place in the layout.
#[derive(Debug, Clone, Default)]
pub struct Screen {
    pub name: String,
    /// "LG Ultra HD", or "Built-in display".
    pub label: String,
    pub size: (f32, f32),
    pub pos: (i32, i32),
    pub scale: f32,
}

impl Screen {
    fn new(o: &Output) -> Screen {
        let builtin = ["eDP", "LVDS", "DSI"].iter().any(|p| o.name.starts_with(p));
        // some panels report only a code ("0x0665") as their model
        let model = o.model.trim();
        let label = if builtin {
            "Built-in display".to_string()
        } else if !model.is_empty() && !model.starts_with("0x") && model != "Unknown" {
            model.to_string()
        } else if !o.make.trim().is_empty() && o.make != "Unknown" {
            o.make.trim().to_string()
        } else {
            o.name.clone()
        };
        let l = o.logical.as_ref();
        Screen {
            name: o.name.clone(),
            label,
            size: l.map_or((0.0, 0.0), |l| (l.width as f32, l.height as f32)),
            pos: l.map_or((0, 0), |l| (l.x, l.y)),
            scale: l.map_or(1.0, |l| l.scale as f32),
        }
    }
}

/// The spare workspace in an output's list (see [`Snapshot::spare`]).
pub fn spare(spaces: &[Workspace]) -> Option<&Workspace> {
    spaces.last().filter(|w| w.empty && w.name.is_none())
}

/// The windows, every output's workspaces (by output, in the order they sit, then in order), the
/// outputs, and the size of the focused one.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub windows: Vec<Placed>,
    pub workspaces: Vec<Workspace>,
    pub screens: Vec<Screen>,
    pub output: Option<(f32, f32)>,
    /// The focused output's name.
    pub focused: Option<String>,
}

#[derive(Deserialize)]
struct Win {
    id: u64,
    title: Option<String>,
    app_id: Option<String>,
    workspace_id: Option<u64>,
    layout: Option<Layout>,
}

#[derive(Deserialize)]
struct Layout {
    pos_in_scrolling_layout: Option<(usize, usize)>,
    tile_size: (f64, f64),
    tile_pos_in_workspace_view: Option<(f64, f64)>,
    window_size: (i32, i32),
    window_offset_in_tile: (f64, f64),
}

#[derive(Deserialize)]
struct Ws {
    id: u64,
    idx: u8,
    name: Option<String>,
    output: Option<String>,
    is_active: bool,
    active_window_id: Option<u64>,
}

#[derive(Deserialize)]
struct Output {
    name: String,
    #[serde(default)]
    make: String,
    #[serde(default)]
    model: String,
    logical: Option<Logical>,
}

#[derive(Deserialize)]
struct Logical {
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    width: u32,
    height: u32,
    #[serde(default = "one")]
    scale: f64,
}

fn one() -> f64 {
    1.0
}


/// Send one request (JSON) and read the one-line answer.
async fn send(req: &str) -> Option<serde_json::Value> {
    let path = std::env::var_os("NIRI_SOCKET")?;
    let mut s = tokio::net::UnixStream::connect(path).await.ok()?;
    s.write_all(req.as_bytes()).await.ok()?;
    s.write_all(b"\n").await.ok()?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).await.ok()?;
    serde_json::from_str(&line).ok()
}

/// The monitors that are on (connector and area), asked without waiting long: for where UniBar
/// goes, at start and once a second after.
pub fn screens_now() -> Vec<(String, f32)> {
    let ask = || -> Option<Vec<(String, f32)>> {
        let outs: std::collections::HashMap<String, Output> = serde_json::from_value(request_now("Outputs")?).ok()?;
        let mut list: Vec<Screen> = outs.values().filter(|o| o.logical.is_some()).map(Screen::new).collect();
        list.sort_by(order);
        Some(list.into_iter().map(|s| (s.name, s.size.0 * s.size.1)).collect())
    };
    ask().unwrap_or_default()
}

/// The monitor in use (its connector), asked without waiting long.
pub fn focused_output_now() -> Option<String> {
    let o: Output = serde_json::from_value(request_now("FocusedOutput")?).ok()?;
    Some(o.name)
}

/// One request by name, without waiting more than a moment, and its answer under that name.
fn request_now(name: &str) -> Option<serde_json::Value> {
    use std::io::{BufRead, Write};
    let path = std::env::var_os("NIRI_SOCKET")?;
    let mut sock = std::os::unix::net::UnixStream::connect(path).ok()?;
    sock.set_read_timeout(Some(std::time::Duration::from_millis(200))).ok()?;
    sock.write_all(format!("\"{name}\"\n").as_bytes()).ok()?;
    let mut line = String::new();
    std::io::BufReader::new(sock).read_line(&mut line).ok()?;
    let mut v: serde_json::Value = serde_json::from_str(&line).ok()?;
    Some(v.get_mut("Ok")?.get_mut(name)?.take())
}

/// One request by name (such as "Windows"), and its answer under that name.
async fn request<T: DeserializeOwned>(name: &str) -> Option<T> {
    let mut v = send(&format!("\"{name}\"")).await?;
    serde_json::from_value(v.get_mut("Ok")?.get_mut(name)?.take()).ok()
}

/// The windows and workspaces. Quick (a local socket), but given up on after a moment so the
/// overview never waits on it.
pub async fn snapshot() -> Snapshot {
    let ask = async {
        let (wins, spaces, out, outs) =
            tokio::join!(request::<Vec<Win>>("Windows"), request::<Vec<Ws>>("Workspaces"), request::<Option<Output>>("FocusedOutput"), request::<std::collections::HashMap<String, Output>>("Outputs"));
        let (wins, spaces) = (wins?, spaces?);
        let out = out.flatten();
        let name = out.as_ref().map(|o| o.name.clone());
        // the outputs left to right (then top to bottom), and each one's workspaces in order
        let mut screens: Vec<Screen> = outs.unwrap_or_default().values().map(Screen::new).collect();
        screens.sort_by(order);
        let rank = |o: &str| screens.iter().position(|s| s.name == o).unwrap_or(usize::MAX);
        let mut all: Vec<Workspace> = spaces
            .iter()
            .filter_map(|w| Some(Workspace { id: w.id, idx: w.idx, output: w.output.clone()?, name: w.name.clone(), active: w.is_active, empty: w.active_window_id.is_none() }))
            .collect();
        all.sort_by_key(|w| (rank(&w.output), w.idx));
        // windows have places on the workspace showing on each output (in that output's coordinates)
        let shown: Vec<u64> = all.iter().filter(|w| w.active).map(|w| w.id).collect();
        let windows = wins
            .into_iter()
            .filter_map(|w| {
                let l = w.layout?;
                let pos = l
                    .tile_pos_in_workspace_view
                    .filter(|_| w.workspace_id.is_some_and(|id| shown.contains(&id)))
                    .map(|(x, y)| ((x + l.window_offset_in_tile.0) as f32, (y + l.window_offset_in_tile.1) as f32));
                Some(Placed {
                    id: w.id,
                    app_id: w.app_id.unwrap_or_default(),
                    title: w.title.unwrap_or_default(),
                    workspace: w.workspace_id,
                    pos,
                    size: (l.window_size.0 as f32, l.window_size.1 as f32),
                    cell: l.pos_in_scrolling_layout,
                    tile: (l.tile_size.0 as f32, l.tile_size.1 as f32),
                })
            })
            .collect();
        let output = out.and_then(|o| o.logical).map(|l| (l.width as f32, l.height as f32));
        Some(Snapshot { windows, workspaces: all, screens, output, focused: name })
    };
    tokio::time::timeout(std::time::Duration::from_millis(150), ask).await.ok().flatten().unwrap_or_default()
}

/// Move a window to a workspace, leaving the focus where it is.
pub async fn move_to_workspace(window: u64, workspace: u64) {
    send(&format!(r#"{{"Action":{{"MoveWindowToWorkspace":{{"window_id":{window},"reference":{{"Id":{workspace}}},"focus":false}}}}}}"#)).await;
}

/// Make sure `output` has at least `n` workspaces besides niri's spare, by naming the spare
/// (niri then keeps it, and makes a new spare after it) until it does.
pub async fn ensure_workspaces(output: &str, n: usize) {
    for _ in 0..8 {
        let mine = snapshot().await.on(output);
        let kept = mine.len() - usize::from(spare(&mine).is_some());
        let Some(spare) = spare(&mine).filter(|_| kept < n) else { return };
        let name = format!("{NAME_PREFIX}{}", spare.id);
        send(&format!(r#"{{"Action":{{"SetWorkspaceName":{{"name":{},"workspace":{{"Id":{}}}}}}}}}"#, serde_json::Value::String(name), spare.id)).await;
    }
}

/// Move a window to a new workspace placed after the first `n`: keep `n` workspaces, then move
/// it to the spare (which niri then keeps, as it isn't empty).
pub async fn move_to_new_workspace(window: u64, output: &str, n: usize) {
    ensure_workspaces(output, n).await;
    if let Some(spare) = spare(&snapshot().await.on(output)) {
        move_to_workspace(window, spare.id).await;
    }
}

/// Take an empty workspace away: drop its name so niri doesn't keep it, and if it's showing go
/// to `then` first (niri removes an empty workspace once it isn't showing).
pub async fn remove_workspace(ws: Workspace, then: Option<u64>) {
    if ws.active {
        if let Some(t) = then {
            focus_workspace(t).await;
        }
    }
    if ws.name.is_some() {
        send(&format!(r#"{{"Action":{{"UnsetWorkspaceName":{{"reference":{{"Id":{}}}}}}}}}"#, ws.id)).await;
    }
}

/// Let the focused app's keyboard shortcut inhibitor have the keys, or take them back.
pub async fn toggle_shortcuts_inhibit() {
    send(r#"{"Action":{"ToggleKeyboardShortcutsInhibit":{}}}"#).await;
}

/// Show a workspace.
pub async fn focus_workspace(workspace: u64) {
    send(&format!(r#"{{"Action":{{"FocusWorkspace":{{"reference":{{"Id":{workspace}}}}}}}}}"#)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str, pos: (i32, i32), size: (f32, f32)) -> Screen {
        Screen { name: name.into(), label: String::new(), size, pos, scale: 1.0 }
    }

    #[test]
    fn monitors_in_the_order_they_sit() {
        let names = |mut v: Vec<Screen>| {
            v.sort_by(order);
            v.into_iter().map(|s| s.name).collect::<Vec<_>>()
        };
        // side by side: left to right
        assert_eq!(names(vec![screen("b", (1920, 0), (2560.0, 1440.0)), screen("a", (0, 0), (1920.0, 1080.0))]), ["a", "b"]);
        // stacked, a little off centre: top to bottom
        assert_eq!(names(vec![screen("low", (358, 1440), (1920.0, 1080.0)), screen("top", (0, 0), (2560.0, 1440.0))]), ["top", "low"]);
        assert_eq!(names(vec![screen("low", (0, 1440), (1920.0, 1080.0)), screen("top", (300, 0), (2560.0, 1440.0))]), ["top", "low"]);
    }
}
