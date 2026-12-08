//! Single layered dual-tone volume slider widget.
//!
//! For standalone rules and groups, renders a single accent fill bar.
//! For grouped rules when the parent group is `< 100%` or muted, renders a lighter
//! base fill for the rule's own volume and a darker inner fill for the effective
//! WASAPI output volume.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::{Border, Color, Element, Event, Length, Rectangle, Shadow, Size, Theme, keyboard, mouse};

use crate::theme;

#[derive(Debug, Default)]
struct State {
    is_dragging: bool,
    shift_held: bool,
}

/// Custom dual-tone horizontal volume slider in `0.0..=1.0`.
pub struct DualSlider<'a, Message> {
    /// Current slider value (rule's own volume or group/master volume) in `0.0..=1.0`.
    value: f32,
    /// Optional effective output volume in `0.0..=1.0` (when grouped & attenuated/muted).
    effective: Option<f32>,
    /// Whether this slider's own item is muted.
    muted: bool,
    opacity: f32,
    on_change: Box<dyn Fn(f32) -> Message + 'a>,
    width: Length,
    height: f32,
}

impl<'a, Message> DualSlider<'a, Message> {
    pub fn new(
        value: f32,
        effective: Option<f32>,
        muted: bool,
        on_change: impl Fn(f32) -> Message + 'a,
    ) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            effective: effective.map(|v| v.clamp(0.0, 1.0)),
            muted,
            opacity: 1.0,
            on_change: Box::new(on_change),
            width: Length::Fill,
            height: 20.0,
        }
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    fn value_from_cursor(&self, bounds: Rectangle, cursor_x: f32) -> f32 {
        let thumb_radius = 6.0;
        let usable_width = (bounds.width - thumb_radius * 2.0).max(1.0);
        let rel = (cursor_x - (bounds.x + thumb_radius)) / usable_width;
        // Snap cleanly to whole percentage steps (0..=100) for crisp readouts.
        let pct = (rel.clamp(0.0, 1.0) * 100.0).round();
        pct / 100.0
    }
}

pub fn dual_slider<'a, Message>(
    value: f32,
    effective: Option<f32>,
    muted: bool,
    on_change: impl Fn(f32) -> Message + 'a,
) -> DualSlider<'a, Message> {
    DualSlider::new(value, effective, muted, on_change)
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for DualSlider<'_, Message>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, self.width, Length::Fixed(self.height))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.is_dragging = true;
                    let next = self.value_from_cursor(bounds, bounds.x + pos.x);
                    shell.publish((self.on_change)(next));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.is_dragging => {
                if let Some(pos) = cursor.position() {
                    let next = self.value_from_cursor(bounds, pos.x);
                    if (next - self.value).abs() > f32::EPSILON {
                        shell.publish((self.on_change)(next));
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.is_dragging =>
            {
                state.is_dragging = false;
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                state.shift_held = mods.shift();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let dy = match *delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y,
                };
                if dy.abs() > f32::EPSILON {
                    let step = if state.shift_held { 0.01 } else { 0.05 };
                    let dir = if dy > 0.0 { 1.0 } else { -1.0 };
                    let next = ((self.value + dir * step).clamp(0.0, 1.0) * 100.0).round() / 100.0;
                    if (next - self.value).abs() > f32::EPSILON {
                        shell.publish((self.on_change)(next));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.is_dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let is_hovered = cursor.is_over(bounds) || state.is_dragging;

        let track_height = 6.0;
        let thumb_radius = 6.0;
        let track_y = bounds.y + (bounds.height - track_height) * 0.5;
        let track_x = bounds.x + thumb_radius;
        let track_w = (bounds.width - thumb_radius * 2.0).max(1.0);

        let with_alpha = |c: Color| Color {
            a: c.a * self.opacity,
            ..c
        };

        // Background rail
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: track_x,
                    y: track_y,
                    width: track_w,
                    height: track_height,
                },
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                shadow: Shadow::default(),
                snap: true,
            },
            with_alpha(theme::BORDER),
        );

        let base_ratio = if self.muted { 0.0 } else { self.value };
        let eff_ratio = match self.effective {
            Some(eff) => eff,
            None => base_ratio,
        };

        // Optional lighter base fill (rule's own setting) when effective differs
        if self.effective.is_some() && base_ratio > 0.0 {
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: track_x,
                        y: track_y,
                        width: (track_w * base_ratio).max(track_height),
                        height: track_height,
                    },
                    border: Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    shadow: Shadow::default(),
                    snap: true,
                },
                with_alpha(theme::ACCENT_SOFT),
            );
        }

        // Primary effective fill
        if eff_ratio > 0.0 {
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: track_x,
                        y: track_y,
                        width: (track_w * eff_ratio).max(track_height),
                        height: track_height,
                    },
                    border: Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    shadow: Shadow::default(),
                    snap: true,
                },
                with_alpha(theme::ACCENT),
            );
        }

        // Circular thumb at `self.value`
        let thumb_cx = track_x + track_w * self.value;
        let thumb_cy = bounds.y + bounds.height * 0.5;
        let thumb_size = if is_hovered { 13.0 } else { 11.0 };
        let thumb_half = thumb_size * 0.5;

        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: thumb_cx - thumb_half,
                    y: thumb_cy - thumb_half,
                    width: thumb_size,
                    height: thumb_size,
                },
                border: Border {
                    color: with_alpha(if is_hovered { theme::ACCENT } else { theme::CARD }),
                    width: 2.0,
                    radius: thumb_half.into(),
                },
                shadow: Shadow::default(),
                snap: true,
            },
            with_alpha(if self.muted {
                theme::TEXT_MUTED
            } else {
                Color::WHITE
            }),
        );
    }
}

impl<'a, Message, Renderer> From<DualSlider<'a, Message>> for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(slider: DualSlider<'a, Message>) -> Self {
        Self::new(slider)
    }
}
