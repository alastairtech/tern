//! Shrink to fit: lays its content out as usual and, when that comes out taller than the space
//! there is, draws it smaller so it all fits (the overview's side panel, instead of scrolling).
//! Clicks, hovering and scrolling are mapped through the same scale.
//!
//! The content is laid out wider by the same factor, so it fills the width once shrunk; that
//! can change how tall it is (text wraps less), so the scale is worked out over a few passes.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Transformation, Vector};

/// No smaller than this: past it the rest is cut off at the bottom rather than unreadable.
pub const MIN_SCALE: f32 = 0.6;

pub struct ShrinkToFit<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
}

pub fn shrink_to_fit<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> ShrinkToFit<'a, Message, Theme, Renderer> {
    ShrinkToFit { content: content.into() }
}

/// The scale for content `natural` high in `space`, given how tall it comes out laid out at
/// each scale (`height_at`): as big as fits, at most 1, at least [`MIN_SCALE`].
pub fn solve(space: f32, mut height_at: impl FnMut(f32) -> f32) -> f32 {
    let mut s: f32 = 1.0;
    let mut h = height_at(s);
    if h <= space || h <= 0.0 {
        return 1.0;
    }
    // laid out wider at a smaller scale it gets shorter, which allows a bigger scale: settle
    for _ in 0..3 {
        let next = (space / h).clamp(MIN_SCALE, 1.0);
        if (next - s).abs() < 0.002 {
            break;
        }
        s = next;
        h = height_at(s);
    }
    // never taller than the space (unless already at the smallest)
    s.min(space / h).max(MIN_SCALE)
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> ShrinkToFit<'_, Message, Theme, Renderer> {
    /// The scale it's drawn at: its width against its content's.
    fn scale(layout: Layout<'_>) -> f32 {
        let inner = layout.children().next().map_or(layout.bounds(), |c| c.bounds());
        if inner.width > 0.0 { (layout.bounds().width / inner.width).min(1.0) } else { 1.0 }
    }

    fn transformation(layout: Layout<'_>) -> Transformation {
        let b = layout.bounds();
        Transformation::translate(b.x, b.y) * Transformation::scale(Self::scale(layout)) * Transformation::translate(-b.x, -b.y)
    }

    fn inner(layout: Layout<'_>) -> Layout<'_> {
        layout.children().next().expect("ShrinkToFit lays out its content")
    }
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer> for ShrinkToFit<'_, Message, Theme, Renderer> {
    fn tag(&self) -> widget::tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> widget::tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let max = limits.max();
        let width = max.width;
        let content = self.content.as_widget_mut();
        let mut lay = |s: f32| content.layout(tree, renderer, &layout::Limits::new(Size::ZERO, Size::new(width / s, f32::INFINITY)));
        let s = if max.height.is_finite() { solve(max.height, |s| lay(s).size().height) } else { 1.0 };
        let node = lay(s);
        let shown = Size::new(width, node.size().height * s);
        layout::Node::with_children(limits.resolve(Length::Fill, Length::Shrink, shown), vec![node])
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let inverse = Self::transformation(layout).inverse();
        // what's cut off at the bottom takes no clicks
        let cursor = if cursor.is_over(layout.bounds()) { cursor * inverse } else { mouse::Cursor::Unavailable };
        self.content.as_widget_mut().update(tree, event, Self::inner(layout), cursor, renderer, clipboard, shell, &(*viewport * inverse));
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let t = Self::transformation(layout);
        let inverse = t.inverse();
        renderer.with_layer(layout.bounds().intersection(viewport).unwrap_or_default(), |renderer| {
            renderer.with_transformation(t, |renderer| {
                self.content.as_widget().draw(tree, renderer, theme, style, Self::inner(layout), cursor * inverse, &(*viewport * inverse));
            });
        });
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        let inverse = Self::transformation(layout).inverse();
        self.content.as_widget().mouse_interaction(tree, Self::inner(layout), cursor * inverse, &(*viewport * inverse), renderer)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, Self::inner(layout), renderer, operation);
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, offset: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        // popups would open where the content would be unshrunk: only when it isn't shrunk
        if Self::scale(layout) < 0.999 {
            return None;
        }
        self.content.as_widget_mut().overlay(tree, Self::inner(layout), renderer, viewport, offset)
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a> From<ShrinkToFit<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer> {
    fn from(w: ShrinkToFit<'a, Message, Theme, Renderer>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_as_is_when_it_fits() {
        assert_eq!(solve(800.0, |_| 600.0), 1.0);
    }

    #[test]
    fn shrinks_just_enough() {
        // the same height whatever the width: plain ratio
        assert!((solve(800.0, |_| 1000.0) - 0.8).abs() < 0.001);
        // shorter when laid out wider: a bit bigger than the plain ratio, and still fits
        let height = |s: f32| 1000.0 - 100.0 * (1.0 - s);
        let s = solve(800.0, height);
        assert!(s > 0.8 && height(s) * s <= 800.0 + 0.01);
    }

    #[test]
    fn stops_at_the_smallest() {
        assert_eq!(solve(100.0, |_| 1000.0), MIN_SCALE);
    }
}
