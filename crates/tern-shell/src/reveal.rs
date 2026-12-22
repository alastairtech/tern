//! Reveal: lays its content out as usual but takes up only a share of its height, cut off at
//! the bottom, so a panel can slide open (share going 0 to 1) or shut (1 to 0) under its tile.
//! What's cut off takes no clicks. Revealed from the bottom, it's the top that's cut off
//! (a menu over a bar at the bottom of the screen grows upward).
//!
//! [`Slide`] keeps the share for something that opens and shuts.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};
use std::time::{Duration, Instant};

/// How long opening or shutting takes.
pub const SLIDE: Duration = Duration::from_millis(220);

/// Ease out (cubic), for `t` from 0 to 1.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Something that slides open and shut: whether it's open, and the slide under way (since when
/// and how much showed then, so turning back halfway doesn't jump).
#[derive(Debug, Clone, Copy, Default)]
pub struct Slide {
    open: bool,
    at: Option<(Instant, f32)>,
}

impl Slide {
    /// Open (or shut) from wherever it is now.
    pub fn set(&mut self, open: bool) {
        if open != self.open {
            self.at = Some((Instant::now(), self.shown()));
            self.open = open;
        }
    }

    /// How much shows: 0 shut to 1 open.
    pub fn shown(&self) -> f32 {
        let Some((t, from)) = self.at else { return if self.open { 1.0 } else { 0.0 } };
        let e = ease_out(t.elapsed().as_secs_f32() / SLIDE.as_secs_f32());
        if self.open { from + (1.0 - from) * e } else { from * (1.0 - e) }
    }

    /// Still sliding (to keep drawing frames).
    pub fn moving(&self) -> bool {
        self.at.is_some_and(|(t, _)| t.elapsed() < SLIDE)
    }

    /// Anything to draw: open, or not yet slid shut.
    pub fn visible(&self) -> bool {
        self.open || self.moving()
    }
}

pub struct Reveal<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    shown: f32,
    from_bottom: bool,
}

/// `content` with `shown` (0 to 1) of its height showing.
pub fn reveal<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>, shown: f32) -> Reveal<'a, Message, Theme, Renderer> {
    Reveal { content: content.into(), shown: shown.clamp(0.0, 1.0), from_bottom: false }
}

impl<Message, Theme, Renderer> Reveal<'_, Message, Theme, Renderer> {
    /// Show the bottom part (cutting off the top) instead.
    pub fn from_bottom(mut self, yes: bool) -> Self {
        self.from_bottom = yes;
        self
    }

    fn inner(layout: Layout<'_>) -> Layout<'_> {
        layout.children().next().expect("Reveal lays out its content")
    }

    fn whole(&self) -> bool {
        self.shown >= 0.999
    }
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer> for Reveal<'_, Message, Theme, Renderer> {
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
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self.content.as_widget_mut().layout(tree, renderer, &layout::Limits::new(Size::ZERO, Size::new(limits.max().width, f32::INFINITY)));
        let full = node.size();
        let height = (full.height * self.shown).round();
        let node = if self.from_bottom { node.move_to(Point::new(0.0, height - full.height)) } else { node };
        layout::Node::with_children(limits.resolve(Length::Shrink, Length::Shrink, Size::new(full.width, height)), vec![node])
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let cursor = if cursor.is_over(layout.bounds()) { cursor } else { mouse::Cursor::Unavailable };
        self.content.as_widget_mut().update(tree, event, Self::inner(layout), cursor, renderer, clipboard, shell, viewport);
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let Some(clip) = layout.bounds().intersection(viewport) else { return };
        if clip.height < 0.5 {
            return;
        }
        renderer.with_layer(clip, |renderer| {
            self.content.as_widget().draw(tree, renderer, theme, style, Self::inner(layout), cursor, &clip);
        });
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(tree, Self::inner(layout), cursor, viewport, renderer)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, Self::inner(layout), renderer, operation);
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, offset: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        // popups only once it's all showing
        if !self.whole() {
            return None;
        }
        self.content.as_widget_mut().overlay(tree, Self::inner(layout), renderer, viewport, offset)
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a> From<Reveal<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer> {
    fn from(w: Reveal<'a, Message, Theme, Renderer>) -> Self {
        Element::new(w)
    }
}
