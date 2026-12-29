use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::metrics::cpu::CpuMetrics;
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::rounded_rect_path;
use crate::theme::GlassPalette;

const CORE_COLUMNS: usize = 4;
const CORE_ROW_HEIGHT: f32 = 15.5;
const CORE_FRAME_OVERHEAD: f32 = 44.0;

/// Pure glassmorphic per-core bars & sparkline dots (zero gradients), frameless for `glass_panel_frame`.
#[derive(Debug)]
struct CpuCoresView {
    per_core_usage: Vec<f32>,
    per_core_history: Vec<Vec<f32>>,
    core_count: usize,
    palette: GlassPalette,
}

impl CpuCoresView {
    fn new(cpu: &CpuMetrics, palette: GlassPalette) -> Self {
        Self {
            per_core_usage: cpu.per_core_usage.clone(),
            per_core_history: cpu
                .per_core_history
                .iter()
                .map(|history| history.values())
                .collect(),
            core_count: cpu.core_count,
            palette,
        }
    }
}

impl<Message> canvas::Program<Message> for CpuCoresView {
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

        if self.core_count == 0 {
            return vec![frame.into_geometry()];
        }

        let cols = if w > 900.0 && self.core_count >= 16 {
            6
        } else if w < 380.0 {
            2
        } else {
            CORE_COLUMNS
        };
        let rows_per_col = self.core_count.div_ceil(cols);
        let col_gap = 10.0;
        let col_w = ((w - col_gap * (cols - 1) as f32) / cols as f32).max(40.0);
        let row_h = (h / rows_per_col.max(1) as f32).clamp(14.5, 24.0);
        let bar_h = (row_h * 0.56).clamp(8.0, 12.0);

        let label_w = 18.0;
        let pct_w = 34.0;
        let show_dots = col_w >= 126.0;
        let dots_w = if show_dots { 34.0 } else { 0.0 };
        let bar_w = (col_w - label_w - pct_w - dots_w - 8.0).max(16.0);

        for i in 0..self.core_count {
            let col = i / rows_per_col;
            let row = i % rows_per_col;

            let x = col as f32 * (col_w + col_gap);
            let y = row as f32 * row_h;

            let usage = self.per_core_usage.get(i).copied().unwrap_or(0.0);
            let bar_color = self.palette.heat_color(usage);

            // Core index
            frame.fill_text(canvas::Text {
                content: format!("{i:>2}"),
                position: Point::new(x, y + row_h * 0.5),
                color: self.palette.text_dim,
                size: iced::Pixels(9.5),
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });

            // Flat recessed glass track
            let bar_x = x + label_w;
            let bar_y = y + (row_h - bar_h) * 0.5;
            let bar_bg = rounded_rect_path(Point::new(bar_x, bar_y), Size::new(bar_w, bar_h), 4.0);
            frame.fill(&bar_bg, with_alpha(self.palette.track_bg, 0.65));
            frame.stroke(
                &bar_bg,
                Stroke::default()
                    .with_color(with_alpha(self.palette.glass_specular, 0.12))
                    .with_width(0.6),
            );

            // Pure flat translucent bar fill (zero gradients, zero neon tip)
            let fill_w = (bar_w * (usage / 100.0).clamp(0.0, 1.0)).min(bar_w);
            if fill_w > 0.5 {
                let bar_fill =
                    rounded_rect_path(Point::new(bar_x, bar_y), Size::new(fill_w, bar_h), 4.0);
                frame.fill(&bar_fill, with_alpha(bar_color, 0.80));
            }

            // Percentage readout
            frame.fill_text(canvas::Text {
                content: format!("{usage:>4.0}%"),
                position: Point::new(bar_x + bar_w + pct_w - 2.0, y + row_h * 0.5),
                color: lerp_color(bar_color, Color::WHITE, 0.16),
                size: iced::Pixels(9.5),
                font: Font {
                    weight: Weight::Medium,
                    ..Font::DEFAULT
                },
                horizontal_alignment: iced::alignment::Horizontal::Right,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });

            // Mini activity heatmap dots
            if show_dots {
                let dots_x = bar_x + bar_w + pct_w + 5.0;
                if let Some(history) = self.per_core_history.get(i) {
                    let num_dots = 12.min(history.len());
                    let start = history.len().saturating_sub(num_dots);
                    let dot_spacing = (dots_w / 12.0).min(2.8);

                    for (j, &val) in history[start..].iter().enumerate() {
                        let dx = dots_x + j as f32 * dot_spacing;
                        let dot_color = self.palette.heat_color(val);
                        let alpha = (val / 100.0).clamp(0.16, 0.95);
                        let dot = Path::circle(Point::new(dx, bar_y + bar_h / 2.0), 1.25);
                        frame.fill(&dot, with_alpha(dot_color, alpha));
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

pub fn cpu_cores_body<'a, Message: 'a>(
    cpu: &CpuMetrics,
    palette: GlassPalette,
) -> Element<'a, Message> {
    Canvas::new(CpuCoresView::new(cpu, palette))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn cpu_cores_preferred_height(cpu: &CpuMetrics) -> f32 {
    let rows = cpu.core_count.max(1).div_ceil(CORE_COLUMNS);
    CORE_FRAME_OVERHEAD + rows as f32 * CORE_ROW_HEIGHT
}
