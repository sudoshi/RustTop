use iced::font::{Font, Weight};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::{button, column, container, row, text, Row, Space};
use iced::{mouse, Color, Element, Length, Padding, Point, Rectangle, Renderer, Theme};

use crate::config::PanelId;
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{
    glass_button_style, glass_pill_style, panel_control_button_style, CARD_RADIUS, PILL_RADIUS,
};
use crate::theme::GlassPalette;
use crate::ui::app::Message;
use crate::ui::widgets::liquid_glass::liquid_glass;

pub struct PanelChrome<'a> {
    pub id: PanelId,
    pub title: String,
    pub accent: Color,
    pub summary: Option<String>,
    pub extra_header: Option<Element<'a, Message>>,
    pub contracted: bool,
    pub focused: bool,
    pub palette: GlassPalette,
}

pub struct DockItem {
    pub id: PanelId,
    pub label: &'static str,
    pub live_value: String,
    pub accent: Color,
}

#[derive(Debug, Clone, Copy)]
enum PanelIconKind {
    Contract,
    Expand,
    Focus,
    Restore,
    Dock,
    Undock,
}

#[derive(Debug)]
struct VectorIcon {
    kind: PanelIconKind,
    color: Color,
}

impl<M> canvas::Program<M> for VectorIcon {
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
        let cx = w * 0.5;
        let cy = h * 0.5;
        let r = (w.min(h) * 0.34).max(2.5);
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.45)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.kind {
            PanelIconKind::Contract => {
                frame.stroke(
                    &Path::line(Point::new(cx - r, cy), Point::new(cx + r, cy)),
                    stroke,
                );
            }
            PanelIconKind::Expand => {
                frame.stroke(
                    &Path::line(Point::new(cx - r, cy), Point::new(cx + r, cy)),
                    stroke,
                );
                frame.stroke(
                    &Path::line(Point::new(cx, cy - r), Point::new(cx, cy + r)),
                    stroke,
                );
            }
            PanelIconKind::Focus => {
                // Top-right outward arrow
                let p1 = Path::new(|b| {
                    b.move_to(Point::new(cx + 0.5, cy - 0.5));
                    b.line_to(Point::new(cx + r, cy - r));
                    b.move_to(Point::new(cx + r * 0.2, cy - r));
                    b.line_to(Point::new(cx + r, cy - r));
                    b.line_to(Point::new(cx + r, cy - r * 0.2));
                });
                // Bottom-left outward arrow
                let p2 = Path::new(|b| {
                    b.move_to(Point::new(cx - 0.5, cy + 0.5));
                    b.line_to(Point::new(cx - r, cy + r));
                    b.move_to(Point::new(cx - r * 0.2, cy + r));
                    b.line_to(Point::new(cx - r, cy + r));
                    b.line_to(Point::new(cx - r, cy + r * 0.2));
                });
                frame.stroke(&p1, stroke);
                frame.stroke(&p2, stroke);
            }
            PanelIconKind::Restore => {
                // Two inward-pointing corner arrows
                let p1 = Path::new(|b| {
                    b.move_to(Point::new(cx + r, cy - r));
                    b.line_to(Point::new(cx + 0.8, cy - 0.8));
                    b.move_to(Point::new(cx + r * 0.8, cy - 0.8));
                    b.line_to(Point::new(cx + 0.8, cy - 0.8));
                    b.line_to(Point::new(cx + 0.8, cy - r * 0.8));
                });
                let p2 = Path::new(|b| {
                    b.move_to(Point::new(cx - r, cy + r));
                    b.line_to(Point::new(cx - 0.8, cy + 0.8));
                    b.move_to(Point::new(cx - r * 0.8, cy + 0.8));
                    b.line_to(Point::new(cx - 0.8, cy + 0.8));
                    b.line_to(Point::new(cx - 0.8, cy + r * 0.8));
                });
                frame.stroke(&p1, stroke);
                frame.stroke(&p2, stroke);
            }
            PanelIconKind::Dock => {
                // Downward arrow into dock tray bar
                let arrow = Path::new(|b| {
                    b.move_to(Point::new(cx, cy - r));
                    b.line_to(Point::new(cx, cy + r * 0.35));
                    b.move_to(Point::new(cx - r * 0.55, cy - r * 0.15));
                    b.line_to(Point::new(cx, cy + r * 0.42));
                    b.line_to(Point::new(cx + r * 0.55, cy - r * 0.15));
                    b.move_to(Point::new(cx - r * 0.85, cy + r * 0.92));
                    b.line_to(Point::new(cx + r * 0.85, cy + r * 0.92));
                });
                frame.stroke(&arrow, stroke);
            }
            PanelIconKind::Undock => {
                // Up-right restore arrow
                let arrow = Path::new(|b| {
                    b.move_to(Point::new(cx - r * 0.7, cy + r * 0.7));
                    b.line_to(Point::new(cx + r * 0.7, cy - r * 0.7));
                    b.move_to(Point::new(cx - r * 0.1, cy - r * 0.7));
                    b.line_to(Point::new(cx + r * 0.7, cy - r * 0.7));
                    b.line_to(Point::new(cx + r * 0.7, cy + r * 0.1));
                });
                frame.stroke(&arrow, stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

fn icon_button<'a>(
    kind: PanelIconKind,
    active: bool,
    accent: Color,
    palette: GlassPalette,
    message: Message,
) -> Element<'a, Message> {
    let icon_color = if active {
        lerp_color(accent, Color::WHITE, 0.30)
    } else {
        palette.text_secondary
    };

    let icon = Canvas::new(VectorIcon {
        kind,
        color: icon_color,
    })
    .width(Length::Fixed(11.0))
    .height(Length::Fixed(11.0));

    button(
        container(icon)
            .center_x(Length::Fixed(16.0))
            .center_y(Length::Fixed(16.0)),
    )
    .on_press(message)
    .padding(Padding::from([2, 2]))
    .style(move |_theme: &Theme, status| {
        panel_control_button_style(palette, active, accent, status)
    })
    .into()
}

/// Unified iOS 26 Liquid Glass panel wrapper with optical squircle bevel speculars,
/// pointer-following touch glow, and Expand/Contract, Focus, and Dock vector controls.
pub fn glass_panel_frame<'a>(
    chrome: PanelChrome<'a>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let palette = chrome.palette;
    let accent = chrome.accent;
    let id = chrome.id;
    let contracted = chrome.contracted && !chrome.focused;
    let focused = chrome.focused;

    let status_dot = container(Space::with_width(Length::Fixed(7.0)))
        .width(Length::Fixed(7.0))
        .height(Length::Fixed(7.0))
        .style(move |_theme: &Theme| container::Style {
            background: Some(accent.into()),
            border: iced::Border {
                color: with_alpha(Color::WHITE, 0.42),
                width: 0.75,
                radius: PILL_RADIUS.into(),
            },
            ..Default::default()
        });

    let title_text = text(chrome.title)
        .size(12.5)
        .font(Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        })
        .color(palette.text_primary);

    let mut header = Row::new()
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .push(status_dot)
        .push(title_text);

    if let Some(extra) = chrome.extra_header {
        header = header.push(extra);
    }

    header = header.push(Space::with_width(Length::Fill));

    if let Some(summary) = chrome.summary {
        let summary_pill = container(
            text(summary)
                .size(10.0)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(lerp_color(accent, Color::WHITE, 0.24)),
        )
        .padding(Padding::from([2, 7]))
        .style(move |_theme: &Theme| glass_pill_style(palette, accent, PILL_RADIUS));
        header = header.push(summary_pill);
    }

    let mut controls = Row::new().spacing(4).align_y(iced::Alignment::Center);
    if !focused {
        controls = controls.push(icon_button(
            if contracted {
                PanelIconKind::Expand
            } else {
                PanelIconKind::Contract
            },
            contracted,
            accent,
            palette,
            Message::ToggleContractPanel(id),
        ));
    }

    controls = controls
        .push(icon_button(
            if focused {
                PanelIconKind::Restore
            } else {
                PanelIconKind::Focus
            },
            focused,
            palette.accent_cyan,
            palette,
            Message::ToggleFocusPanel(id),
        ))
        .push(icon_button(
            PanelIconKind::Dock,
            false,
            palette.accent_blue,
            palette,
            Message::DockPanel(id),
        ));

    header = header.push(controls);

    if contracted {
        return liquid_glass(header, palette)
            .tint(Some(accent))
            .radius(CARD_RADIUS)
            .bezel(13.0)
            .padding(Padding::from([7, 13]))
            .width(Length::Fill)
            .height(Length::Shrink)
            .into();
    }

    liquid_glass(
        column![header, body]
            .spacing(7)
            .width(Length::Fill)
            .height(Length::Fill),
        palette,
    )
    .tint(Some(accent))
    .radius(CARD_RADIUS)
    .bezel(17.0)
    .padding(Padding::from([10, 14]))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Floating iOS 26 Liquid Glass Dock capsule bar for docked panels with live telemetry.
pub fn dock_bar_view<'a>(items: Vec<DockItem>, palette: GlassPalette) -> Element<'a, Message> {
    let mut dock_row = Row::new().spacing(7).align_y(iced::Alignment::Center).push(
        text("Dock")
            .size(11)
            .font(Font {
                weight: Weight::Semibold,
                ..Font::DEFAULT
            })
            .color(palette.text_dim),
    );

    for item in items {
        let accent = item.accent;
        let dot = container(Space::with_width(Length::Fixed(6.0)))
            .width(Length::Fixed(6.0))
            .height(Length::Fixed(6.0))
            .style(move |_theme: &Theme| container::Style {
                background: Some(accent.into()),
                border: iced::Border {
                    radius: PILL_RADIUS.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

        let undock_icon = Canvas::new(VectorIcon {
            kind: PanelIconKind::Undock,
            color: palette.text_secondary,
        })
        .width(Length::Fixed(10.0))
        .height(Length::Fixed(10.0));

        let pill_content = row![
            dot,
            text(item.label)
                .size(11)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(palette.text_primary),
            text(item.live_value)
                .size(10.5)
                .color(lerp_color(accent, Color::WHITE, 0.22)),
            undock_icon,
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);

        dock_row = dock_row.push(
            button(pill_content)
                .on_press(Message::UndockPanel(item.id))
                .padding(Padding::from([4, 11]))
                .style(move |_theme: &Theme, status| {
                    glass_button_style(palette, false, accent, status)
                }),
        );
    }

    dock_row = dock_row.push(Space::with_width(Length::Fill)).push(
        button(text("Restore All").size(10.5).font(Font {
            weight: Weight::Medium,
            ..Font::DEFAULT
        }))
        .on_press(Message::RestoreAllPanels)
        .padding(Padding::from([4, 11]))
        .style(move |_theme: &Theme, status| {
            glass_button_style(palette, false, palette.accent_cyan, status)
        }),
    );

    liquid_glass(dock_row, palette)
        .elevated(true)
        .radius(20.0)
        .bezel(13.0)
        .padding(Padding::from([6, 14]))
        .width(Length::Fill)
        .height(Length::Shrink)
        .into()
}
