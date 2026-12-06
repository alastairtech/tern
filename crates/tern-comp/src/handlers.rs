//! Wayland protocol handlers and the window-management glue around them.

use smithay::{
    backend::{allocator::dmabuf::Dmabuf, renderer::{ImportDma, utils::on_commit_buffer_handler}},
    delegate_compositor, delegate_data_device, delegate_dmabuf, delegate_layer_shell, delegate_output, delegate_seat,
    delegate_shm, delegate_xdg_decoration, delegate_xdg_shell,
    desktop::{LayerSurface, PopupKind, Window, WindowSurfaceType, find_popup_root_surface, layer_map_for_output},
    input::{Seat, SeatHandler, SeatState, pointer::CursorImageStatus},
    output::Output,
    reexports::{
        wayland_protocols::xdg::{decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode, shell::server::xdg_toplevel},
        wayland_server::{
            Client, Resource,
            protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface},
        },
    },
    utils::{SERIAL_COUNTER, Serial},
    wayland::{
        buffer::BufferHandler,
        compositor::{CompositorClientState, CompositorHandler, CompositorState, get_parent, is_sync_subsurface, with_states},
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        output::OutputHandler,
        selection::{
            SelectionHandler,
            data_device::{ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler, set_data_device_focus},
        },
        shell::{
            wlr_layer::{KeyboardInteractivity, Layer, LayerSurface as WlrLayerSurface, LayerSurfaceCachedState, LayerSurfaceData, WlrLayerShellHandler, WlrLayerShellState},
            xdg::{
                PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState, XdgToplevelSurfaceData,
                decoration::XdgDecorationHandler,
            },
        },
        shm::{ShmHandler, ShmState},
    },
};

use crate::state::{ClientState, Tern};

// ---------------------------------------------------------------- window management

impl Tern {
    /// Recompute tile positions and sizes and tell clients.
    pub fn arrange(&mut self) {
        let Some(output) = self.output().cloned() else { return };
        let area = layer_map_for_output(&output).non_exclusive_zone();
        let focused = self.layout.focused().cloned();
        for (window, rect) in self.layout.arrange(area) {
            let Some(toplevel) = window.toplevel() else { continue };
            toplevel.with_pending_state(|s| {
                s.size = Some(rect.size);
                s.states.set(xdg_toplevel::State::TiledLeft);
                s.states.set(xdg_toplevel::State::TiledRight);
                s.states.set(xdg_toplevel::State::TiledTop);
                s.states.set(xdg_toplevel::State::TiledBottom);
            });
            window.set_activated(Some(&window) == focused.as_ref());
            if toplevel.is_initial_configure_sent() {
                toplevel.send_pending_configure();
            }
            let offset = window.geometry().loc;
            self.space.map_element(window.clone(), rect.loc - offset, false);
        }
        self.request_redraw();
    }

    /// The tile rectangle a window currently occupies (may be off screen).
    pub fn tile_rect(&self, window: &Window) -> Option<smithay::utils::Rectangle<i32, smithay::utils::Logical>> {
        let loc = self.space.element_location(window)?;
        let mut geo = window.geometry();
        geo.loc += loc;
        Some(geo)
    }

    pub fn focus_window(&mut self, window: &Window) {
        self.layout.focus_window(window);
        self.mru.retain(|w| w != window);
        self.mru.insert(0, window.clone());
        self.arrange();
        self.refocus();
    }

    /// Keyboard focus: an exclusive layer surface (search, switcher pane) wins; otherwise the focused tile.
    pub fn refocus(&mut self) {
        let serial = SERIAL_COUNTER.next_serial();
        let target = self.exclusive_layer().or_else(|| {
            if self.switcher.open { None } else { self.layout.focused().and_then(|w| w.toplevel().map(|t| t.wl_surface().clone())) }
        });
        if let Some(kb) = self.seat.get_keyboard() {
            if kb.current_focus() != target {
                kb.set_focus(self, target, serial);
            }
        }
    }

    fn exclusive_layer(&self) -> Option<WlSurface> {
        let output = self.output()?;
        let map = layer_map_for_output(output);
        map.layers()
            .filter(|l| matches!(l.layer(), Layer::Overlay | Layer::Top))
            .find(|l| {
                with_states(l.wl_surface(), |s| {
                    s.cached_state.get::<LayerSurfaceCachedState>().current().keyboard_interactivity == KeyboardInteractivity::Exclusive
                })
            })
            .map(|l| l.wl_surface().clone())
    }

    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else { return };
        let Some(window) = self.window_for_surface(&root) else { return };
        let (Some(output), Some(win_geo)) = (self.output(), self.space.element_geometry(&window)) else { return };
        let Some(mut target) = self.space.output_geometry(output) else { return };
        target.loc -= smithay::desktop::get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= win_geo.loc;
        popup.with_pending_state(|s| s.geometry = s.positioner.get_unconstrained_geometry(target));
    }
}

// ---------------------------------------------------------------- compositor / buffers

impl CompositorHandler for Tern {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_for_surface(&root) {
                window.on_commit();
            }
        }

        // First commit of a toplevel: send its tiled size.
        if let Some(window) = self.window_for_surface(surface) {
            let sent = with_states(surface, |s| s.data_map.get::<XdgToplevelSurfaceData>().unwrap().lock().unwrap().initial_configure_sent);
            if !sent {
                window.toplevel().unwrap().send_configure();
            }
        }

        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(xdg)) = self.popups.find_popup(surface) {
            if !xdg.is_initial_configure_sent() {
                let _ = xdg.send_configure();
            }
        }

        // Layer surfaces (UniBar, search, ...)
        if let Some(output) = self.output().cloned() {
            let mut map = layer_map_for_output(&output);
            if map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL).is_some() {
                let sent = with_states(surface, |s| s.data_map.get::<LayerSurfaceData>().unwrap().lock().unwrap().initial_configure_sent);
                map.arrange();
                if !sent {
                    map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL).unwrap().layer_surface().send_configure();
                }
                drop(map);
                self.arrange();
                self.refocus();
            }
        }
        self.request_redraw();
    }
}

impl BufferHandler for Tern {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Tern {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl DmabufHandler for Tern {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf.as_mut().expect("dmabuf").0
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let ok = self.backend.as_mut().is_some_and(|b| b.renderer().import_dmabuf(&dmabuf, None).is_ok());
        if ok {
            let _ = notifier.successful::<Tern>();
        } else {
            notifier.failed();
        }
    }
}

delegate_compositor!(Tern);
delegate_shm!(Tern);
delegate_dmabuf!(Tern);

// ---------------------------------------------------------------- seat / selection / output

impl SeatHandler for Tern {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Tern> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _: &Seat<Self>, _: CursorImageStatus) {}

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|s| self.display_handle.get_client(s.id()).ok());
        set_data_device_focus(&self.display_handle, seat, client);
    }
}

impl SelectionHandler for Tern {
    type SelectionUserData = ();
}

impl DataDeviceHandler for Tern {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for Tern {}
impl ServerDndGrabHandler for Tern {}
impl OutputHandler for Tern {}

delegate_seat!(Tern);
delegate_data_device!(Tern);
delegate_output!(Tern);

// ---------------------------------------------------------------- xdg-shell

impl XdgShellHandler for Tern {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window.clone(), (0, 0), false);
        self.layout.add(window.clone());
        self.focus_window(&window);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let Some(window) = self.window_for_surface(surface.wl_surface()) else { return };
        self.layout.remove(&window);
        self.space.unmap_elem(&window);
        self.mru.retain(|w| w != &window);
        self.switcher.windows.retain(|w| w != &window);
        self.switcher.selected = self.switcher.selected.min(self.switcher.windows.len().saturating_sub(1));
        // focus the most recently used remaining window
        if let Some(next) = self.mru.first().cloned() {
            self.layout.focus_window(&next);
        }
        self.arrange();
        self.refocus();
    }

    fn new_popup(&mut self, surface: PopupSurface, _: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|s| {
            s.geometry = positioner.get_geometry();
            s.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    // Tiling: clients can't move or resize themselves.
    fn move_request(&mut self, _: ToplevelSurface, _: wl_seat::WlSeat, _: Serial) {}
    fn resize_request(&mut self, _: ToplevelSurface, _: wl_seat::WlSeat, _: Serial, _: xdg_toplevel::ResizeEdge) {}
    fn grab(&mut self, _: PopupSurface, _: wl_seat::WlSeat, _: Serial) {}
}

delegate_xdg_shell!(Tern);

/// Tell clients to drop their own title bars (like niri's prefer-no-csd).
impl XdgDecorationHandler for Tern {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
    }
    fn request_mode(&mut self, toplevel: ToplevelSurface, _: DecorationMode) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }
    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.request_mode(toplevel, DecorationMode::ServerSide);
    }
}

delegate_xdg_decoration!(Tern);

// ---------------------------------------------------------------- layer-shell

impl WlrLayerShellHandler for Tern {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(&mut self, surface: WlrLayerSurface, wl_output: Option<wl_output::WlOutput>, _: Layer, namespace: String) {
        let Some(output) = wl_output.as_ref().and_then(Output::from_resource).or_else(|| self.output().cloned()) else { return };
        let mut map = layer_map_for_output(&output);
        if let Err(e) = map.map_layer(&LayerSurface::new(surface, namespace)) {
            tracing::warn!("layer surface rejected: {e}");
        }
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        if let Some(output) = self.output().cloned() {
            let mut map = layer_map_for_output(&output);
            let layer = map.layers().find(|l| l.layer_surface() == &surface).cloned();
            if let Some(layer) = layer {
                map.unmap_layer(&layer);
            }
        }
        self.arrange();
        self.refocus();
    }
}

delegate_layer_shell!(Tern);

// ---------------------------------------------------------------- viewporter / fractional scale (iced needs both)

impl smithay::wayland::fractional_scale::FractionalScaleHandler for Tern {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let scale = self.output().map(|o| o.current_scale().fractional_scale()).unwrap_or(1.0);
        with_states(&surface, |states| {
            smithay::wayland::fractional_scale::with_fractional_scale(states, |fs| fs.set_preferred_scale(scale));
        });
    }
}

smithay::delegate_viewporter!(Tern);
smithay::delegate_fractional_scale!(Tern);
