//! Embedded SVG icons for `gain-ui`.
//!
//! Raw `.svg` files live in `crates/gain-ui/assets/icons/` so they can be
//! edited or replaced directly and re-bundled at compile time.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{container, svg};
use iced::{Color, Element, Length};

const VOLUME_ON_SVG: &[u8] = include_bytes!("../assets/icons/volume_on.svg");
const VOLUME_MUTED_SVG: &[u8] = include_bytes!("../assets/icons/volume_muted.svg");
const EDIT_SVG: &[u8] = include_bytes!("../assets/icons/edit.svg");
const CHEVRON_RIGHT_SVG: &[u8] = include_bytes!("../assets/icons/chevron_right.svg");
const CHEVRON_DOWN_SVG: &[u8] = include_bytes!("../assets/icons/chevron_down.svg");
const CLOSE_SVG: &[u8] = include_bytes!("../assets/icons/close.svg");
const PLUS_SVG: &[u8] = include_bytes!("../assets/icons/plus.svg");
const SETTINGS_SVG: &[u8] = include_bytes!("../assets/icons/settings.svg");
const SCALE_LOG_SVG: &[u8] = include_bytes!("../assets/icons/scale_log.svg");
const SCALE_LINEAR_SVG: &[u8] = include_bytes!("../assets/icons/scale_linear.svg");
const MIDI_FADERS_SVG: &[u8] = include_bytes!("../assets/icons/midi_faders.svg");

fn tinted_svg<'a, M: 'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, M> {
    svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

/// Wraps an SVG icon in a fill container that centers it both horizontally and vertically
/// (ideal for square icon buttons).
fn centered_svg<'a, M: 'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, M> {
    container(tinted_svg(bytes, size, color))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .into()
}

pub fn volume<'a, M: 'a>(muted: bool, size: f32, color: Color) -> Element<'a, M> {
    let bytes = if muted {
        VOLUME_MUTED_SVG
    } else {
        VOLUME_ON_SVG
    };
    centered_svg(bytes, size, color)
}

pub fn edit<'a, M: 'a>(size: f32, color: Color) -> Element<'a, M> {
    centered_svg(EDIT_SVG, size, color)
}

pub fn close<'a, M: 'a>(size: f32, color: Color) -> Element<'a, M> {
    centered_svg(CLOSE_SVG, size, color)
}

pub fn plus<'a, M: 'a>(size: f32, color: Color) -> Element<'a, M> {
    centered_svg(PLUS_SVG, size, color)
}

pub fn settings<'a, M: 'a>(size: f32, color: Color) -> Element<'a, M> {
    centered_svg(SETTINGS_SVG, size, color)
}

pub fn scale_centered<'a, M: 'a>(logarithmic: bool, size: f32, color: Color) -> Element<'a, M> {
    let bytes = if logarithmic {
        SCALE_LOG_SVG
    } else {
        SCALE_LINEAR_SVG
    };
    centered_svg(bytes, size, color)
}

pub fn chevron<'a, M: 'a>(collapsed: bool, size: f32, color: Color) -> Element<'a, M> {
    let bytes = if collapsed {
        CHEVRON_RIGHT_SVG
    } else {
        CHEVRON_DOWN_SVG
    };
    tinted_svg(bytes, size, color)
}

pub fn chevron_centered<'a, M: 'a>(collapsed: bool, size: f32, color: Color) -> Element<'a, M> {
    let bytes = if collapsed {
        CHEVRON_RIGHT_SVG
    } else {
        CHEVRON_DOWN_SVG
    };
    centered_svg(bytes, size, color)
}

pub fn midi_faders<'a, M: 'a>(size: f32, color: Color) -> Element<'a, M> {
    tinted_svg(MIDI_FADERS_SVG, size, color)
}
