use iced::Color;

// Typography — crisp high-legibility Apple-inspired neutrals
pub const TEXT_PRIMARY: Color = Color::from_rgb(0.95, 0.96, 0.98);
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.68, 0.71, 0.78);
pub const TEXT_DIM: Color = Color::from_rgb(0.46, 0.49, 0.56);

// Accent colors — refined macOS / iOS system tones (no harsh neon)
pub const ACCENT_BLUE: Color = Color::from_rgb(0.38, 0.63, 0.98);
pub const ACCENT_CYAN: Color = Color::from_rgb(0.38, 0.78, 0.95);
pub const ACCENT_GREEN: Color = Color::from_rgb(0.32, 0.82, 0.52);
pub const ACCENT_YELLOW: Color = Color::from_rgb(0.94, 0.76, 0.34);
pub const ACCENT_ORANGE: Color = Color::from_rgb(0.94, 0.56, 0.32);
pub const ACCENT_RED: Color = Color::from_rgb(0.92, 0.38, 0.44);
pub const ACCENT_MAGENTA: Color = Color::from_rgb(0.66, 0.50, 0.92);

/// Return a color with modified alpha.
pub fn with_alpha(color: Color, alpha: f32) -> Color {
    Color {
        a: alpha.clamp(0.0, 1.0),
        ..color
    }
}

/// Interpolate between two colors.
pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Get a theme-aware heat color from low -> mid -> high based on percentage (0-100).
pub fn heat_color_with(percent: f32, low: Color, mid: Color, high: Color) -> Color {
    let pct = percent.clamp(0.0, 100.0);
    if pct < 50.0 {
        lerp_color(low, mid, pct / 50.0)
    } else {
        lerp_color(mid, high, (pct - 50.0) / 50.0)
    }
}
