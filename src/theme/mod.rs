pub mod colors;
pub mod glass;

use iced::{Color, Theme};

/// Pure, understated translucent glass palette (flat surfaces, crisp 1px hairlines, zero gradients).
#[derive(Debug, Clone, Copy)]
pub struct GlassPalette {
    pub transparent: bool,
    pub opacity: f32,

    // Pure flat translucent surface alpha weights
    pub window_fill_alpha: f32,
    pub card_fill_alpha: f32,
    pub elevated_fill_alpha: f32,

    // Pure flat translucent surfaces
    pub window_base: Color,
    pub glass_surface: Color,
    pub glass_elevated: Color,

    // Hairline border, shadow, recessed tracks
    pub glass_specular: Color,
    pub glass_border: Color,
    pub glass_shadow: Color,
    pub track_bg: Color,

    // Typography
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_dim: Color,
    pub on_accent: Color,

    // Accents
    pub accent_blue: Color,
    pub accent_cyan: Color,
    pub accent_green: Color,
    pub accent_yellow: Color,
    pub accent_orange: Color,
    pub accent_red: Color,
    pub accent_magenta: Color,

    // Semantic bindings
    pub cpu_color: Color,
    pub mem_color: Color,
    pub net_rx_color: Color,
    pub net_tx_color: Color,
}

impl GlassPalette {
    pub fn from_theme(theme_name: &str, transparent: bool, opacity: f32) -> Self {
        let opacity = opacity.clamp(0.25, 1.0);
        match theme_name {
            "liquid-clear" => Self {
                transparent,
                opacity,
                window_fill_alpha: 0.22,
                card_fill_alpha: 0.22,
                elevated_fill_alpha: 0.30,
                window_base: Color::from_rgb(0.06, 0.07, 0.09),
                glass_surface: Color::from_rgb(0.16, 0.18, 0.22),
                glass_elevated: Color::from_rgb(0.22, 0.24, 0.29),
                glass_specular: Color::WHITE,
                glass_border: Color::from_rgb(0.92, 0.94, 0.98),
                glass_shadow: Color::from_rgb(0.0, 0.0, 0.02),
                track_bg: Color::from_rgb(0.08, 0.09, 0.12),
                text_primary: Color::WHITE,
                text_secondary: Color::from_rgb(0.78, 0.81, 0.87),
                text_dim: Color::from_rgb(0.56, 0.60, 0.68),
                on_accent: Color::from_rgb(0.04, 0.05, 0.08),
                accent_blue: colors::ACCENT_BLUE,
                accent_cyan: colors::ACCENT_CYAN,
                accent_green: colors::ACCENT_GREEN,
                accent_yellow: colors::ACCENT_YELLOW,
                accent_orange: colors::ACCENT_ORANGE,
                accent_red: colors::ACCENT_RED,
                accent_magenta: colors::ACCENT_MAGENTA,
                cpu_color: colors::ACCENT_CYAN,
                mem_color: colors::ACCENT_MAGENTA,
                net_rx_color: colors::ACCENT_GREEN,
                net_tx_color: colors::ACCENT_RED,
            },
            "nord" => Self {
                transparent,
                opacity,
                window_fill_alpha: 0.44,
                card_fill_alpha: 0.46,
                elevated_fill_alpha: 0.54,
                window_base: Color::from_rgb(0.09, 0.11, 0.15),
                glass_surface: Color::from_rgb(0.14, 0.17, 0.22),
                glass_elevated: Color::from_rgb(0.19, 0.22, 0.29),
                glass_specular: Color::from_rgb(0.90, 0.94, 0.98),
                glass_border: Color::from_rgb(0.78, 0.84, 0.92),
                glass_shadow: Color::from_rgb(0.01, 0.02, 0.04),
                track_bg: Color::from_rgb(0.09, 0.11, 0.15),
                text_primary: Color::from_rgb(0.93, 0.95, 0.98),
                text_secondary: Color::from_rgb(0.70, 0.76, 0.84),
                text_dim: Color::from_rgb(0.50, 0.56, 0.65),
                on_accent: Color::from_rgb(0.06, 0.08, 0.12),
                accent_blue: Color::from_rgb(0.51, 0.66, 0.85),
                accent_cyan: Color::from_rgb(0.53, 0.78, 0.84),
                accent_green: Color::from_rgb(0.60, 0.78, 0.58),
                accent_yellow: Color::from_rgb(0.90, 0.80, 0.54),
                accent_orange: Color::from_rgb(0.84, 0.58, 0.44),
                accent_red: Color::from_rgb(0.80, 0.44, 0.48),
                accent_magenta: Color::from_rgb(0.72, 0.58, 0.80),
                cpu_color: Color::from_rgb(0.53, 0.78, 0.84),
                mem_color: Color::from_rgb(0.72, 0.58, 0.80),
                net_rx_color: Color::from_rgb(0.60, 0.78, 0.58),
                net_tx_color: Color::from_rgb(0.80, 0.44, 0.48),
            },
            "aurora" | "catppuccin" => Self {
                transparent,
                opacity,
                window_fill_alpha: 0.44,
                card_fill_alpha: 0.44,
                elevated_fill_alpha: 0.52,
                window_base: Color::from_rgb(0.08, 0.08, 0.12),
                glass_surface: Color::from_rgb(0.14, 0.13, 0.20),
                glass_elevated: Color::from_rgb(0.19, 0.18, 0.27),
                glass_specular: Color::from_rgb(0.94, 0.92, 0.98),
                glass_border: Color::from_rgb(0.84, 0.80, 0.94),
                glass_shadow: Color::from_rgb(0.02, 0.01, 0.04),
                track_bg: Color::from_rgb(0.09, 0.08, 0.13),
                text_primary: Color::from_rgb(0.94, 0.93, 0.98),
                text_secondary: Color::from_rgb(0.73, 0.71, 0.83),
                text_dim: Color::from_rgb(0.53, 0.51, 0.63),
                on_accent: Color::from_rgb(0.06, 0.05, 0.10),
                accent_blue: Color::from_rgb(0.54, 0.70, 0.94),
                accent_cyan: Color::from_rgb(0.56, 0.84, 0.82),
                accent_green: Color::from_rgb(0.62, 0.84, 0.62),
                accent_yellow: Color::from_rgb(0.94, 0.84, 0.64),
                accent_orange: Color::from_rgb(0.94, 0.68, 0.52),
                accent_red: Color::from_rgb(0.90, 0.54, 0.64),
                accent_magenta: Color::from_rgb(0.78, 0.64, 0.92),
                cpu_color: Color::from_rgb(0.56, 0.84, 0.82),
                mem_color: Color::from_rgb(0.78, 0.64, 0.92),
                net_rx_color: Color::from_rgb(0.62, 0.84, 0.62),
                net_tx_color: Color::from_rgb(0.90, 0.54, 0.64),
            },
            "high-contrast" => Self {
                transparent,
                opacity: opacity.max(0.72),
                window_fill_alpha: 0.78,
                card_fill_alpha: 0.74,
                elevated_fill_alpha: 0.82,
                window_base: Color::from_rgb(0.02, 0.025, 0.03),
                glass_surface: Color::from_rgb(0.08, 0.09, 0.11),
                glass_elevated: Color::from_rgb(0.13, 0.14, 0.17),
                glass_specular: Color::WHITE,
                glass_border: Color::from_rgb(0.88, 0.91, 0.96),
                glass_shadow: Color::BLACK,
                track_bg: Color::from_rgb(0.04, 0.045, 0.06),
                text_primary: Color::WHITE,
                text_secondary: Color::from_rgb(0.84, 0.87, 0.92),
                text_dim: Color::from_rgb(0.62, 0.66, 0.74),
                on_accent: Color::BLACK,
                accent_blue: Color::from_rgb(0.46, 0.72, 1.0),
                accent_cyan: Color::from_rgb(0.36, 0.88, 0.98),
                accent_green: Color::from_rgb(0.36, 0.90, 0.56),
                accent_yellow: Color::from_rgb(0.98, 0.86, 0.36),
                accent_orange: Color::from_rgb(0.98, 0.64, 0.30),
                accent_red: Color::from_rgb(0.98, 0.38, 0.46),
                accent_magenta: Color::from_rgb(0.80, 0.56, 0.98),
                cpu_color: Color::from_rgb(0.36, 0.88, 0.98),
                mem_color: Color::from_rgb(0.80, 0.56, 0.98),
                net_rx_color: Color::from_rgb(0.36, 0.90, 0.56),
                net_tx_color: Color::from_rgb(0.98, 0.38, 0.46),
            },
            _ => Self {
                transparent,
                opacity,
                // Refined charcoal glass
                window_fill_alpha: 0.48,
                card_fill_alpha: 0.50,
                elevated_fill_alpha: 0.58,
                window_base: Color::from_rgb(0.086, 0.090, 0.102),
                glass_surface: Color::from_rgb(0.125, 0.130, 0.148),
                glass_elevated: Color::from_rgb(0.168, 0.175, 0.198),
                glass_specular: Color::WHITE,
                glass_border: Color::from_rgb(0.88, 0.90, 0.95),
                glass_shadow: Color::from_rgb(0.0, 0.0, 0.015),
                track_bg: Color::from_rgb(0.078, 0.082, 0.096),
                text_primary: colors::TEXT_PRIMARY,
                text_secondary: colors::TEXT_SECONDARY,
                text_dim: colors::TEXT_DIM,
                on_accent: Color::from_rgb(0.05, 0.06, 0.08),
                accent_blue: colors::ACCENT_BLUE,
                accent_cyan: colors::ACCENT_CYAN,
                accent_green: colors::ACCENT_GREEN,
                accent_yellow: colors::ACCENT_YELLOW,
                accent_orange: colors::ACCENT_ORANGE,
                accent_red: colors::ACCENT_RED,
                accent_magenta: colors::ACCENT_MAGENTA,
                cpu_color: colors::ACCENT_CYAN,
                mem_color: colors::ACCENT_MAGENTA,
                net_rx_color: colors::ACCENT_GREEN,
                net_tx_color: colors::ACCENT_RED,
            },
        }
    }

    /// Scales a base glass opacity according to transparency & user opacity setting.
    pub fn surface_alpha(self, base: f32) -> f32 {
        if self.transparent {
            (base * (0.32 + 0.85 * self.opacity)).clamp(0.08, 0.90)
        } else {
            (base + 0.34).clamp(0.42, 0.94)
        }
    }

    /// Scales crisp 1px glass hairline border opacity.
    pub fn border_alpha(self, base: f32) -> f32 {
        if self.transparent {
            (base * 1.1).clamp(0.08, 0.36)
        } else {
            base.clamp(0.08, 0.32)
        }
    }

    pub fn heat_color(self, percent: f32) -> Color {
        colors::heat_color_with(
            percent,
            self.accent_green,
            self.accent_yellow,
            self.accent_red,
        )
    }
}

pub fn app_theme(theme_name: &str) -> Theme {
    let p = GlassPalette::from_theme(theme_name, true, 0.78);
    let palette = iced::theme::Palette {
        background: p.window_base,
        text: p.text_primary,
        primary: p.accent_cyan,
        success: p.accent_green,
        danger: p.accent_red,
    };

    Theme::custom(format!("RustTop {}", theme_label(theme_name)), palette)
}

pub fn next_theme(theme_name: &str) -> &'static str {
    match theme_name {
        "tokyo-night" => "liquid-clear",
        "liquid-clear" => "nord",
        "nord" => "aurora",
        "aurora" | "catppuccin" => "high-contrast",
        _ => "tokyo-night",
    }
}

pub fn theme_label(theme_name: &str) -> &'static str {
    match theme_name {
        "liquid-clear" => "Liquid Clear",
        "nord" => "Arctic Frost",
        "aurora" | "catppuccin" => "Aurora Glass",
        "high-contrast" => "Obsidian Clarity",
        _ => "Liquid Glass",
    }
}

#[cfg(test)]
mod tests {
    use super::{next_theme, GlassPalette};

    #[test]
    fn theme_cycle_is_stable() {
        assert_eq!(next_theme("tokyo-night"), "liquid-clear");
        assert_eq!(next_theme("liquid-clear"), "nord");
        assert_eq!(next_theme("nord"), "aurora");
        assert_eq!(next_theme("aurora"), "high-contrast");
        assert_eq!(next_theme("high-contrast"), "tokyo-night");
    }

    #[test]
    fn glass_palette_clamps_opacity() {
        let low = GlassPalette::from_theme("tokyo-night", true, 0.0);
        let high = GlassPalette::from_theme("tokyo-night", true, 2.0);
        assert!((low.opacity - 0.25).abs() < f32::EPSILON);
        assert!((high.opacity - 1.0).abs() < f32::EPSILON);
    }
}
