//! Non-interactive floating overlay widget for rendering the actively dragged
//! rule or group card directly beneath the cursor.
//!
//! Tracks live cursor coordinates inside widget-local state and calls
//! `shell.request_redraw()` rather than publishing application messages,
//! avoiding full `view()` / `layout()` rebuilds on every mouse move.

use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme, Vector, mouse};

const MIN_REDRAW_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Debug, Default)]
struct State {
    cursor: Option<Point>,
    last_redraw: Option<Instant>,
}

pub struct Floating<'a, Message, Renderer = iced::Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    initial_cursor: Point,
    grab_offset: Vector,
    card_width: f32,
}

impl<'a, Message, Renderer> Floating<'a, Message, Renderer> {
    pub fn new(
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
        initial_cursor: Point,
        grab_offset: Vector,
        card_width: f32,
    ) -> Self {
        Self {
            content: content.into(),
            initial_cursor,
            grab_offset,
            card_width,
        }
    }
}

pub fn floating<'a, Message, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    initial_cursor: Point,
    grab_offset: Vector,
    card_width: f32,
) -> Floating<'a, Message, Renderer> {
    Floating::new(content, initial_cursor, grab_offset, card_width)
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for Floating<'_, Message, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max_size = limits.max();
        let width = self.card_width.min((max_size.width - 28.0).max(200.0));
        let child_limits = layout::Limits::new(
            Size::new(width, 0.0),
            Size::new(width, max_size.height),
        );
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &child_limits);

        layout::Node::with_children(max_size, vec![child.move_to(Point::ORIGIN)])
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            let state = tree.state.downcast_mut::<State>();
            if state.cursor != Some(*position) {
                state.cursor = Some(*position);
                let now = Instant::now();
                if state
                    .last_redraw
                    .is_none_or(|prev| now.duration_since(prev) >= MIN_REDRAW_INTERVAL)
                {
                    state.last_redraw = Some(now);
                    // Cap software-rendered redraws (~60 FPS) since softbuffer/GDI has no VSync.
                    shell.request_redraw();
                }
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child_layout) = layout.children().next() else {
            return;
        };

        let state = tree.state.downcast_ref::<State>();
        let cursor = state.cursor.unwrap_or(self.initial_cursor);
        let max_bounds = layout.bounds();
        let child_size = child_layout.bounds().size();

        let target_x = (cursor.x - self.grab_offset.x - 10.0)
            .clamp(8.0, (max_bounds.width - child_size.width - 8.0).max(8.0));
        let target_y = (cursor.y - self.grab_offset.y - 6.0)
            .clamp(8.0, (max_bounds.height - child_size.height - 8.0).max(8.0));

        let translation = Vector::new(target_x, target_y);
        let local_viewport = Rectangle {
            x: viewport.x - translation.x,
            y: viewport.y - translation.y,
            width: viewport.width,
            height: viewport.height,
        };

        renderer.with_translation(translation, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                mouse::Cursor::Unavailable,
                &local_viewport,
            );
        });
    }
}

impl<'a, Message, Renderer> From<Floating<'a, Message, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(widget: Floating<'a, Message, Renderer>) -> Self {
        Self::new(widget)
    }
}
