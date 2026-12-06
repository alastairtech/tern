//! Idle timers (ext-idle-notify-v1): the compositor says when you've been idle for a while and
//! when you're back. tern-shell uses them to lock, turn the displays off and suspend, as the
//! Power page sets. Apps that inhibit idle (a video playing) hold them off, as they should.

use std::sync::mpsc;

use iced::futures::SinkExt;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_callback::WlCallback, wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self as note, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

/// What a timer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lock,
    MonitorsOff,
    /// Displays off a while after locking (armed when the lock screen starts).
    AfterLock,
    Suspend,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Idle),
    Idled(Kind),
    Unavailable(String),
}

enum Cmd {
    /// Replace every timer: (what, seconds). Zero seconds leaves that one off.
    Set(Vec<(Kind, u32)>),
    /// Start one timer again from now (for after-lock, when the lock screen starts).
    Rearm(Kind, u32),
}

/// Handle the UI keeps to change the timers.
#[derive(Clone)]
pub struct Idle {
    tx: mpsc::Sender<Cmd>,
    conn: Connection,
    qh: QueueHandle<State>,
}

impl std::fmt::Debug for Idle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Idle")
    }
}

impl Idle {
    pub fn set(&self, timers: Vec<(Kind, u32)>) {
        let _ = self.tx.send(Cmd::Set(timers));
        self.wake();
    }

    pub fn rearm(&self, kind: Kind, secs: u32) {
        let _ = self.tx.send(Cmd::Rearm(kind, secs));
        self.wake();
    }

    fn wake(&self) {
        self.conn.display().sync(&self.qh, ());
        let _ = self.conn.flush();
    }
}

struct State {
    notifier: ExtIdleNotifierV1,
    seat: WlSeat,
    timers: Vec<(Kind, ExtIdleNotificationV1)>,
    out: tokio::sync::mpsc::UnboundedSender<Event>,
}

impl State {
    fn add(&mut self, kind: Kind, secs: u32, qh: &QueueHandle<State>) {
        if secs > 0 {
            let n = self.notifier.get_idle_notification(secs.saturating_mul(1000), &self.seat, qh, kind);
            self.timers.push((kind, n));
        }
    }

    fn remove(&mut self, kind: Kind) {
        self.timers.retain(|(k, n)| {
            if *k == kind {
                n.destroy();
            }
            *k != kind
        });
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlSeat, ()> for State {
    fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlCallback, ()> for State {
    fn event(_: &mut Self, _: &WlCallback, _: <WlCallback as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ExtIdleNotifierV1, ()> for State {
    fn event(_: &mut Self, _: &ExtIdleNotifierV1, _: <ExtIdleNotifierV1 as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ExtIdleNotificationV1, Kind> for State {
    fn event(state: &mut Self, _: &ExtIdleNotificationV1, event: note::Event, kind: &Kind, _: &Connection, _: &QueueHandle<Self>) {
        // coming back needs nothing: niri turns the displays on at the first input
        if let note::Event::Idled = event {
            let _ = state.out.send(Event::Idled(*kind));
        }
    }
}

fn run(out: tokio::sync::mpsc::UnboundedSender<Event>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let notifier: ExtIdleNotifierV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| "the compositor has no ext-idle-notify, so nothing happens when idle".to_string())?;
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).map_err(|_| "no seat".to_string())?;
    let (tx, rx) = mpsc::channel::<Cmd>();
    let _ = out.send(Event::Ready(Idle { tx, conn: conn.clone(), qh: qh.clone() }));
    let mut state = State { notifier, seat, timers: Vec::new(), out };
    loop {
        queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Set(timers) => {
                    for (_, n) in state.timers.drain(..) {
                        n.destroy();
                    }
                    for (kind, secs) in timers {
                        state.add(kind, secs, &qh);
                    }
                }
                Cmd::Rearm(kind, secs) => {
                    state.remove(kind);
                    state.add(kind, secs, &qh);
                }
            }
        }
        let _ = conn.flush();
        if state.out.is_closed() {
            return Ok(());
        }
    }
}

/// Stream of idle events for an iced subscription.
pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(16, async |mut out| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
        std::thread::Builder::new()
            .name("tern-idle".into())
            .spawn(move || {
                if let Err(e) = run(tx.clone()) {
                    let _ = tx.send(Event::Unavailable(e));
                }
            })
            .expect("spawn idle thread");
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
    })
}
