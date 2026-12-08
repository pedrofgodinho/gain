//! Lightweight drop-zone wrapper widget for drag-and-drop row reordering.
//!
//! When `active` is `true`, tracks cursor movement over the child's bounds and
//! emits a message **only** when the cursor enters a new drop zone (top vs. bottom
//! relative to `split_ratio`), avoiding per-pixel message floods.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::{Element, Event, Length, Rectangle, Size, Theme, Vector, mouse};

#[derive(Debug, Default)]
struct State {
    last_zone: Option<bool>,
}

pub struct DropZone<'a, Message, Renderer = iced::Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    active: bool,
    split_ratio: f32,
    /// Called with `true` when in the upper zone (`ratio < split_ratio`), `false` for lower zone.
    on_hover_zone: Box<dyn Fn(bool) -> Message + 'a>,
}

impl<'a, Message, Renderer> DropZone<'a, Message, Renderer> {
    pub fn new(
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
        active: bool,
        split_ratio: f32,
        on_hover_zone: impl Fn(bool) -> Message + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            active,
            split_ratio,
            on_hover_zone: Box::new(on_hover_zone),
        }
    }
}

pub fn drop_zone<'a, Message, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    active: bool,
    split_ratio: f32,
    on_hover_zone: impl Fn(bool) -> Message + 'a,
) -> DropZone<'a, Message, Renderer> {
    DropZone::new(content, active, split_ratio, on_hover_zone)
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for DropZone<'_, Message, Renderer>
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
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        if !self.active {
            state.last_zone = None;
        } else if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) {
            if let Some(pos) = cursor.position_in(layout.bounds()) {
                let h = layout.bounds().height.max(1.0);
                let ratio = (pos.y / h).clamp(0.0, 1.0);
                let is_upper = ratio < self.split_ratio;
                if state.last_zone != Some(is_upper) {
                    state.last_zone = Some(is_upper);
                    shell.publish((self.on_hover_zone)(is_upper));
                }
            } else {
                state.last_zone = None;
            }
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.active && cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Renderer> From<DropZone<'a, Message, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(zone: DropZone<'a, Message, Renderer>) -> Self {
        Self::new(zone)
    }
}
