use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Stroke};
use iced::widget::{column, container, row, text};
use iced::{mouse, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};

use crate::metrics::gpu::{self, GpuMetrics, GpuVendor};
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{glass_pill_style, rounded_rect_path, PILL_RADIUS};
use crate::theme::GlassPalette;
use crate::ui::widgets::graph::embedded_graph_view;

/// Pure flat glass horizontal bar for GPU VRAM telemetry (zero gradients).
#[derive(Debug)]
struct HorizontalBar {
    percent: f32,
    color: Color,
    label: String,
    detail: String,
    palette: GlassPalette,
}

impl HorizontalBar {
    fn new(percent: f32, color: Color, label: &str, detail: &str, palette: GlassPalette) -> Self {
        Self {
            percent: percent.clamp(0.0, 100.0),
            color,
            label: label.to_string(),
            detail: detail.to_string(),
            palette,
        }
    }
}

impl<Message> canvas::Program<Message> for HorizontalBar {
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
        let bar_h = 10.0;
        let bar_y = (h - bar_h) / 2.0;

        frame.fill_text(canvas::Text {
            content: self.label.clone(),
            position: Point::new(0.0, bar_y + bar_h / 2.0),
            color: self.palette.text_secondary,
            size: iced::Pixels(11.0),
            font: Font {
                weight: Weight::Medium,
                ..Font::DEFAULT
            },
            vertical_alignment: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });

        let label_w = 44.0;
        let detail_text = format!("{:.0}%  {}", self.percent, self.detail);
        let detail_w = (detail_text.chars().count() as f32 * 6.8 + 8.0).clamp(96.0, 148.0);
        let bar_x = label_w;
        let bar_w = (w - label_w - detail_w - 8.0).max(20.0);

        // Flat recessed glass track
        let bg = rounded_rect_path(Point::new(bar_x, bar_y), Size::new(bar_w, bar_h), 5.0);
        frame.fill(&bg, with_alpha(self.palette.track_bg, 0.65));
        frame.stroke(
            &bg,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_specular, 0.14))
                .with_width(0.8),
        );

        // Clean flat translucent bar fill (zero gradients, zero neon tip)
        let fill_w = (bar_w * (self.percent / 100.0)).min(bar_w);
        if fill_w > 0.5 {
            let heat = self.palette.heat_color(self.percent);
            let bar_color = lerp_color(self.color, heat, 0.30);
            let fill = rounded_rect_path(Point::new(bar_x, bar_y), Size::new(fill_w, bar_h), 5.0);
            frame.fill(&fill, with_alpha(bar_color, 0.80));
        }

        frame.fill_text(canvas::Text {
            content: detail_text,
            position: Point::new(w, bar_y + bar_h / 2.0),
            color: lerp_color(self.color, Color::WHITE, 0.2),
            size: iced::Pixels(11.0),
            font: Font {
                weight: Weight::Medium,
                ..Font::DEFAULT
            },
            horizontal_alignment: iced::alignment::Horizontal::Right,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });

        vec![frame.into_geometry()]
    }
}

fn horizontal_bar_view<'a, Message: 'a>(
    percent: f32,
    color: Color,
    label: &str,
    detail: &str,
    palette: GlassPalette,
) -> Element<'a, Message> {
    Canvas::new(HorizontalBar::new(percent, color, label, detail, palette))
        .width(Length::Fill)
        .height(Length::Fixed(20.0))
        .into()
}

pub fn gpu_vendor_accent(gpu: &GpuMetrics, palette: GlassPalette) -> Color {
    match gpu.devices.first().map(|dev| &dev.vendor) {
        Some(GpuVendor::Amd) => palette.accent_red,
        Some(GpuVendor::Intel) => palette.accent_cyan,
        _ => palette.accent_green,
    }
}

pub fn gpu_panel_title(gpu: &GpuMetrics) -> String {
    if let Some(dev) = gpu.devices.first() {
        dev.name.clone()
    } else {
        "GPU".to_string()
    }
}

pub fn gpu_panel_summary(gpu: &GpuMetrics) -> String {
    if let Some(dev) = gpu.devices.first() {
        match dev.temperature_edge {
            Some(t) => format!("{:.0}% • {t:.0}°C", dev.gpu_usage),
            None => format!("{:.0}%", dev.gpu_usage),
        }
    } else {
        "Offline".to_string()
    }
}

pub fn gpu_header_badges<'a, Message: 'a>(
    gpu: &GpuMetrics,
    palette: GlassPalette,
) -> Option<Element<'a, Message>> {
    let dev = gpu.devices.first()?;
    let (vendor_label, vendor_color) = match dev.vendor {
        GpuVendor::Amd => ("AMD", palette.accent_red),
        GpuVendor::Intel => ("INTEL", palette.accent_cyan),
        GpuVendor::Nvidia => ("NVIDIA", palette.accent_green),
    };

    let vendor_badge = container(
        text(vendor_label)
            .size(9.0)
            .font(Font {
                weight: Weight::Bold,
                ..Font::DEFAULT
            })
            .color(lerp_color(vendor_color, Color::WHITE, 0.2)),
    )
    .padding(Padding::from([1, 6]))
    .style(move |_theme: &Theme| glass_pill_style(palette, vendor_color, PILL_RADIUS));

    let mut badges = row![vendor_badge]
        .spacing(4)
        .align_y(iced::Alignment::Center);

    if let Some(temp) = dev.temperature_edge {
        let temp_color = palette.heat_color(temp.min(100.0));
        badges = badges.push(stat_pill(format!("{temp:.0}°C"), temp_color, palette));
    }
    if let Some(clock) = dev.gpu_clock_mhz {
        badges = badges.push(stat_pill(
            format!("{clock}MHz"),
            palette.accent_cyan,
            palette,
        ));
    }
    if let Some(power) = dev.power_watts {
        badges = badges.push(stat_pill(
            format!("{power:.0}W"),
            palette.accent_orange,
            palette,
        ));
    }
    if let Some(rpm) = dev.fan_rpm {
        let fan_text = match dev.vendor {
            GpuVendor::Nvidia => format!("{rpm}%"),
            GpuVendor::Amd | GpuVendor::Intel => format!("{rpm}rpm"),
        };
        badges = badges.push(stat_pill(fan_text, palette.text_secondary, palette));
    }

    Some(badges.into())
}

/// Frameless GPU body hosted inside a unified `glass_panel_frame`.
pub fn gpu_panel_body<'a, Message: 'a>(
    gpu: &GpuMetrics,
    palette: GlassPalette,
) -> Element<'a, Message> {
    if !gpu.available || gpu.devices.is_empty() {
        return column![
            text("No GPU detected")
                .size(12)
                .color(palette.text_secondary),
            text("Supports AMD, Intel, and NVIDIA on Linux; AMD via IOKit on macOS")
                .size(10.5)
                .color(palette.text_dim),
        ]
        .spacing(4)
        .into();
    }

    let mut panels: Vec<Element<'a, Message>> = Vec::new();

    for (idx, dev) in gpu.devices.iter().enumerate() {
        let vram_bar = horizontal_bar_view(
            dev.vram_usage_percent,
            palette.accent_magenta,
            "VRAM",
            &format!(
                "{} / {}",
                gpu::format_vram(dev.vram_used),
                gpu::format_vram(dev.vram_total),
            ),
            palette,
        );

        let gpu_history = dev.gpu_history.values();
        let gpu_graph = embedded_graph_view(
            &gpu_history,
            100.0,
            palette.accent_green,
            "GPU Utilization",
            &format!("{:.0}%", dev.gpu_usage),
            palette,
        );

        let mut gpu_col = column![].spacing(5).height(Length::Fill);
        if idx > 0 {
            gpu_col = gpu_col.push(
                text(dev.name.clone())
                    .size(11.5)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..Font::DEFAULT
                    })
                    .color(palette.text_primary),
            );
        }
        gpu_col = gpu_col.push(vram_bar).push(gpu_graph);
        panels.push(gpu_col.into());
    }

    column(panels)
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn stat_pill<'a, Message: 'a>(
    label: String,
    tint: Color,
    palette: GlassPalette,
) -> Element<'a, Message> {
    container(
        text(label)
            .size(10)
            .font(Font {
                weight: Weight::Medium,
                ..Font::DEFAULT
            })
            .color(lerp_color(tint, Color::WHITE, 0.22)),
    )
    .padding(Padding::from([2, 8]))
    .style(move |_theme: &Theme| glass_pill_style(palette, tint, PILL_RADIUS))
    .into()
}
