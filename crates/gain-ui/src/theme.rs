//! Visual palette and Iced 0.14 styling helpers for `gain`.

use iced::widget::{button, container, pick_list, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub const BG: Color = Color::from_rgb(0.071, 0.078, 0.094); // #121418
pub const CARD: Color = Color::from_rgb(0.102, 0.114, 0.141); // #1A1D24
pub const SURFACE: Color = Color::from_rgb(0.133, 0.149, 0.188); // #222630
pub const SURFACE_HOVER: Color = Color::from_rgb(0.165, 0.188, 0.239); // #2A303D
pub const BORDER: Color = Color::from_rgb(0.180, 0.204, 0.259); // #2E3442
pub const TEXT: Color = Color::from_rgb(0.925, 0.937, 0.957); // #ECEFF4
pub const TEXT_MUTED: Color = Color::from_rgb(0.557, 0.592, 0.659); // #8E97A8
pub const TEXT_DIM: Color = Color::from_rgb(0.420, 0.455, 0.525); // #6B7486
pub const GHOST_TEXT: Color = Color::from_rgba(0.925, 0.937, 0.957, 0.60);
pub const GHOST_MUTED: Color = Color::from_rgba(0.557, 0.592, 0.659, 0.48);
pub const ACCENT: Color = Color::from_rgb(0.306, 0.604, 0.945); // #4E9AF1
pub const ACCENT_SOFT: Color = Color::from_rgba(0.306, 0.604, 0.945, 0.30);
pub const ACCENT_TEXT: Color = Color::from_rgb(0.055, 0.075, 0.110);
pub const SUCCESS: Color = Color::from_rgb(0.204, 0.827, 0.600); // #34D399
pub const SUCCESS_BG: Color = Color::from_rgba(0.204, 0.827, 0.600, 0.14);
pub const DANGER: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
pub const BACKDROP: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.58);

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
            radius: 10.0.into(),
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
            width: 2.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn drag_ghost(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.133, 0.153, 0.200, 0.50))),
        text_color: Some(GHOST_TEXT),
        border: Border {
            color: Color::from_rgba(0.306, 0.604, 0.945, 0.45),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    }
}

pub fn ghost_chip(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.102, 0.114, 0.141, 0.40))),
        text_color: Some(GHOST_TEXT),
        border: Border {
            color: Color::from_rgba(0.180, 0.204, 0.259, 0.40),
            width: 1.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    }
}

pub fn drop_gap(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.306, 0.604, 0.945, 0.08))),
        border: Border {
            color: Color::from_rgba(0.306, 0.604, 0.945, 0.38),
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn group_header(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        text_color: Some(TEXT),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn group_header_drop_into(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.306, 0.604, 0.945, 0.16))),
        text_color: Some(TEXT),
        border: Border {
            color: ACCENT,
            width: 1.5,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn segmented_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_active(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SUCCESS_BG)),
        text_color: Some(SUCCESS),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn badge_inactive(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BORDER)),
        text_color: Some(TEXT_MUTED),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn rule_match_chip(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CARD)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn tooltip_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb(0.08, 0.09, 0.12))),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER,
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
        background: Some(Background::Color(if active { SUCCESS } else { BORDER })),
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
            color: BORDER,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    }
}

pub fn tab_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(CARD))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(SURFACE_HOVER))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { TEXT } else { TEXT_MUTED },
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn filter_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(ACCENT))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(SURFACE_HOVER))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { ACCENT_TEXT } else { TEXT_MUTED },
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(0.380, 0.659, 0.969),
        button::Status::Pressed => Color::from_rgb(0.247, 0.533, 0.878),
        _ => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: ACCENT_TEXT,
        border: Border {
            radius: 7.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn secondary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, border_color) = match status {
        button::Status::Hovered => (SURFACE_HOVER, ACCENT),
        button::Status::Pressed => (SURFACE, ACCENT),
        _ => (SURFACE, BORDER),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn icon_button(active_muted: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => SURFACE_HOVER,
            _ if active_muted => Color::from_rgba(0.973, 0.443, 0.443, 0.14),
            _ => SURFACE,
        };
        let border_color = if active_muted {
            Color::from_rgba(0.973, 0.443, 0.443, 0.45)
        } else {
            BORDER
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active_muted { DANGER } else { TEXT },
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 5.0.into(),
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
        button::Status::Hovered => Some(Background::Color(Color::from_rgba(0.133, 0.149, 0.188, 0.7))),
        _ => Some(Background::Color(Color::from_rgba(0.133, 0.149, 0.188, 0.3))),
    };
    button::Style {
        background: bg,
        text_color: match status {
            button::Status::Hovered => TEXT,
            _ => TEXT_MUTED,
        },
        border: Border::default(),
        ..Default::default()
    }
}

pub fn danger_text_button(_theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: match status {
            button::Status::Hovered => Some(Background::Color(Color::from_rgba(0.973, 0.443, 0.443, 0.14))),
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

pub fn link_button(_theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: match status {
            button::Status::Hovered => Some(Background::Color(Color::from_rgba(0.306, 0.604, 0.945, 0.14))),
            _ => None,
        },
        text_color: ACCENT,
        border: Border {
            radius: 5.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered => Color::from_rgb(0.25, 0.28, 0.35),
        _ => BORDER,
    };
    text_input::Style {
        background: Background::Color(SURFACE),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 7.0.into(),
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
            radius: 7.0.into(),
        },
    }
}
