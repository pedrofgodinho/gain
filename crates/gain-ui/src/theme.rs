//! Catppuccin Mocha (Blue) visual palette and Iced 0.14 styling helpers for `gain`.

use iced::border::Radius;
use iced::font::{Font, Weight};
use iced::widget::{button, container, pick_list, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub const FONT_SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

// Catppuccin Mocha surface ramp
pub const BG: Color = Color::from_rgb(0.067, 0.067, 0.106); // Crust   #11111B
pub const CARD: Color = Color::from_rgb(0.094, 0.094, 0.145); // Mantle  #181825
pub const SURFACE: Color = Color::from_rgb(0.118, 0.118, 0.180); // Base    #1E1E2E
pub const SURFACE_HOVER: Color = Color::from_rgb(0.192, 0.196, 0.267); // Surface0 #313244
pub const TRACK: Color = Color::from_rgb(0.192, 0.196, 0.267); // Surface0 #313244
pub const BORDER: Color = Color::from_rgb(0.157, 0.161, 0.224); // Quiet hairline #282939
pub const BORDER_STRONG: Color = Color::from_rgb(0.271, 0.278, 0.353); // Surface1 #45475A

// Catppuccin Mocha typography
pub const TEXT: Color = Color::from_rgb(0.847, 0.875, 0.969); // Brightened Mocha Text #D8DFF7
pub const TEXT_MUTED: Color = Color::from_rgb(0.686, 0.714, 0.816); // Subtext0/1 #AFB6D0
pub const TEXT_DIM: Color = Color::from_rgb(0.576, 0.600, 0.698); // Overlay2   #9399B2
pub const TEXT_INACTIVE: Color = Color::from_rgb(0.620, 0.647, 0.749); // Overlay2+  #9EA5BF
pub const GHOST_TEXT: Color = Color::from_rgba(0.847, 0.875, 0.969, 0.65);
pub const GHOST_MUTED: Color = Color::from_rgba(0.686, 0.714, 0.816, 0.50);

// Catppuccin Mocha Blue accent & semantic colors
pub const ACCENT: Color = Color::from_rgb(0.537, 0.706, 0.980); // Blue  #89B4FA
pub const ACCENT_HOVER: Color = Color::from_rgb(0.612, 0.753, 0.984);
pub const ACCENT_PRESSED: Color = Color::from_rgb(0.455, 0.631, 0.933);
pub const ACCENT_SOFT: Color = Color::from_rgba(0.537, 0.706, 0.980, 0.30);
pub const ACCENT_TEXT: Color = Color::from_rgb(0.067, 0.067, 0.106); // Crust #11111B
pub const SUCCESS: Color = Color::from_rgb(0.651, 0.890, 0.631); // Green #A6E3A1
pub const DANGER: Color = Color::from_rgb(0.953, 0.545, 0.659); // Red   #F38BA8

// Opaque backdrop avoids tiny-skia partial-damage alpha accumulation when hovering inputs inside modals.
pub const BACKDROP: Color = Color::from_rgb(0.043, 0.043, 0.071); // Deep Crust #0B0B12

pub fn window_bg(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG)),
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CARD)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_drop_into(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CARD)),
        text_color: Some(TEXT),
        border: Border {
            color: ACCENT,
            width: 1.5,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn drag_ghost(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.118, 0.118, 0.180, 0.72))),
        text_color: Some(GHOST_TEXT),
        border: Border {
            color: Color::from_rgba(0.537, 0.706, 0.980, 0.55),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn drop_gap(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.537, 0.706, 0.980, 0.09))),
        border: Border {
            color: Color::from_rgba(0.537, 0.706, 0.980, 0.45),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn group_header(collapsed: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let radius = if collapsed {
            Radius::from(7.0)
        } else {
            Radius {
                top_left: 7.0,
                top_right: 7.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            }
        };
        container::Style {
            background: Some(Background::Color(SURFACE)),
            text_color: Some(TEXT),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius,
            },
            ..Default::default()
        }
    }
}

pub fn group_header_drop_into(collapsed: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let radius = if collapsed {
            Radius::from(7.0)
        } else {
            Radius {
                top_left: 7.0,
                top_right: 7.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            }
        };
        container::Style {
            background: Some(Background::Color(Color::from_rgba(0.537, 0.706, 0.980, 0.16))),
            text_color: Some(TEXT),
            border: Border {
                color: ACCENT,
                width: 1.0,
                radius,
            },
            ..Default::default()
        }
    }
}

pub fn segmented_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CARD)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn rule_match_chip(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    }
}

pub fn tooltip_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER_STRONG,
            width: 1.0,
            radius: 6.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 10.0,
        },
        ..Default::default()
    }
}

pub fn divider(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BORDER)),
        ..Default::default()
    }
}

pub fn dot(active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(if active {
            SUCCESS
        } else {
            Color::from_rgba(0.424, 0.439, 0.525, 0.30)
        })),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn modal_backdrop(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BACKDROP)),
        ..Default::default()
    }
}

pub fn modal_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CARD)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER_STRONG,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn tab_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(SURFACE_HOVER))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(SURFACE))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { TEXT } else { TEXT_MUTED },
            border: Border {
                radius: 5.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => ACCENT_HOVER,
        button::Status::Pressed => ACCENT_PRESSED,
        _ => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: ACCENT_TEXT,
        border: Border {
            radius: 6.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn secondary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, border_color) = match status {
        button::Status::Hovered => (SURFACE_HOVER, BORDER_STRONG),
        button::Status::Pressed => (SURFACE, ACCENT),
        _ => (SURFACE, BORDER),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn mute_icon_button(active_muted: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered if active_muted => {
                Some(Background::Color(Color::from_rgba(0.953, 0.545, 0.659, 0.22)))
            }
            button::Status::Hovered => Some(Background::Color(SURFACE_HOVER)),
            _ if active_muted => {
                Some(Background::Color(Color::from_rgba(0.953, 0.545, 0.659, 0.14)))
            }
            _ => None,
        };
        button::Style {
            background: bg,
            text_color: if active_muted { DANGER } else { TEXT_MUTED },
            border: Border {
                radius: 5.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn subtle_icon_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(SURFACE_HOVER)),
        _ => None,
    };
    button::Style {
        background: bg,
        text_color: match status {
            button::Status::Hovered => TEXT,
            _ => TEXT_MUTED,
        },
        border: Border {
            radius: 5.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn fold_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(SURFACE)),
        _ => None,
    };
    button::Style {
        background: bg,
        text_color: match status {
            button::Status::Hovered => TEXT,
            _ => TEXT_MUTED,
        },
        border: Border {
            radius: Radius {
                top_left: 0.0,
                top_right: 0.0,
                bottom_right: 7.0,
                bottom_left: 7.0,
            },
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn danger_text_button(_theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: match status {
            button::Status::Hovered => {
                Some(Background::Color(Color::from_rgba(0.953, 0.545, 0.659, 0.14)))
            }
            _ => None,
        },
        text_color: DANGER,
        border: Border {
            radius: 6.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered => BORDER_STRONG,
        _ => BORDER,
    };
    text_input::Style {
        background: Background::Color(SURFACE),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_DIM,
        value: TEXT,
        selection: ACCENT_SOFT,
    }
}

pub fn pick_list_style(_theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let border_color = match status {
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => ACCENT,
        pick_list::Status::Active => BORDER,
    };
    pick_list::Style {
        text_color: TEXT,
        placeholder_color: TEXT_DIM,
        handle_color: TEXT_MUTED,
        background: Background::Color(SURFACE),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
    }
}
