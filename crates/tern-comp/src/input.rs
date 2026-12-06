//! Keyboard bindings, pointer input and the window switcher's controls.

use std::time::Instant;

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState, KeyboardKeyEvent,
        PointerAxisEvent, PointerButtonEvent,
    },
    desktop::{Window, layer_map_for_output},
    input::{
        keyboard::{FilterResult, Keysym, ModifiersState},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size},
};

use crate::state::{Anim, ModKey, Tern, spawn};

const SWITCH_MS: f64 = 240.0;

#[derive(Debug, Clone, Copy)]
enum Action {
    Terminal,
    Close,
    Focus(i32),
    MoveColumn(i32),
    CycleWidth,
    FullWidth,
    Search,
    SwitcherNext,
    SwitcherPrev,
    Quit,
    // inside the switcher
    SwStep(i32),
    SwCommit,
    SwCancel,
}

impl Tern {
    fn mod_down(&self, m: &ModifiersState) -> bool {
        match self.mod_key {
            ModKey::Super => m.logo,
            ModKey::Alt => m.alt,
        }
    }

    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event } => self.on_key(event.key_code().raw(), event.state(), Event::time_msec(&event)),
            InputEvent::PointerMotionAbsolute { event } => {
                let Some(output) = self.output().cloned() else { return };
                let Some(geo) = self.space.output_geometry(&output) else { return };
                let pos = event.position_transformed(geo.size) + geo.loc.to_f64();
                if self.switcher.open {
                    if let Some(i) = self.switcher_cell_at(pos) {
                        self.switcher.selected = i;
                        self.request_redraw();
                    }
                }
                let under = self.surface_under(pos);
                let pointer = self.seat.get_pointer().unwrap();
                pointer.motion(self, under, &MotionEvent { location: pos, serial: SERIAL_COUNTER.next_serial(), time: event.time_msec() });
                pointer.frame(self);
            }
            InputEvent::PointerButton { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                let pos = pointer.current_location();
                if event.state() == ButtonState::Pressed && self.switcher.open {
                    // clicks on layer surfaces (UniBar) still go through
                    if self.surface_under(pos).is_none() {
                        match self.switcher_cell_at(pos) {
                            Some(i) => {
                                self.switcher.selected = i;
                                self.run(Action::SwCommit);
                            }
                            None => self.run(Action::SwCancel),
                        }
                        return;
                    }
                }
                if event.state() == ButtonState::Pressed && !pointer.is_grabbed() && !self.switcher.open {
                    if let Some((window, _)) = self.space.element_under(pos).map(|(w, l)| (w.clone(), l)) {
                        if self.layout.focused() != Some(&window) {
                            self.focus_window(&window);
                        }
                    } else if let Some(surface) = self.layer_on_demand_at(pos) {
                        let kb = self.seat.get_keyboard().unwrap();
                        kb.set_focus(self, Some(surface), SERIAL_COUNTER.next_serial());
                    }
                }
                pointer.button(
                    self,
                    &ButtonEvent { button: event.button_code(), state: event.state(), serial: SERIAL_COUNTER.next_serial(), time: event.time_msec() },
                );
                pointer.frame(self);
            }
            InputEvent::PointerAxis { event } => {
                let source = event.source();
                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let amount = event.amount(axis).unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0);
                    if amount != 0.0 {
                        frame = frame.value(axis, amount);
                        if let Some(d) = event.amount_v120(axis) {
                            frame = frame.v120(axis, d as i32);
                        }
                    }
                    if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }

    fn layer_on_demand_at(&self, pos: Point<f64, Logical>) -> Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface> {
        let output = self.output()?;
        let map = layer_map_for_output(output);
        let layer = map.layers().find(|l| map.layer_geometry(l).is_some_and(|g| g.to_f64().contains(pos)))?;
        layer.can_receive_keyboard_focus().then(|| layer.wl_surface().clone())
    }

    fn on_key(&mut self, code: u32, state: KeyState, time: u32) {
        let serial = SERIAL_COUNTER.next_serial();
        let kb = self.seat.get_keyboard().unwrap();
        let action = kb.input::<Action, _>(self, code.into(), state, serial, time, |tern, mods, handle| {
            let pressed = state == KeyState::Pressed;
            let sym = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(handle.modified_sym());

            if tern.switcher.open {
                // Letting go of the modifier picks the selected window.
                if !tern.mod_down(mods) {
                    return FilterResult::Intercept(Action::SwCommit);
                }
                if !pressed {
                    return FilterResult::Intercept(Action::SwStep(0));
                }
                let cols = tern.switcher_columns() as i32;
                return FilterResult::Intercept(match sym {
                    Keysym::Tab | Keysym::ISO_Left_Tab if mods.shift => Action::SwStep(-1),
                    Keysym::Tab | Keysym::Right | Keysym::l => Action::SwStep(1),
                    Keysym::Left | Keysym::h => Action::SwStep(-1),
                    Keysym::Down | Keysym::j => Action::SwStep(cols),
                    Keysym::Up | Keysym::k => Action::SwStep(-cols),
                    Keysym::Return | Keysym::KP_Enter => Action::SwCommit,
                    Keysym::Escape => Action::SwCancel,
                    _ => Action::SwStep(0),
                });
            }

            if !pressed {
                if let Some(i) = tern.suppressed.iter().position(|c| *c == code) {
                    tern.suppressed.swap_remove(i);
                    return FilterResult::Intercept(Action::SwStep(0));
                }
                return FilterResult::Forward;
            }
            if !tern.mod_down(mods) {
                return FilterResult::Forward;
            }
            let action = match (sym, mods.shift) {
                (Keysym::Return | Keysym::t, false) => Action::Terminal,
                (Keysym::q, false) => Action::Close,
                (Keysym::Left | Keysym::h, false) => Action::Focus(-1),
                (Keysym::Right | Keysym::l, false) => Action::Focus(1),
                (Keysym::Left | Keysym::h, true) => Action::MoveColumn(-1),
                (Keysym::Right | Keysym::l, true) => Action::MoveColumn(1),
                (Keysym::r, false) => Action::CycleWidth,
                (Keysym::f, false) => Action::FullWidth,
                (Keysym::space, false) => Action::Search,
                (Keysym::Tab, false) => Action::SwitcherNext,
                (Keysym::Tab | Keysym::ISO_Left_Tab, true) => Action::SwitcherPrev,
                (Keysym::e | Keysym::E, true) => Action::Quit,
                _ => return FilterResult::Forward,
            };
            tern.suppressed.push(code);
            FilterResult::Intercept(action)
        });
        if let Some(action) = action {
            self.run(action);
        }
    }

    /// Commands from the control socket.
    pub fn command(&mut self, cmd: &str) -> bool {
        let action = match cmd {
            "switcher next" => if self.switcher.open { Action::SwStep(1) } else { Action::SwitcherNext },
            "switcher prev" => if self.switcher.open { Action::SwStep(-1) } else { Action::SwitcherPrev },
            "switcher commit" => Action::SwCommit,
            "switcher cancel" => Action::SwCancel,
            "focus left" => Action::Focus(-1),
            "focus right" => Action::Focus(1),
            _ => return false,
        };
        self.run(action);
        true
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::Terminal => spawn(&std::env::var("TERMINAL").unwrap_or_else(|_| "alacritty".into()), &[]),
            Action::Close => {
                if let Some(t) = self.layout.focused().and_then(|w| w.toplevel().cloned()) {
                    t.send_close();
                }
            }
            Action::Focus(d) => {
                self.layout.move_focus(d);
                if let Some(w) = self.layout.focused().cloned() {
                    self.focus_window(&w);
                }
            }
            Action::MoveColumn(d) => {
                self.layout.move_column(d);
                self.arrange();
            }
            Action::CycleWidth => {
                self.layout.cycle_width();
                self.arrange();
            }
            Action::FullWidth => {
                self.layout.toggle_full();
                self.arrange();
            }
            Action::Search => spawn("tern-shell", &["msg".into(), "search".into(), "toggle".into()]),
            Action::SwitcherNext => self.open_switcher(1),
            Action::SwitcherPrev => self.open_switcher(-1),
            Action::Quit => self.loop_signal.stop(),
            Action::SwStep(0) => {}
            Action::SwStep(d) => {
                let n = self.switcher.windows.len() as i32;
                if n > 0 {
                    let next = self.switcher.selected as i32 + d;
                    self.switcher.selected = if d.abs() == 1 { next.rem_euclid(n) } else { next.clamp(0, n - 1) } as usize;
                }
                self.request_redraw();
            }
            Action::SwCommit => {
                let pick = self.switcher.windows.get(self.switcher.selected).cloned();
                self.close_switcher(pick);
            }
            Action::SwCancel => {
                let back = self.switcher.windows.first().cloned();
                self.close_switcher(back);
            }
        }
    }

    // ------------------------------------------------------------ switcher

    fn open_switcher(&mut self, dir: i32) {
        // keep the MRU list in sync with what exists
        let windows: Vec<Window> = self.mru.iter().filter(|w| self.layout.columns.iter().any(|c| &c.window == *w)).cloned().collect();
        if windows.is_empty() {
            return;
        }
        let n = windows.len();
        self.switcher.selected = match n {
            1 => 0,
            _ if dir < 0 => n - 1,
            _ => 1,
        };
        self.switcher.windows = windows;
        self.switcher.open = true;
        let from = self.switcher.progress;
        self.switcher.anim = Some(Anim { from, to: 1.0, start: Instant::now(), ms: SWITCH_MS });
        // the mod key that opened us is held: its release must reach the filter
        self.suppressed.clear();
        self.refocus();
        self.request_redraw();
    }

    fn close_switcher(&mut self, pick: Option<Window>) {
        self.switcher.open = false;
        let from = self.switcher.progress;
        self.switcher.anim = Some(Anim { from, to: 0.0, start: Instant::now(), ms: SWITCH_MS });
        match pick {
            Some(w) => self.focus_window(&w),
            None => self.refocus(),
        }
        self.request_redraw();
    }

    pub fn switcher_columns(&self) -> usize {
        match self.switcher.windows.len() {
            0..=1 => 1,
            2..=4 => 2,
            _ => 3,
        }
    }

    /// Grid cells, in the left 60% of the working area.
    pub fn switcher_cells(&self) -> Vec<Rectangle<i32, Logical>> {
        let Some(output) = self.output() else { return vec![] };
        let area = layer_map_for_output(output).non_exclusive_zone();
        let n = self.switcher.windows.len();
        if n == 0 {
            return vec![];
        }
        let pad = 48;
        let gap = 28;
        let cols = self.switcher_columns();
        let rows = n.div_ceil(cols);
        let gw = (area.size.w as f64 * 0.6) as i32 - 2 * pad;
        let gh = area.size.h - 2 * pad;
        let cw = (gw - (cols as i32 - 1) * gap) / cols as i32;
        // tall cells suit Tern's column windows; never taller than the row allows
        let ch = ((gh - (rows as i32 - 1) * gap) / rows as i32).min((cw as f64 * 1.25) as i32);
        (0..n)
            .map(|i| {
                let (c, r) = ((i % cols) as i32, (i / cols) as i32);
                Rectangle::new(
                    Point::from((area.loc.x + pad + c * (cw + gap), area.loc.y + pad + r * (ch + gap))),
                    Size::from((cw.max(1), ch.max(1))),
                )
            })
            .collect()
    }

    fn switcher_cell_at(&self, pos: Point<f64, Logical>) -> Option<usize> {
        self.switcher_cells().iter().position(|r| r.to_f64().contains(pos))
    }
}
