//! Nested backend: tern-comp runs in a window on the host compositor.

use std::time::Duration;

use smithay::{
    backend::{
        egl::EGLDevice,
        renderer::{ImportDma, damage::OutputDamageTracker, gles::GlesRenderer},
        winit::{self, WinitEvent},
    },
    desktop::layer_map_for_output,
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::Transform,
    wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState},
};

use crate::{render::CLEAR, state::Tern};

pub fn init(event_loop: &mut EventLoop<Tern>, state: &mut Tern) -> Result<(), Box<dyn std::error::Error>> {
    let (mut backend, winit) = winit::init::<GlesRenderer>()?;
    let mode = Mode { size: backend.window_size(), refresh: 60_000 };
    let output = Output::new(
        "winit".into(),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "Tern".into(), model: "Nested".into() },
    );
    let _global = output.create_global::<Tern>(&state.display_handle);
    output.change_current_state(Some(mode), Some(Transform::Flipped180), None, Some((0, 0).into()));
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));

    // GPU clients (EGL/Vulkan) need linux-dmabuf; Mesa wants v4 feedback.
    let formats = backend.renderer().dmabuf_formats();
    let node = EGLDevice::device_for_display(backend.renderer().egl_context().display()).ok().and_then(|d| d.try_get_render_node().ok().flatten());
    let mut dmabuf_state = DmabufState::new();
    let global = match node.and_then(|n| DmabufFeedbackBuilder::new(n.dev_id(), formats.clone()).build().ok()) {
        Some(feedback) => dmabuf_state.create_global_with_default_feedback::<Tern>(&state.display_handle, &feedback),
        None => {
            tracing::warn!("no render node; linux-dmabuf v3 only");
            dmabuf_state.create_global::<Tern>(&state.display_handle, formats)
        }
    };
    state.dmabuf = Some((dmabuf_state, global));

    state.damage_tracker = Some(OutputDamageTracker::from_output(&output));
    state.output = Some(output.clone());
    state.backend = Some(backend);

    event_loop.handle().insert_source(winit, move |event, _, state| match event {
        WinitEvent::Resized { size, .. } => {
            output.change_current_state(Some(Mode { size, refresh: 60_000 }), None, None, None);
            layer_map_for_output(&output).arrange();
            state.arrange();
        }
        WinitEvent::Input(event) => state.process_input_event(event),
        WinitEvent::Redraw => state.render_frame(),
        WinitEvent::CloseRequested => state.loop_signal.stop(),
        _ => {}
    })?;
    Ok(())
}

impl Tern {
    pub fn render_frame(&mut self) {
        let animating = self.tick_switcher();
        let (Some(mut backend), Some(output)) = (self.backend.take(), self.output().cloned()) else { return };
        let mut tracker = self.damage_tracker.take().expect("damage tracker");
        let age = backend.buffer_age().unwrap_or(0);
        let damage = {
            match backend.bind() {
                Ok((renderer, mut fb)) => {
                    let elements = self.elements(renderer);
                    match tracker.render_output(renderer, &mut fb, age, &elements, CLEAR) {
                        Ok(res) => res.damage.cloned(),
                        Err(e) => {
                            tracing::warn!("render failed: {e:?}");
                            None
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("bind failed: {e}");
                    None
                }
            }
        };
        if let Some(d) = damage.filter(|d| !d.is_empty()) {
            let _ = backend.submit(Some(&d));
        }
        self.damage_tracker = Some(tracker);

        // frame callbacks for windows and layer surfaces
        let now = self.start_time.elapsed();
        self.space.elements().for_each(|w| w.send_frame(&output, now, Some(Duration::ZERO), |_, _| Some(output.clone())));
        for l in layer_map_for_output(&output).layers() {
            l.send_frame(&output, now, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
        self.space.refresh();
        self.popups.cleanup();
        layer_map_for_output(&output).cleanup();
        let _ = self.display_handle.flush_clients();

        // keep drawing (the host throttles us to its refresh rate)
        backend.window().request_redraw();
        let _ = animating;
        self.backend = Some(backend);
    }
}
