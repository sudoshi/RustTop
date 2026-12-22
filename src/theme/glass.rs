use iced::widget::canvas::{Frame, Path, Stroke};
use iced::widget::{button, container, scrollable, text_input};
use iced::{border, Background, Border, Color, Point, Rectangle, Shadow, Size, Vector};

use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::GlassPalette;

/// Concentric corner radii.
pub const CARD_RADIUS: f32 = 16.0;
pub const INNER_RADIUS: f32 = 10.0;
pub const PILL_RADIUS: f32 = 999.0;

/// Pure flat translucent glass window backdrop (zero gradients).
pub fn window_backdrop_style(palette: GlassPalette) -> container::Style {
    let bg = if palette.transparent {
        with_alpha(
            palette.window_base,
            (palette.window_fill_alpha * palette.opacity).clamp(0.06, 0.88),
        )
    } else {
        palette.window_base
    };

    container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(palette.text_primary),
        border: Border {
            color: with_alpha(
                palette.glass_specular,
                if palette.transparent { 0.22 } else { 0.10 },
            ),
            width: if palette.transparent { 1.0 } else { 0.0 },
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

/// Elevated inner Liquid Glass surface (detail cards, confirmation banners).
pub fn glass_elevated_style(
    palette: GlassPalette,
    accent: Option<Color>,
    radius: f32,
) -> container::Style {
    let base = match accent {
        Some(tint) => lerp_color(palette.glass_elevated, tint, 0.08),
        None => palette.glass_elevated,
    };

    let border_color = match accent {
        Some(tint) => with_alpha(
            lerp_color(palette.glass_border, tint, 0.26),
            palette.border_alpha(0.30),
        ),
        None => with_alpha(palette.glass_border, palette.border_alpha(0.24)),
    };

    container::Style {
        background: Some(Background::Color(with_alpha(
            base,
            palette.surface_alpha(0.52),
        ))),
        text_color: Some(palette.text_primary),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: radius.into(),
        },
        shadow: Shadow {
            color: with_alpha(palette.glass_shadow, 0.20),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
    }
}

/// Pure flat translucent glass pill badge (telemetry stats, alerts, status tags).
pub fn glass_pill_style(palette: GlassPalette, tint: Color, radius: f32) -> container::Style {
    let fill = lerp_color(palette.glass_elevated, tint, 0.14);
    container::Style {
        background: Some(Background::Color(with_alpha(
            fill,
            palette.surface_alpha(0.28),
        ))),
        text_color: Some(tint),
        border: Border {
            color: with_alpha(palette.glass_border, 0.16),
            width: 1.0,
            radius: radius.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Crisp iOS-style frosted keycap badge for the bottom help bar.
pub fn glass_keycap_style(palette: GlassPalette) -> container::Style {
    container::Style {
        background: Some(Background::Color(with_alpha(palette.glass_specular, 0.13))),
        text_color: Some(palette.text_primary),
        border: Border {
            color: with_alpha(palette.glass_specular, 0.28),
            width: 1.0,
            radius: 6.0.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Interactive Liquid Glass capsule button (zero gradients).
pub fn glass_button_style(
    palette: GlassPalette,
    active: bool,
    accent: Color,
    status: button::Status,
) -> button::Style {
    if active {
        let bg = match status {
            button::Status::Hovered => lerp_color(accent, Color::WHITE, 0.16),
            button::Status::Pressed => lerp_color(accent, palette.window_base, 0.10),
            _ => accent,
        };

        button::Style {
            background: Some(Background::Color(with_alpha(bg, 0.88))),
            text_color: palette.on_accent,
            border: Border {
                color: with_alpha(Color::WHITE, 0.24),
                width: 1.0,
                radius: PILL_RADIUS.into(),
            },
            shadow: Shadow::default(),
        }
    } else {
        let (bg_alpha, border_alpha, text_color) = match status {
            button::Status::Hovered => (0.58, 0.38, palette.text_primary),
            button::Status::Pressed => (0.68, 0.46, palette.text_primary),
            _ => (0.34, 0.22, palette.text_secondary),
        };

        let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            lerp_color(palette.glass_elevated, accent, 0.14)
        } else {
            palette.glass_elevated
        };

        button::Style {
            background: Some(Background::Color(with_alpha(
                bg,
                palette.surface_alpha(bg_alpha),
            ))),
            text_color,
            border: Border {
                color: with_alpha(
                    lerp_color(palette.glass_border, accent, 0.20),
                    palette.border_alpha(border_alpha),
                ),
                width: 1.0,
                radius: PILL_RADIUS.into(),
            },
            shadow: Shadow::default(),
        }
    }
}

/// Minimal circular/pill panel control button (−, +, ⤢, ↓) in each panel's top-right corner.
pub fn panel_control_button_style(
    palette: GlassPalette,
    active: bool,
    accent: Color,
    status: button::Status,
) -> button::Style {
    if active {
        return button::Style {
            background: Some(Background::Color(with_alpha(accent, 0.26))),
            text_color: lerp_color(accent, Color::WHITE, 0.25),
            border: Border {
                color: with_alpha(accent, 0.55),
                width: 1.0,
                radius: PILL_RADIUS.into(),
            },
            shadow: Shadow::default(),
        };
    }

    let (alpha, border_alpha, text_color) = match status {
        button::Status::Hovered => (0.20, 0.38, palette.text_primary),
        button::Status::Pressed => (0.28, 0.48, palette.text_primary),
        _ => (0.08, 0.16, palette.text_secondary),
    };

    button::Style {
        background: Some(Background::Color(with_alpha(palette.glass_specular, alpha))),
        text_color,
        border: Border {
            color: with_alpha(palette.glass_specular, border_alpha),
            width: 1.0,
            radius: PILL_RADIUS.into(),
        },
        shadow: Shadow::default(),
    }
}

/// Pure frosted glass search input with luminous accent ring on focus.
pub fn glass_input_style(palette: GlassPalette, status: text_input::Status) -> text_input::Style {
    let (bg_alpha, border_color, border_width) = match status {
        text_input::Status::Focused => (0.56, with_alpha(palette.accent_cyan, 0.80), 1.25),
        text_input::Status::Hovered => (0.48, with_alpha(palette.glass_specular, 0.36), 1.0),
        _ => (
            0.38,
            with_alpha(palette.glass_border, palette.border_alpha(0.24)),
            1.0,
        ),
    };

    text_input::Style {
        background: Background::Color(with_alpha(
            palette.track_bg,
            palette.surface_alpha(bg_alpha),
        )),
        border: Border {
            color: border_color,
            width: border_width,
            radius: PILL_RADIUS.into(),
        },
        icon: palette.text_secondary,
        placeholder: palette.text_dim,
        value: palette.text_primary,
        selection: with_alpha(palette.accent_cyan, 0.30),
    }
}

/// Sleek minimal translucent pill scrollbar.
pub fn glass_scrollable_style(
    palette: GlassPalette,
    status: scrollable::Status,
) -> scrollable::Style {
    let base_rail = scrollable::Rail {
        background: Some(Background::Color(with_alpha(palette.track_bg, 0.12))),
        border: border::rounded(8),
        scroller: scrollable::Scroller {
            color: with_alpha(palette.glass_specular, 0.24),
            border: Border {
                color: with_alpha(palette.glass_specular, 0.18),
                width: 1.0,
                radius: 8.0.into(),
            },
        },
    };

    let hovered_rail = scrollable::Rail {
        scroller: scrollable::Scroller {
            color: with_alpha(palette.accent_cyan, 0.56),
            border: Border {
                color: with_alpha(palette.accent_cyan, 0.45),
                width: 1.0,
                radius: 8.0.into(),
            },
        },
        ..base_rail
    };

    let dragged_rail = scrollable::Rail {
        scroller: scrollable::Scroller {
            color: with_alpha(palette.accent_cyan, 0.82),
            border: Border {
                color: with_alpha(Color::WHITE, 0.40),
                width: 1.0,
                radius: 8.0.into(),
            },
        },
        ..base_rail
    };

    match status {
        scrollable::Status::Active => scrollable::Style {
            container: container::Style::default(),
            vertical_rail: base_rail,
            horizontal_rail: base_rail,
            gap: None,
        },
        scrollable::Status::Hovered {
            is_horizontal_scrollbar_hovered,
            is_vertical_scrollbar_hovered,
        } => scrollable::Style {
            container: container::Style::default(),
            vertical_rail: if is_vertical_scrollbar_hovered {
                hovered_rail
            } else {
                base_rail
            },
            horizontal_rail: if is_horizontal_scrollbar_hovered {
                hovered_rail
            } else {
                base_rail
            },
            gap: None,
        },
        scrollable::Status::Dragged {
            is_horizontal_scrollbar_dragged,
            is_vertical_scrollbar_dragged,
        } => scrollable::Style {
            container: container::Style::default(),
            vertical_rail: if is_vertical_scrollbar_dragged {
                dragged_rail
            } else {
                base_rail
            },
            horizontal_rail: if is_horizontal_scrollbar_dragged {
                dragged_rail
            } else {
                base_rail
            },
            gap: None,
        },
    }
}

/// Pure cubic-Bézier rounded rectangle path that avoids `iced_graphics`'s `arc_to`
/// `acos()` NaN bug on fractional layout bounds (affecting both wgpu and tiny-skia).
pub fn rounded_rect_path(top_left: Point, size: Size, radius: f32) -> Path {
    let w = size.width.max(0.0);
    let h = size.height.max(0.0);
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));

    if r <= 0.01 {
        return Path::rectangle(top_left, Size::new(w, h));
    }

    let k = r * 0.552_284_8;
    let x0 = top_left.x;
    let y0 = top_left.y;
    let x1 = x0 + w;
    let y1 = y0 + h;

    Path::new(|b| {
        b.move_to(Point::new(x0 + r, y0));
        b.line_to(Point::new(x1 - r, y0));
        b.bezier_curve_to(
            Point::new(x1 - r + k, y0),
            Point::new(x1, y0 + r - k),
            Point::new(x1, y0 + r),
        );
        b.line_to(Point::new(x1, y1 - r));
        b.bezier_curve_to(
            Point::new(x1, y1 - r + k),
            Point::new(x1 - r + k, y1),
            Point::new(x1 - r, y1),
        );
        b.line_to(Point::new(x0 + r, y1));
        b.bezier_curve_to(
            Point::new(x0 + r - k, y1),
            Point::new(x0, y1 - r + k),
            Point::new(x0, y1 - r),
        );
        b.line_to(Point::new(x0, y0 + r));
        b.bezier_curve_to(
            Point::new(x0, y0 + r - k),
            Point::new(x0 + r - k, y0),
            Point::new(x0 + r, y0),
        );
        b.close();
    })
}

/// Draws a pure gradient-free iOS 26 Liquid Glass inner surface inside a Canvas:
/// flat translucent glass plate + crisp hairline specular border.
pub fn draw_embedded_glass_plate(
    frame: &mut Frame,
    bounds: Rectangle,
    radius: f32,
    palette: GlassPalette,
    accent: Option<Color>,
) {
    let w = bounds.width;
    let h = bounds.height;
    if w <= 2.0 || h <= 2.0 {
        return;
    }

    let rect = rounded_rect_path(
        Point::new(0.5, 0.5),
        Size::new((w - 1.0).max(0.0), (h - 1.0).max(0.0)),
        radius,
    );

    let fill_base = match accent {
        Some(tint) => lerp_color(palette.track_bg, tint, 0.04),
        None => palette.track_bg,
    };
    frame.fill(&rect, with_alpha(fill_base, palette.surface_alpha(0.32)));

    let border_color = match accent {
        Some(tint) => with_alpha(
            lerp_color(palette.glass_border, tint, 0.16),
            palette.border_alpha(0.18),
        ),
        None => with_alpha(palette.glass_border, palette.border_alpha(0.16)),
    };
    frame.stroke(
        &rect,
        Stroke::default().with_color(border_color).with_width(1.0),
    );
}
