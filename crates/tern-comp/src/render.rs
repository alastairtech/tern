//! Frame rendering, including the switcher: real windows scaled between their tiles and grid cells.

use smithay::{
    backend::renderer::{
        gles::GlesRenderer,
        element::{
            AsRenderElements, Kind,
            solid::SolidColorRenderElement,
            surface::WaylandSurfaceRenderElement,
            utils::{ConstrainAlign, ConstrainScaleBehavior, CropRenderElement, RelocateRenderElement, RescaleRenderElement},
        },
    },
    desktop::{
        Window, layer_map_for_output,
        space::{ConstrainBehavior, ConstrainReference, SpaceRenderElements, constrain_space_element, space_render_elements},
    },
    utils::{Logical, Point, Rectangle, Size},
    wayland::shell::wlr_layer::Layer,
};

use crate::state::Tern;

pub const CLEAR: [f32; 4] = [0.05, 0.067, 0.09, 1.0];
const SCRIM: [f32; 4] = [0.02, 0.03, 0.045, 1.0];
const ACCENT: [f32; 4] = [0.94, 0.65, 0.29, 1.0];

smithay::backend::renderer::element::render_elements! {
    pub TernElement<=GlesRenderer>;
    Space = SpaceRenderElements<GlesRenderer, WaylandSurfaceRenderElement<GlesRenderer>>,
    Surface = WaylandSurfaceRenderElement<GlesRenderer>,
    Preview = CropRenderElement<RelocateRenderElement<RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>>>,
    Solid = SolidColorRenderElement,
}

/// The largest rect with `size`'s proportions that fits centred in `cell`.
fn fit(size: Size<i32, Logical>, cell: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    if size.w <= 0 || size.h <= 0 {
        return cell;
    }
    let k = (cell.size.w as f64 / size.w as f64).min(cell.size.h as f64 / size.h as f64);
    let (w, h) = ((size.w as f64 * k).round() as i32, (size.h as f64 * k).round() as i32);
    Rectangle::new(Point::from((cell.loc.x + (cell.size.w - w) / 2, cell.loc.y + (cell.size.h - h) / 2)), Size::from((w.max(1), h.max(1))))
}

fn lerp_rect(a: Rectangle<i32, Logical>, b: Rectangle<i32, Logical>, t: f64) -> Rectangle<i32, Logical> {
    let l = |x: i32, y: i32| (x as f64 + (y - x) as f64 * t).round() as i32;
    Rectangle::new(Point::from((l(a.loc.x, b.loc.x), l(a.loc.y, b.loc.y))), Size::from((l(a.size.w, b.size.w).max(1), l(a.size.h, b.size.h).max(1))))
}

impl Tern {
    /// Advance the switcher animation; returns true while it is still moving.
    pub fn tick_switcher(&mut self) -> bool {
        if let Some(anim) = self.switcher.anim {
            self.switcher.progress = anim.value();
            if anim.done() {
                self.switcher.progress = anim.to;
                self.switcher.anim = None;
                if !self.switcher.open {
                    self.switcher.windows.clear();
                }
            }
            return true;
        }
        false
    }

    pub fn elements(&mut self, renderer: &mut GlesRenderer) -> Vec<TernElement> {
        let Some(output) = self.output().cloned() else { return vec![] };
        let p = self.switcher.progress;
        if p <= 0.0 && !self.switcher.open {
            return space_render_elements(renderer, [&self.space], &output, 1.0)
                .unwrap_or_default()
                .into_iter()
                .map(TernElement::Space)
                .collect();
        }

        let scale = output.current_scale().fractional_scale();
        // computed before taking the layer-map lock (switcher_cells locks it too)
        let cells = self.switcher_cells();
        let layer_elements = |renderer: &mut GlesRenderer, layers: &[Layer]| -> Vec<TernElement> {
            let map = layer_map_for_output(&output);
            let mut out = Vec::new();
            for layer in layers {
                for l in map.layers_on(*layer).rev() {
                    let Some(geo) = map.layer_geometry(l) else { continue };
                    let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                        AsRenderElements::<GlesRenderer>::render_elements(l, renderer, geo.loc.to_physical_precise_round(scale), scale.into(), 1.0);
                    out.extend(elems.into_iter().map(TernElement::Surface));
                }
            }
            out
        };

        // front to back
        let mut out = layer_elements(renderer, &[Layer::Overlay, Layer::Top]);

        let behavior = ConstrainBehavior { reference: ConstrainReference::Geometry, behavior: ConstrainScaleBehavior::Fit, align: ConstrainAlign::CENTER };
        let windows: Vec<Window> = self.switcher.windows.clone();
        let rects: Vec<(Window, Rectangle<i32, Logical>)> = windows
            .iter()
            .zip(cells.iter())
            .filter_map(|(w, cell)| {
                let tile = self.tile_rect(w)?;
                Some((w.clone(), lerp_rect(tile, fit(tile.size, *cell), p)))
            })
            .collect();

        // selection ring around the selected cell, fading in with the grid
        if let Some((_, r)) = rects.get(self.switcher.selected).cloned() {
            let t = 3;
            let sides: [Rectangle<i32, Logical>; 4] = [
                Rectangle::new((r.loc.x - t, r.loc.y - t).into(), (r.size.w + 2 * t, t).into()),
                Rectangle::new((r.loc.x - t, r.loc.y + r.size.h).into(), (r.size.w + 2 * t, t).into()),
                Rectangle::new((r.loc.x - t, r.loc.y).into(), (t, r.size.h).into()),
                Rectangle::new((r.loc.x + r.size.w, r.loc.y).into(), (t, r.size.h).into()),
            ];
            for (buf, side) in self.ring.iter_mut().zip(sides) {
                buf.update(side.size, ACCENT);
                out.push(TernElement::Solid(SolidColorRenderElement::from_buffer(
                    buf,
                    side.loc.to_physical_precise_round(scale),
                    scale,
                    p as f32,
                    Kind::Unspecified,
                )));
            }
        }

        // selected window drawn above the others
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by_key(|i| if *i == self.switcher.selected { 0 } else { 1 });
        for i in order {
            let (w, rect) = &rects[i];
            out.extend(constrain_space_element(renderer, w, rect.loc, 1.0, scale, *rect, behavior));
        }

        // dim everything underneath
        if let Some(geo) = self.space.output_geometry(&output) {
            self.scrim.update(geo.size, SCRIM);
            out.push(TernElement::Solid(SolidColorRenderElement::from_buffer(
                &self.scrim,
                geo.loc.to_physical_precise_round(scale),
                scale,
                0.85 * p as f32,
                Kind::Unspecified,
            )));
        }
        // windows not in the switcher (none today) and the background layers
        out.extend(layer_elements(renderer, &[Layer::Bottom, Layer::Background]));
        out
    }
}
