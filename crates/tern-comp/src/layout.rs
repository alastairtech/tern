//! Scrolling columns, like the strip you know from niri: one window per column,
//! columns side by side, the view scrolls to keep the focused one visible.

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
};

pub const GAP: i32 = 12;
const PRESETS: [f64; 3] = [1.0 / 3.0, 0.5, 2.0 / 3.0];

#[derive(Debug, Clone)]
pub struct Column {
    pub window: Window,
    /// Fraction of the working area width.
    pub width: f64,
}

#[derive(Debug, Default)]
pub struct Layout {
    pub columns: Vec<Column>,
    pub focus: usize,
    /// Horizontal scroll of the strip, in logical pixels.
    pub view_x: i32,
}

impl Layout {
    pub fn focused(&self) -> Option<&Window> {
        self.columns.get(self.focus).map(|c| &c.window)
    }

    pub fn add(&mut self, window: Window) {
        let at = if self.columns.is_empty() { 0 } else { self.focus + 1 };
        self.columns.insert(at, Column { window, width: 0.5 });
        self.focus = at;
    }

    pub fn remove(&mut self, window: &Window) -> bool {
        let Some(i) = self.columns.iter().position(|c| &c.window == window) else { return false };
        self.columns.remove(i);
        if self.focus >= i && self.focus > 0 {
            self.focus -= 1;
        }
        self.focus = self.focus.min(self.columns.len().saturating_sub(1));
        true
    }

    pub fn focus_window(&mut self, window: &Window) {
        if let Some(i) = self.columns.iter().position(|c| &c.window == window) {
            self.focus = i;
        }
    }

    pub fn move_focus(&mut self, d: i32) {
        if !self.columns.is_empty() {
            self.focus = (self.focus as i32 + d).clamp(0, self.columns.len() as i32 - 1) as usize;
        }
    }

    pub fn move_column(&mut self, d: i32) {
        let to = self.focus as i32 + d;
        if to >= 0 && (to as usize) < self.columns.len() {
            self.columns.swap(self.focus, to as usize);
            self.focus = to as usize;
        }
    }

    pub fn cycle_width(&mut self) {
        if let Some(c) = self.columns.get_mut(self.focus) {
            c.width = PRESETS.iter().copied().find(|p| *p > c.width + 0.01).unwrap_or(PRESETS[0]);
        }
    }

    pub fn toggle_full(&mut self) {
        if let Some(c) = self.columns.get_mut(self.focus) {
            c.width = if c.width > 0.99 { 0.5 } else { 1.0 };
        }
    }

    /// Tile rectangles for every column within `area` (the output minus layer-shell zones).
    /// Updates the scroll so the focused column is fully visible.
    pub fn arrange(&mut self, area: Rectangle<i32, Logical>) -> Vec<(Window, Rectangle<i32, Logical>)> {
        let h = (area.size.h - 2 * GAP).max(1);
        let widths: Vec<i32> = self.columns.iter().map(|c| ((area.size.w - GAP) as f64 * c.width) as i32 - GAP).collect();
        let mut xs = Vec::with_capacity(widths.len());
        let mut x = GAP;
        for w in &widths {
            xs.push(x);
            x += w + GAP;
        }
        if let (Some(&fx), Some(&fw)) = (xs.get(self.focus), widths.get(self.focus)) {
            if fx - GAP < self.view_x {
                self.view_x = fx - GAP;
            } else if fx + fw + GAP > self.view_x + area.size.w {
                self.view_x = fx + fw + GAP - area.size.w;
            }
            self.view_x = self.view_x.clamp(0, (x - area.size.w).max(0));
        }
        self.columns
            .iter()
            .zip(xs.iter().zip(widths.iter()))
            .map(|(c, (&x, &w))| {
                let loc = Point::from((area.loc.x + x - self.view_x, area.loc.y + GAP));
                (c.window.clone(), Rectangle::new(loc, Size::from((w.max(1), h))))
            })
            .collect()
    }
}
