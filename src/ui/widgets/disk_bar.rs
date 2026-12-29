use std::f32::consts::{FRAC_PI_2, TAU};

use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{mouse, Color, Element, Length, Padding, Point, Radians, Rectangle, Renderer, Theme};

use crate::metrics::disk::{DiskInfo, DiskMetrics};
use crate::metrics::units::{format_binary_bytes, format_binary_rate};
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{glass_pill_style, glass_scrollable_style, INNER_RADIUS, PILL_RADIUS};
use crate::theme::GlassPalette;

#[derive(Debug)]
struct DiskDonutGauge {
    percent: f32,
    palette: GlassPalette,
}

impl DiskDonutGauge {
    fn new(percent: f32, palette: GlassPalette) -> Self {
        Self {
            percent: percent.clamp(0.0, 100.0),
            palette,
        }
    }
}

impl<Message> canvas::Program<Message> for DiskDonutGauge {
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
        let radius = ((w.min(h) - 10.0) / 2.0).max(15.0);
        let center = Point::new(w / 2.0, h / 2.0);
        let ring_w = 4.5;
        let percent = self.percent.clamp(0.0, 100.0);
        let used_color = self.palette.heat_color(percent);

        // Flat frosted circular backdrop
        let disc = Path::circle(center, radius + ring_w * 0.6);
        frame.fill(&disc, with_alpha(self.palette.track_bg, 0.52));
        frame.stroke(
            &disc,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_specular, 0.14))
                .with_width(0.8),
        );

        // Recessed track ring
        let track = Path::circle(center, radius);
        frame.stroke(
            &track,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_specular, 0.10))
                .with_width(ring_w),
        );

        // Crisp precision donut arc (zero neon glow)
        let start = -FRAC_PI_2;
        if percent > 0.2 {
            let sweep = (TAU * (percent / 100.0)).min(TAU - 0.001);
            let arc_path = Path::new(|builder| {
                builder.arc(canvas::path::Arc {
                    center,
                    radius,
                    start_angle: Radians(start),
                    end_angle: Radians(start + sweep),
                });
            });

            frame.stroke(
                &arc_path,
                Stroke::default()
                    .with_color(used_color)
                    .with_width(ring_w)
                    .with_line_cap(LineCap::Round),
            );
        }

        frame.fill_text(canvas::Text {
            content: format!("{percent:.0}%"),
            position: center,
            color: lerp_color(used_color, Color::WHITE, 0.25),
            size: iced::Pixels(10.5),
            font: Font {
                weight: Weight::Bold,
                ..Font::DEFAULT
            },
            horizontal_alignment: iced::alignment::Horizontal::Center,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn disk_summary(disks: &DiskMetrics) -> String {
    let visible: Vec<_> = disks.disks.iter().filter(|d| d.total_space > 0).collect();
    if let Some(root) = visible.first() {
        format!("{:.0}% • {} mounts", root.usage_percent, visible.len())
    } else {
        "0 mounts".to_string()
    }
}

/// Frameless Storage body hosted inside a unified `glass_panel_frame`.
pub fn disk_body<'a, Message: 'a>(
    disks: &'a DiskMetrics,
    palette: GlassPalette,
) -> Element<'a, Message> {
    let visible_disks: Vec<_> = disks
        .disks
        .iter()
        .filter(|disk| disk.total_space > 0)
        .collect();

    if visible_disks.is_empty() {
        return text("No disks detected")
            .size(12)
            .color(palette.text_dim)
            .into();
    }

    let mut rows = column![].spacing(6);
    for disk in visible_disks {
        rows = rows.push(disk_row_view::<Message>(disk, palette));
    }

    scrollable(rows)
        .style(move |_theme, status| glass_scrollable_style(palette, status))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn disk_row_view<'a, Message: 'a>(
    disk: &'a DiskInfo,
    palette: GlassPalette,
) -> Element<'a, Message> {
    let used = format_binary_bytes(disk.used_space);
    let total = format_binary_bytes(disk.total_space);
    let available = format_binary_bytes(disk.available_space);
    let fs_type = if disk.fs_type.trim().is_empty() {
        "fs"
    } else {
        disk.fs_type.as_str()
    };
    let pressure_color = palette.heat_color(disk.usage_percent);

    let fs_pill = container(text(fs_type).size(9.5).color(palette.text_secondary))
        .padding(Padding::from([1, 6]))
        .style(move |_theme: &Theme| {
            glass_pill_style(palette, palette.text_secondary, PILL_RADIUS)
        });

    let details = column![
        row![
            text(compact_mount_label(&disk.mount_point))
                .size(12)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(palette.text_primary),
            Space::with_width(Length::Fill),
            fs_pill,
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
        row![
            text(format!("{used} / {total}"))
                .size(10.5)
                .color(palette.text_secondary),
            Space::with_width(Length::Fill),
            text(format!("{available} free")).size(10).color(lerp_color(
                pressure_color,
                palette.text_secondary,
                0.35
            )),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
        row![
            text(format!("R {}", format_binary_rate(disk.read_rate)))
                .size(10)
                .color(palette.net_rx_color),
            text("•").size(10).color(palette.text_dim),
            text(format!("W {}", format_binary_rate(disk.write_rate)))
                .size(10)
                .color(palette.accent_orange),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
    ]
    .spacing(2)
    .width(Length::Fill);

    container(
        row![
            disk_gauge_view::<Message>(disk.usage_percent, palette),
            details
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill),
    )
    .padding(Padding::from([5, 9]))
    .style(move |_theme: &Theme| container::Style {
        background: Some(with_alpha(palette.track_bg, palette.surface_alpha(0.32)).into()),
        border: iced::Border {
            color: with_alpha(palette.glass_specular, 0.12),
            width: 1.0,
            radius: INNER_RADIUS.into(),
        },
        ..Default::default()
    })
    .width(Length::Fill)
    .into()
}

fn disk_gauge_view<'a, Message: 'a>(percent: f32, palette: GlassPalette) -> Element<'a, Message> {
    Canvas::new(DiskDonutGauge::new(percent, palette))
        .width(Length::Fixed(48.0))
        .height(Length::Fixed(48.0))
        .into()
}

fn compact_mount_label(mount_point: &str) -> String {
    const MAX_CHARS: usize = 20;

    if mount_point.chars().count() <= MAX_CHARS {
        return mount_point.to_string();
    }

    let mut compact: String = mount_point.chars().take(MAX_CHARS - 3).collect();
    compact.push_str("...");
    compact
}
