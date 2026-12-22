use iced::font::{Font, Weight};
use iced::widget::{column, container, row, text, Space};
use iced::{Color, Element, Length, Padding, Theme};

use crate::metrics::memory::MemoryMetrics;
use crate::metrics::network::NetworkMetrics;
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{glass_pill_style, INNER_RADIUS, PILL_RADIUS};
use crate::theme::GlassPalette;

use super::graph::embedded_graph_view;

pub fn network_rate_pills<'a, Message: 'a>(
    net: &'a NetworkMetrics,
    palette: GlassPalette,
) -> Element<'a, Message> {
    row![
        rate_pill(
            format!("↓ {}", NetworkMetrics::format_rate(net.total_rx_rate)),
            palette.net_rx_color,
            palette,
        ),
        rate_pill(
            format!("↑ {}", NetworkMetrics::format_rate(net.total_tx_rate)),
            palette.net_tx_color,
            palette,
        ),
    ]
    .spacing(5)
    .align_y(iced::Alignment::Center)
    .into()
}

/// Frameless Network body hosted inside a unified `glass_panel_frame`.
pub fn network_body<'a, Message: 'a>(
    net: &'a NetworkMetrics,
    palette: GlassPalette,
    expanded_view: bool,
) -> Element<'a, Message> {
    let rx_history = net.rx_history.values();
    let tx_history = net.tx_history.values();

    let max_net = rx_history
        .iter()
        .chain(tx_history.iter())
        .cloned()
        .fold(1024.0_f64, f64::max);

    let rx_f32: Vec<f32> = rx_history.iter().map(|v| *v as f32).collect();
    let tx_f32: Vec<f32> = tx_history.iter().map(|v| *v as f32).collect();

    let rx_graph = embedded_graph_view(
        &rx_f32,
        max_net as f32,
        palette.net_rx_color,
        "Download",
        &NetworkMetrics::format_rate(net.total_rx_rate),
        palette,
    );

    let tx_graph = embedded_graph_view(
        &tx_f32,
        max_net as f32,
        palette.net_tx_color,
        "Upload",
        &NetworkMetrics::format_rate(net.total_tx_rate),
        palette,
    );

    let iface_limit = if expanded_view { 6 } else { 2 };
    let mut interface_rows: Vec<Element<'a, Message>> = Vec::new();
    for interface in net.interfaces.iter().take(iface_limit) {
        interface_rows.push(
            container(
                row![
                    text(&interface.name)
                        .size(10.5)
                        .font(Font {
                            weight: Weight::Medium,
                            ..Font::DEFAULT
                        })
                        .color(palette.text_primary),
                    Space::with_width(Length::Fill),
                    text(format!(
                        "↓ {} ({})",
                        NetworkMetrics::format_rate(interface.rx_rate),
                        MemoryMetrics::format_bytes(interface.received_bytes),
                    ))
                    .size(9.5)
                    .color(palette.net_rx_color),
                    text(format!(
                        "↑ {} ({})",
                        NetworkMetrics::format_rate(interface.tx_rate),
                        MemoryMetrics::format_bytes(interface.transmitted_bytes),
                    ))
                    .size(9.5)
                    .color(palette.net_tx_color),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            )
            .padding(Padding::from([4, 9]))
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
            .into(),
        );
    }

    let mut content = column![
        container(rx_graph)
            .width(Length::Fill)
            .height(Length::FillPortion(1)),
        container(tx_graph)
            .width(Length::Fill)
            .height(Length::FillPortion(1)),
    ]
    .spacing(6)
    .width(Length::Fill)
    .height(Length::Fill);

    for iface_row in interface_rows {
        content = content.push(iface_row);
    }

    content.into()
}

fn rate_pill<'a, Message: 'a>(
    label: String,
    tint: Color,
    palette: GlassPalette,
) -> Element<'a, Message> {
    container(
        text(label)
            .size(10)
            .font(Font {
                weight: Weight::Semibold,
                ..Font::DEFAULT
            })
            .color(lerp_color(tint, Color::WHITE, 0.22)),
    )
    .padding(Padding::from([2, 7]))
    .style(move |_theme: &Theme| glass_pill_style(palette, tint, PILL_RADIUS))
    .into()
}
