use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Stroke};
use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{mouse, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};

use crate::metrics::sensors::{temperature_status, SensorMetrics, SensorStatus};
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{glass_scrollable_style, rounded_rect_path, INNER_RADIUS};
use crate::theme::GlassPalette;

#[derive(Debug)]
struct ThermalBar {
    ratio: f32,
    color: Color,
    palette: GlassPalette,
}

impl<Message> canvas::Program<Message> for ThermalBar {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let bar_h = 6.0;
        let y = (h - bar_h) / 2.0;

        let track = rounded_rect_path(Point::new(0.0, y), Size::new(w, bar_h), 3.0);
        frame.fill(&track, with_alpha(self.palette.track_bg, 0.65));
        frame.stroke(
            &track,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_specular, 0.12))
                .with_width(0.6),
        );

        // Pure flat translucent bar (zero gradients)
        let fill_w = (w * self.ratio.clamp(0.0, 1.0)).min(w);
        if fill_w > 0.5 {
            let fill = rounded_rect_path(Point::new(0.0, y), Size::new(fill_w, bar_h), 3.0);
            frame.fill(&fill, with_alpha(self.color, 0.80));
        }

        vec![frame.into_geometry()]
    }
}

/// Frameless Sensors body hosted inside the unified right-panel `glass_panel_frame`.
pub fn sensors_panel_body<'a, Message: 'a>(
    sensors: &'a SensorMetrics,
    palette: GlassPalette,
) -> Element<'a, Message> {
    if sensors.components.is_empty() {
        return text("No thermal sensors exposed on this system")
            .size(11.5)
            .color(palette.text_dim)
            .into();
    }

    let mut cards = column![].spacing(6);
    for component in &sensors.components {
        let status = temperature_status(component.temperature, component.critical);
        let status_color = sensor_status_color(status, palette);
        let temp_str = component
            .temperature
            .map(|value| format!("{value:.1}°C"))
            .unwrap_or_else(|| "--".to_string());
        let limit_val = component.critical.or(component.max).unwrap_or(100.0);
        let limit_label = component
            .critical
            .or(component.max)
            .map(|value| format!("limit {value:.0}°C"))
            .unwrap_or_else(|| "no limit".to_string());
        let ratio = component
            .temperature
            .map(|t| (t / limit_val.max(1.0)).clamp(0.0, 1.0))
            .unwrap_or(0.0);

        let bar = Canvas::new(ThermalBar {
            ratio,
            color: status_color,
            palette,
        })
        .width(Length::Fill)
        .height(Length::Fixed(10.0));

        let card = container(
            column![
                row![
                    text(&component.label)
                        .size(11.5)
                        .font(Font {
                            weight: Weight::Medium,
                            ..Font::DEFAULT
                        })
                        .color(palette.text_primary),
                    Space::with_width(Length::Fill),
                    text(limit_label).size(10).color(palette.text_dim),
                    text(temp_str)
                        .size(11.5)
                        .font(Font {
                            weight: Weight::Semibold,
                            ..Font::DEFAULT
                        })
                        .color(lerp_color(status_color, Color::WHITE, 0.16)),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                bar,
            ]
            .spacing(4),
        )
        .padding(Padding::from([7, 10]))
        .style(move |_theme: &Theme| container::Style {
            background: Some(with_alpha(palette.track_bg, palette.surface_alpha(0.32)).into()),
            border: iced::Border {
                color: with_alpha(lerp_color(palette.glass_border, status_color, 0.22), 0.20),
                width: 1.0,
                radius: INNER_RADIUS.into(),
            },
            ..Default::default()
        })
        .width(Length::Fill);

        cards = cards.push(card);
    }

    scrollable(cards)
        .style(move |_theme, status| glass_scrollable_style(palette, status))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn sensor_status_color(status: SensorStatus, palette: GlassPalette) -> Color {
    match status {
        SensorStatus::Normal => palette.accent_green,
        SensorStatus::Warm => palette.accent_yellow,
        SensorStatus::Critical => palette.accent_red,
        SensorStatus::Unknown => palette.text_dim,
    }
}
