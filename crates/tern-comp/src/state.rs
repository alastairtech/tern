use std::{ffi::OsString, sync::Arc, time::Instant};

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, element::solid::SolidColorBuffer, gles::GlesRenderer},
        winit::WinitGraphicsBackend,
    },
    desktop::{PopupManager, Space, Window, WindowSurfaceType, layer_map_for_output},
    input::{Seat, SeatState, keyboard::XkbConfig},
    output::Output,
    reexports::{
        calloop::{EventLoop, Interest, LoopSignal, Mode, PostAction, generic::Generic},
        wayland_server::{
            Display, DisplayHandle,
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        dmabuf::{DmabufGlobal, DmabufState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::{
            wlr_layer::{Layer, WlrLayerShellState},
            xdg::{XdgShellState, decoration::XdgDecorationState},
        },
        shm::ShmState,
        socket::ListeningSocketSource,
        viewporter::ViewporterState,
        fractional_scale::FractionalScaleManagerState,
    },
};

use crate::layout::Layout;

/// Which modifier drives Tern's bindings. Nested, the host compositor keeps Super,
/// so Alt is used instead (as niri does).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKey {
    Super,
    Alt,
}

#[derive(Debug, Clone, Copy)]
pub struct Anim {
    pub from: f64,
    pub to: f64,
    pub start: Instant,
    pub ms: f64,
}

impl Anim {
    pub fn value(&self) -> f64 {
        let t = (self.start.elapsed().as_secs_f64() * 1000.0 / self.ms).clamp(0.0, 1.0);
        // ease-out cubic
        let e = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * e
    }
    pub fn done(&self) -> bool {
        self.start.elapsed().as_secs_f64() * 1000.0 >= self.ms
    }
}

/// The Super+Tab window grid. Real windows are scaled from their tiles into grid cells.
#[derive(Debug, Default)]
pub struct Switcher {
    pub open: bool,
    pub windows: Vec<Window>,
    pub selected: usize,
    pub anim: Option<Anim>,
    /// Progress 0 (tiles) .. 1 (grid), kept after the animation ends.
    pub progress: f64,
}

pub struct Tern {
    pub start_time: Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,
    pub loop_signal: LoopSignal,

    pub space: Space<Window>,
    pub layout: Layout,
    pub mru: Vec<Window>,
    pub switcher: Switcher,
    pub mod_key: ModKey,
    /// Keycodes whose press was taken by a binding; their release is swallowed too.
    pub suppressed: Vec<u32>,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    pub viewporter_state: ViewporterState,
    pub fractional_scale_state: FractionalScaleManagerState,
    pub dmabuf: Option<(DmabufState, DmabufGlobal)>,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Tern>,
    pub data_device_state: DataDeviceState,
    pub popups: PopupManager,
    pub seat: Seat<Self>,

    // backend (nested for now)
    pub backend: Option<WinitGraphicsBackend<GlesRenderer>>,
    pub output: Option<Output>,
    pub damage_tracker: Option<OutputDamageTracker>,
    pub scrim: SolidColorBuffer,
    pub ring: [SolidColorBuffer; 4],
}

impl Tern {
    pub fn new(event_loop: &mut EventLoop<Tern>, display: Display<Self>) -> Self {
        let dh = display.handle();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
        let layer_shell_state = WlrLayerShellState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let viewporter_state = ViewporterState::new::<Self>(&dh);
        let fractional_scale_state = FractionalScaleManagerState::new::<Self>(&dh);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "seat0");
        seat.add_keyboard(XkbConfig::default(), 400, 30).expect("keyboard");
        seat.add_pointer();

        let socket_name = Self::listen(display, event_loop);
        let mod_key = match std::env::var("TERN_MOD").as_deref() {
            Ok("super") => ModKey::Super,
            _ => ModKey::Alt,
        };

        Self {
            start_time: Instant::now(),
            socket_name,
            display_handle: dh,
            loop_signal: event_loop.get_signal(),
            space: Space::default(),
            layout: Layout::default(),
            mru: Vec::new(),
            switcher: Switcher::default(),
            mod_key,
            suppressed: Vec::new(),
            compositor_state,
            xdg_shell_state,
            xdg_decoration_state,
            layer_shell_state,
            shm_state,
            viewporter_state,
            fractional_scale_state,
            dmabuf: None,
            output_manager_state,
            seat_state,
            data_device_state,
            popups: PopupManager::default(),
            seat,
            backend: None,
            output: None,
            damage_tracker: None,
            scrim: SolidColorBuffer::default(),
            ring: Default::default(),
        }
    }

    fn listen(display: Display<Tern>, event_loop: &mut EventLoop<Tern>) -> OsString {
        let socket = ListeningSocketSource::new_auto().expect("wayland socket");
        let name = socket.socket_name().to_os_string();
        let handle = event_loop.handle();
        handle
            .insert_source(socket, |stream, _, state| {
                if let Err(e) = state.display_handle.insert_client(stream, Arc::new(ClientState::default())) {
                    tracing::warn!("client rejected: {e}");
                }
            })
            .expect("socket source");
        handle
            .insert_source(Generic::new(display, Interest::READ, Mode::Level), |_, display, state| {
                // SAFETY: the display is not dropped while the loop runs.
                unsafe { display.get_mut().dispatch_clients(state).unwrap() };
                Ok(PostAction::Continue)
            })
            .expect("display source");
        name
    }

    pub fn output(&self) -> Option<&Output> {
        self.output.as_ref()
    }

    /// Surface under the pointer: overlay/top layers, then windows, then bottom/background layers.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.output()?;
        let map = layer_map_for_output(output);
        let layer_hit = |layer: Layer| {
            map.layer_under(layer, pos).and_then(|l| {
                let geo = map.layer_geometry(l)?;
                l.surface_under(pos - geo.loc.to_f64(), WindowSurfaceType::ALL)
                    .map(|(s, p)| (s, (p + geo.loc).to_f64()))
            })
        };
        if self.switcher.open {
            return layer_hit(Layer::Overlay).or_else(|| layer_hit(Layer::Top));
        }
        layer_hit(Layer::Overlay)
            .or_else(|| layer_hit(Layer::Top))
            .or_else(|| {
                self.space.element_under(pos).and_then(|(w, loc)| {
                    w.surface_under(pos - loc.to_f64(), WindowSurfaceType::ALL).map(|(s, p)| (s, (p + loc).to_f64()))
                })
            })
            .or_else(|| layer_hit(Layer::Bottom))
            .or_else(|| layer_hit(Layer::Background))
    }

    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<Window> {
        self.space.elements().find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface)).cloned()
    }

    pub fn request_redraw(&self) {
        if let Some(b) = &self.backend {
            b.window().request_redraw();
        }
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

/// Start a program, reaping it in the background.
pub fn spawn(prog: &str, args: &[String]) {
    use std::os::unix::process::CommandExt;
    match std::process::Command::new(prog).args(args).process_group(0).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => tracing::warn!("could not start {prog}: {e}"),
    }
}
