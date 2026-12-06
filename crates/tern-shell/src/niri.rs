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

/// A workspace on the output the overview is on.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub id: u64,
    pub idx: u8,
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
    /// niri's own spare: the empty, unnamed workspace it always keeps last.
    pub fn spare(&self) -> Option<&Workspace> {
        spare(&self.workspaces)
    }
}

/// The spare workspace in an output's list (see [`Snapshot::spare`]).
pub fn spare(spaces: &[Workspace]) -> Option<&Workspace> {
    spaces.last().filter(|w| w.empty && w.name.is_none())
}

/// The windows, the output's workspaces in order, and the output's size.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub windows: Vec<Placed>,
    pub workspaces: Vec<Workspace>,
    pub output: Option<(f32, f32)>,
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
    logical: Option<Logical>,
}

#[derive(Deserialize)]
struct Logical {
    width: u32,
    height: u32,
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

/// One request by name (such as "Windows"), and its answer under that name.
async fn request<T: DeserializeOwned>(name: &str) -> Option<T> {
    let mut v = send(&format!("\"{name}\"")).await?;
    serde_json::from_value(v.get_mut("Ok")?.get_mut(name)?.take()).ok()
}

/// The windows and workspaces. Quick (a local socket), but given up on after a moment so the
/// overview never waits on it.
pub async fn snapshot() -> Snapshot {
    let ask = async {
        let (wins, spaces, out) = tokio::join!(request::<Vec<Win>>("Windows"), request::<Vec<Ws>>("Workspaces"), request::<Option<Output>>("FocusedOutput"));
        let (wins, spaces) = (wins?, spaces?);
        let out = out.flatten();
        let name = out.as_ref().map(|o| o.name.clone());
        // the workspaces on the output the overview opens on, and the one showing there
        let mut mine: Vec<Workspace> = spaces
            .iter()
            .filter(|w| w.output.is_some() && w.output == name)
            .map(|w| Workspace { id: w.id, idx: w.idx, name: w.name.clone(), active: w.is_active, empty: w.active_window_id.is_none() })
            .collect();
        mine.sort_by_key(|w| w.idx);
        let shown = mine.iter().find(|w| w.active).map(|w| w.id);
        let windows = wins
            .into_iter()
            .filter_map(|w| {
                let l = w.layout?;
                let pos = l
                    .tile_pos_in_workspace_view
                    .filter(|_| shown.is_some() && w.workspace_id == shown)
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
        Some(Snapshot { windows, workspaces: mine, output })
    };
    tokio::time::timeout(std::time::Duration::from_millis(150), ask).await.ok().flatten().unwrap_or_default()
}

/// Move a window to a workspace, leaving the focus where it is.
pub async fn move_to_workspace(window: u64, workspace: u64) {
    send(&format!(r#"{{"Action":{{"MoveWindowToWorkspace":{{"window_id":{window},"reference":{{"Id":{workspace}}},"focus":false}}}}}}"#)).await;
}

/// Make sure the output has at least `n` workspaces besides niri's spare, by naming the spare
/// (niri then keeps it, and makes a new spare after it) until it does.
pub async fn ensure_workspaces(n: usize) {
    for _ in 0..8 {
        let snap = snapshot().await;
        let kept = snap.workspaces.len() - usize::from(snap.spare().is_some());
        let Some(spare) = snap.spare().filter(|_| kept < n) else { return };
        let name = format!("{NAME_PREFIX}{}", spare.id);
        send(&format!(r#"{{"Action":{{"SetWorkspaceName":{{"name":{},"workspace":{{"Id":{}}}}}}}}}"#, serde_json::Value::String(name), spare.id)).await;
    }
}

/// Move a window to a new workspace placed after the first `n`: keep `n` workspaces, then move
/// it to the spare (which niri then keeps, as it isn't empty).
pub async fn move_to_new_workspace(window: u64, n: usize) {
    ensure_workspaces(n).await;
    if let Some(spare) = snapshot().await.spare() {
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

/// Show a workspace.
pub async fn focus_workspace(workspace: u64) {
    send(&format!(r#"{{"Action":{{"FocusWorkspace":{{"reference":{{"Id":{workspace}}}}}}}}}"#)).await;
}
