use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{draw_embedded_glass_plate, rounded_rect_path, INNER_RADIUS};
use crate::theme::GlassPalette;

/// Pure glassmorphic area graph (zero gradients) with smooth curves and luminous live dot.
#[derive(Debug)]
pub struct Graph {
    data: Vec<f32>,
    max_value: f32,
    color: Color,
    label: Option<String>,
    current_value: Option<String>,
    palette: GlassPalette,
    embedded: bool,
}

impl Graph {
    fn frameless(data: &[f32], max_value: f32, color: Color, palette: GlassPalette) -> Self {
        Self {
            data: data.to_vec(),
            max_value: max_value.max(0.0001),
            color,
            label: None,
            current_value: None,
            palette,
            embedded: false,
        }
    }

    fn embedded(
        data: &[f32],
        max_value: f32,
        color: Color,
        label: &str,
        current_value: &str,
        palette: GlassPalette,
    ) -> Self {
        Self {
            data: data.to_vec(),
            max_value: max_value.max(0.0001),
            color,
            label: Some(label.to_string()),
            current_value: Some(current_value.to_string()),
            palette,
            embedded: true,
        }
    }
}

impl<Message> canvas::Program<Message> for Graph {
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

        if self.embedded {
            draw_embedded_glass_plate(
                &mut frame,
                bounds,
                INNER_RADIUS,
                self.palette,
                Some(self.color),
            );
        }

        let padding_x = if self.embedded { 10.0 } else { 4.0 };
        let padding_top = if self.embedded { 8.0 } else { 4.0 };
        let padding_bottom = if self.embedded { 8.0 } else { 6.0 };
        let header_h = if self.embedded { 22.0 } else { 0.0 };
        let graph_h = (h - padding_top - padding_bottom - header_h).max(1.0);
        let graph_y = padding_top + header_h;
        let graph_bottom = graph_y + graph_h;

        // Subtle glass grid lines
        for i in 1..4 {
            let y = graph_y + graph_h * (i as f32 / 4.0);
            let grid_line = Path::line(Point::new(padding_x, y), Point::new(w - padding_x, y));
            frame.stroke(
                &grid_line,
                Stroke::default()
                    .with_color(with_alpha(self.palette.glass_specular, 0.08))
                    .with_width(0.75),
            );
        }

        // Baseline hairline
        let baseline = Path::line(
            Point::new(padding_x, graph_bottom),
            Point::new(w - padding_x, graph_bottom),
        );
        frame.stroke(
            &baseline,
            Stroke::default()
                .with_color(with_alpha(self.palette.glass_specular, 0.14))
                .with_width(0.75),
        );

        // Smooth curve + flat translucent glass area fill (zero gradients)
        if self.data.len() >= 2 {
            let data_len = self.data.len();
            let graph_w = (w - padding_x * 2.0).max(1.0);
            let step = graph_w / (data_len.max(2) - 1) as f32;

            let points: Vec<Point> = self
                .data
                .iter()
                .enumerate()
                .map(|(i, &raw)| {
                    let x = padding_x + i as f32 * step;
                    let norm = (raw / self.max_value).clamp(0.0, 1.0);
                    let y = graph_y + graph_h * (1.0 - norm);
                    Point::new(x, y)
                })
                .collect();

            let line_path = build_smooth_curve(&points, false, graph_bottom);
            let fill_path = build_smooth_curve(&points, true, graph_bottom);

            // Pure flat subtle translucent area fill (no gradient, no glow)
            frame.fill(&fill_path, with_alpha(self.color, 0.11));

            // Crisp, refined data curve (no neon bloom)
            frame.stroke(
                &line_path,
                Stroke::default()
                    .with_color(self.color)
                    .with_width(1.75)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            );

            // Clean precision endpoint dot (no multi-ring glow)
            if let Some(&last) = points.last() {
                frame.fill(&Path::circle(last, 2.8), self.color);
                frame.stroke(
                    &Path::circle(last, 2.8),
                    Stroke::default()
                        .with_color(with_alpha(Color::WHITE, 0.70))
                        .with_width(0.8),
                );
            }
        }

        if let Some(label) = &self.label {
            let dot_x = padding_x + 4.0;
            let dot_y = padding_top + 7.5;
            frame.fill(&Path::circle(Point::new(dot_x, dot_y), 2.2), self.color);

            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(padding_x + 12.0, padding_top + 0.5),
                color: self.palette.text_secondary,
                size: iced::Pixels(11.0),
                font: Font {
                    weight: Weight::Medium,
                    ..Font::DEFAULT
                },
                ..canvas::Text::default()
            });
        }

        if let Some(current_value) = &self.current_value {
            let pill_w = (current_value.chars().count() as f32 * 7.2 + 14.0)
                .clamp(42.0, (w * 0.48).max(42.0));
            let pill_h = 18.0;
            let pill_x = (w - padding_x - pill_w).max(padding_x);
            let pill_y = padding_top - 1.5;
            let pill =
                rounded_rect_path(Point::new(pill_x, pill_y), Size::new(pill_w, pill_h), 9.0);
            frame.fill(&pill, with_alpha(self.color, 0.12));
            frame.stroke(
                &pill,
                Stroke::default()
                    .with_color(with_alpha(self.palette.glass_border, 0.16))
                    .with_width(0.8),
            );

            frame.fill_text(canvas::Text {
                content: current_value.clone(),
                position: Point::new(pill_x + pill_w / 2.0, pill_y + pill_h / 2.0),
                color: lerp_color(self.color, Color::WHITE, 0.20),
                size: iced::Pixels(11.5),
                font: Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                },
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }

        vec![frame.into_geometry()]
    }
}

fn build_smooth_curve(points: &[Point], closed_fill: bool, baseline_y: f32) -> Path {
    Path::new(|builder| {
        if points.is_empty() {
            return;
        }
        let first = points[0];
        if closed_fill {
            builder.move_to(Point::new(first.x, baseline_y));
            builder.line_to(first);
        } else {
            builder.move_to(first);
        }

        if points.len() == 2 {
            builder.line_to(points[1]);
        } else {
            for i in 1..points.len() - 1 {
                let curr = points[i];
                let next = points[i + 1];
                let mid = Point::new((curr.x + next.x) * 0.5, (curr.y + next.y) * 0.5);
                builder.quadratic_curve_to(curr, mid);
            }
            if let (Some(&prev), Some(&last)) = (points.get(points.len() - 2), points.last()) {
                builder.quadratic_curve_to(prev, last);
            }
        }

        if closed_fill {
            if let Some(&last) = points.last() {
                builder.line_to(Point::new(last.x, baseline_y));
            }
            builder.close();
        }
    })
}

/// Frameless graph body designed to sit inside a unified `glass_panel_frame`.
pub fn graph_body_view<'a, Message: 'a>(
    data: &[f32],
    max_value: f32,
    color: Color,
    palette: GlassPalette,
) -> Element<'a, Message> {
    Canvas::new(Graph::frameless(data, max_value, color, palette))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Embedded inner-glass graph for GPU and Network cards.
pub fn embedded_graph_view<'a, Message: 'a>(
    data: &[f32],
    max_value: f32,
    color: Color,
    label: &str,
    current_value: &str,
    palette: GlassPalette,
) -> Element<'a, Message> {
    Canvas::new(Graph::embedded(
        data,
        max_value,
        color,
        label,
        current_value,
        palette,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
