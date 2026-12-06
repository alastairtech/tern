//! Open windows (wlr-foreign-toplevel-management) and workspaces (ext-workspace-v1).
//!
//! This is a standard protocol (niri, sway, Hyprland and later tern-comp all speak it),
//! so the shell does not depend on any one compositor. A dedicated thread owns the
//! Wayland connection and pushes snapshots to iced; activation goes back through
//! [`Toplevels::activate`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use iced::futures::SinkExt;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self as wgroup, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self as wsh, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{self as wsm, ExtWorkspaceManagerV1},
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub key: u32,
    pub name: String,
    pub active: bool,
    pub urgent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub id: u32,
    pub title: String,
    pub app_id: String,
    pub activated: bool,
}

/// Handle the UI keeps to act on windows.
#[derive(Clone)]
pub struct Toplevels {
    conn: Connection,
    seat: Option<WlSeat>,
    handles: Arc<Mutex<HashMap<u32, ZwlrForeignToplevelHandleV1>>>,
    workspaces: Arc<Mutex<(Option<ExtWorkspaceManagerV1>, HashMap<u32, ExtWorkspaceHandleV1>)>>,
}

impl std::fmt::Debug for Toplevels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Toplevels")
    }
}

impl Toplevels {
    pub fn activate(&self, id: u32) {
        let Some(seat) = &self.seat else { return };
        if let Some(h) = self.handles.lock().unwrap().get(&id) {
            h.activate(seat);
            let _ = self.conn.flush();
        }
    }

    /// Ask the window to close (as its own close button would).
    pub fn close(&self, id: u32) {
        if let Some(h) = self.handles.lock().unwrap().get(&id) {
            h.close();
            let _ = self.conn.flush();
        }
    }

    pub fn activate_workspace(&self, key: u32) {
        let g = self.workspaces.lock().unwrap();
        if let (Some(mgr), Some(ws)) = (&g.0, g.1.get(&key)) {
            ws.activate();
            mgr.commit();
            let _ = self.conn.flush();
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Toplevels),
    /// Most recently activated first.
    Windows(Vec<Window>),
    /// Workspaces of the first workspace group (one output), in order.
    Workspaces(Vec<Workspace>),
    Unavailable(String),
}

struct Pending {
    handle: ZwlrForeignToplevelHandleV1,
    win: Window,
    last_active: u64,
}

struct WsEntry {
    handle: ExtWorkspaceHandleV1,
    name: String,
    coords: Vec<u32>,
    state: u32,
}

struct State {
    tops: Vec<Pending>,
    clock: u64,
    dirty: bool,
    groups: Vec<(ExtWorkspaceGroupHandleV1, Vec<ExtWorkspaceHandleV1>)>,
    spaces: Vec<WsEntry>,
    ws_dirty: bool,
}

impl State {
    fn snapshot(&self) -> Vec<Window> {
        let mut v: Vec<&Pending> = self.tops.iter().collect();
        v.sort_by(|a, b| b.last_active.cmp(&a.last_active));
        v.into_iter().map(|p| p.win.clone()).collect()
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlSeat, ()> for State {
    fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(state: &mut Self, _: &ZwlrForeignToplevelManagerV1, event: manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let manager::Event::Toplevel { toplevel } = event {
            let id = toplevel.id().protocol_id();
            state.tops.push(Pending {
                handle: toplevel,
                win: Window { id, title: String::new(), app_id: String::new(), activated: false },
                last_active: 0,
            });
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(state: &mut Self, proxy: &ZwlrForeignToplevelHandleV1, event: handle::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(idx) = state.tops.iter().position(|p| &p.handle == proxy) else { return };
        match event {
            handle::Event::Title { title } => state.tops[idx].win.title = title,
            handle::Event::AppId { app_id } => state.tops[idx].win.app_id = app_id,
            handle::Event::State { state: raw } => {
                let activated = raw
                    .chunks_exact(4)
                    .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
                    .any(|s| s == handle::State::Activated as u32);
                if activated && !state.tops[idx].win.activated {
                    state.clock += 1;
                    state.tops[idx].last_active = state.clock;
                }
                state.tops[idx].win.activated = activated;
            }
            handle::Event::Done => state.dirty = true,
            handle::Event::Closed => {
                let p = state.tops.remove(idx);
                p.handle.destroy();
                state.dirty = true;
            }
            _ => {}
        }
    }
}

impl State {
    fn workspaces(&self) -> Vec<Workspace> {
        let Some((_, members)) = self.groups.first() else { return vec![] };
        let mut list: Vec<&WsEntry> = self.spaces.iter().filter(|w| members.contains(&w.handle)).collect();
        list.sort_by(|a, b| a.coords.cmp(&b.coords).then(a.name.cmp(&b.name)));
        list.into_iter()
            .map(|w| Workspace {
                key: w.handle.id().protocol_id(),
                name: w.name.clone(),
                active: w.state & 1 != 0,
                urgent: w.state & 2 != 0,
            })
            .collect()
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for State {
    fn event(state: &mut Self, _: &ExtWorkspaceManagerV1, event: wsm::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wsm::Event::WorkspaceGroup { workspace_group } => state.groups.push((workspace_group, vec![])),
            wsm::Event::Workspace { workspace } => {
                state.spaces.push(WsEntry { handle: workspace, name: String::new(), coords: vec![], state: 0 })
            }
            wsm::Event::Done => state.ws_dirty = true,
            _ => {}
        }
    }

    event_created_child!(State, ExtWorkspaceManagerV1, [
        wsm::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        wsm::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for State {
    fn event(state: &mut Self, proxy: &ExtWorkspaceGroupHandleV1, event: wgroup::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(g) = state.groups.iter_mut().find(|(h, _)| h == proxy) else { return };
        match event {
            wgroup::Event::WorkspaceEnter { workspace } => g.1.push(workspace),
            wgroup::Event::WorkspaceLeave { workspace } => g.1.retain(|w| w != &workspace),
            wgroup::Event::Removed => {
                proxy.destroy();
                state.groups.retain(|(h, _)| h != proxy);
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for State {
    fn event(state: &mut Self, proxy: &ExtWorkspaceHandleV1, event: wsh::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(w) = state.spaces.iter_mut().find(|w| &w.handle == proxy) else { return };
        match event {
            wsh::Event::Name { name } => w.name = name,
            wsh::Event::Coordinates { coordinates } => {
                w.coords = coordinates.chunks_exact(4).map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect()
            }
            wsh::Event::State { state: st } => w.state = st.into_result().map(|s| s.bits()).unwrap_or(0),
            wsh::Event::Removed => {
                proxy.destroy();
                state.spaces.retain(|w| &w.handle != proxy);
                for g in &mut state.groups {
                    g.1.retain(|w| w != proxy);
                }
            }
            _ => {}
        }
    }
}

/// Stream of window events for an iced subscription.
pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(32, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
        std::thread::Builder::new()
            .name("tern-toplevels".into())
            .spawn(move || {
                if let Err(e) = run(&tx) {
                    let _ = tx.send(Event::Unavailable(e));
                }
            })
            .expect("spawn toplevel thread");
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
    })
}

fn run(tx: &tokio::sync::mpsc::UnboundedSender<Event>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let mgr: ZwlrForeignToplevelManagerV1 = globals
        .bind(&qh, 1..=3, ())
        .map_err(|_| "compositor has no wlr-foreign-toplevel-management".to_string())?;
    let _ = mgr;
    let seat: Option<WlSeat> = globals.bind(&qh, 1..=7, ()).ok();
    let ws_mgr: Option<ExtWorkspaceManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    if ws_mgr.is_none() {
        eprintln!("tern-shell: compositor has no ext-workspace-v1; workspaces hidden");
    }

    let handles: Arc<Mutex<HashMap<u32, ZwlrForeignToplevelHandleV1>>> = Default::default();
    let workspaces = Arc::new(Mutex::new((ws_mgr, HashMap::new())));
    let _ = tx.send(Event::Ready(Toplevels { conn: conn.clone(), seat, handles: handles.clone(), workspaces: workspaces.clone() }));

    let mut state = State { tops: Vec::new(), clock: 0, dirty: false, groups: vec![], spaces: vec![], ws_dirty: false };
    loop {
        queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
        if state.dirty {
            state.dirty = false;
            *handles.lock().unwrap() = state.tops.iter().map(|p| (p.win.id, p.handle.clone())).collect();
            if tx.send(Event::Windows(state.snapshot())).is_err() {
                return Ok(());
            }
        }
        if state.ws_dirty {
            state.ws_dirty = false;
            workspaces.lock().unwrap().1 = state.spaces.iter().map(|w| (w.handle.id().protocol_id(), w.handle.clone())).collect();
            if tx.send(Event::Workspaces(state.workspaces())).is_err() {
                return Ok(());
            }
        }
    }
}
