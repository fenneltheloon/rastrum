//! The widget that shows the pages of a preview, one below the other, with
//! the box around what is written at the cursor. A click tells where on
//! which page it was.

use iced::advanced::image::{Handle, Image, Renderer as _};
use iced::advanced::widget::{tree, Tree};
use iced::keyboard::{self, Modifiers};
use iced::advanced::{layout, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::{mouse, Color, Element, Event, Length, Rectangle, Renderer, Shadow, Size, Theme, Vector};
use rastrum_cli::session::PageBox;

use crate::theme;

/// Between and around the pages.
pub const GAP: f32 = 16.0;

/// Where each page goes, for pages this large in a pane this wide.
pub fn place(sizes: &[Size], width: f32) -> Vec<Rectangle> {
    let width = total_width(sizes, width);
    let mut y = GAP;
    sizes
        .iter()
        .map(|s| {
            let r = Rectangle { x: ((width - s.width) / 2.0).round(), y: y.round(), width: s.width, height: s.height };
            y += s.height + GAP;
            r
        })
        .collect()
}

fn total_width(sizes: &[Size], width: f32) -> f32 {
    sizes.iter().map(|s| s.width + 2.0 * GAP).fold(width, f32::max)
}

/// A box on a page, in the coordinates of [`place`].
pub fn box_on(pages: &[Rectangle], b: &PageBox) -> Option<Rectangle> {
    let p = pages.get(b.page)?;
    let r = Rectangle { x: p.x + b.x as f32 * p.width, y: p.y + b.y as f32 * p.height, width: b.w as f32 * p.width, height: b.h as f32 * p.height };
    Some(r.expand(3.0))
}

pub struct Pages<'a, Message> {
    pub places: Vec<Rectangle>,
    pub images: Vec<Option<&'a Handle>>,
    /// At least this wide.
    pub width: f32,
    pub highlight: Option<PageBox>,
    pub on_click: Box<dyn Fn(usize, f64, f64) -> Message + 'a>,
    /// The wheel was turned with Ctrl (or ⌘) held: up or down.
    pub on_zoom: Box<dyn Fn(bool) -> Message + 'a>,
}

impl<Message> Pages<'_, Message> {
    fn size(&self) -> Size {
        let sizes: Vec<Size> = self.places.iter().map(|p| p.size()).collect();
        Size::new(total_width(&sizes, self.width), self.places.last().map_or(0.0, |p| p.y + p.height + GAP))
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Pages<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Modifiers>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Modifiers::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Pages::size(self))
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let held = tree.state.downcast_mut::<Modifiers>();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(m)) = event {
            *held = *m;
        }
        if let Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } }) = event {
            if held.command() && *y != 0.0 && cursor.is_over(layout.bounds()) {
                shell.publish((self.on_zoom)(*y > 0.0));
                shell.capture_event();
            }
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            let Some(at) = cursor.position_in(layout.bounds()) else { return };
            if let Some((i, p)) = self.places.iter().enumerate().find(|(_, p)| p.contains(at)) {
                shell.publish((self.on_click)(i, ((at.x - p.x) / p.width) as f64, ((at.y - p.y) / p.height) as f64));
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        match cursor.position_in(layout.bounds()) {
            Some(at) if self.places.iter().any(|p| p.contains(at)) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let offset = Vector::new(bounds.x, bounds.y);
        let c = theme::of(theme);
        for (p, image) in self.places.iter().zip(&self.images) {
            let r = *p + offset;
            if !r.intersects(&clip) {
                continue;
            }
            let shadow = Shadow { color: Color::BLACK.scale_alpha(if c.dark { 0.5 } else { 0.22 }), offset: Vector::new(0.0, 1.0), blur_radius: 5.0 };
            renderer.fill_quad(renderer::Quad { bounds: r, shadow, ..Default::default() }, Color::WHITE);
            if let Some(h) = image {
                renderer.draw_image(Image::new((*h).clone()).snap(true), r, clip);
            }
        }
        if let Some(b) = self.highlight.and_then(|b| box_on(&self.places, &b)) {
            // In a layer of its own: images are drawn over boxes.
            renderer.with_layer(clip, |r| {
                let border = iced::Border { color: theme::colors(false).accent.scale_alpha(0.7), width: 1.5, radius: 3.0.into() };
                r.fill_quad(renderer::Quad { bounds: b + offset, border, ..Default::default() }, theme::colors(false).accent.scale_alpha(0.16));
            });
        }
    }
}

impl<'a, Message: 'a> From<Pages<'a, Message>> for Element<'a, Message, Theme, Renderer> {
    fn from(p: Pages<'a, Message>) -> Self {
        Element::new(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_centred_below_each_other() {
        let p = place(&[Size::new(100.0, 50.0), Size::new(200.0, 50.0)], 300.0);
        assert_eq!((p[0].x, p[0].y, p[1].x, p[1].y), (100.0, 16.0, 50.0, 82.0));
        // Wider than the pane: the pane scrolls sideways.
        assert_eq!(place(&[Size::new(400.0, 50.0)], 300.0)[0].x, 16.0);
        let b = box_on(&p, &PageBox { page: 1, x: 0.5, y: 0.0, w: 0.1, h: 0.5 }).unwrap();
        assert_eq!((b.x, b.y, b.width), (147.0, 79.0, 26.0));
    }
}
