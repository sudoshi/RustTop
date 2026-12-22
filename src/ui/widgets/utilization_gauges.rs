use std::f32::consts::PI;

use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme};

use crate::metrics::cpu::CpuMetrics;
use crate::metrics::gpu::GpuMetrics;
use crate::metrics::memory::MemoryMetrics;
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::rounded_rect_path;
use crate::theme::GlassPalette;

#[derive(Debug)]
struct SystemUsageGauges {
    gauges: Vec<UsageGauge>,
    palette: GlassPalette,
}

#[derive(Debug)]
struct UsageGauge {
    label: String,
    subtitle: String,
    percent: Option<f32>,
    accent: Color,
}

impl UsageGauge {
    fn active(label: &str, subtitle: String, percent: f32, accent: Color) -> Self {
        Self {
            label: label.to_string(),
            subtitle,
            percent: Some(percent.clamp(0.0, 100.0)),
            accent,
        }
    }

    fn unavailable(label: &str, subtitle: String, accent: Color) -> Self {
        Self {
            label: label.to_string(),
            subtitle,
            percent: None,
            accent,
        }
    }
}

impl SystemUsageGauges {
    fn new(
        cpu: &CpuMetrics,
        gpu: &GpuMetrics,
        memory: &MemoryMetrics,
        show_cpu: bool,
        show_gpu: bool,
        show_memory: bool,
        palette: GlassPalette,
    ) -> Self {
        let mut gauges = Vec::new();

        if show_cpu {
            gauges.push(UsageGauge::active(
                "CPU",
                format!("{} threads", cpu.core_count),
                cpu.global_usage,
                palette.cpu_color,
            ));
        }

        if show_gpu {
            let gpu_summary = gpu.available.then_some(()).and_then(|_| {
                gpu.devices
                    .iter()
                    .max_by(|a, b| a.gpu_usage.total_cmp(&b.gpu_usage))
            });

            gauges.push(match gpu_summary {
                Some(dev) => {
                    let sub = dev
                        .temperature_edge
                        .map(|t| format!("{t:.0}°C"))
                        .unwrap_or_else(|| format!("VRAM {:.0}%", dev.vram_usage_percent));
                    UsageGauge::active("GPU", sub, dev.gpu_usage, palette.accent_green)
                }
                None => UsageGauge::unavailable("GPU", "offline".to_string(), palette.accent_green),
            });
        }

        if show_memory {
            gauges.push(UsageGauge::active(
                "Memory",
                MemoryMetrics::format_bytes(memory.used_mem),
                memory.mem_usage_percent,
                palette.mem_color,
            ));
        }

        Self { gauges, palette }
    }
}

impl<Message> canvas::Program<Message> for SystemUsageGauges {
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

        if self.gauges.is_empty() {
            frame.fill_text(canvas::Text {
                content: "No CPU, GPU, or memory panels enabled".to_string(),
                position: Point::new(w / 2.0, h / 2.0),
                color: self.palette.text_dim,
                size: iced::Pixels(12.0),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
            return vec![frame.into_geometry()];
        }

        let count = self.gauges.len() as f32;
        let padding = 6.0;
        let available_w = (w - padding * 2.0).max(1.0);
        let slot_w = available_w / count;

        for (index, gauge) in self.gauges.iter().enumerate() {
            let slot_x = padding + index as f32 * slot_w;
            draw_glass_gauge(
                &mut frame,
                gauge,
                self.palette,
                Rectangle {
                    x: slot_x,
                    y: 2.0,
                    width: slot_w,
                    height: (h - 4.0).max(1.0),
                },
            );
        }

        vec![frame.into_geometry()]
    }
}

fn draw_glass_gauge(frame: &mut Frame, gauge: &UsageGauge, palette: GlassPalette, area: Rectangle) {
    const START_ANGLE: f32 = PI * 0.78;
    const END_ANGLE: f32 = PI * 2.22;

    let span = END_ANGLE - START_ANGLE;
    let center = Point::new(area.x + area.width / 2.0, area.y + area.height * 0.49);
    let radius = (area.width * 0.28).min(area.height * 0.42).max(24.0);
    let stroke_width = (radius * 0.17).clamp(6.5, 10.0);
    let enabled = gauge.percent.is_some();

    // Pure flat translucent Liquid Glass circular disc (zero gradients)
    let dial_radius = radius + stroke_width * 0.92;
    let dial = Path::circle(center, dial_radius);
    frame.fill(
        &dial,
        with_alpha(palette.track_bg, palette.surface_alpha(0.38)),
    );
    frame.stroke(
        &dial,
        Stroke::default()
            .with_color(with_alpha(palette.glass_specular, 0.16))
            .with_width(1.0),
    );

    // Recessed glass track arc
    draw_arc(
        frame,
        center,
        radius,
        START_ANGLE,
        END_ANGLE,
        with_alpha(palette.track_bg, 0.65),
        stroke_width + 2.5,
    );

    // Subtle zone hint arcs
    let zone_alpha = if enabled { 0.16 } else { 0.08 };
    draw_arc(
        frame,
        center,
        radius,
        START_ANGLE,
        START_ANGLE + span * 0.60,
        with_alpha(palette.accent_green, zone_alpha),
        stroke_width,
    );
    draw_arc(
        frame,
        center,
        radius,
        START_ANGLE + span * 0.62,
        START_ANGLE + span * 0.84,
        with_alpha(palette.accent_yellow, zone_alpha),
        stroke_width,
    );
    draw_arc(
        frame,
        center,
        radius,
        START_ANGLE + span * 0.86,
        END_ANGLE,
        with_alpha(palette.accent_red, zone_alpha),
        stroke_width,
    );

    // Minimal perimeter ticks
    for tick in 0..=10 {
        let pct = tick as f32 * 10.0;
        let angle = START_ANGLE + span * (pct / 100.0);
        let major = tick % 5 == 0;
        let outer = point_on_circle(center, radius - stroke_width * 0.65, angle);
        let inner = point_on_circle(
            center,
            radius - stroke_width * if major { 1.45 } else { 1.1 },
            angle,
        );
        frame.stroke(
            &Path::line(inner, outer),
            Stroke::default()
                .with_color(with_alpha(
                    palette.glass_specular,
                    if major { 0.45 } else { 0.18 },
                ))
                .with_width(if major { 1.2 } else { 0.75 })
                .with_line_cap(LineCap::Round),
        );
    }

    // Active precision arc (clean & restrained, zero neon bloom)
    let (value_text, value_color) = match gauge.percent {
        Some(percent) => {
            let active_color = if percent < 65.0 {
                lerp_color(gauge.accent, palette.heat_color(percent), 0.30)
            } else {
                palette.heat_color(percent)
            };
            let sweep_end = START_ANGLE + span * (percent / 100.0).max(0.015);

            draw_arc(
                frame,
                center,
                radius,
                START_ANGLE,
                sweep_end,
                active_color,
                stroke_width,
            );

            // Clean precision cap dot at arc end
            let tip_pt = point_on_circle(center, radius, sweep_end);
            frame.fill(&Path::circle(tip_pt, stroke_width * 0.30), Color::WHITE);

            (
                format!("{percent:.0}%"),
                lerp_color(active_color, Color::WHITE, 0.16),
            )
        }
        None => ("N/A".to_string(), palette.text_dim),
    };

    // Bold centered percentage readout
    frame.fill_text(canvas::Text {
        content: value_text,
        position: Point::new(center.x, center.y - radius * 0.12),
        color: value_color,
        size: iced::Pixels((radius * 0.42).clamp(15.0, 22.0)),
        font: Font {
            weight: Weight::Bold,
            ..Font::DEFAULT
        },
        horizontal_alignment: iced::alignment::Horizontal::Center,
        vertical_alignment: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });

    // Telemetry subtitle
    frame.fill_text(canvas::Text {
        content: gauge.subtitle.clone(),
        position: Point::new(center.x, center.y + radius * 0.36),
        color: palette.text_dim,
        size: iced::Pixels(9.5),
        horizontal_alignment: iced::alignment::Horizontal::Center,
        vertical_alignment: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });

    // Liquid Glass label pill underneath dial
    let pill_w = (gauge.label.len() as f32 * 7.0 + 18.0).max(46.0);
    let pill_h = 16.0;
    let pill_x = center.x - pill_w / 2.0;
    let pill_y = area.y + area.height - pill_h - 1.0;
    let pill = rounded_rect_path(Point::new(pill_x, pill_y), Size::new(pill_w, pill_h), 8.0);
    let label_color = if enabled {
        gauge.accent
    } else {
        palette.text_dim
    };
    frame.fill(
        &pill,
        with_alpha(label_color, if enabled { 0.12 } else { 0.06 }),
    );
    frame.stroke(
        &pill,
        Stroke::default()
            .with_color(with_alpha(
                palette.glass_border,
                if enabled { 0.16 } else { 0.08 },
            ))
            .with_width(0.8),
    );

    frame.fill_text(canvas::Text {
        content: gauge.label.clone(),
        position: Point::new(center.x, pill_y + pill_h / 2.0),
        color: if enabled {
            lerp_color(label_color, Color::WHITE, 0.20)
        } else {
            palette.text_dim
        },
        size: iced::Pixels(10.5),
        font: Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        },
        horizontal_alignment: iced::alignment::Horizontal::Center,
        vertical_alignment: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

fn draw_arc(
    frame: &mut Frame,
    center: Point,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    color: Color,
    width: f32,
) {
    let arc_path = Path::new(|builder| {
        builder.arc(canvas::path::Arc {
            center,
            radius,
            start_angle: Radians(start_angle),
            end_angle: Radians(end_angle),
        });
    });
    frame.stroke(
        &arc_path,
        Stroke::default()
            .with_color(color)
            .with_width(width)
            .with_line_cap(LineCap::Round),
    );
}

fn point_on_circle(center: Point, radius: f32, angle: f32) -> Point {
    Point::new(
        center.x + radius * angle.cos(),
        center.y + radius * angle.sin(),
    )
}

/// Frameless gauges body hosted inside a unified `glass_panel_frame`.
pub fn utilization_gauges_body<'a, Message: 'a>(
    cpu: &CpuMetrics,
    gpu: &GpuMetrics,
    memory: &MemoryMetrics,
    show_cpu: bool,
    show_gpu: bool,
    show_memory: bool,
    palette: GlassPalette,
) -> Element<'a, Message> {
    Canvas::new(SystemUsageGauges::new(
        cpu,
        gpu,
        memory,
        show_cpu,
        show_gpu,
        show_memory,
        palette,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
