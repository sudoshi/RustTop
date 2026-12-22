use iced::font::{Font, Weight};
use iced::widget::{button, row, text, Space};
use iced::{Element, Length, Padding, Theme};

use crate::config::{LayoutPreset, RuntimeOptions};
use crate::theme::glass::{glass_button_style, CARD_RADIUS};
use crate::theme::{self, GlassPalette};
use crate::ui::app::Message;
use crate::ui::widgets::liquid_glass::liquid_glass;

pub fn settings_panel_view(
    settings: &RuntimeOptions,
    has_modified_panels: bool,
    palette: GlassPalette,
) -> Element<'_, Message> {
    let opacity_pct = (settings.window_opacity * 100.0).round() as u32;
    let window_size_label = format!("{:.0}×{:.0}", settings.window.width, settings.window.height);
    let window_size_label = format!(
        "{:.0}×{:.0}",
        settings.window.width, settings.window.height
    );

    let mut content = row![
        text("Customize")
            .size(12.5)
            .font(Font {
                weight: Weight::Semibold,
                ..Font::DEFAULT
            })
            .color(palette.accent_cyan),
        layout_button(
            "Balanced",
            LayoutPreset::Balanced,
            settings.layout_preset,
            palette,
        ),
        layout_button(
            "Process",
            LayoutPreset::FocusProcesses,
            settings.layout_preset,
            palette,
        ),
        layout_button(
            "Minimal",
            LayoutPreset::Minimal,
            settings.layout_preset,
            palette,
        ),
        button(text(format!("Split {}", settings.split_ratio.label())).size(11))
            .on_press(Message::CycleSplitRatio)
            .padding(Padding::from([4, 9]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(palette, false, palette.accent_blue, status)
            }),
        text(window_size_label).size(10.5).color(palette.text_dim),
        text(window_size_label)
            .size(10.5)
            .color(palette.text_dim),
        Space::with_width(Length::Fill),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);

    if has_modified_panels {
        content = content.push(
            button(text("Restore Panels").size(11))
                .on_press(Message::RestoreAllPanels)
                .padding(Padding::from([4, 9]))
                .style(move |_theme: &Theme, status| {
                    glass_button_style(palette, false, palette.accent_orange, status)
                }),
        );
    }

    content = content
        .push(
            button(text(theme::theme_label(&settings.theme)).size(11))
                .on_press(Message::CycleTheme)
                .padding(Padding::from([4, 9]))
                .style(move |_theme: &Theme, status| {
                    glass_button_style(palette, false, palette.accent_magenta, status)
                }),
        )
        .push(
            button(
                text(if settings.transparent_background {
                    "Glass"
                } else {
                    "Solid"
                })
                .size(11),
            )
            .on_press(Message::ToggleTransparency)
            .padding(Padding::from([4, 9]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(
                    palette,
                    settings.transparent_background,
                    palette.accent_cyan,
                    status,
                )
            }),
        )
        .push(
            row![
                button(text("−").size(11))
                    .on_press(Message::AdjustOpacity(-0.08))
                    .padding(Padding::from([4, 7]))
                    .style(move |_theme: &Theme, status| {
                        glass_button_style(palette, false, palette.accent_cyan, status)
                    }),
                text(format!("{opacity_pct}%"))
                    .size(11)
                    .font(Font {
                        weight: Weight::Medium,
                        ..Font::DEFAULT
                    })
                    .color(palette.text_primary),
                button(text("+").size(11))
                    .on_press(Message::AdjustOpacity(0.08))
                    .padding(Padding::from([4, 7]))
                    .style(move |_theme: &Theme, status| {
                        glass_button_style(palette, false, palette.accent_cyan, status)
                    }),
            ]
            .spacing(4)
            .align_y(iced::Alignment::Center),
        )
        .push(
            button(
                text(if settings.compact_mode {
                    "Dense"
                } else {
                    "Roomy"
                })
                .size(11),
            )
            .on_press(Message::ToggleCompactMode)
            .padding(Padding::from([4, 9]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(palette, settings.compact_mode, palette.accent_blue, status)
            }),
        )
        .push(
            button(
                text(if settings.alerts.enabled {
                    "Alerts"
                } else {
                    "Muted"
                })
                .size(11),
            )
            .on_press(Message::ToggleAlerts)
            .padding(Padding::from([4, 9]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(
                    palette,
                    settings.alerts.enabled,
                    palette.accent_green,
                    status,
                )
            }),
        )
        .push(
            button(text("Done").size(11))
                .on_press(Message::ToggleSettings)
                .padding(Padding::from([4, 9]))
                .style(move |_theme: &Theme, status| {
                    glass_button_style(palette, false, palette.text_secondary, status)
                }),
        );

    liquid_glass(content, palette)
        .elevated(true)
        .radius(CARD_RADIUS)
        .bezel(14.0)
        .padding(Padding::from([7, 13]))
        .width(Length::Fill)
        .height(Length::Shrink)
        .into()
}

fn layout_button<'a>(
    label: &'static str,
    preset: LayoutPreset,
    current: LayoutPreset,
    palette: GlassPalette,
) -> Element<'a, Message> {
    let active = preset == current;
    button(text(label).size(11).font(Font {
        weight: if active {
            Weight::Semibold
        } else {
            Weight::Normal
        },
        ..Font::DEFAULT
    }))
    .on_press(Message::ApplyLayoutPreset(preset))
    .padding(Padding::from([4, 9]))
    .style(move |_theme: &Theme, status| {
        glass_button_style(palette, active, palette.accent_cyan, status)
    })
    .into()
}
