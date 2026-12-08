//! Responsive drag handle widget that captures the exact cursor position
//! and grab offset on mouse-down with zero idle event overhead.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::{
    Border, Element, Event, Length, Point, Rectangle, Shadow, Size, Theme, Vector, mouse,
};

use crate::theme;

pub struct DragHandle<'a, Message> {
    on_press: Box<dyn Fn(Point, Vector) -> Message + 'a>,
    width: f32,
    height: f32,
}

impl<'a, Message> DragHandle<'a, Message> {
    pub fn new(on_press: impl Fn(Point, Vector) -> Message + 'a) -> Self {
        Self {
            on_press: Box::new(on_press),
            width: 20.0,
            height: 24.0,
        }
    }
}

pub fn drag_handle<'a, Message>(
    on_press: impl Fn(Point, Vector) -> Message + 'a,
) -> DragHandle<'a, Message> {
    DragHandle::new(on_press)
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for DragHandle<'_, Message>
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) {
            let bounds = layout.bounds();
            if let Some(pos) = cursor.position()
                && bounds.contains(pos)
            {
                let offset = Vector::new(pos.x - bounds.x, pos.y - bounds.y);
                shell.publish((self.on_press)(pos, offset));
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let hovered = cursor.is_over(bounds);

        if hovered {
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    shadow: Shadow::default(),
                    snap: true,
                },
                theme::SURFACE_HOVER,
            );
        }

        // Draw crisp 2x3 grip dots centered inside the handle bounds.
        let dot_color = if hovered {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        let dot_size = 2.0;
        let col_gap = 4.0;
        let row_gap = 4.0;
        let grid_w = dot_size * 2.0 + col_gap;
        let grid_h = dot_size * 3.0 + row_gap * 2.0;
        let start_x = bounds.x + (bounds.width - grid_w) * 0.5;
        let start_y = bounds.y + (bounds.height - grid_h) * 0.5;

        for row in 0..3 {
            for col in 0..2 {
                let x = start_x + col as f32 * (dot_size + col_gap);
                let y = start_y + row as f32 * (dot_size + row_gap);
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle {
                            x,
                            y,
                            width: dot_size,
                            height: dot_size,
                        },
                        border: Border {
                            radius: 1.0.into(),
                            ..Default::default()
                        },
                        shadow: Shadow::default(),
                        snap: true,
                    },
                    dot_color,
                );
            }
        }
    }
}

impl<'a, Message, Renderer> From<DragHandle<'a, Message>> for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(handle: DragHandle<'a, Message>) -> Self {
        Self::new(handle)
    }
}
