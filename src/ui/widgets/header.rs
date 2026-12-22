use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, column, container, row, text, Space};
use iced::{mouse, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};

use crate::alerts::{Alert, AlertSeverity, AlertUnit};
use crate::metrics::battery::BatteryMetrics;
use crate::metrics::SystemMetrics;
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{
    glass_button_style, glass_pill_style, rounded_rect_path, CARD_RADIUS, PILL_RADIUS,
};
use crate::theme::GlassPalette;
use crate::ui::app::Message;
use crate::ui::widgets::liquid_glass::liquid_glass;

#[derive(Debug)]
struct RustTopEmblem {
    palette: GlassPalette,
}

impl<M> canvas::Program<M> for RustTopEmblem {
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
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let r = (bounds.width.min(bounds.height) * 0.44).max(6.0);

        // Clean frosted circular emblem (no outer glow halo)
        let orb = Path::circle(center, r);
        frame.fill(&orb, with_alpha(self.palette.glass_elevated, 0.72));
        frame.stroke(
            &orb,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_border, 0.24))
                .with_width(1.0),
        );

        let pulse = Path::new(|b| {
            b.move_to(Point::new(center.x - r * 0.52, center.y + 1.0));
            b.line_to(Point::new(center.x - r * 0.20, center.y + 1.0));
            b.line_to(Point::new(center.x - r * 0.04, center.y - r * 0.38));
            b.line_to(Point::new(center.x + r * 0.14, center.y + r * 0.32));
            b.line_to(Point::new(center.x + r * 0.30, center.y - 0.5));
            b.line_to(Point::new(center.x + r * 0.52, center.y - 0.5));
        });
        frame.stroke(
            &pulse,
            Stroke::default()
                .with_color(self.palette.accent_cyan)
                .with_width(1.6),
        );

        vec![frame.into_geometry()]
    }
}

#[derive(Debug)]
struct BatteryIndicator {
    percent: f32,
    palette: GlassPalette,
}

impl BatteryIndicator {
    fn new(metrics: &BatteryMetrics, palette: GlassPalette) -> Option<Self> {
        let percent = metrics
            .batteries
            .iter()
            .find_map(|battery| battery.capacity_percent);

        percent.map(|percent| Self {
            percent: percent.clamp(0.0, 100.0),
            palette,
        })
    }
}

impl<M> canvas::Program<M> for BatteryIndicator {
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
        let body_w = (w - 8.0).max(1.0);
        let body_h = (h - 4.0).max(1.0);
        let body_y = 2.0;
        let percent = self.percent.clamp(0.0, 100.0);
        let fill_color = self.palette.heat_color(100.0 - percent);

        let body = rounded_rect_path(
            Point::new(0.5, body_y + 0.5),
            Size::new(body_w - 1.0, body_h - 1.0),
            6.0,
        );
        frame.fill(&body, with_alpha(self.palette.track_bg, 0.60));
        frame.stroke(
            &body,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_specular, 0.30))
                .with_width(1.0),
        );

        let terminal = rounded_rect_path(
            Point::new(body_w + 1.5, h * 0.34),
            Size::new(4.0, h * 0.32),
            2.0,
        );
        frame.fill(&terminal, with_alpha(self.palette.glass_specular, 0.42));

        // Pure flat translucent battery fill (zero gradients)
        let fill_w = ((body_w - 6.0) * (percent / 100.0)).max(0.0);
        if fill_w > 0.5 {
            let fill = rounded_rect_path(
                Point::new(3.0, body_y + 3.0),
                Size::new(fill_w, (body_h - 6.0).max(1.0)),
                4.0,
            );
            frame.fill(&fill, with_alpha(fill_color, 0.48));
        }

        frame.fill_text(canvas::Text {
            content: format!("{percent:.0}%"),
            position: Point::new(body_w / 2.0, h / 2.0),
            color: lerp_color(fill_color, Color::WHITE, 0.35),
            size: iced::Pixels(10.5),
            font: Font {
                weight: Weight::Semibold,
                ..Font::DEFAULT
            },
            horizontal_alignment: iced::alignment::Horizontal::Center,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn header_view<'a>(
    metrics: &'a SystemMetrics,
    active_alerts: &'a [Alert],
    palette: GlassPalette,
    settings_open: bool,
) -> Element<'a, Message> {
    let emblem = Canvas::new(RustTopEmblem { palette })
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0));

    let title = text("RustTop")
        .size(18)
        .font(Font {
            weight: Weight::Bold,
            ..Font::DEFAULT
        })
        .color(palette.text_primary);

    let host_info = text(format!(
        "{}  •  {} {}  •  Kernel {}",
        metrics.hostname, metrics.os_name, metrics.os_version, metrics.kernel_version,
    ))
    .size(11.5)
    .color(palette.text_secondary);

    let left = row![emblem, column![title, host_info].spacing(1)]
        .spacing(10)
        .align_y(iced::Alignment::Center);

    let uptime_pill = meta_pill(
        format!("Up {}", metrics.format_uptime()),
        palette.accent_blue,
        palette,
    );

    let tasks_pill = meta_pill(
        format!(
            "Tasks {}  ({} run)",
            metrics.processes.total_count, metrics.processes.running_count
        ),
        palette.accent_cyan,
        palette,
    );

    let refresh_label = format!(
        "{}{}",
        metrics.collector_status.as_str(),
        metrics
            .last_refresh_duration
            .map(|d| format!(" {:.0}ms", d.as_secs_f64() * 1000.0))
            .unwrap_or_default(),
    );
    let collector_pill = meta_pill(refresh_label, palette.text_secondary, palette);

    let settings_btn = button(text("Customize").size(11).font(Font {
        weight: Weight::Medium,
        ..Font::DEFAULT
    }))
    .on_press(Message::ToggleSettings)
    .padding(Padding::from([4, 11]))
    .style(move |_theme: &Theme, status| {
        glass_button_style(palette, settings_open, palette.accent_cyan, status)
    });

    let mut header_row =
        row![left, Space::with_width(Length::Fill)].align_y(iced::Alignment::Center);

    if let Some(alert_badge) = alerts_badge(active_alerts, palette) {
        header_row = header_row.push(alert_badge);
    }

    if let Some(indicator) = BatteryIndicator::new(&metrics.battery, palette) {
        header_row = header_row.push(
            Canvas::new(indicator)
                .width(Length::Fixed(56.0))
                .height(Length::Fixed(24.0)),
        );
    }

    header_row = header_row
        .push(uptime_pill)
        .push(tasks_pill)
        .push(collector_pill)
        .push(settings_btn);

    liquid_glass(header_row.spacing(8), palette)
        .radius(CARD_RADIUS)
        .bezel(16.0)
        .padding(Padding::from([8, 14]))
        .width(Length::Fill)
        .height(Length::Shrink)
        .into()
}

fn meta_pill<'a>(label: String, tint: Color, palette: GlassPalette) -> Element<'a, Message> {
    container(
        text(label)
            .size(11)
            .color(lerp_color(tint, palette.text_primary, 0.35)),
    )
    .padding(Padding::from([3, 9]))
    .style(move |_theme: &Theme| glass_pill_style(palette, tint, PILL_RADIUS))
    .into()
}

fn alerts_badge<'a>(
    active_alerts: &'a [Alert],
    palette: GlassPalette,
) -> Option<Element<'a, Message>> {
    let first = active_alerts.first()?;
    let has_critical = active_alerts
        .iter()
        .any(|alert| alert.severity == AlertSeverity::Critical);
    let tint = if has_critical {
        palette.accent_red
    } else {
        palette.accent_yellow
    };
    let unit = match first.unit {
        AlertUnit::Percent => "%",
        AlertUnit::Celsius => "°C",
    };
    let label = if active_alerts.len() == 1 {
        format!("! {} {:.0}{}", first.label, first.value, unit)
    } else {
        format!(
            "! {} alerts • {} {:.0}{}",
            active_alerts.len(),
            first.label,
            first.value,
            unit
        )
    };

    Some(
        container(
            text(label)
                .size(11)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(lerp_color(tint, Color::WHITE, 0.2)),
        )
        .padding(Padding::from([3, 10]))
        .style(move |_theme: &Theme| glass_pill_style(palette, tint, PILL_RADIUS))
        .into(),
    )
}
